//! The audio render command: the path's extension picks the file format, so the
//! same mix and chain deliver a 16-bit WAV or an MP3.

use std::sync::atomic::{AtomicUsize, Ordering};

use serde_json::json;
use snapshort_engine::Session;

static NEXT: AtomicUsize = AtomicUsize::new(0);

fn unique(tag: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!(
        "snapshort-audio-render-{tag}-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::SeqCst)
    ))
}

async fn session() -> Session {
    let dir = unique("session");
    let session = Session::new(dir);
    session.start().await.expect("session starts");
    session
}

/// A 4-second mono WAV, synthesised in place so the test carries its own media
/// fixture and needs nothing from outside the repo.
fn write_tone(path: &std::path::Path) {
    let sample_rate = 48_000u32;
    let frames = sample_rate * 4;
    let mut bytes = Vec::new();
    for i in 0..frames {
        let value = (6000.0
            * (2.0 * std::f64::consts::PI * 440.0 * i as f64 / sample_rate as f64).sin())
            as i16;
        bytes.extend_from_slice(&value.to_le_bytes());
    }
    let mut wav = Vec::new();
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&((36 + bytes.len()) as u32).to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes());
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&(sample_rate * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
    wav.extend_from_slice(&bytes);
    std::fs::write(path, wav).unwrap();
}

async fn timeline_with_tone(session: &Session) {
    let dir = unique("media");
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("reel.wav");
    write_tone(&path);
    let imported = session
        .execute(
            "asset.import",
            json!({"paths": [path.display().to_string()]}),
        )
        .await
        .unwrap();
    let asset = imported["assets"][0]["id"].as_str().unwrap().to_string();
    session
        .execute(
            "timeline.addAsset",
            json!({"asset": asset, "start": {"us": 0}, "duration": {"us": 4_000_000}}),
        )
        .await
        .unwrap();
}

#[tokio::test]
async fn an_mp3_path_writes_the_mp3_the_extension_promised() {
    let session = session().await;
    timeline_with_tone(&session).await;
    let path = unique("render").join("mix.mp3");
    let report = session
        .execute("audio.render", json!({"path": path.display().to_string()}))
        .await
        .expect("render mp3");

    assert_eq!(report["path"], path.display().to_string());
    assert_eq!(report["sampleRate"], 48_000);
    assert_eq!(report["channels"], 2);
    assert!(report["frames"].as_u64().unwrap() > 48_000 * 3);

    let bytes = std::fs::read(&path).expect("the mp3 exists");
    let cbr_floor = 4 * 192_000 / 8;
    assert!(
        bytes.len() > cbr_floor,
        "192 kbps for 4 s is {cbr_floor} bytes, measured {}",
        bytes.len()
    );
    assert!(
        bytes.starts_with(b"ID3")
            || bytes.len() >= 4 && bytes[0] == 0xFF && bytes[1] & 0xE0 == 0xE0,
        "the file is an MP3, not something else"
    );
}

#[tokio::test]
async fn a_wav_path_still_writes_a_wav() {
    let session = session().await;
    timeline_with_tone(&session).await;
    let path = unique("render").join("mix.wav");
    let report = session
        .execute("audio.render", json!({"path": path.display().to_string()}))
        .await
        .expect("render wav");

    assert_eq!(report["path"], path.display().to_string());
    let bytes = std::fs::read(&path).expect("the wav exists");
    assert_eq!(&bytes[..4], b"RIFF", "a 16-bit WAV, as before");
    assert_eq!(&bytes[8..12], b"WAVE");
}

#[tokio::test]
async fn an_extension_that_is_not_audio_is_refused() {
    let session = session().await;
    timeline_with_tone(&session).await;
    let path = unique("render").join("mix.mkv");
    let failure = session
        .execute("audio.render", json!({"path": path.display().to_string()}))
        .await
        .expect_err("mkv is not an audio render format");
    assert!(
        failure.to_string().contains(".wav or an .mp3"),
        "the refusal names the formats, got {failure}"
    );
    assert!(!path.exists(), "no file was written");
}
