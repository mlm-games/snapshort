//! FCPXML import: the primary storyline becomes the video spine, connected
//! clips ride lanes onto their own tracks, titles become text clips and
//! captions become subtitle clips.

use std::collections::HashMap;

use miniter_domain::{
    AudioClip, Clip, ClipId, ClipKind, MediaDuration, SubtitleClip, TextOverlay, TextStyle,
    Timeline, Timestamp, Track, TrackKind, Transition, TransitionKind, VideoClip,
};

use crate::xml::Element;
use crate::{InterchangeError, Rate};

struct AssetInfo {
    path: String,
    has_video: bool,
    has_audio: bool,
    duration_us: i64,
}

pub fn import(text: &str) -> Result<Timeline, InterchangeError> {
    let root = crate::xml::parse_xml(text)
        .map_err(|e| InterchangeError::Other(format!("FCPXML parse error: {e}")))?;
    if root.name != "fcpxml" {
        return Err(InterchangeError::Other(format!(
            "root element is <{}>, expected <fcpxml>",
            root.name
        )));
    }
    let mut all: Vec<&Element> = Vec::new();
    crate::xml::flatten(&root, &mut all);

    let mut formats: HashMap<String, (Rate, u32, u32)> = HashMap::new();
    for el in all.iter().filter(|e| e.name == "format") {
        let Some(id) = el.attr("id") else { continue };
        let rate = el
            .attr("frameDuration")
            .and_then(parse_fraction_secs)
            .map(|secs_per_frame| {
                Rate::new(
                    secs_per_frame.1.max(1) as u32,
                    secs_per_frame.0.max(1) as u32,
                )
            })
            .unwrap_or_else(|| Rate::new(24, 1));
        let width = el
            .attr("width")
            .and_then(|v| v.parse().ok())
            .unwrap_or(1920);
        let height = el
            .attr("height")
            .and_then(|v| v.parse().ok())
            .unwrap_or(1080);
        formats.insert(id.to_string(), (rate, width, height));
    }

    let seq = all
        .iter()
        .find(|e| e.name == "sequence")
        .ok_or_else(|| InterchangeError::Other("no sequence in the document".into()))?;
    let spine = seq
        .child("spine")
        .ok_or_else(|| InterchangeError::Other("the sequence has no spine".into()))?;
    let (rate, width, height) = seq
        .attr("format")
        .and_then(|id| formats.get(id).copied())
        .unwrap_or((Rate::new(24, 1), 1920, 1080));

    let mut assets: HashMap<String, AssetInfo> = HashMap::new();
    for el in all.iter().filter(|e| e.name == "asset") {
        let Some(id) = el.attr("id") else { continue };
        let src = el
            .attr("src")
            .map(file_url_to_path)
            .or_else(|| {
                el.children_named("media-rep")
                    .next()
                    .and_then(|r| r.attr("src"))
                    .map(file_url_to_path)
            })
            .unwrap_or_default();
        let dur_us = el
            .attr("duration")
            .and_then(|d| parse_fcpxml_time(d, rate))
            .unwrap_or(0);
        assets.insert(
            id.to_string(),
            AssetInfo {
                path: src,
                has_video: el
                    .attr("hasVideo")
                    .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true")),
                has_audio: el
                    .attr("hasAudio")
                    .is_some_and(|v| v == "1" || v.eq_ignore_ascii_case("true")),
                duration_us: dur_us,
            },
        );
    }

    let mut timeline = Timeline::new();
    let mut track_index: HashMap<String, usize> = HashMap::new();
    let mut lane_tracks: HashMap<i64, usize> = HashMap::new();
    let mut next_video = 2usize;
    let mut next_audio = 1usize;
    let mut next_title = 1usize;

    let mut track_for = |timeline: &mut Timeline,
                         key: String,
                         kind: TrackKind,
                         name: String,
                         lane_tracks: &mut HashMap<i64, usize>,
                         next_video: &mut usize,
                         next_audio: &mut usize,
                         next_title: &mut usize|
     -> usize {
        if let Some(&idx) = track_index.get(&key) {
            return idx;
        }
        let idx = timeline.tracks.len();
        timeline.add_track(Track::new(kind, name));
        lane_tracks.insert(lane_key(&key), idx);
        track_index.insert(key, idx);
        if kind == TrackKind::Video {
            *next_video += 1;
        } else if kind == TrackKind::Audio {
            *next_audio += 1;
        } else {
            *next_title += 1;
        }
        idx
    };

    for el in spine.children.iter() {
        match el.name.as_str() {
            "asset-clip" => {
                let Some(asset) = el.attr("ref").and_then(|r| assets.get(r)) else {
                    continue;
                };
                let offset_us = el
                    .attr("offset")
                    .and_then(|o| parse_fcpxml_time(o, rate))
                    .unwrap_or(0);
                let start_us = el
                    .attr("start")
                    .and_then(|o| parse_fcpxml_time(o, rate))
                    .unwrap_or(0);
                let dur_us = el
                    .attr("duration")
                    .and_then(|o| parse_fcpxml_time(o, rate))
                    .unwrap_or(0);
                if dur_us <= 0 {
                    continue;
                }
                let lane = el
                    .attr("lane")
                    .and_then(|l| l.parse::<i64>().ok())
                    .unwrap_or(0);
                let is_audio_only = !asset.has_video;
                let idx = if lane == 0 && !is_audio_only {
                    track_for(
                        &mut timeline,
                        "primary".into(),
                        TrackKind::Video,
                        "V1".into(),
                        &mut lane_tracks,
                        &mut next_video,
                        &mut next_audio,
                        &mut next_title,
                    )
                } else if is_audio_only {
                    let key = format!("audio:{lane}");
                    if let Some(&i) = lane_tracks.get(&lane_key(&key)) {
                        i
                    } else {
                        let n = next_audio;
                        track_for(
                            &mut timeline,
                            key,
                            TrackKind::Audio,
                            format!("A{n}"),
                            &mut lane_tracks,
                            &mut next_video,
                            &mut next_audio,
                            &mut next_title,
                        )
                    }
                } else {
                    let key = format!("video:{lane}");
                    if let Some(&i) = lane_tracks.get(&lane_key(&key)) {
                        i
                    } else {
                        let n = next_video;
                        track_for(
                            &mut timeline,
                            key,
                            TrackKind::Video,
                            format!("V{n}"),
                            &mut lane_tracks,
                            &mut next_video,
                            &mut next_audio,
                            &mut next_title,
                        )
                    }
                };
                let total = if asset.duration_us > 0 {
                    asset.duration_us
                } else {
                    start_us + dur_us
                };
                let mut clip = base_clip(offset_us, dur_us, start_us, start_us + dur_us, total);
                clip.kind = if is_audio_only {
                    ClipKind::Audio(AudioClip {
                        source_path: asset.path.clone(),
                        sample_rate: 48000,
                        channels: 2,
                        filters: Vec::new(),
                    })
                } else {
                    ClipKind::Video(VideoClip {
                        source_path: asset.path.clone(),
                        width,
                        height,
                        fps: rate.as_f64(),
                        filters: Vec::new(),
                        audio_filters: Vec::new(),
                        masks: Vec::new(),
                    })
                };
                apply_transition(el, rate, &mut clip);
                timeline.tracks[idx].clips.push(clip);
            }
            "title" => {
                let offset_us = el
                    .attr("offset")
                    .and_then(|o| parse_fcpxml_time(o, rate))
                    .unwrap_or(0);
                let dur_us = el
                    .attr("duration")
                    .and_then(|o| parse_fcpxml_time(o, rate))
                    .unwrap_or(0);
                if dur_us <= 0 {
                    continue;
                }
                let lane = el
                    .attr("lane")
                    .and_then(|l| l.parse::<i64>().ok())
                    .unwrap_or(0);
                let key = format!("text:{lane}");
                let idx = if let Some(&i) = lane_tracks.get(&lane_key(&key)) {
                    i
                } else {
                    let n = next_title;
                    track_for(
                        &mut timeline,
                        key,
                        TrackKind::Text,
                        format!("T{n}"),
                        &mut lane_tracks,
                        &mut next_video,
                        &mut next_audio,
                        &mut next_title,
                    )
                };
                let body = el
                    .children_named("text")
                    .next()
                    .map(|t| t.text.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .or_else(|| el.attr("name").map(str::to_string))
                    .unwrap_or_default();
                let mut clip = base_clip(offset_us, dur_us, 0, dur_us, dur_us);
                clip.kind = ClipKind::Text(TextOverlay {
                    text: body,
                    style: TextStyle::default(),
                });
                timeline.tracks[idx].clips.push(clip);
            }
            "caption" => {
                let offset_us = el
                    .attr("offset")
                    .and_then(|o| parse_fcpxml_time(o, rate))
                    .unwrap_or(0);
                let dur_us = el
                    .attr("duration")
                    .and_then(|o| parse_fcpxml_time(o, rate))
                    .unwrap_or(0);
                if dur_us <= 0 {
                    continue;
                }
                let key = "subtitles".to_string();
                let idx = track_for(
                    &mut timeline,
                    key,
                    TrackKind::Subtitle,
                    "Subtitles".into(),
                    &mut lane_tracks,
                    &mut next_video,
                    &mut next_audio,
                    &mut next_title,
                );
                let mut clip = base_clip(offset_us, dur_us, 0, dur_us, dur_us);
                clip.kind = ClipKind::Subtitle(SubtitleClip {
                    source_path: el.attr("name").unwrap_or_default().to_string(),
                    font_path: None,
                });
                timeline.tracks[idx].clips.push(clip);
            }
            "transition" => {
                let offset_us = el
                    .attr("offset")
                    .and_then(|o| parse_fcpxml_time(o, rate))
                    .unwrap_or(0);
                let dur_us = el
                    .attr("duration")
                    .and_then(|o| parse_fcpxml_time(o, rate))
                    .unwrap_or(0);
                let kind = el.attr("name").unwrap_or("Cross Dissolve");
                let transition = Transition {
                    kind: transition_kind(kind),
                    duration: MediaDuration::from_micros(dur_us.max(1)),
                };
                for track in timeline.tracks.iter_mut() {
                    for clip in track.clips.iter_mut() {
                        let end = clip.timeline_end().0;
                        if (end - offset_us).abs() <= dur_us.max(1) {
                            clip.transition_out = Some(transition.clone());
                        }
                        if clip.timeline_start.0 == offset_us + dur_us {
                            clip.transition_in = Some(transition.clone());
                        }
                    }
                }
            }
            _ => {}
        }
    }

    for track in timeline.tracks.iter_mut() {
        track.clips.sort_by_key(|c| c.timeline_start.0);
    }
    if timeline.tracks.is_empty() {
        return Err(InterchangeError::Other(
            "the sequence holds no clips".into(),
        ));
    }
    Ok(timeline)
}

fn lane_key(key: &str) -> i64 {
    key.rsplit(':')
        .next()
        .and_then(|s| s.parse().ok())
        .unwrap_or(0)
}

fn base_clip(
    start_us: i64,
    dur_us: i64,
    source_start: i64,
    source_end: i64,
    source_total: i64,
) -> Clip {
    Clip {
        id: ClipId::new(),
        timeline_start: Timestamp(start_us.max(0)),
        timeline_duration: MediaDuration::from_micros(dur_us.max(1)),
        source_start: MediaDuration::from_micros(source_start.max(0)),
        source_end: MediaDuration::from_micros(source_end.max(0)),
        source_total_duration: MediaDuration::from_micros(source_total.max(source_end).max(1)),
        speed: 1.0,
        volume: 1.0,
        opacity: 1.0,
        muted: false,
        transition_in: None,
        transition_out: None,
        kind: ClipKind::Video(VideoClip {
            source_path: String::new(),
            width: 1920,
            height: 1080,
            fps: 24.0,
            filters: Vec::new(),
            audio_filters: Vec::new(),
            masks: Vec::new(),
        }),
        keyframes: Default::default(),
        blend_mode: Default::default(),
    }
}

fn apply_transition(el: &Element, rate: Rate, clip: &mut Clip) {
    let _ = rate;
    if let Some(tr) = el.children_named("transition-in").next() {
        clip.transition_in = Some(transition_of(tr));
    }
    if let Some(tr) = el.children_named("transition-out").next() {
        clip.transition_out = Some(transition_of(tr));
    }
}

fn transition_of(el: &Element) -> Transition {
    let dur_us = el
        .attr("duration")
        .and_then(|d| parse_fcpxml_time(d, Rate::new(24, 1)))
        .unwrap_or(0);
    Transition {
        kind: transition_kind(el.attr("name").unwrap_or("Cross Dissolve")),
        duration: MediaDuration::from_micros(dur_us.max(1)),
    }
}

fn transition_kind(name: &str) -> TransitionKind {
    let lower = name.to_ascii_lowercase();
    if lower.contains("wipe") {
        TransitionKind::WipeFromLeft
    } else if lower.contains("push") || lower.contains("slide") {
        TransitionKind::SlideLeft
    } else if lower.contains("circle") || lower.contains("iris") {
        TransitionKind::IrisOpen
    } else if lower.contains("black") {
        TransitionKind::FadeThroughBlack
    } else if lower.contains("cross") {
        TransitionKind::CrossFade
    } else {
        TransitionKind::Dissolve
    }
}

fn file_url_to_path(url: &str) -> String {
    let decoded = percent_decode(url.strip_prefix("file://").unwrap_or(url));
    decoded
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
            if let Ok(v) = u8::from_str_radix(hex, 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Parses `num/den s` (or a plain number of seconds) into `(num, den)` seconds.
fn parse_fraction_secs(text: &str) -> Option<(i64, i64)> {
    let t = text.trim().trim_end_matches('s');
    if let Some((n, d)) = t.split_once('/') {
        let n: i64 = n.trim().parse().ok()?;
        let d: i64 = d.trim().parse().ok()?;
        Some((n, d))
    } else {
        let v: f64 = t.parse().ok()?;
        Some(((v * 1_000_000.0).round() as i64, 1_000_000))
    }
}

fn parse_fcpxml_time(text: &str, rate: Rate) -> Option<i64> {
    let (num, den) = parse_fraction_secs(text)?;
    if den <= 0 {
        return None;
    }
    // num/den seconds; the format's frame duration is den/num of the rate,
    // so a value like 24/24000s at 23.976 is 24 frames.
    let _ = rate;
    Some((num * 1_000_000) / den)
}
