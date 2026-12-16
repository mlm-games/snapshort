//! Downloadable royalty-free sounds: fetch on demand into the data dir,
//! register as assets, place on the timeline at a start time.

use serde_json::{Value, json};

use crate::commands::cmd;
use crate::params;
use crate::{EngineError, Session};

use super::{RunFuture, always, has_project};

pub fn specs() -> Vec<crate::commands::CommandSpec> {
    vec![
        cmd!(
            "sounds.list",
            "List Downloaded Sounds",
            [],
            None::<&'static str>,
            "{}",
            always,
            run_list
        ),
        cmd!(
            "sounds.add",
            "Add Catalogue Sound",
            [],
            None::<&'static str>,
            "{\"id\": string, \"start\"?: time}",
            has_project,
            run_add
        ),
    ]
}

fn sounds_dir(s: &Session) -> std::path::PathBuf {
    s.data_dir().join("sounds")
}

fn downloaded_ids(s: &Session) -> Vec<String> {
    let dir = sounds_dir(s);
    snapshort_usecases::SOUNDS
        .iter()
        .filter(|entry| {
            std::fs::metadata(dir.join(entry.file))
                .map(|m| m.len() == entry.size_bytes)
                .unwrap_or(false)
        })
        .map(|entry| entry.id.to_string())
        .collect()
}

fn run_list<'a>(s: &'a Session, _p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let downloaded = downloaded_ids(s);
        s.emit_sounds_changed(downloaded.clone());
        Ok(json!({"downloaded": downloaded}))
    })
}

fn download_entry(
    s: &Session,
    entry: &'static snapshort_usecases::SoundEntry,
) -> Result<std::path::PathBuf, EngineError> {
    let dir = sounds_dir(s);
    std::fs::create_dir_all(&dir).map_err(|e| EngineError::Other(e.to_string()))?;
    let dest = dir.join(entry.file);
    if std::fs::metadata(&dest)
        .map(|m| m.len() == entry.size_bytes)
        .unwrap_or(false)
    {
        return Ok(dest);
    }
    let agent = download_agent();
    let mut body = agent
        .get(entry.url)
        .call()
        .map_err(|e| EngineError::bad("sounds.add", format!("{}: {e}", entry.url)))?
        .into_body();
    let mut bytes = Vec::new();
    {
        use std::io::Read as _;
        body.as_reader()
            .read_to_end(&mut bytes)
            .map_err(|e| EngineError::Other(e.to_string()))?;
    }
    if bytes.len() as u64 != entry.size_bytes {
        return Err(EngineError::bad(
            "sounds.add",
            format!(
                "{} size mismatch: got {} want {}",
                entry.file,
                bytes.len(),
                entry.size_bytes
            ),
        ));
    }
    let part = dir.join(format!("{}.part", entry.file));
    std::fs::write(&part, &bytes).map_err(|e| EngineError::Other(e.to_string()))?;
    std::fs::rename(&part, &dest).map_err(|e| EngineError::Other(e.to_string()))?;
    Ok(dest)
}

pub(crate) fn download_agent() -> ureq::Agent {
    let provider = std::sync::Arc::new(rustls_rustcrypto::provider());
    ureq::Agent::config_builder()
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::Rustls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .unversioned_rustls_crypto_provider(provider)
                .build(),
        )
        .timeout_connect(Some(std::time::Duration::from_secs(30)))
        .build()
        .into()
}

fn run_add<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let id = params::require_str(p, "id", "sounds.add")?;
        let entry = snapshort_usecases::find_sound(id)
            .ok_or_else(|| EngineError::bad("sounds.add", format!("unknown sound `{id}`")))?;
        let path = download_entry(s, entry)?;
        let imported = s
            .execute(
                "asset.import",
                json!({"paths": [path.display().to_string()]}),
            )
            .await?;
        let asset_id = imported["assets"][0]["id"]
            .as_str()
            .ok_or_else(|| EngineError::bad("sounds.add", "sound was not imported"))?
            .to_string();
        let duration_us = s
            .services()
            .project
            .list_assets()
            .await
            .iter()
            .find(|a| a.id.to_string() == asset_id)
            .and_then(|a| a.media_info.as_ref())
            .map(|m| (m.duration_ms as i64) * 1000)
            .filter(|us| *us > 0)
            .unwrap_or(2_000_000);
        let report = s
            .execute(
                "timeline.addAsset",
                json!({
                    "asset": asset_id,
                    "start": params::value_p(p, "start"),
                    "duration": {"us": duration_us},
                }),
            )
            .await?;
        s.emit_sounds_changed(downloaded_ids(s));
        Ok(json!({
            "id": entry.id,
            "file": entry.file,
            "durationUs": duration_us,
            "timeline": report,
        }))
    })
}
