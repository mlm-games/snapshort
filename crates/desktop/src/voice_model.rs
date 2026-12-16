//! HTDemucs voice-separation model: download on first use, then register the
//! separator with the audio engine so `AudioFilter::VoiceIsolate` has one.
//!
//! The weights are never bundled; the pinned file is fetched from the model's
//! Hugging Face repository, checked against its SHA-256 and only then loaded.

use std::path::{Path, PathBuf};

const URL: &str = "https://huggingface.co/StemSplitio/htdemucs-onnx/resolve/main/htdemucs.onnx";
const SHA256: &str = "68d0bf16428ef66e692cdff8a9ccf28f1ef3f69440d57e58605a4cc55fcc5e74";
const SIZE: u64 = 316_446_953;

pub fn model_path(data_dir: &Path) -> PathBuf {
    data_dir
        .join("models")
        .join("htdemucs")
        .join("htdemucs.onnx")
}

fn fetch(dest: &Path) -> Result<Vec<u8>, String> {
    use sha2::Digest;
    use std::io::{Read, Write};
    let dir = dest.parent().ok_or("model path has no parent")?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    if let Ok(bytes) = std::fs::read(dest) {
        if bytes.len() as u64 == SIZE {
            return Ok(bytes);
        }
    }
    let provider = std::sync::Arc::new(rustls_rustcrypto::provider());
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .tls_config(
            ureq::tls::TlsConfig::builder()
                .provider(ureq::tls::TlsProvider::Rustls)
                .root_certs(ureq::tls::RootCerts::PlatformVerifier)
                .unversioned_rustls_crypto_provider(provider)
                .build(),
        )
        .timeout_connect(Some(std::time::Duration::from_secs(30)))
        .build()
        .into();
    let resp = agent.get(URL).call().map_err(|e| format!("{URL}: {e}"))?;
    let mut body = resp.into_body();
    let mut reader = body.as_reader();
    let part = dest.with_extension("part");
    let mut out = std::io::BufWriter::new(std::fs::File::create(&part).map_err(|e| e.to_string())?);
    let mut hasher = sha2::Sha256::new();
    let mut buf = vec![0u8; 1 << 20];
    let mut bytes = Vec::with_capacity(SIZE as usize);
    loop {
        let n = reader.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        out.write_all(&buf[..n]).map_err(|e| e.to_string())?;
        bytes.extend_from_slice(&buf[..n]);
    }
    drop(out);
    let sha: String = hasher
        .finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    if sha != SHA256 || bytes.len() as u64 != SIZE {
        let _ = std::fs::remove_file(&part);
        return Err(format!(
            "htdemucs.onnx checksum mismatch (got {sha}, {} bytes)",
            bytes.len()
        ));
    }
    std::fs::rename(&part, dest).map_err(|e| e.to_string())?;
    Ok(bytes)
}

/// Download (if needed) and register the separator. Blocks for the whole load,
/// so call it from a thread, not the runtime's workers.
pub fn ensure_registered(data_dir: &Path) -> Result<(), String> {
    if miniter_media_native::voice_model_ready() {
        return Ok(());
    }
    let bytes = fetch(&model_path(data_dir))?;
    if miniter_media_native::register_voice_model(bytes) {
        let separator: miniter_audio::dsp::VoiceSeparator =
            std::sync::Arc::new(miniter_media_native::separate_vocals);
        miniter_audio::dsp::set_voice_separator(separator);
        Ok(())
    } else {
        Err("htdemucs model rejected by tract".into())
    }
}
