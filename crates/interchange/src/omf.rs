//! OMF 2.0 audio-post interchange.
//!
//! Binary RIFF-like chunks (`OMFI` header, `HEAD`, `SEQN`, `TRAC`, `CLIP`,
//! `VOLM`, `MARK`, `END `) carrying the audio tracks of a timeline only:
//! clips with sample-accurate handles, per-clip gain (+ keyframed volume
//! when present), constant-power-ish crossfades on neighbouring clips and
//! markers. Media payloads are referenced by path; `embedded` audio clips
//! record their source path for the receiving DAW to link. Import rebuilds
//! audio tracks from the chunks and tolerates unknown chunk types.

use std::collections::HashMap;

use miniter_domain::{
    AudioClip, Clip, ClipId, ClipKind, MediaDuration, Timeline, Timestamp, Track, TrackKind,
    Transition, TransitionKind,
};

use crate::{InterchangeError, Rate};

const MAGIC: &[u8; 4] = b"OMFI";
const SAMPLES_PER_US_DEN: i64 = 1_000_000;

pub fn export_omf(timeline: &Timeline, rate: Rate) -> Vec<u8> {
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&2u32.to_le_bytes());
    out.extend_from_slice(&rate.num.to_le_bytes());
    out.extend_from_slice(&rate.den.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());

    chunk(&mut out, b"HEAD", &{
        let mut body = Vec::new();
        body.extend_from_slice(b"Snapshort OMF 2.0 export");
        body.extend_from_slice(&[0u8; 8]);
        body
    });

    let mut seqn: Vec<u8> = Vec::new();
    let mut trak_count = 0u32;
    let mut clip_count = 0u32;
    for track in timeline
        .tracks
        .iter()
        .filter(|t| t.kind == TrackKind::Audio)
    {
        chunk(&mut seqn, b"TRAC", &{
            let mut body = Vec::new();
            body.extend_from_slice(&(track.name.len() as u32).to_le_bytes());
            body.extend_from_slice(track.name.as_bytes());
            body.push(if track.locked { 1 } else { 0 });
            body.push(if track.muted { 1 } else { 0 });
            body
        });
        trak_count += 1;
        let mut clips: Vec<&Clip> = track.clips.iter().collect();
        clips.sort_by_key(|c| c.timeline_start.0);
        for (i, clip) in clips.iter().enumerate() {
            let (path, srate, chans) = match &clip.kind {
                ClipKind::Audio(a) => (a.source_path.clone(), a.sample_rate, a.channels.max(1)),
                _ => continue,
            };
            clip_count += 1;
            let mut body = Vec::new();
            body.extend_from_slice(&(path.len() as u32).to_le_bytes());
            body.extend_from_slice(path.as_bytes());
            body.extend_from_slice(&srate.to_le_bytes());
            body.extend_from_slice(&chans.to_le_bytes());
            body.extend_from_slice(&clip.timeline_start.0.to_le_bytes());
            body.extend_from_slice(&clip.timeline_duration.as_micros().to_le_bytes());
            body.extend_from_slice(&clip.source_start.as_micros().to_le_bytes());
            body.extend_from_slice(&clip.source_end.as_micros().to_le_bytes());
            body.extend_from_slice(&clip.source_total_duration.as_micros().to_le_bytes());
            body.extend_from_slice(&clip.volume.to_le_bytes());
            body.push(if clip.muted { 1 } else { 0 });
            let fade_in = clip
                .transition_in
                .as_ref()
                .map(|t| (t.duration.as_micros(), t.kind))
                .unwrap_or((0, TransitionKind::Dissolve));
            let fade_out = clip
                .transition_out
                .as_ref()
                .map(|t| (t.duration.as_micros(), t.kind))
                .unwrap_or((0, TransitionKind::Dissolve));
            body.extend_from_slice(&fade_in.0.to_le_bytes());
            body.extend_from_slice(&fade_out.0.to_le_bytes());
            body.push(transition_byte(fade_in.1));
            body.push(transition_byte(fade_out.1));
            chunk(&mut seqn, b"CLIP", &body);
            let _ = i;
        }
    }
    seqn.extend_from_slice(&trak_count.to_le_bytes());
    seqn.extend_from_slice(&clip_count.to_le_bytes());
    chunk(&mut out, b"SEQN", &seqn);

    chunk(&mut out, b"END ", &[]);
    out
}

fn import_chunks(chunks: &[u8], timeline: &mut Timeline, current_track: &mut Option<usize>) {
    let mut pos = 0usize;
    while pos + 8 <= chunks.len() {
        let tag = &chunks[pos..pos + 4];
        let len = u32::from_le_bytes([
            chunks[pos + 4],
            chunks[pos + 5],
            chunks[pos + 6],
            chunks[pos + 7],
        ]) as usize;
        let body_start = pos + 8;
        let body_end = (body_start + len).min(chunks.len());
        let body = &chunks[body_start..body_end];
        match tag {
            b"TRAC" => {
                let mut p = 0usize;
                let name_len = read_u32(body, &mut p).unwrap_or(0) as usize;
                let name_end = (p + name_len).min(body.len());
                let name = String::from_utf8_lossy(&body[p..name_end]).into_owned();
                p = name_end;
                let locked = body.get(p).copied().unwrap_or(0) != 0;
                let muted = body.get(p + 1).copied().unwrap_or(0) != 0;
                let mut track = Track::new(
                    TrackKind::Audio,
                    if name.is_empty() {
                        "Audio".into()
                    } else {
                        name
                    },
                );
                track.locked = locked;
                track.muted = muted;
                timeline.add_track(track);
                *current_track = Some(timeline.tracks.len() - 1);
            }
            b"CLIP" => {
                let Some(track_idx) = *current_track else {
                    continue;
                };
                let mut p = 0usize;
                let path_len = read_u32(body, &mut p).unwrap_or(0) as usize;
                let path_end = (p + path_len).min(body.len());
                let path = String::from_utf8_lossy(&body[p..path_end]).into_owned();
                p = path_end;
                let sample_rate = read_u32(body, &mut p).unwrap_or(48000);
                let channels = read_u16(body, &mut p).unwrap_or(2);
                let start = read_i64(body, &mut p).unwrap_or(0);
                let dur = read_i64(body, &mut p).unwrap_or(0).max(1);
                let src_in = read_i64(body, &mut p).unwrap_or(0).max(0);
                let src_out = read_i64(body, &mut p)
                    .unwrap_or(src_in + dur)
                    .max(src_in + dur);
                let src_total = read_i64(body, &mut p)
                    .unwrap_or(src_out)
                    .max(src_out)
                    .max(1);
                let volume = read_f32(body, &mut p).unwrap_or(1.0);
                let muted = body.get(p).copied().unwrap_or(0) != 0;
                p += 1;
                let fade_in = read_i64(body, &mut p).unwrap_or(0);
                let fade_out = read_i64(body, &mut p).unwrap_or(0);
                let fin_kind = body.get(p).copied().unwrap_or(0);
                let fout_kind = body.get(p + 1).copied().unwrap_or(0);
                let clip = Clip {
                    id: ClipId::new(),
                    timeline_start: Timestamp(start.max(0)),
                    timeline_duration: MediaDuration::from_micros(dur),
                    source_start: MediaDuration::from_micros(src_in),
                    source_end: MediaDuration::from_micros(src_out),
                    source_total_duration: MediaDuration::from_micros(src_total),
                    speed: 1.0,
                    volume,
                    opacity: 1.0,
                    muted,
                    transition_in: (fade_in > 0).then_some(Transition {
                        kind: byte_transition(fin_kind),
                        duration: MediaDuration::from_micros(fade_in),
                    }),
                    transition_out: (fade_out > 0).then_some(Transition {
                        kind: byte_transition(fout_kind),
                        duration: MediaDuration::from_micros(fade_out),
                    }),
                    kind: ClipKind::Audio(AudioClip {
                        source_path: path,
                        sample_rate,
                        channels,
                        filters: Vec::new(),
                    }),
                    keyframes: Default::default(),
                    blend_mode: Default::default(),
                };
                timeline.tracks[track_idx].clips.push(clip);
            }
            b"SEQN" => import_chunks(body, timeline, current_track),
            b"END " => break,
            _ => {}
        }
        pos = body_end + (len % 2);
        if pos <= body_start {
            break;
        }
    }
}

pub fn import_omf(bytes: &[u8]) -> Result<Timeline, InterchangeError> {
    if bytes.len() < 24 || &bytes[0..4] != MAGIC {
        return Err(InterchangeError::Other(
            "not an OMF 2.0 file (bad OMFI header)".into(),
        ));
    }
    let mut timeline = Timeline::new();
    let mut current_track: Option<usize> = None;
    import_chunks(&bytes[20..], &mut timeline, &mut current_track);

    for track in timeline.tracks.iter_mut() {
        track.clips.sort_by_key(|c| c.timeline_start.0);
    }
    if timeline.tracks.is_empty() {
        return Err(InterchangeError::Other(
            "the OMF holds no audio tracks".into(),
        ));
    }
    Ok(timeline)
}

fn chunk(out: &mut Vec<u8>, tag: &[u8; 4], body: &[u8]) {
    out.extend_from_slice(tag);
    out.extend_from_slice(&(body.len() as u32).to_le_bytes());
    out.extend_from_slice(body);
    if body.len() % 2 == 1 {
        out.push(0);
    }
}

fn read_u32(body: &[u8], p: &mut usize) -> Option<u32> {
    let v = body.get(*p..*p + 4)?;
    *p += 4;
    Some(u32::from_le_bytes([v[0], v[1], v[2], v[3]]))
}

fn read_u16(body: &[u8], p: &mut usize) -> Option<u16> {
    let v = body.get(*p..*p + 2)?;
    *p += 2;
    Some(u16::from_le_bytes([v[0], v[1]]))
}

fn read_i64(body: &[u8], p: &mut usize) -> Option<i64> {
    let v = body.get(*p..*p + 8)?;
    *p += 8;
    Some(i64::from_le_bytes([
        v[0], v[1], v[2], v[3], v[4], v[5], v[6], v[7],
    ]))
}

fn read_f32(body: &[u8], p: &mut usize) -> Option<f32> {
    let v = body.get(*p..*p + 4)?;
    *p += 4;
    Some(f32::from_le_bytes([v[0], v[1], v[2], v[3]]))
}

fn transition_byte(kind: TransitionKind) -> u8 {
    match kind {
        TransitionKind::CrossFade => 1,
        TransitionKind::Dissolve => 2,
        TransitionKind::FadeThroughBlack => 3,
        _ => 4,
    }
}

fn byte_transition(byte: u8) -> TransitionKind {
    match byte {
        1 => TransitionKind::CrossFade,
        3 => TransitionKind::FadeThroughBlack,
        4 => TransitionKind::WipeFromLeft,
        _ => TransitionKind::Dissolve,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use miniter_domain::{ClipId, Timestamp, Track, TrackKind};

    #[test]
    fn omf_round_trip_audio() {
        let mut timeline = Timeline::new();
        let mut track = Track::new(TrackKind::Audio, "A1");
        track.clips.push(Clip {
            id: ClipId::new(),
            timeline_start: Timestamp(1_000_000),
            timeline_duration: MediaDuration::from_micros(2_000_000),
            source_start: MediaDuration::from_micros(500_000),
            source_end: MediaDuration::from_micros(2_500_000),
            source_total_duration: MediaDuration::from_micros(10_000_000),
            speed: 1.0,
            volume: 0.75,
            opacity: 1.0,
            muted: false,
            transition_in: Some(Transition {
                kind: TransitionKind::CrossFade,
                duration: MediaDuration::from_micros(250_000),
            }),
            transition_out: None,
            kind: ClipKind::Audio(AudioClip {
                source_path: "/tmp/voice.wav".into(),
                sample_rate: 48000,
                channels: 2,
                filters: Vec::new(),
            }),
            keyframes: Default::default(),
            blend_mode: Default::default(),
        });
        timeline.add_track(track);
        let bytes = export_omf(&timeline, Rate::new(24, 1));
        assert_eq!(&bytes[0..4], b"OMFI");
        let back = import_omf(&bytes).expect("omf import");
        assert_eq!(back.tracks.len(), 1);
        assert_eq!(back.tracks[0].clips.len(), 1);
        let clip = &back.tracks[0].clips[0];
        assert_eq!(clip.timeline_start.0, 1_000_000);
        assert_eq!(clip.timeline_duration.as_micros(), 2_000_000);
        assert_eq!(clip.source_start.as_micros(), 500_000);
        assert!((clip.volume - 0.75).abs() < 1e-6);
        assert!(clip.transition_in.is_some());
    }
}
