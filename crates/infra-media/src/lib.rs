use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MediaInfo {
    pub container: String,
    pub duration_ms: u64,
    pub file_size: u64,
    pub video_streams: Vec<VideoStream>,
    pub audio_streams: Vec<AudioStream>,
    pub waveform: Option<Vec<f32>>,
}

fn duration_frames(millis: u64, fps: f64) -> i64 {
    (millis as f64 * fps / 1000.0).round().max(0.0) as i64
}

impl MediaInfo {
    pub fn primary_video(&self) -> Option<&VideoStream> {
        self.video_streams.first()
    }

    pub fn primary_audio(&self) -> Option<&AudioStream> {
        self.audio_streams.first()
    }

    pub fn fps(&self) -> Option<f64> {
        self.primary_video().map(|v| v.fps)
    }

    pub fn resolution(&self) -> Option<(u32, u32)> {
        self.primary_video().map(|v| (v.width, v.height))
    }

    pub fn duration_frames(&self, fps: f64) -> i64 {
        duration_frames(self.duration_ms, fps)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoStream {
    pub codec_name: String,
    pub codec_profile: String,
    pub bit_depth: Option<u8>,
    pub chroma_subsampling: Option<String>,
    pub width: u32,
    pub height: u32,
    pub fps: f64,
    pub duration_frames: i64,
    pub pixel_format: String,
    pub color_space: String,
    pub hdr: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioStream {
    pub codec_name: String,
    pub codec_profile: String,
    pub bit_depth: Option<u8>,
    pub channels: u16,
    pub sample_rate: u32,
    pub duration_samples: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProxyInfo {
    pub path: PathBuf,
    pub codec: String,
    pub bitrate_kbps: u32,
    pub fps: f64,
    pub width: u32,
    pub height: u32,
    pub created_at: chrono::DateTime<chrono::Utc>,
}

#[derive(Debug, thiserror::Error)]
pub enum MediaError {
    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),
    #[error("JSON parse error: {0}")]
    Json(#[from] serde_json::Error),
    #[error("External tool failed: {tool}: {message}")]
    ExternalTool { tool: &'static str, message: String },
    #[error("Media file not found: {0}")]
    NotFound(String),
}

#[derive(Debug, Clone, Default)]
pub struct MediaEngine;

impl MediaEngine {
    pub fn probe(&self, path: &Path) -> Result<MediaInfo, MediaError> {
        self.probe_impl(path, true)
    }

    /// Metadata without the full audio decode. Used by `create_proxy`, which
    /// only needs container/video-stream info — decoding the whole track for
    /// a waveform it discards wastes time and spams a symphonia probe per job.
    pub fn probe_without_waveform(&self, path: &Path) -> Result<MediaInfo, MediaError> {
        self.probe_impl(path, false)
    }

    fn probe_impl(&self, path: &Path, with_waveform: bool) -> Result<MediaInfo, MediaError> {
        if !path.exists() {
            return Err(MediaError::NotFound(path.display().to_string()));
        }

        let file_size = std::fs::metadata(path).map(|m| m.len())?;

        let container = path
            .extension()
            .and_then(|e| e.to_str())
            .map(|s| s.to_lowercase())
            .unwrap_or_else(|| "unknown".to_string());

        let minfo = miniter_media_native::probe::probe_media(path).map_err(|e| {
            MediaError::ExternalTool {
                tool: "miniter-probe",
                message: e.to_string(),
            }
        })?;

        let mut video_streams = Vec::new();
        let mut audio_streams = Vec::new();

        let duration_ms = minfo
            .duration_us
            .map(|u| (u as f64 / 1000.0) as u64)
            .unwrap_or(0);

        for vs in &minfo.video_streams {
            video_streams.push(VideoStream {
                codec_name: vs.codec.clone(),
                codec_profile: "unknown".to_string(),
                bit_depth: None,
                chroma_subsampling: None,
                width: vs.width,
                height: vs.height,
                fps: vs.frame_rate,
                duration_frames: duration_frames(duration_ms, vs.frame_rate),
                pixel_format: "unknown".to_string(),
                color_space: "unknown".to_string(),
                hdr: false,
            });
        }

        for as_ in &minfo.audio_streams {
            audio_streams.push(AudioStream {
                codec_name: as_.codec.clone(),
                codec_profile: "unknown".to_string(),
                bit_depth: None,
                channels: as_.channels as u16,
                sample_rate: as_.sample_rate,
                duration_samples: (duration_ms as f64 / 1000.0 * as_.sample_rate as f64) as u64,
            });
        }

        let mut info = MediaInfo {
            container,
            duration_ms,
            file_size,
            video_streams,
            audio_streams,
            waveform: None,
        };

        if with_waveform && !info.audio_streams.is_empty() {
            if let Ok(waveform) = self.extract_waveform(path) {
                info.waveform = Some(waveform);
            }
        }

        Ok(info)
    }

    pub fn create_proxy(
        &self,
        asset_id: uuid::Uuid,
        input_path: &Path,
        out_dir: &Path,
        progress: Option<std::sync::Arc<dyn Fn(u8) + Send + Sync>>,
    ) -> Result<ProxyInfo, MediaError> {
        use miniter_media_native::proxy::{ProxyOptions, generate_source_rate_proxy};

        fn tool_err(message: String) -> MediaError {
            MediaError::ExternalTool {
                tool: "create_proxy",
                message,
            }
        }

        if !input_path.exists() {
            return Err(MediaError::NotFound(input_path.display().to_string()));
        }

        let info = self
            .probe_without_waveform(input_path)
            .map_err(|e| tool_err(e.to_string()))?;
        let video = info
            .primary_video()
            .ok_or_else(|| tool_err("no video stream - only video files get proxies".into()))?;
        if video.width == 0 || video.height == 0 {
            return Err(tool_err("video stream has no dimensions".into()));
        }
        let fps = if video.fps > 0.0 { video.fps } else { 30.0 };
        let total_frames = info.duration_frames(fps).max(1) as f64;

        let opts = ProxyOptions {
            max_dimension: 960,
            fps: fps as f32,
            bitrate_kbps: 2000,
        };
        let out_path = out_dir.join(format!("{asset_id}_proxy.mp4"));
        let mut last_pct = 0;
        let stats = generate_source_rate_proxy(input_path, &out_path, &opts, |frames| {
            let pct = ((frames as f64 * 100.0 / total_frames) as u8).clamp(1, 99);
            if let Some(report) = &progress
                && pct > last_pct
            {
                last_pct = pct;
                report(pct);
            }
        })
        .map_err(|e| tool_err(e.to_string()))?;

        Ok(ProxyInfo {
            path: out_path,
            codec: "h264".to_string(),
            bitrate_kbps: opts.bitrate_kbps,
            fps,
            width: stats.width,
            height: stats.height,
            created_at: chrono::Utc::now(),
        })
    }

    pub fn extract_waveform(&self, path: &Path) -> Result<Vec<f32>, MediaError> {
        miniter_audio::waveform::peak_envelope(path, 20).map_err(|e| MediaError::ExternalTool {
            tool: "peak_envelope",
            message: e.to_string(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Full native round-trip: synthesize a tiny H.264 mp4 with the same
    /// encoder/muxer the proxy path uses, then run `create_proxy` on it.
    /// Proves decode → scale → encode → mux works with no ffmpeg.
    #[test]
    fn proxy_round_trip_without_ffmpeg() {
        use miniter_media_native::EncodedVideoOutput;
        use miniter_media_native::encoder::VideoEncodeSession;
        use miniter_media_native::frame::RgbaFrame;
        use miniter_media_native::mux::{
            ContainerFormat, Mp4Muxer, VideoTrackCodecOut, extract_sps_pps,
        };

        let dir = tempfile::tempdir().unwrap();
        let src_path = dir.path().join("src.mp4");
        let w = 64u32;
        let h = 64u32;
        let fps = 30.0;

        let mut encoder = VideoEncodeSession::new(w, h, 2000, fps as f32, 5).unwrap();
        let mut muxer: Option<Mp4Muxer<std::io::BufWriter<std::fs::File>>> = None;
        let mut writer: Option<std::io::BufWriter<std::fs::File>> = Some(std::io::BufWriter::new(
            std::fs::File::create(&src_path).unwrap(),
        ));
        for i in 0..8u32 {
            let shade = (i * 30) as u8;
            let frame = RgbaFrame {
                width: w,
                height: h,
                data: vec![shade, 100, 150, 255].repeat((w * h) as usize),
                pts_us: (i as i64) * 33_333,
                color_info: Default::default(),
            };
            match encoder.encode_frame(&frame).unwrap() {
                EncodedVideoOutput::Sample {
                    bytes, is_keyframe, ..
                } => {
                    if muxer.is_none() {
                        let (sps, pps) = extract_sps_pps(&bytes).unwrap();
                        muxer = Some(
                            Mp4Muxer::new(
                                writer.take().unwrap(),
                                w,
                                h,
                                fps,
                                &sps,
                                &pps,
                                ContainerFormat::Mp4,
                                None,
                                None,
                                VideoTrackCodecOut::H264,
                                frame.color_info.matrix,
                            )
                            .unwrap(),
                        );
                    }
                    muxer
                        .as_mut()
                        .unwrap()
                        .write_sample_at(frame.pts_us as u64, &bytes, is_keyframe)
                        .unwrap();
                }
                EncodedVideoOutput::Skipped => {}
            }
        }
        muxer.as_mut().unwrap().finish().unwrap();
        drop(muxer);
        drop(writer);

        let engine = MediaEngine;
        let out_dir = dir.path().join("proxies");
        let proxy = engine
            .create_proxy(uuid::Uuid::new_v4(), &src_path, &out_dir, None)
            .expect("native proxy generation must not need ffmpeg");

        assert_eq!(proxy.codec, "h264");
        assert_eq!((proxy.width, proxy.height), (64, 64));
        assert!(proxy.path.exists(), "proxy file must exist");
        assert!(
            std::fs::metadata(&proxy.path).unwrap().len() > 0,
            "proxy file must not be empty"
        );
        let info = engine.probe(&proxy.path).unwrap();
        assert!(info.primary_video().is_some());
    }

    #[test]
    fn proxy_rejects_non_video_with_plain_message() {
        let dir = tempfile::tempdir().unwrap();
        let txt = dir.path().join("note.txt");
        std::fs::write(&txt, b"hello").unwrap();
        let engine = MediaEngine;
        let err = engine
            .create_proxy(uuid::Uuid::new_v4(), &txt, dir.path(), None)
            .unwrap_err();
        let msg = err.to_string();
        assert!(
            msg.contains("only video files get proxies") || msg.contains("probe"),
            "unexpected message: {msg}"
        );
    }
}
