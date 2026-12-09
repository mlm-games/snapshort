//! SubRip/WebVTT cue parsing and SRT writing, shared by the captions
//! panel (export) and the web backend (import as text clips).

#[derive(Debug, Clone, PartialEq)]
pub struct CaptionCue {
    pub start_us: i64,
    pub end_us: i64,
    pub text: String,
}

fn parse_timestamp_us(value: &str) -> Option<i64> {
    let value = value.trim();
    let (main, millis) = value.split_once(['.', ','])?;
    let millis: i64 = millis.trim().parse().ok()?;
    let parts: Vec<&str> = main.split(':').collect();
    let (h, m, s) = match parts.len() {
        3 => (
            parts[0].trim().parse::<i64>().ok()?,
            parts[1].trim().parse::<i64>().ok()?,
            parts[2].trim().parse::<i64>().ok()?,
        ),
        2 => (
            0,
            parts[0].trim().parse::<i64>().ok()?,
            parts[1].trim().parse::<i64>().ok()?,
        ),
        _ => return None,
    };
    Some(((h * 3600 + m * 60 + s) * 1000 + millis) * 1000)
}

pub fn parse_srt_cues(content: &str) -> Vec<CaptionCue> {
    let normalized = content.replace("\r\n", "\n");
    let mut cues = Vec::new();
    for block in normalized.split("\n\n") {
        let mut lines = block.lines();
        let timing = lines.by_ref().find(|l| l.contains("-->"));
        let Some(timing) = timing else {
            continue;
        };
        let Some((start_s, end_s)) = timing.split_once("-->") else {
            continue;
        };
        let (Some(start_us), Some(end_us)) = (
            parse_timestamp_us(start_s),
            parse_timestamp_us(end_s.trim().split_whitespace().next().unwrap_or("")),
        ) else {
            continue;
        };
        let text = lines.collect::<Vec<_>>().join("\n").trim().to_string();
        if text.is_empty() || end_us <= start_us {
            continue;
        }
        cues.push(CaptionCue {
            start_us,
            end_us,
            text,
        });
    }
    cues.sort_by_key(|c| c.start_us);
    cues
}

pub fn format_srt_time(us: i64) -> String {
    let us = us.max(0);
    let ms = us / 1000;
    format!(
        "{:02}:{:02}:{:02},{:03}",
        ms / 3_600_000,
        (ms / 60_000) % 60,
        (ms / 1000) % 60,
        ms % 1000
    )
}

pub fn cues_to_srt(cues: &[CaptionCue]) -> String {
    let mut out = String::new();
    for (i, cue) in cues.iter().enumerate() {
        out.push_str(&format!(
            "{}\n{} --> {}\n{}\n\n",
            i + 1,
            format_srt_time(cue.start_us),
            format_srt_time(cue.end_us),
            cue.text
        ));
    }
    out
}


/// Group transcript words into caption cues: a new cue starts after a long
/// pause, when the cue runs long, or when the next word would overflow the
/// line. Cue ends are extended to a readable minimum duration.
pub fn words_to_cues(words: &[snapshort_edit::Word]) -> Vec<CaptionCue> {
    const MAX_CUE_US: i64 = 7_000_000;
    const MAX_PAUSE_US: i64 = 800_000;
    const MAX_CHARS: usize = 42;
    const MIN_CUE_US: i64 = 400_000;

    let mut cues: Vec<CaptionCue> = Vec::new();
    let mut text = String::new();
    let mut start_us: i64 = 0;
    let mut end_us: i64 = 0;
    for word in words {
        let word_text = word.text.trim();
        if word_text.is_empty() {
            continue;
        }
        let flush = !text.is_empty()
            && (word.start_us - end_us >= MAX_PAUSE_US
                || word.start_us - start_us >= MAX_CUE_US
                || text.len() + 1 + word_text.len() > MAX_CHARS);
        if flush || text.is_empty() {
            if !text.is_empty() {
                cues.push(CaptionCue {
                    start_us,
                    end_us: end_us.max(start_us + MIN_CUE_US),
                    text: std::mem::take(&mut text),
                });
            }
            start_us = word.start_us;
        }
        if !text.is_empty() {
            text.push(' ');
        }
        text.push_str(word_text);
        end_us = word.end_us.max(word.start_us);
    }
    if !text.is_empty() {
        cues.push(CaptionCue {
            start_us,
            end_us: end_us.max(start_us + MIN_CUE_US),
            text,
        });
    }
    cues
}

/// Edit commands that place cues as text clips on the first unlocked text
/// track (creating a "Captions" track when none exists). Shared by SRT
/// import and ASR caption generation so both land identically.
pub fn caption_clip_commands(
    timeline: &miniter_domain::Timeline,
    cues: &[CaptionCue],
) -> Vec<miniter_usecases::EditCommand> {
    use miniter_domain::{
        BlendMode, Clip, ClipId, ClipKind, MediaDuration, TextOverlay, TextStyle, Timestamp,
        TrackId, TrackKind,
    };
    let mut cmds = Vec::with_capacity(cues.len() + 1);
    let text_track_id = match timeline
        .tracks
        .iter()
        .find(|t| t.kind == TrackKind::Text && !t.locked)
        .map(|t| t.id)
    {
        Some(id) => id,
        None => {
            let id = TrackId::new();
            cmds.push(miniter_usecases::EditCommand::AddTrack {
                kind: TrackKind::Text,
                name: "Captions".to_string(),
                track_id: Some(id),
            });
            id
        }
    };
    for cue in cues {
        let duration_us = (cue.end_us - cue.start_us).max(100_000);
        let duration = MediaDuration::from_micros(duration_us);
        cmds.push(miniter_usecases::EditCommand::AddClip {
            track_id: text_track_id,
            clip: Clip {
                id: ClipId::new(),
                timeline_start: Timestamp(cue.start_us.max(0)),
                timeline_duration: duration,
                source_start: MediaDuration::ZERO,
                source_end: duration,
                source_total_duration: duration,
                speed: 1.0,
                volume: 1.0,
                opacity: 1.0,
                muted: false,
                transition_in: None,
                transition_out: None,
                kind: ClipKind::Text(TextOverlay {
                    text: cue.text.clone(),
                    style: TextStyle::default(),
                }),
                keyframes: Default::default(),
                blend_mode: BlendMode::Normal,
            },
        });
    }
    cmds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_srt_and_vtt_cues() {
        let srt = "1\n00:00:01,000 --> 00:00:02,500\nHello world\n\n2\n00:00:03,000 --> 00:00:04,000\nSecond cue\n";
        let cues = parse_srt_cues(srt);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].start_us, 1_000_000);
        assert_eq!(cues[0].end_us, 2_500_000);
        assert_eq!(cues[0].text, "Hello world");

        let vtt = "WEBVTT\n\n00:00:05.000 --> 00:00:06.250\nVTT cue\n";
        let cues = parse_srt_cues(vtt);
        assert_eq!(cues.len(), 1);
        assert_eq!(cues[0].start_us, 5_000_000);
        assert_eq!(cues[0].text, "VTT cue");
    }

    #[test]
    fn words_group_into_cues() {
        let words = vec![
            snapshort_edit::Word::new("Ask", 0, 300_000),
            snapshort_edit::Word::new("not", 350_000, 600_000),
            // 1.2 s pause: new cue.
            snapshort_edit::Word::new("what", 1_800_000, 2_100_000),
            snapshort_edit::Word::new("your", 2_150_000, 2_400_000),
            snapshort_edit::Word::new("country", 2_500_000, 2_900_000),
        ];
        let cues = words_to_cues(&words);
        assert_eq!(cues.len(), 2);
        assert_eq!(cues[0].text, "Ask not");
        assert_eq!(cues[0].start_us, 0);
        assert_eq!(cues[0].end_us, 600_000);
        assert_eq!(cues[1].text, "what your country");
        assert_eq!(cues[1].start_us, 1_800_000);
        assert!(words_to_cues(&[]).is_empty());
    }

    #[test]
    fn writes_indexed_srt() {
        let out = cues_to_srt(&[CaptionCue {
            start_us: 61_500_000,
            end_us: 63_000_000,
            text: "Late".into(),
        }]);
        assert_eq!(out, "1\n00:01:01,500 --> 00:01:03,000\nLate\n\n");
    }
}
