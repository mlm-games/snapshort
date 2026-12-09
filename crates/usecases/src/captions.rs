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
    fn writes_indexed_srt() {
        let out = cues_to_srt(&[CaptionCue {
            start_us: 61_500_000,
            end_us: 63_000_000,
            text: "Late".into(),
        }]);
        assert_eq!(out, "1\n00:01:01,500 --> 00:01:03,000\nLate\n\n");
    }
}
