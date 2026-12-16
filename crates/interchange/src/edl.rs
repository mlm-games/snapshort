//! CMX3600 EDL: the oldest and most widely understood cut list.
//!
//! Export writes drop-frame timecode for 29.97/59.94 rates, `D`/`W`
//! transition events with lengths, `M2` speed-change events, and
//! `* FROM CLIP NAME:` comments. Import reads CMX3600 documents back into a
//! timeline: events grouped by track designator, dissolves and wipes become
//! transitions, speed changes become clip speed (scaling the source range),
//! and `* FROM CLIP NAME:` restores the media path when present.

use std::collections::HashMap;

use miniter_domain::{
    AudioClip, Clip, ClipId, ClipKind, MediaDuration, Timestamp, Timeline, Track, TrackKind,
    Transition, TransitionKind, VideoClip,
};

use crate::{InterchangeError, Rate};

/// A CMX3600 EDL for the timeline.
pub fn export_edl(title: &str, timeline: &Timeline, rate: Rate) -> String {
    let drop = is_drop_frame(rate);
    let mut out = String::new();
    out.push_str(&format!("TITLE: {}\n", sanitize(title)));
    out.push_str(&format!(
        "FCM: {}\n\n",
        if drop { "DROP FRAME" } else { "NON-DROP FRAME" }
    ));

    let mut event = 1u32;
    for kind in [TrackKind::Video, TrackKind::Audio] {
        let designator = track_letter(kind);
        for track in timeline.tracks.iter().filter(|t| t.kind == kind) {
            let mut clips: Vec<&Clip> = track.clips.iter().collect();
            clips.sort_by_key(|c| c.timeline_start.0);
            for clip in clips {
                let (reel, from, to, path) = match &clip.kind {
                    ClipKind::Video(v) => (
                        reel_name(&v.source_path),
                        clip.source_start.as_micros(),
                        clip.source_end.as_micros(),
                        v.source_path.as_str(),
                    ),
                    ClipKind::Audio(a) => (
                        reel_name(&a.source_path),
                        clip.source_start.as_micros(),
                        clip.source_end.as_micros(),
                        a.source_path.as_str(),
                    ),
                    _ => continue,
                };
                let record_in = clip.timeline_start.as_micros();
                let record_out = clip.timeline_end().as_micros();
                let transition = clip
                    .transition_in
                    .as_ref()
                    .map(|t| {
                        let code = match t.kind {
                            TransitionKind::CrossFade | TransitionKind::Dissolve => "D",
                            TransitionKind::FadeThroughBlack => "D",
                            TransitionKind::WipeFromLeft
                            | TransitionKind::WipeFromRight
                            | TransitionKind::WipeFromTop
                            | TransitionKind::WipeFromBottom => "W",
                            _ => "D",
                        };
                        let frames = frames_at(t.duration.as_micros(), rate);
                        format!("{code} {frames:03}")
                    })
                    .unwrap_or_else(|| "C".to_string());
                out.push_str(&format!(
                    "{event:03}  {reel:8} {designator:5} {transition}    {src_in} {src_out} {rec_in} {rec_out}\n",
                    event = event,
                    reel = reel,
                    designator = designator,
                    transition = transition,
                    src_in = timecode(from, rate),
                    src_out = timecode(to, rate),
                    rec_in = timecode(record_in, rate),
                    rec_out = timecode(record_out, rate),
                ));
                if (clip.speed - 1.0).abs() > 0.001 {
                    let percent = (clip.speed * 100.0).round() as i64;
                    out.push_str(&format!("M2     {percent:03}%\n"));
                }
                out.push_str(&format!(
                    "* FROM CLIP NAME: {}\n",
                    name_of(path)
                ));
                event += 1;
            }
        }
    }

    if event == 1 {
        out.push_str("* No cuts in the timeline.\n");
    }
    out
}

pub fn import_edl(text: &str, rate: Rate) -> Result<Timeline, InterchangeError> {
    let drop = text.to_ascii_lowercase().contains("drop frame")
        || (rate.den > 1 && (rate.num as f64 / rate.den as f64 - 29.97).abs() < 0.1);
    let mut timeline = Timeline::new();
    let mut tracks: HashMap<String, usize> = HashMap::new();
    let mut last_clip: HashMap<String, usize> = HashMap::new();
    let mut last_event_track: HashMap<String, String> = HashMap::new();
    let mut pending_name: Option<String> = None;
    let mut pending_speed: HashMap<String, f64> = HashMap::new();

    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with("TITLE:") || line.starts_with("FCM:") {
            continue;
        }
        if let Some(rest) = line.strip_prefix("* FROM CLIP NAME:") {
            pending_name = Some(rest.trim().to_string());
            continue;
        }
        if line.starts_with('*') {
            continue;
        }
        if let Some(rest) = line.strip_prefix("M2") {
            let pct: f64 = rest
                .trim()
                .trim_end_matches('%')
                .trim()
                .parse()
                .unwrap_or(100.0);
            if let Some(key) = last_event_track.values().next().cloned() {
                pending_speed.insert(key, pct / 100.0);
            }
            continue;
        }
        let Some(event) = parse_event_line(line, rate, drop) else {
            continue;
        };
        let key = format!("{}:{}", event.designator, event.track_no);
        let idx = match tracks.get(&key) {
            Some(&i) => i,
            None => {
                let kind = if event.designator.starts_with('A') {
                    TrackKind::Audio
                } else if event.designator.starts_with('T') {
                    TrackKind::Text
                } else {
                    TrackKind::Video
                };
                let name = match kind {
                    TrackKind::Video => format!("V{}", event.track_no.max(1)),
                    TrackKind::Audio => format!("A{}", event.track_no.max(1)),
                    _ => format!("T{}", event.track_no.max(1)),
                };
                timeline.add_track(Track::new(kind, name));
                let i = timeline.tracks.len() - 1;
                tracks.insert(key.clone(), i);
                i
            }
        };
        let speed = pending_speed.remove(&key).unwrap_or(1.0);
        let src_len_us = (event.src_out_us - event.src_in_us).max(0);
        let rec_len_us = (event.rec_out_us - event.rec_in_us).max(0);
        let dur_us = if speed > 0.0 && (speed - 1.0).abs() > 0.001 && rec_len_us > 0 {
            rec_len_us
        } else if src_len_us > 0 {
            src_len_us
        } else {
            rec_len_us
        }
        .max(1);
        let path = pending_name
            .take()
            .unwrap_or(event.reel.clone());
        let mut clip = Clip {
            id: ClipId::new(),
            timeline_start: Timestamp(event.rec_in_us.max(0)),
            timeline_duration: MediaDuration::from_micros(dur_us),
            source_start: MediaDuration::from_micros(event.src_in_us.max(0)),
            source_end: MediaDuration::from_micros((event.src_in_us + src_len_us).max(event.src_in_us + dur_us)),
            source_total_duration: MediaDuration::from_micros(
                (event.src_in_us + src_len_us).max(1),
            ),
            speed,
            volume: 1.0,
            opacity: 1.0,
            muted: false,
            transition_in: event.transition.clone(),
            transition_out: None,
            kind: match timeline.tracks[idx].kind {
                TrackKind::Audio => ClipKind::Audio(AudioClip {
                    source_path: path,
                    sample_rate: 48000,
                    channels: 2,
                    filters: Vec::new(),
                }),
                TrackKind::Text => ClipKind::Text(miniter_domain::TextOverlay {
                    text: path,
                    style: Default::default(),
                }),
                _ => ClipKind::Video(VideoClip {
                    source_path: path,
                    width: 1920,
                    height: 1080,
                    fps: rate.as_f64(),
                    filters: Vec::new(),
                    audio_filters: Vec::new(),
                    masks: Vec::new(),
                }),
            },
            keyframes: Default::default(),
            blend_mode: Default::default(),
        };
        if speed > 0.0 && (speed - 1.0).abs() > 0.001 {
            clip.source_end = MediaDuration::from_micros(
                clip.source_start.as_micros() + (dur_us as f64 * speed).round() as i64,
            );
            clip.source_total_duration = MediaDuration::from_micros(
                clip.source_end.as_micros().max(1),
            );
        }
        let clip_idx = timeline.tracks[idx].clips.len();
        timeline.tracks[idx].clips.push(clip);
        last_clip.insert(key.clone(), clip_idx);
        last_event_track.insert(key.clone(), key);
    }

    for track in timeline.tracks.iter_mut() {
        track.clips.sort_by_key(|c| c.timeline_start.0);
    }
    if timeline.tracks.is_empty() {
        return Err(InterchangeError::Other(
            "the EDL holds no events".into(),
        ));
    }
    Ok(timeline)
}

struct EventLine {
    reel: String,
    designator: String,
    track_no: i64,
    transition: Option<Transition>,
    src_in_us: i64,
    src_out_us: i64,
    rec_in_us: i64,
    rec_out_us: i64,
}

fn parse_event_line(line: &str, rate: Rate, drop: bool) -> Option<EventLine> {
    let parts: Vec<&str> = line.split_whitespace().collect();
    if parts.len() < 6 {
        return None;
    }
    let _event_no: u32 = parts[0].parse().ok()?;
    let reel = parts[1].to_string();
    let designator = parts[2].to_string();
    let track_no: i64 = designator
        .chars()
        .filter(|c| c.is_ascii_digit())
        .collect::<String>()
        .parse()
        .unwrap_or(0);
    let mut idx = 3usize;
    let mut transition = None;
    if idx < parts.len() {
        match parts[idx] {
            "C" => idx += 1,
            "D" | "W" => {
                let frames: i64 = parts.get(idx + 1).and_then(|s| s.parse().ok()).unwrap_or(0);
                transition = Some(Transition {
                    kind: if parts[idx] == "W" {
                        TransitionKind::WipeFromLeft
                    } else {
                        TransitionKind::CrossFade
                    },
                    duration: MediaDuration::from_micros(frames_us(frames, rate)),
                });
                idx += 2;
            }
            "K" => {
                idx += 1;
            }
            _ => {}
        }
    }
    if idx + 3 >= parts.len() {
        return None;
    }
    Some(EventLine {
        reel,
        designator,
        track_no,
        transition,
        src_in_us: parse_timecode(parts[idx], rate, drop)?,
        src_out_us: parse_timecode(parts[idx + 1], rate, drop)?,
        rec_in_us: parse_timecode(parts[idx + 2], rate, drop)?,
        rec_out_us: parse_timecode(parts[idx + 3], rate, drop)?,
    })
}

pub fn parse_timecode(stamp: &str, rate: Rate, drop: bool) -> Option<i64> {
    let sep = if stamp.contains(';') { ';' } else { ':' };
    let fields: Vec<&str> = stamp.split(sep).collect();
    if fields.len() != 4 {
        return None;
    }
    let h: i64 = fields[0].parse().ok()?;
    let m: i64 = fields[1].parse().ok()?;
    let s: i64 = fields[2].parse().ok()?;
    let f: i64 = fields[3].parse().ok()?;
    let fps = ((rate.num + rate.den / 2) / rate.den).max(1) as i64;
    let mut frames = ((h * 3600 + m * 60 + s) * fps) + f;
    if drop && fps >= 29 {
        let total_minutes = h * 60 + m;
        frames -= 2 * (total_minutes - total_minutes / 10);
    }
    Some(frames_us(frames, rate))
}

fn frames_us(frames: i64, rate: Rate) -> i64 {
    // frames * den/num seconds
    let num = rate.num.max(1) as i128;
    let den = rate.den.max(1) as i128;
    ((frames as i128 * den * 1_000_000) / num) as i64
}

pub fn is_drop_frame(rate: Rate) -> bool {
    let fps = rate.as_f64();
    (fps - 29.97).abs() < 0.1 || (fps - 59.94).abs() < 0.1
}

/// `HH:MM:SS:FF` at the sequence rate (drop-frame `;` separator at
/// 29.97/59.94). The seconds count whole seconds of *frame slots*, so a
/// 23.976 sequence labels 24 slots per second and its clock runs slightly
/// fast against wall time, exactly as NLEs write it.
pub fn timecode(us: i64, rate: Rate) -> String {
    let drop = is_drop_frame(rate);
    let fps = ((rate.num + rate.den / 2) / rate.den).max(1) as i64;
    let mut frames = frames_at(us, rate);
    if drop {
        // Compensate: every minute except every tenth loses 2 (or 4 at 59.94)
        // frame labels.
        let per_minute = if fps >= 59 { 4i64 } else { 2i64 };
        let total_minutes = frames / (fps * 60);
        frames += per_minute * (total_minutes - total_minutes / 10);
    }
    let f = frames % fps;
    let seconds = frames / fps;
    let (h, m, s) = (seconds / 3600, (seconds / 60) % 60, seconds % 60);
    let sep = if drop { ';' } else { ':' };
    format!("{h:02}:{m:02}:{s:02}{sep}{f:02}")
}

pub fn frames_at(us: i64, rate: Rate) -> i64 {
    let num = rate.num as i128;
    let den = rate.den as i128;
    ((us.max(0) as i128 * num) / (1_000_000 * den)) as i64
}

/// CMX reel names are 8 characters and uppercase.
fn reel_name(path: &str) -> String {
    let stem = name_of(path);
    let cleaned: String = stem
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase();
    let mut reel = cleaned;
    reel.truncate(8);
    if reel.is_empty() {
        reel.push_str("BL");
    }
    reel
}

fn name_of(path: &str) -> String {
    std::path::Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("clip")
        .to_string()
}

fn track_letter(kind: TrackKind) -> &'static str {
    match kind {
        TrackKind::Audio => "A",
        _ => "V",
    }
}

/// EDL titles have a fixed shape.
fn sanitize(title: &str) -> String {
    title
        .chars()
        .filter(|c| c.is_ascii_alphanumeric() || *c == ' ' || *c == '-' || *c == '_')
        .take(64)
        .collect::<String>()
        .trim()
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use miniter_domain::{
        BlendMode, Clip, ClipId, ClipKind, KeyframeCurve, MediaDuration, Timeline, Timestamp,
        Track, TrackKind, VideoClip,
    };

    fn clip(start_us: i64, length_us: i64, path: &str) -> Clip {
        Clip {
            id: ClipId::new(),
            timeline_start: Timestamp::from_micros(start_us),
            timeline_duration: MediaDuration::from_micros(length_us),
            source_start: MediaDuration::ZERO,
            source_end: MediaDuration::from_micros(length_us),
            source_total_duration: MediaDuration::from_micros(length_us * 4),
            speed: 1.0,
            volume: 1.0,
            opacity: 1.0,
            muted: false,
            transition_in: None,
            transition_out: None,
            kind: ClipKind::Video(VideoClip {
                source_path: path.into(),
                width: 1920,
                height: 1080,
                fps: 24.0,
                filters: Vec::new(),
                audio_filters: Vec::new(),
                masks: Vec::new(),
            }),
            keyframes: KeyframeCurve::default(),
            blend_mode: BlendMode::Normal,
        }
    }

    #[test]
    fn a_cut_list_has_one_event_per_clip() {
        let mut timeline = Timeline::new();
        let mut track = Track::new(TrackKind::Video, "V1");
        track.clips.push(clip(0, 1_000_000, "/tmp/wide shot.mp4"));
        track
            .clips
            .push(clip(1_000_000, 1_000_000, "/tmp/close up.mp4"));
        timeline.add_track(track);

        let edl = export_edl("My Cut", &timeline, Rate::new(24, 1));
        assert!(edl.starts_with("TITLE: My Cut\n"));
        assert!(
            edl.contains(
                "001  WIDESHOT V     C    00:00:00:00 00:00:01:00 00:00:00:00 00:00:01:00"
            )
        );
        assert!(
            edl.contains(
                "002  CLOSEUP  V     C    00:00:00:00 00:00:01:00 00:00:01:00 00:00:02:00"
            )
        );
        assert_eq!(edl.matches("* FROM CLIP NAME:").count(), 2);
    }

    #[test]
    fn timecode_falls_on_frame_boundaries() {
        assert_eq!(timecode(0, Rate::new(24, 1)), "00:00:00:00");
        assert_eq!(timecode(1_000_000, Rate::new(24, 1)), "00:00:01:00");
        assert_eq!(timecode(1_041_666, Rate::new(24, 1)), "00:00:01:00");
        assert_eq!(timecode(1_041_668, Rate::new(24, 1)), "00:00:01:01");
        assert_eq!(timecode(1_000_000, Rate::new(24_000, 1001)), "00:00:00:23");
        assert_eq!(timecode(1_041_666, Rate::new(24_000, 1001)), "00:00:01:00");
    }

    #[test]
    fn drop_frame_timecode_skips_labels() {
        let rate = Rate::new(30000, 1001);
        assert!(is_drop_frame(rate));
        assert_eq!(timecode(60_000_000, rate), "00:01:00;02");
        assert_eq!(parse_timecode("00:01:00;02", rate, true), Some(60_060_060));
    }

    #[test]
    fn an_empty_timeline_is_still_a_valid_edl() {
        let edl = export_edl("Empty", &Timeline::new(), Rate::new(24, 1));
        assert!(edl.starts_with("TITLE: Empty"));
        assert!(edl.contains("* No cuts"));
    }

    #[test]
    fn dissolve_writes_a_transition_event() {
        let mut timeline = Timeline::new();
        let mut track = Track::new(TrackKind::Video, "V1");
        let mut first = clip(0, 2_000_000, "/tmp/one.mp4");
        first.transition_in = Some(miniter_domain::Transition::new(
            miniter_domain::TransitionKind::CrossFade,
            miniter_domain::MediaDuration::from_micros(500_000),
        ));
        track.clips.push(first);
        timeline.add_track(track);

        let edl = export_edl("Fade", &timeline, Rate::new(24, 1));
        assert!(edl.contains("001  ONE      V     D 012 "));
        let mut plain = Timeline::new();
        let mut track = Track::new(TrackKind::Video, "V1");
        track.clips.push(clip(0, 1_000_000, "/tmp/two.mp4"));
        plain.add_track(track);
        assert!(export_edl("Cut", &plain, Rate::new(24, 1)).contains("001  TWO      V     C    "));
    }

    #[test]
    fn edl_round_trip() {
        let mut timeline = Timeline::new();
        let mut track = Track::new(TrackKind::Video, "V1");
        track.clips.push(clip(0, 2_000_000, "/tmp/reel_one.mp4"));
        let mut second = clip(2_000_000, 1_000_000, "/tmp/reel_two.mp4");
        second.transition_in = Some(Transition {
            kind: TransitionKind::CrossFade,
            duration: MediaDuration::from_micros(500_000),
        });
        track.clips.push(second);
        timeline.add_track(track);

        let edl = export_edl("RT", &timeline, Rate::new(24, 1));
        let back = import_edl(&edl, Rate::new(24, 1)).expect("edl import");
        assert_eq!(back.tracks.len(), 1);
        assert_eq!(back.tracks[0].clips.len(), 2);
        assert_eq!(back.tracks[0].clips[1].timeline_start.0, 2_000_000);
        assert!(back.tracks[0].clips[1].transition_in.is_some());
    }
}
