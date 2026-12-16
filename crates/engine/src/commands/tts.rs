//! Narration: text to speech on a track, and the voice catalogue.
//!
//! The formant voices ship with the app and need no download, so a script becomes
//! audio with nothing to install; they sound synthetic, which is what the voice
//! descriptions say rather than hide.

use serde_json::{Value, json};
use snapshort_tts as tts;

use crate::commands::cmd;
use crate::params;
use crate::{EngineError, Result, Session};

use super::{RunFuture, has_project, query};

pub fn specs() -> Vec<crate::commands::CommandSpec> {
    vec![
        query!("tts.voices", "Voices", "{}", run_voices),
        query!(
            "tts.script",
            "Parse a Narration Script",
            "{\"text\": string, \"pace\"?: number, \"semitones\"?: number}",
            run_script
        ),
        cmd!(
            "tts.preview",
            "Preview a Voice",
            [],
            None::<&'static str>,
            "{\"text\": string, \"voice\"?: string, \"pace\"?: number, \"semitones\"?: number}",
            has_project,
            run_preview
        ),
        cmd!(
            "tts.addToTimeline",
            "Add Narration",
            [],
            None::<&'static str>,
            "{\"text\": string, \"voice\"?: string, \"pace\"?: number, \"semitones\"?: number, \"track\"?: id, \"start\"?: time}",
            has_project,
            run_add
        ),
    ]
}

fn load_voice(s: &Session, p: &Value) -> std::result::Result<Box<dyn tts::Voice>, EngineError> {
    let id = params::str_p(p, "voice").unwrap_or(tts::default_voice_id());
    let models_dir = s.data_dir().join("models");
    match tts::voice_in(id, Some(&models_dir)) {
        Ok(v) => Ok(v),
        Err(tts::TtsError::NotInstalled) => {
            download_neural_package(s)?;
            tts::voice_in(id, Some(&models_dir))
                .map_err(|why| EngineError::bad("tts", why.to_string()))
        }
        Err(why) => Err(EngineError::bad("tts", why.to_string())),
    }
}

fn download_neural_package(s: &Session) -> std::result::Result<(), EngineError> {
    use sha2::Digest as _;
    let dir = tts::catalog::package_dir(&s.data_dir().join("models"));
    std::fs::create_dir_all(&dir).map_err(|e| EngineError::Other(e.to_string()))?;
    let agent = super::sounds::download_agent();
    for f in tts::catalog::FILES {
        let dest = dir.join(f.name);
        if std::fs::metadata(&dest)
            .map(|m| m.len() == f.size)
            .unwrap_or(false)
        {
            continue;
        }
        tracing::info!(file = f.name, "downloading natural voice package");
        let mut body = agent
            .get(f.url)
            .call()
            .map_err(|e| EngineError::bad("tts", format!("{}: {e}", f.url)))?
            .into_body();
        let mut bytes = Vec::new();
        {
            use std::io::Read as _;
            body.as_reader()
                .read_to_end(&mut bytes)
                .map_err(|e| EngineError::Other(e.to_string()))?;
        }
        let sha: String = sha2::Sha256::digest(&bytes)
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        if sha != f.sha256 || bytes.len() as u64 != f.size {
            return Err(EngineError::bad(
                "tts",
                format!("{} failed checksum verification", f.name),
            ));
        }
        let part = dir.join(format!("{}.part", f.name));
        std::fs::write(&part, &bytes).map_err(|e| EngineError::Other(e.to_string()))?;
        std::fs::rename(&part, &dest).map_err(|e| EngineError::Other(e.to_string()))?;
    }
    Ok(())
}

fn params_of(p: &Value) -> std::result::Result<tts::Params, EngineError> {
    Ok(tts::Params {
        semitones: params::f64_p(p, "semitones").unwrap_or(0.0),
        pace: params::f64_p(p, "pace").unwrap_or(1.0),
    })
}

/// A named audio track, or an error naming the bogus id instead of silently
/// landing the narration on whatever track is first.
fn track_of(p: &Value) -> std::result::Result<Option<String>, EngineError> {
    match params::str_p(p, "track") {
        None => Ok(None),
        Some(id) => uuid::Uuid::parse_str(id)
            .map(|_| Some(id.to_string()))
            .map_err(|_| EngineError::bad("tts.addToTimeline", format!("no such track `{id}`"))),
    }
}

fn run_voices<'a>(s: &'a Session, _p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let voices: Vec<Value> = tts::voices_in(Some(&s.data_dir().join("models")))
            .into_iter()
            .map(|v| {
                json!({
                    "id": v.id,
                    "name": v.name,
                    "language": v.language,
                    "gender": format!("{:?}", v.gender),
                    "engine": v.engine,
                    "description": v.description,
                    "license": v.license,
                    "installed": v.installed,
                })
            })
            .collect();
        Ok(json!({"count": voices.len(), "voices": voices}))
    })
}

fn run_script<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let text = params::require_str(p, "text", "tts.script")?;
        let params = params_of(p)?;
        let segments = tts::script::parse(text);
        let voice = load_voice(s, p)?;
        let audio = voice
            .synthesize(text, &params)
            .map_err(|why| EngineError::bad("tts.script", why.to_string()))?;
        Ok(json!({
            "segments": segments.len(),
            "seconds": audio.seconds(),
            "sampleRate": audio.sample_rate,
        }))
    })
}

fn run_preview<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let text = params::require_str(p, "text", "tts.preview")?;
        let params = params_of(p)?;
        let voice = load_voice(s, p)?;
        let audio = voice
            .synthesize(text, &params)
            .map_err(|why| EngineError::bad("tts.preview", why.to_string()))?;
        Ok(json!({
            "seconds": audio.seconds(),
            "sampleRate": audio.sample_rate,
            "samples": audio.samples.len(),
        }))
    })
}

fn run_add<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let text = params::require_str(p, "text", "tts.addToTimeline")?;
        let params = params_of(p)?;
        let track = track_of(p)?;
        let voice = load_voice(s, p)?;
        let audio = voice
            .synthesize(text, &params)
            .map_err(|why| EngineError::bad("tts.addToTimeline", why.to_string()))?;

        let dir = s.data_dir().join("narrations");
        std::fs::create_dir_all(&dir)
            .map_err(|why| EngineError::bad("tts.addToTimeline", why.to_string()))?;
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let path = dir.join(format!(
            "narration-{}-{}-{}.wav",
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap_or_default()
                .as_millis(),
            std::process::id(),
            NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed),
        ));
        write_wav(&path, &audio)
            .map_err(|why| EngineError::bad("tts.addToTimeline", why.to_string()))?;

        let imported = s
            .execute(
                "asset.import",
                json!({"paths": [path.display().to_string()]}),
            )
            .await?;
        let asset_id = imported["assets"][0]["id"]
            .as_str()
            .ok_or_else(|| EngineError::bad("tts.addToTimeline", "the narration was not imported"))?
            .to_string();
        let report = s
            .execute(
                "timeline.addAsset",
                json!({
                    "asset": asset_id,
                    "track": track,
                    "start": params::value_p(p, "start"),
                    "duration": {"us": (audio.seconds() * 1e6) as i64},
                }),
            )
            .await?;
        let mut result = json!({
            "seconds": audio.seconds(),
            "path": path.display().to_string(),
            "sampleRate": audio.sample_rate,
        });
        if let Some(object) = result.as_object_mut() {
            object.insert("timeline".into(), report);
        }
        Ok(result)
    })
}

fn write_wav(path: &std::path::Path, audio: &tts::Audio) -> std::io::Result<()> {
    let mut bytes = Vec::new();
    for sample in &audio.samples {
        let clamped = sample.clamp(-1.0, 1.0);
        let value = (clamped * 32_767.0) as i16;
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    let rate = audio.sample_rate;
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&((36 + bytes.len()) as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&rate.to_le_bytes());
    wav.extend_from_slice(&(rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    wav.extend_from_slice(&bytes);
    std::fs::write(path, wav)
}
