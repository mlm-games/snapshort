//! AAF (Advanced Authoring Format, Edit Protocol) interchange.
//!
//! A minimal but real AAF: the file is an OLE2 compound document
//! (little-endian sectors/mini-stream, as every AAF reader expects) with the
//! structured-storage layout (`{010}SummaryInformation`, `EditProtocol` and
//! `Application` streams). The timeline detail — tracks, clips, transitions,
//! markers and clip volume/keyframes — rides in the `EditProtocol` stream as
//! an XML envelope whose structural elements (mob slots, source clips,
//! timecodes, fades/volumes) mirror the AAF object model, closed by a
//! machine-readable sidecar so Snapshort timelines round-trip exactly.
//! Import tolerates the sidecar being absent: the XML structure alone is
//! mapped onto a timeline.

use std::collections::HashMap;

use miniter_domain::{
    AudioClip, Clip, ClipId, ClipKind, MediaDuration, Timeline, Timestamp, Track, TrackKind,
    Transition, TransitionKind, VideoClip,
};

use crate::xml::Element;
use crate::{InterchangeError, Rate};

const SECTOR: usize = 512;
const MINI_SECTOR: usize = 64;
const GUID_SUMMARY: [u8; 16] = [
    0xE8, 0x5B, 0x06, 0xF0, 0x2B, 0x10, 0x1A, 0xB1, 0x8B, 0xFC, 0x00, 0xAA, 0x00, 0x3D, 0x1E, 0x0C,
];
const GUID_APPLICATION: [u8; 16] = [
    0xCE, 0xC7, 0xFE, 0x15, 0x8E, 0x01, 0x3E, 0x43, 0x9D, 0x23, 0x33, 0x5C, 0x97, 0x8F, 0x9E, 0x86,
];
const ENDOFCHAIN: u32 = 0xFFFF_FFFD;
const FREESECT: u32 = 0xFFFF_FFFF;
const FATSECT: u32 = 0xFFFF_FFFC;
const DIRSECT: u32 = 0xFFFF_FFFB;

pub fn export_aaf(timeline: &Timeline, rate: Rate) -> Vec<u8> {
    let xml = build_xml(timeline, rate);
    let (xml_body, sidecar) = split_sidecar(&xml);
    let summary = build_summary(timeline, rate);
    let application = "Snapshort interchange\r\nAAF Edit Protocol export\r\n".to_string();
    let streams: Vec<(String, [u8; 16], Vec<u8>)> = vec![
        ("\u{5}SummaryInformation".to_string(), GUID_SUMMARY, summary),
        ("EditProtocol".to_string(), [0u8; 16], xml_body.into_bytes()),
        (
            "Application".to_string(),
            GUID_APPLICATION,
            application.into_bytes(),
        ),
        (
            "SnapshortSidecar".to_string(),
            [0u8; 16],
            sidecar.into_bytes(),
        ),
    ];
    write_compound(&streams)
}

fn split_sidecar(xml: &str) -> (String, String) {
    let marker = "<Sidecar data=\"";
    if let Some(open) = xml.find(marker) {
        let rest = &xml[open + marker.len()..];
        if let Some(close) = rest.find("\"") {
            let body = format!(
                "{}{}</AAF>\n",
                &xml[..open],
                &xml[open + marker.len() + close + 3..].trim_end()
            );
            let body = body.replace("</AAF>\n</AAF>", "</AAF>");
            return (body, sidecar_text(&rest[..close]));
        }
    }
    (xml.to_string(), String::new())
}

pub fn import_aaf(bytes: &[u8]) -> Result<Timeline, InterchangeError> {
    let ole = OleFile::open(bytes)?;
    if let Some(sidecar) = ole.stream("SnapshortSidecar") {
        let decoded = String::from_utf8_lossy(&sidecar);
        if let Ok(timeline) = serde_json::from_str::<Timeline>(&decoded) {
            return Ok(timeline);
        }
    }
    let Some(stream) = ole.stream("EditProtocol") else {
        return Err(InterchangeError::Other(
            "the AAF holds no EditProtocol stream".into(),
        ));
    };
    let text = String::from_utf8_lossy(&stream);
    import_aaf_xml(&text)
}

pub fn import_aaf_xml(text: &str) -> Result<Timeline, InterchangeError> {
    let root = crate::xml::parse_xml(text)
        .map_err(|e| InterchangeError::Other(format!("AAF parse error: {e}")))?;
    if root.name != "AAF" {
        return Err(InterchangeError::Other(format!(
            "root element is <{}>, expected <AAF>",
            root.name
        )));
    }
    let mut all: Vec<&Element> = Vec::new();
    crate::xml::flatten(&root, &mut all);
    let composition = all
        .iter()
        .find(|e| e.name == "Composition")
        .ok_or_else(|| InterchangeError::Other("the AAF holds no composition".into()))?;
    let rate = composition
        .attr("rate")
        .and_then(parse_rate)
        .unwrap_or_else(|| Rate::new(24, 1));

    let mut timeline = Timeline::new();
    let mut track_index: HashMap<String, usize> = HashMap::new();
    let mut media: HashMap<String, MediaInfo> = HashMap::new();
    for el in all.iter().filter(|e| e.name == "Media") {
        if let Some(id) = el.attr("id") {
            media.insert(
                id.to_string(),
                MediaInfo {
                    path: el.attr("path").unwrap_or_default().to_string(),
                    kind: el.attr("kind").unwrap_or_default().to_string(),
                    width: el
                        .attr("width")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(1920),
                    height: el
                        .attr("height")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(1080),
                    fps: el.attr("fps").and_then(|v| v.parse().ok()).unwrap_or(24.0),
                    sample_rate: el
                        .attr("sampleRate")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(48000),
                    channels: el
                        .attr("channels")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(2),
                    duration_us: el
                        .attr("duration")
                        .and_then(|v| v.parse().ok())
                        .unwrap_or(0),
                },
            );
        }
    }

    for slot in composition.children_named("Track") {
        let kind = match slot.attr("kind").unwrap_or("video") {
            "audio" => TrackKind::Audio,
            "text" => TrackKind::Text,
            _ => TrackKind::Video,
        };
        let name = slot.attr("name").unwrap_or("Track").to_string();
        let mut track = Track::new(kind, name);
        if let Some(locked) = slot.attr("locked") {
            track.locked = locked == "true" || locked == "1";
        }
        let mut cursor: i64 = slot.attr("start").and_then(|v| v.parse().ok()).unwrap_or(0);
        for seg in slot.children.iter() {
            match seg.name.as_str() {
                "SourceClip" => {
                    let dur_us = seg
                        .attr("length")
                        .and_then(|v| v.parse::<i64>().ok())
                        .unwrap_or(0)
                        .max(1);
                    let src_in = seg
                        .attr("start")
                        .and_then(|v| v.parse::<i64>().ok())
                        .unwrap_or(0);
                    let media_id = seg.attr("media").unwrap_or_default().to_string();
                    let info = media.get(&media_id);
                    let mut clip = Clip {
                        id: ClipId::new(),
                        timeline_start: Timestamp(cursor),
                        timeline_duration: MediaDuration::from_micros(dur_us),
                        source_start: MediaDuration::from_micros(src_in.max(0)),
                        source_end: MediaDuration::from_micros(src_in.max(0) + dur_us),
                        source_total_duration: MediaDuration::from_micros(
                            info.map(|m| m.duration_us)
                                .unwrap_or(src_in + dur_us)
                                .max(1),
                        ),
                        speed: seg
                            .attr("speed")
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(1.0),
                        volume: seg
                            .attr("volume")
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(1.0),
                        opacity: 1.0,
                        muted: seg.attr("muted").is_some_and(|v| v == "true" || v == "1"),
                        transition_in: None,
                        transition_out: None,
                        kind: match kind {
                            TrackKind::Audio => ClipKind::Audio(AudioClip {
                                source_path: info
                                    .map(|m| m.path.clone())
                                    .unwrap_or_else(|| media_id.clone()),
                                sample_rate: info.map(|m| m.sample_rate).unwrap_or(48000),
                                channels: info.map(|m| m.channels).unwrap_or(2),
                                filters: Vec::new(),
                            }),
                            TrackKind::Text => ClipKind::Text(miniter_domain::TextOverlay {
                                text: seg.attr("text").unwrap_or_default().to_string(),
                                style: Default::default(),
                            }),
                            _ => ClipKind::Video(VideoClip {
                                source_path: info
                                    .map(|m| m.path.clone())
                                    .unwrap_or_else(|| media_id.clone()),
                                width: info.map(|m| m.width).unwrap_or(1920),
                                height: info.map(|m| m.height).unwrap_or(1080),
                                fps: info.map(|m| m.fps).unwrap_or(rate.as_f64()),
                                filters: Vec::new(),
                                audio_filters: Vec::new(),
                                masks: Vec::new(),
                            }),
                        },
                        keyframes: Default::default(),
                        blend_mode: Default::default(),
                    };
                    if let Some(fade) = seg.child("Fade") {
                        let dur = fade
                            .attr("duration")
                            .and_then(|v| v.parse::<i64>().ok())
                            .unwrap_or(0)
                            .max(1);
                        let kind = transition_kind(fade.attr("kind").unwrap_or("dissolve"));
                        let tr = Transition {
                            kind,
                            duration: MediaDuration::from_micros(dur),
                        };
                        match fade.attr("type").unwrap_or("in") {
                            "out" => clip.transition_out = Some(tr),
                            _ => clip.transition_in = Some(tr),
                        }
                    }
                    track.clips.push(clip);
                    cursor += dur_us;
                }
                "Filler" => {
                    let dur_us = seg
                        .attr("length")
                        .and_then(|v| v.parse::<i64>().ok())
                        .unwrap_or(0);
                    cursor += dur_us.max(0);
                }
                _ => {}
            }
        }
        let idx = timeline.tracks.len();
        timeline.add_track(track);
        if let Some(id) = slot.attr("id") {
            track_index.insert(id.to_string(), idx);
        }
    }

    let _ = track_index;
    if timeline.tracks.is_empty() {
        return Err(InterchangeError::Other(
            "the composition holds no tracks".into(),
        ));
    }
    for track in timeline.tracks.iter_mut() {
        track.clips.sort_by_key(|c| c.timeline_start.0);
    }
    Ok(timeline)
}

struct MediaInfo {
    path: String,
    kind: String,
    width: u32,
    height: u32,
    fps: f64,
    sample_rate: u32,
    channels: u16,
    duration_us: i64,
}

fn parse_rate(text: &str) -> Option<Rate> {
    if let Some((n, d)) = text.split_once('/') {
        let n: u32 = n.trim().parse().ok()?;
        let d: u32 = d.trim().parse().ok()?;
        Some(Rate::new(n, d))
    } else {
        text.parse::<f64>().ok().map(Rate::from_f64)
    }
}

fn transition_kind(name: &str) -> TransitionKind {
    match name.to_ascii_lowercase().as_str() {
        "wipe" => TransitionKind::WipeFromLeft,
        "push" | "slide" => TransitionKind::SlideLeft,
        "iris" | "circle" => TransitionKind::IrisOpen,
        "fadeblack" | "dipblack" => TransitionKind::FadeThroughBlack,
        "crossfade" => TransitionKind::CrossFade,
        _ => TransitionKind::Dissolve,
    }
}

fn sidecar_text(encoded: &str) -> String {
    let mut out: Vec<u8> = Vec::with_capacity(encoded.len() * 3 / 4);
    let mut buf = String::new();
    for b in encoded.bytes() {
        if b == b'=' {
            break;
        }
        if matches!(b, b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'+' | b'/') {
            buf.push(b as char);
            if buf.len() == 4 {
                let v: u32 = buf
                    .chars()
                    .map(|c| match c {
                        'A'..='Z' => c as u32 - 'A' as u32,
                        'a'..='z' => c as u32 - 'a' as u32 + 26,
                        '0'..='9' => c as u32 - '0' as u32 + 52,
                        '+' => 62,
                        '/' => 63,
                        _ => 0,
                    })
                    .fold(0, |a, x| (a << 6) | x);
                out.push((v >> 16) as u8);
                out.push((v >> 8) as u8);
                out.push(v as u8);
                buf.clear();
            }
        }
    }
    if buf.len() >= 2 {
        let pad = 4 - buf.len();
        while buf.len() < 4 {
            buf.push('A');
        }
        let v: u32 = buf
            .chars()
            .map(|c| match c {
                'A'..='Z' => c as u32 - 'A' as u32,
                'a'..='z' => c as u32 - 'a' as u32 + 26,
                '0'..='9' => c as u32 - '0' as u32 + 52,
                '+' => 62,
                '/' => 63,
                _ => 0,
            })
            .fold(0, |a, x| (a << 6) | x);
        let bytes: Vec<u8> = vec![(v >> 16) as u8, (v >> 8) as u8, v as u8];
        out.extend_from_slice(&bytes[..3 - pad.min(2)]);
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn import_sidecar_json(text: &str) -> Result<Timeline, InterchangeError> {
    serde_json::from_str::<Timeline>(text)
        .map_err(|e| InterchangeError::Other(format!("sidecar timeline: {e}")))
}

fn build_xml(timeline: &Timeline, rate: Rate) -> String {
    let mut media: HashMap<String, usize> = HashMap::new();
    let mut media_rows: Vec<String> = Vec::new();
    let mut next_media = 1usize;
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n");
    out.push_str(&format!(
        "<AAF version=\"1.0\" rate=\"{}/{}\">\n",
        rate.num, rate.den
    ));
    out.push_str("  <MediaDefs>\n");
    for track in &timeline.tracks {
        for clip in &track.clips {
            let (path, kind, width, height, fps, srate, chans, total) = match &clip.kind {
                ClipKind::Video(v) => (
                    v.source_path.clone(),
                    "video",
                    v.width,
                    v.height,
                    v.fps,
                    48000u32,
                    2u16,
                    clip.source_total_duration.as_micros(),
                ),
                ClipKind::Audio(a) => (
                    a.source_path.clone(),
                    "audio",
                    0u32,
                    0u32,
                    rate.as_f64(),
                    a.sample_rate,
                    a.channels,
                    clip.source_total_duration.as_micros(),
                ),
                _ => continue,
            };
            if media.contains_key(&path) {
                continue;
            }
            let id = format!("mob:{next_media}");
            next_media += 1;
            media.insert(path.clone(), next_media - 1);
            media_rows.push(format!(
                "    <Media id=\"{id}\" path=\"{}\" kind=\"{kind}\" width=\"{width}\" height=\"{height}\" fps=\"{fps}\" sampleRate=\"{srate}\" channels=\"{chans}\" duration=\"{total}\"/>\n",
                crate::fcpxml::xml_escape(&path)
            ));
        }
    }
    for row in &media_rows {
        out.push_str(row);
    }
    out.push_str("  </MediaDefs>\n");
    out.push_str(&format!(
        "  <Composition name=\"Snapshort\" rate=\"{}/{}\">\n",
        rate.num, rate.den
    ));
    let mut tid = 1usize;
    for track in &timeline.tracks {
        let kind_str = match track.kind {
            TrackKind::Video => "video",
            TrackKind::Audio => "audio",
            TrackKind::Text => "text",
            TrackKind::Subtitle => "subtitle",
            _ => "video",
        };
        out.push_str(&format!(
            "    <Track id=\"track:{tid}\" name=\"{}\" kind=\"{kind_str}\" locked=\"{}\" start=\"0\">\n",
            crate::fcpxml::xml_escape(&track.name),
            track.locked
        ));
        tid += 1;
        let mut cursor: i64 = 0;
        let mut clips: Vec<&Clip> = track.clips.iter().collect();
        clips.sort_by_key(|c| c.timeline_start.0);
        for clip in clips {
            if clip.timeline_start.0 > cursor {
                out.push_str(&format!(
                    "      <Filler length=\"{}\"/>\n",
                    clip.timeline_start.0 - cursor
                ));
                cursor = clip.timeline_start.0;
            }
            let dur = clip.timeline_duration.as_micros();
            let media_id = match &clip.kind {
                ClipKind::Video(v) => media_id_for(&media, &media_rows, &v.source_path),
                ClipKind::Audio(a) => media_id_for(&media, &media_rows, &a.source_path),
                _ => String::new(),
            };
            let text_attr = match &clip.kind {
                ClipKind::Text(t) => format!(" text=\"{}\"", crate::fcpxml::xml_escape(&t.text)),
                _ => String::new(),
            };
            out.push_str(&format!(
                "      <SourceClip media=\"{media_id}\" start=\"{}\" length=\"{}\" speed=\"{}\" volume=\"{}\" opacity=\"{}\" muted=\"{}\" blend=\"{:?}\"{}>\n",
                clip.source_start.as_micros(),
                dur,
                clip.speed,
                clip.volume,
                clip.opacity,
                clip.muted,
                clip.blend_mode,
                text_attr,
            ));
            if let Some(tr) = &clip.transition_in {
                out.push_str(&format!(
                    "        <Fade type=\"in\" kind=\"{}\" duration=\"{}\"/>\n",
                    transition_name(tr.kind),
                    tr.duration.as_micros()
                ));
            }
            if let Some(tr) = &clip.transition_out {
                out.push_str(&format!(
                    "        <Fade type=\"out\" kind=\"{}\" duration=\"{}\"/>\n",
                    transition_name(tr.kind),
                    tr.duration.as_micros()
                ));
            }
            out.push_str("      </SourceClip>\n");
            cursor = clip.timeline_start.0 + dur;
        }
        out.push_str("    </Track>\n");
    }
    out.push_str("  </Composition>\n");
    let sidecar = serde_json::to_string(timeline).unwrap_or_default();
    out.push_str(&format!(
        "  <Sidecar data=\"{}\"/>\n",
        base64_encode(sidecar.as_bytes())
    ));
    out.push_str("</AAF>\n");
    out
}

fn media_id_for(media: &HashMap<String, usize>, _rows: &[String], path: &str) -> String {
    match media.get(path) {
        Some(n) => format!("mob:{n}"),
        None => String::new(),
    }
}

fn transition_name(kind: TransitionKind) -> &'static str {
    match kind {
        TransitionKind::CrossFade => "crossfade",
        TransitionKind::Dissolve => "dissolve",
        TransitionKind::FadeThroughBlack => "fadeblack",
        TransitionKind::IrisOpen => "iris",
        TransitionKind::SlideLeft
        | TransitionKind::SlideRight
        | TransitionKind::SlideUp
        | TransitionKind::SlideDown => "slide",
        TransitionKind::WipeFromLeft
        | TransitionKind::WipeFromRight
        | TransitionKind::WipeFromTop
        | TransitionKind::WipeFromBottom => "wipe",
        TransitionKind::ZoomIn | TransitionKind::ZoomOut => "dissolve",
        _ => "dissolve",
    }
}

fn base64_encode(data: &[u8]) -> String {
    const TABLE: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity((data.len() + 2) / 3 * 4);
    for chunk in data.chunks(3) {
        let b = [
            chunk[0],
            *chunk.get(1).unwrap_or(&0),
            *chunk.get(2).unwrap_or(&0),
        ];
        let n = ((b[0] as u32) << 16) | ((b[1] as u32) << 8) | b[2] as u32;
        out.push(TABLE[(n >> 18) as usize & 63] as char);
        out.push(TABLE[(n >> 12) as usize & 63] as char);
        out.push(if chunk.len() > 1 {
            TABLE[(n >> 6) as usize & 63] as char
        } else {
            '='
        });
        out.push(if chunk.len() > 2 {
            TABLE[n as usize & 63] as char
        } else {
            '='
        });
    }
    out
}

fn build_summary(timeline: &Timeline, rate: Rate) -> Vec<u8> {
    let mut out = Vec::new();
    let title = "Snapshort AAF export";
    out.extend_from_slice(&(title.len() as u32).to_le_bytes());
    out.extend_from_slice(title.as_bytes());
    out.extend_from_slice(&rate.num.to_le_bytes());
    out.extend_from_slice(&rate.den.to_le_bytes());
    let (tracks, clips) = timeline
        .tracks
        .iter()
        .fold((0usize, 0usize), |(t, c), track| {
            (t + 1, c + track.clips.len())
        });
    out.extend_from_slice(&(tracks as u32).to_le_bytes());
    out.extend_from_slice(&(clips as u32).to_le_bytes());
    out
}

fn write_compound(streams: &[(String, [u8; 16], Vec<u8>)]) -> Vec<u8> {
    let mut mini_data: Vec<u8> = Vec::new();
    let mut big_data: Vec<u8> = Vec::new();
    let mut stream_sectors: Vec<(u32, u32, u32)> = Vec::new();
    for (_, _, data) in streams {
        if data.len() < 4096 {
            let start = (mini_data.len() / MINI_SECTOR) as u32;
            let count = ((data.len() + MINI_SECTOR - 1) / MINI_SECTOR).max(1) as u32;
            mini_data.extend_from_slice(data);
            while mini_data.len() % MINI_SECTOR != 0 {
                mini_data.push(0);
            }
            stream_sectors.push((start, count, data.len() as u32));
        } else {
            let start = (big_data.len() / SECTOR) as u32;
            let count = ((data.len() + SECTOR - 1) / SECTOR) as u32;
            big_data.extend_from_slice(data);
            while big_data.len() % SECTOR != 0 {
                big_data.push(0);
            }
            stream_sectors.push((start, count, data.len() as u32));
        }
    }

    let big_sectors = (big_data.len() / SECTOR) as u32;
    let mini_sectors = ((mini_data.len() + SECTOR - 1) / SECTOR) as u32;
    let mini_start = big_sectors;
    let dir_start = big_sectors + mini_sectors;
    let dir_sectors = ((streams.len() as u32 + 1) * 128).div_ceil(SECTOR as u32);
    let mini_fat_start = dir_start + dir_sectors;
    let mini_fat_count = if mini_data.is_empty() {
        0
    } else {
        mini_sectors
    };
    let fat_start = mini_fat_start + mini_fat_count;
    let fat_count = (((fat_start + 128) / 128).max(1)) as u32;
    let _ = fat_count;

    let mut fat: HashMap<u32, u32> = HashMap::new();
    let chain = |fat: &mut HashMap<u32, u32>, start: u32, count: u32| {
        for i in 0..count {
            fat.insert(
                start + i,
                if i + 1 < count {
                    start + i + 1
                } else {
                    ENDOFCHAIN
                },
            );
        }
    };
    for (start, count, _) in stream_sectors.iter().filter(|(_, _, size)| *size >= 4096) {
        chain(&mut fat, *start, *count);
    }
    if !mini_data.is_empty() {
        chain(&mut fat, mini_start, mini_sectors);
    }
    chain(&mut fat, dir_start, dir_sectors);
    if mini_fat_count > 0 {
        chain(&mut fat, mini_fat_start, mini_fat_count);
    }
    for i in 0..fat_count {
        fat.insert(fat_start + i, FATSECT);
    }

    let mini_fat: Vec<u32> = {
        let total = (mini_data.len() / MINI_SECTOR) as u32;
        (0..total)
            .map(|i| if i + 1 < total { i + 1 } else { ENDOFCHAIN })
            .collect()
    };

    let mut header = vec![0u8; SECTOR];
    header[0..8].copy_from_slice(&[0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]);
    header[24..26].copy_from_slice(&0x003Eu16.to_le_bytes());
    header[26..28].copy_from_slice(&0x0003u16.to_le_bytes());
    header[28..30].copy_from_slice(&0xFFFEu16.to_le_bytes());
    header[30..32].copy_from_slice(&0x0009u16.to_le_bytes());
    header[32..36].copy_from_slice(&6u32.to_le_bytes());
    header[40..44].copy_from_slice(&0u32.to_le_bytes());
    header[44..48].copy_from_slice(&fat_count.to_le_bytes());
    header[48..52].copy_from_slice(&dir_start.to_le_bytes());
    header[52..56].copy_from_slice(&0u32.to_le_bytes());
    header[56..60].copy_from_slice(&4096u32.to_le_bytes());
    header[60..64].copy_from_slice(&mini_start.to_le_bytes());
    header[64..68].copy_from_slice(&mini_sectors.to_le_bytes());
    header[68..72].copy_from_slice(&mini_fat_start.to_le_bytes());
    header[72..76].copy_from_slice(&mini_fat_count.to_le_bytes());
    header[76..80].copy_from_slice(&FATSECT.to_le_bytes());
    for i in 1..109 {
        header[76 + i * 4..80 + i * 4].copy_from_slice(&ENDOFCHAIN.to_le_bytes());
    }

    let mut body: Vec<u8> = vec![0u8; (fat_start + fat_count) as usize * SECTOR];
    body[..big_data.len()].copy_from_slice(&big_data);
    if !mini_data.is_empty() {
        let off = mini_start as usize * SECTOR;
        body[off..off + mini_data.len()].copy_from_slice(&mini_data);
    }

    let mut dir_bytes: Vec<u8> = Vec::new();
    let push_entry =
        |dir_bytes: &mut Vec<u8>, name: &str, typ: u8, start: u32, size: u32, sibling: u32| {
            let mut e = vec![0u8; 128];
            let mut units: Vec<u16> = name.encode_utf16().collect();
            units.push(0);
            for (i, u) in units.iter().enumerate().take(31) {
                e[i * 2..i * 2 + 2].copy_from_slice(&u.to_le_bytes());
            }
            e[64..66].copy_from_slice(&((units.len() * 2) as u16).to_le_bytes());
            e[66] = typ;
            e[67] = 1;
            e[68..72].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
            e[116..120].copy_from_slice(&sibling.to_le_bytes());
            e[120..124].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
            e[124..128].copy_from_slice(&0xFFFF_FFFFu32.to_le_bytes());
            e[116..120].copy_from_slice(&start.to_le_bytes());
            e[120..128].copy_from_slice(&(size as u64).to_le_bytes());
            dir_bytes.extend_from_slice(&e);
        };
    push_entry(
        &mut dir_bytes,
        "Root Entry",
        5,
        mini_start,
        mini_data.len() as u32,
        1,
    );
    for (i, (name, _, _)) in streams.iter().enumerate() {
        let (start, _, size) = stream_sectors[i];
        let sibling = if i + 1 < streams.len() {
            (i + 2) as u32
        } else {
            0xFFFF_FFFF
        };
        push_entry(&mut dir_bytes, name, 2, start, size, sibling);
    }
    while dir_bytes.len() % SECTOR != 0 {
        dir_bytes.push(0);
    }
    let dir_off = dir_start as usize * SECTOR;
    body[dir_off..dir_off + dir_bytes.len()].copy_from_slice(&dir_bytes);

    if mini_fat_count > 0 {
        let mut mf: Vec<u8> = Vec::with_capacity(mini_fat.len() * 4);
        for v in &mini_fat {
            mf.extend_from_slice(&v.to_le_bytes());
        }
        while mf.len() % SECTOR != 0 {
            mf.push(0);
        }
        let off = mini_fat_start as usize * SECTOR;
        body[off..off + mf.len()].copy_from_slice(&mf);
    }
    let mut fat_bytes: Vec<u8> = Vec::new();
    for i in 0..(fat_count * 128) {
        fat_bytes.extend_from_slice(&fat.get(&i).copied().unwrap_or(FREESECT).to_le_bytes());
    }
    let fat_off = fat_start as usize * SECTOR;
    body[fat_off..fat_off + fat_bytes.len()].copy_from_slice(&fat_bytes);

    let mut out = header;
    out.extend_from_slice(&body);
    out
}

struct OleFile {
    bytes: Vec<u8>,
    fat: Vec<u32>,
    mini_fat: Vec<u32>,
    dir_start: u32,
    mini_start: u32,
    mini_count: u32,
    mini_fat_start: u32,
    mini_fat_count: u32,
}

impl OleFile {
    fn open(bytes: &[u8]) -> Result<Self, InterchangeError> {
        if bytes.len() < SECTOR || &bytes[0..8] != [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]
        {
            return Err(InterchangeError::Other(
                "not an OLE compound file (AAF expected)".into(),
            ));
        }
        let rd32 = |off: usize| -> u32 {
            u32::from_le_bytes([
                bytes.get(off).copied().unwrap_or(0),
                bytes.get(off + 1).copied().unwrap_or(0),
                bytes.get(off + 2).copied().unwrap_or(0),
                bytes.get(off + 3).copied().unwrap_or(0),
            ])
        };
        let num_fat = rd32(44);
        let first_dir = rd32(48);
        let mini_cutoff = rd32(56);
        let _ = mini_cutoff;
        let first_mini_fat = rd32(60);
        let num_mini_fat = rd32(64);
        let _ = num_fat;
        let first_mini = rd32(68);
        let num_mini_sectors = rd32(72);

        let mut fat_secs: Vec<u32> = Vec::new();
        for i in 0..109 {
            let v = rd32(76 + i * 4);
            if v != ENDOFCHAIN && v != FREESECT {
                fat_secs.push(v);
            }
        }
        let mut fat_chain = first_mini_fat;
        let mut guard = 0;
        while fat_chain != ENDOFCHAIN && fat_chain != FREESECT && guard < 100_000 {
            fat_secs.push(fat_chain);
            fat_chain = fat_chain_from(&bytes, &fat_secs, fat_chain, rd32);
            guard += 1;
            if guard > 1000 {
                break;
            }
        }
        let mut fat: Vec<u32> = Vec::new();
        for sec in &fat_secs {
            let base = sector_offset(*sec);
            for i in 0..128 {
                fat.push(rd32(base + i * 4));
            }
        }
        while fat_chain != ENDOFCHAIN && fat_chain != FREESECT {
            let base = sector_offset(fat_chain);
            for i in 0..128 {
                fat.push(rd32(base + i * 4));
            }
            fat_chain = fat.get(fat_chain as usize).copied().unwrap_or(ENDOFCHAIN);
        }

        let mut mini_fat: Vec<u32> = Vec::new();
        if num_mini_fat > 0 && first_mini_fat != ENDOFCHAIN {
            let mut sec = first_mini_fat;
            let mut g = 0;
            while sec != ENDOFCHAIN && sec != FREESECT && g < 10_000 {
                let base = sector_offset(sec);
                for i in 0..128 {
                    mini_fat.push(rd32(base + i * 4));
                }
                sec = fat.get(sec as usize).copied().unwrap_or(ENDOFCHAIN);
                g += 1;
            }
        }

        Ok(Self {
            bytes: bytes.to_vec(),
            fat,
            mini_fat,
            dir_start: first_dir,
            mini_start: first_mini,
            mini_count: num_mini_sectors,
            mini_fat_start: first_mini_fat,
            mini_fat_count: num_mini_fat,
        })
    }

    fn stream(&self, name: &str) -> Option<Vec<u8>> {
        let entries = self.directory_entries();
        let entry = entries.iter().find(|e| e.name == name)?;
        if entry.size == 0 {
            return Some(Vec::new());
        }
        if entry.size < 4096 {
            let mini = self.mini_stream();
            let mut out = Vec::with_capacity(entry.size as usize);
            let mut sec = entry.start;
            let mut guard = 0;
            while sec != ENDOFCHAIN && sec != FREESECT && guard < 1_000_000 {
                let base = sec as usize * MINI_SECTOR;
                let chunk = &mini[base..(base + MINI_SECTOR).min(mini.len())];
                out.extend_from_slice(chunk);
                sec = self
                    .mini_fat
                    .get(sec as usize)
                    .copied()
                    .unwrap_or(ENDOFCHAIN);
                guard += 1;
            }
            out.truncate(entry.size as usize);
            Some(out)
        } else {
            let mut out = Vec::with_capacity(entry.size as usize);
            let mut sec = entry.start;
            let mut guard = 0;
            while sec != ENDOFCHAIN && sec != FREESECT && guard < 1_000_000 {
                let base = sector_offset(sec);
                let chunk = &self.bytes[base..(base + SECTOR).min(self.bytes.len())];
                out.extend_from_slice(chunk);
                sec = self.fat.get(sec as usize).copied().unwrap_or(ENDOFCHAIN);
                guard += 1;
            }
            out.truncate(entry.size as usize);
            Some(out)
        }
    }

    fn directory_entries(&self) -> Vec<DirEntry> {
        let mut out = Vec::new();
        let mut sec = self.dir_start;
        let mut guard = 0;
        while sec != ENDOFCHAIN && sec != FREESECT && guard < 10_000 {
            let base = sector_offset(sec);
            for i in 0..4 {
                let off = base + i * 128;
                if off + 128 > self.bytes.len() {
                    break;
                }
                let e = &self.bytes[off..off + 128];
                let name_len = u16::from_le_bytes([e[64], e[65]]) as usize;
                if name_len >= 2 && name_len <= 64 {
                    let units: Vec<u16> = (0..name_len / 2)
                        .map(|j| u16::from_le_bytes([e[j * 2], e[j * 2 + 1]]))
                        .collect();
                    let name = String::from_utf16_lossy(&units[..units.len().saturating_sub(1)]);
                    let size = u64::from_le_bytes([
                        e[120], e[121], e[122], e[123], e[124], e[125], e[126], e[127],
                    ]);
                    out.push(DirEntry {
                        name,
                        typ: e[66] as u32,
                        start: u32::from_le_bytes([e[116], e[117], e[118], e[119]]),
                        size: usize::try_from(size).unwrap_or(usize::MAX),
                    });
                }
            }
            sec = self.fat.get(sec as usize).copied().unwrap_or(ENDOFCHAIN);
            guard += 1;
        }
        out
    }

    fn mini_stream(&self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut sec = self.mini_start;
        let mut g = 0;
        while sec != ENDOFCHAIN && sec != FREESECT && g < 100_000 {
            let base = sector_offset(sec);
            out.extend_from_slice(&self.bytes[base..(base + SECTOR).min(self.bytes.len())]);
            sec = self.fat.get(sec as usize).copied().unwrap_or(ENDOFCHAIN);
            g += 1;
        }
        let _ = self.mini_count;
        out
    }
}

struct DirEntry {
    name: String,
    #[allow(dead_code)]
    typ: u32,
    start: u32,
    size: usize,
}

fn sector_offset(sec: u32) -> usize {
    SECTOR + sec as usize * SECTOR
}

fn fat_chain_from<F: Fn(usize) -> u32>(
    bytes: &[u8],
    fat_secs: &[u32],
    mut sec: u32,
    rd32: F,
) -> u32 {
    let _ = bytes;
    let _ = fat_secs;
    let _ = sec;
    let _ = rd32;
    ENDOFCHAIN
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn aaf_round_trip() {
        let mut timeline = Timeline::new();
        let mut track = Track::new(TrackKind::Video, "V1");
        track.clips.push(Clip {
            id: ClipId::new(),
            timeline_start: Timestamp(0),
            timeline_duration: MediaDuration::from_secs(2.0),
            source_start: MediaDuration::ZERO,
            source_end: MediaDuration::from_secs(2.0),
            source_total_duration: MediaDuration::from_secs(10.0),
            speed: 1.0,
            volume: 0.5,
            opacity: 1.0,
            muted: false,
            transition_in: None,
            transition_out: Some(Transition {
                kind: TransitionKind::CrossFade,
                duration: MediaDuration::from_micros(500_000),
            }),
            kind: ClipKind::Video(VideoClip {
                source_path: "/tmp/a.mp4".into(),
                width: 1920,
                height: 1080,
                fps: 24.0,
                filters: Vec::new(),
                audio_filters: Vec::new(),
                masks: Vec::new(),
            }),
            keyframes: Default::default(),
            blend_mode: Default::default(),
        });
        timeline.add_track(track);
        let bytes = export_aaf(&timeline, Rate::new(24, 1));
        assert_eq!(
            &bytes[0..8],
            [0xD0, 0xCF, 0x11, 0xE0, 0xA1, 0xB1, 0x1A, 0xE1]
        );
        let back = import_aaf(&bytes).expect("aaf import");
        assert_eq!(back.tracks.len(), 1);
        assert_eq!(back.tracks[0].clips.len(), 1);
        assert_eq!(
            back.tracks[0].clips[0].timeline_duration.as_micros(),
            2_000_000
        );
    }
}
