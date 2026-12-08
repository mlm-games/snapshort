//! Realtime preview audio: one output stream mixes every audible clip
//! sample-by-sample (via the shared `RealtimeMixer`), and the device's own
//! sample counter is the playback master clock — no second clock to drift
//! against. This mirrors how Concat (and every mature editor) clocks
//! playback: audio hardware position drives the playhead, picture follows.

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::Arc;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{BufferSize, SampleFormat, StreamConfig};
use miniter_audio::mix::{MixConfig, RealtimeMixer};
use miniter_domain::time::Timestamp;
use miniter_domain::Project;

struct Shared {
    mixer: RealtimeMixer,
    /// Timeline frame the next pulled sample belongs to (seek anchor).
    anchor_frame: AtomicI64,
    /// Device frames consumed since the anchor was set.
    consumed: AtomicU64,
    playing: AtomicBool,
}

pub struct AudioEngine {
    stream: Option<cpal::Stream>,
    shared: Arc<Shared>,
    sample_rate: u32,
}

fn micros_to_frames(micros: i64, sample_rate: u32) -> i64 {
    if sample_rate == 0 || micros <= 0 {
        return 0;
    }
    ((micros as i128 * sample_rate as i128 + 500_000) / 1_000_000) as i64
}

fn frames_to_micros(frames: i64, sample_rate: u32) -> i64 {
    if sample_rate == 0 || frames <= 0 {
        return 0;
    }
    ((frames as i128 * 1_000_000 + (sample_rate as i128) / 2) / sample_rate as i128) as i64
}

impl AudioEngine {
    /// Build an engine for `project` on the default output device.
    /// Returns Err when no device/config is available; callers fall back
    /// to wall-clock playback (silent) in that case.
    pub fn new(project: &Project) -> Result<Self, String> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or_else(|| "no default output device".to_string())?;
        let supported = device
            .default_output_config()
            .map_err(|e| format!("output config: {e}"))?;
        let mut config: StreamConfig = supported.config();
        config.buffer_size = BufferSize::Default;
        let sample_rate = config.sample_rate;
        let channels = config.channels.max(1);

        let mixer = RealtimeMixer::new(
            project,
            MixConfig {
                sample_rate,
                channels,
            },
        )
        .map_err(|e| format!("realtime mix build: {e}"))?;

        let shared = Arc::new(Shared {
            mixer,
            anchor_frame: AtomicI64::new(0),
            consumed: AtomicU64::new(0),
            playing: AtomicBool::new(false),
        });

        let shared_cb = shared.clone();
        let err_fn = |e| eprintln!("audio output stream error: {e}");
        let stream = match supported.sample_format() {
            SampleFormat::F32 => device
                .build_output_stream(
                    &config,
                    move |data: &mut [f32], _| fill(&shared_cb, data, channels as usize),
                    err_fn,
                    None,
                )
                .map_err(|e| format!("build output stream: {e}"))?,
            SampleFormat::I16 => {
                let shared_cb = shared.clone();
                device
                    .build_output_stream(
                        &config,
                        move |data: &mut [i16], _| {
                            let mut scratch = vec![0.0f32; data.len()];
                            fill(&shared_cb, &mut scratch, channels as usize);
                            for (dst, src) in data.iter_mut().zip(scratch.iter()) {
                                *dst = (src.clamp(-1.0, 1.0) * i16::MAX as f32) as i16;
                            }
                        },
                        err_fn,
                        None,
                    )
                    .map_err(|e| format!("build output stream: {e}"))?
            }
            other => return Err(format!("unsupported output sample format {other:?}")),
        };

        Ok(Self {
            stream: Some(stream),
            shared,
            sample_rate,
        })
    }

    /// Timeline position at the next sample the device will play.
    pub fn position(&self) -> Timestamp {
        let frame = self
            .shared
            .anchor_frame
            .load(Ordering::Relaxed)
            .saturating_add(self.shared.consumed.load(Ordering::Relaxed) as i64);
        Timestamp::from_micros(frames_to_micros(frame, self.sample_rate))
    }

    pub fn seek(&self, timestamp: Timestamp) {
        self.shared.anchor_frame.store(
            micros_to_frames(timestamp.0, self.sample_rate),
            Ordering::Relaxed,
        );
        self.shared.consumed.store(0, Ordering::Relaxed);
    }

    pub fn play(&self) {
        self.shared.playing.store(true, Ordering::Relaxed);
        if let Some(stream) = &self.stream {
            let _ = stream.play();
        }
    }

    pub fn pause(&self) {
        self.shared.playing.store(false, Ordering::Relaxed);
        if let Some(stream) = &self.stream {
            let _ = stream.pause();
        }
    }

    pub fn stop(&self) {
        self.pause();
        self.seek(Timestamp::ZERO);
    }
}

fn fill(shared: &Shared, data: &mut [f32], channels: usize) {
    if !shared.playing.load(Ordering::Relaxed) {
        data.fill(0.0);
        return;
    }
    let frames = data.len() / channels.max(1);
    if frames == 0 {
        return;
    }
    let anchor = shared.anchor_frame.load(Ordering::Relaxed).max(0) as usize;
    let consumed = shared.consumed.load(Ordering::Relaxed) as usize;
    let window = shared.mixer.render_window(anchor + consumed, frames);
    let n = window.len().min(data.len());
    data[..n].copy_from_slice(&window[..n]);
    if n < data.len() {
        data[n..].fill(0.0);
    }
    shared
        .consumed
        .fetch_add(frames as u64, Ordering::Relaxed);
}
