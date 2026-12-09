//! End-to-end stabilization analysis: a synthetically panning clip must
//! produce horizontal correction offsets (and near-zero vertical ones).

use serde_json::json;
use snapshort_engine::Session;

fn session_with_dir() -> (Session, std::path::PathBuf) {
    let dir = std::env::temp_dir().join(format!(
        "snapshort-stab-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    (Session::new(dir.clone()), dir)
}

#[tokio::test]
async fn stabilize_analysis_writes_offsets() {
    // Generate a panning test clip with ffmpeg (skipped when unavailable).
    let dir = std::env::temp_dir().join(format!("snapshort-stab-src-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let video = dir.join("shaky.mp4");
    // Static per-pixel hash noise (same texture every frame) cropped with a
    // sinusoidal pan: pure camera motion, nothing animated in the scene.
    let geq = "geq=r='255*mod(sin(X*12.9898+Y*78.233)*43758.5453,1)':g='255*mod(sin(X*26.651+Y*34.217)*24634.6345,1)':b='255*mod(sin(X*54.891+Y*12.345)*98765.4321,1)',crop=480:270:'40+30*sin(2*PI*t*0.7)':45";
    let ffmpeg_ok = std::process::Command::new("ffmpeg")
        .args([
            "-y",
            "-f",
            "lavfi",
            "-i",
            "nullsrc=s=640x360:r=30:d=3",
            "-vf",
            geq,
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-preset",
            "veryfast",
            video.to_str().unwrap(),
        ])
        .status()
        .map(|s| s.success())
        .unwrap_or(false);
    if !ffmpeg_ok || !video.exists() {
        eprintln!("skipping: ffmpeg unavailable or encode failed");
        return;
    }

    let (session, _data_dir) = session_with_dir();
    session.start().await.expect("session starts");
    session
        .execute("project.new", json!({"name": "stab"}))
        .await
        .unwrap();
    let imported = session
        .execute("asset.import", json!({"paths": [video.to_str().unwrap()]}))
        .await
        .unwrap();
    let asset_id = imported["assets"][0]["id"].as_str().unwrap().to_string();
    session
        .execute(
            "timeline.addAsset",
            json!({"asset": asset_id, "start": {"us": 0}, "duration": {"us": 3_000_000}}),
        )
        .await
        .unwrap();
    let timeline = session
        .execute("timeline.inspect", json!({}))
        .await
        .unwrap();
    let clip_id = timeline["tracks"][0]["clips"][0]["id"]
        .as_str()
        .expect("clip id")
        .to_string();

    let report = session
        .execute("clip.stabilize", json!({"clipId": clip_id}))
        .await
        .unwrap();
    let samples = report["samples"].as_u64().expect("samples") as usize;
    assert!(samples >= 20, "expected >=20 samples, got {samples}");

    let timeline = session
        .services()
        .project
        .current_timeline()
        .await
        .expect("timeline");
    let clip = timeline.tracks[0].clips[0].clone();
    let miniter_domain::ClipKind::Video(v) = &clip.kind else {
        panic!("expected video clip");
    };
    let stab = v
        .filters
        .iter()
        .find_map(|e| match &e.filter {
            miniter_domain::VideoFilter::Stabilize { offsets, .. } => Some(offsets.clone()),
            _ => None,
        })
        .expect("stabilize filter present");
    let offsets: Vec<serde_json::Value> = stab
        .iter()
        .map(|o| json!({"at_us": o.at_us, "dx": o.dx, "dy": o.dy}))
        .collect();
    let max_dx = offsets
        .iter()
        .map(|o| o["dx"].as_f64().unwrap().abs())
        .fold(0f64, f64::max);
    let max_dy = offsets
        .iter()
        .map(|o| o["dy"].as_f64().unwrap().abs())
        .fold(0f64, f64::max);
    assert!(
        (0.005..0.25).contains(&max_dx),
        "horizontal correction magnitude {max_dx} out of expected range"
    );
    assert!(
        max_dy < 0.05,
        "vertical correction should stay near zero for a horizontal pan, got {max_dy}"
    );
}
