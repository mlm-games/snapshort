//! Realtime preview audio: one output stream mixes every audible clip
//! sample-by-sample (via the shared `RealtimeMixer`), and the device's own
//! sample counter is the playback master clock — no second clock to drift
//! against. This mirrors how Concat (and every mature editor) clocks
//! playback: audio hardware position drives the playhead, picture follows.
//!
//! Desktop uses a cpal output stream whose callback pulls mixed windows.
//! Wasm schedules sample-accurate `AudioBufferSourceNode` chunks against
//! `AudioContext.currentTime`, which is the same master-clock contract.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::Arc;

use miniter_audio::mix::{MixConfig, RealtimeMixer};
use miniter_domain::time::Timestamp;
use miniter_domain::Project;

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

#[cfg(target_arch = "wasm32")]
fn js_err(e: &wasm_bindgen::JsValue) -> String {
    e.as_string()
        .unwrap_or_else(|| "javascript error".to_string())
}

#[cfg(not(target_arch = "wasm32"))]
mod desktop {
    use super::*;
    use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
    use cpal::{BufferSize, SampleFormat, StreamConfig};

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

    impl AudioEngine {
        /// Build an engine for `project` on the default output device.
        /// Returns Err when no device/config is available; callers fall
        /// back to wall-clock playback (silent) in that case.
        pub fn new(project: &Project) -> Result<Self, String> {
            Self::new_with_source_map(project, None)
        }

        pub fn new_with_source_map(
            project: &Project,
            source_map: Option<&HashMap<String, Vec<u8>>>,
        ) -> Result<Self, String> {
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

            let mixer = RealtimeMixer::new_with_source_map(
                project,
                MixConfig {
                    sample_rate,
                    channels,
                },
                source_map,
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

        /// Stereo peaks rendered since the last call (resets trackers).
        pub fn peaks(&self) -> (f32, f32) {
            self.shared.mixer.take_peaks()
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
}

#[cfg(not(target_arch = "wasm32"))]
pub use desktop::AudioEngine;

#[cfg(target_arch = "wasm32")]
mod wasm_engine {
    use super::*;
    use std::sync::Mutex;
    use wasm_bindgen::closure::Closure;
    use wasm_bindgen::JsCast;
    use web_sys::{AudioBufferSourceNode, AudioContext};

    const SCHEDULE_AHEAD_SECS: f64 = 0.35;
    const CHUNK_FRAMES: usize = 1024;

    struct Shared {
        ctx: AudioContext,
        mixer: RealtimeMixer,
        rate: u32,
        /// Timeline frame at `anchor_time` (the seek/play anchor).
        anchor_frame: AtomicI64,
        anchor_time: AtomicU64, // f64 bits
        /// Timeline frame of the next unscheduled sample.
        next_frame: AtomicU64,
        /// AudioContext time at which `next_frame` will sound (f64 bits).
        next_time: AtomicU64,
        /// Frame the playhead rests at while paused.
        paused_frame: AtomicI64,
        playing: AtomicBool,
        sources: Mutex<Vec<(f64, AudioBufferSourceNode)>>, // (end time, node)
    }

    pub struct AudioEngine {
        shared: Arc<Shared>,
        // Keep the interval closure alive for the engine's lifetime.
        _scheduler: Closure<dyn FnMut()>,
        interval_id: i32,
    }

    impl Drop for AudioEngine {
        fn drop(&mut self) {
            if let Ok(window) = web_sys::window().ok_or(()) {
                let _ = window.clear_interval_with_handle(self.interval_id);
            }
            self.shared.playing.store(false, Ordering::Relaxed);
            stop_sources(&self.shared);
            let _ = self.shared.ctx.close();
        }
    }

    fn f64_bits(v: f64) -> u64 {
        v.to_bits()
    }

    fn bits_f64(b: u64) -> f64 {
        f64::from_bits(b)
    }

    fn stop_sources(shared: &Shared) {
        if let Ok(mut sources) = shared.sources.lock() {
            for (_, src) in sources.drain(..) {
                let _ = src.stop();
            }
        }
    }

    fn prune_sources(shared: &Shared) {
        let now = shared.ctx.current_time();
        if let Ok(mut sources) = shared.sources.lock() {
            sources.retain(|(end, _)| *end > now);
        }
    }

    fn schedule_ahead(shared: &Arc<Shared>) {
        if !shared.playing.load(Ordering::Relaxed) {
            return;
        }
        prune_sources(shared);
        let now = shared.ctx.current_time();
        let horizon = now + SCHEDULE_AHEAD_SECS;
        loop {
            let mut next_time = bits_f64(shared.next_time.load(Ordering::Relaxed));
            if next_time < now {
                // Stalled (hidden tab, long task): skip the silent gap
                // instead of bursting every missed chunk at once.
                next_time = now + 0.05;
                let anchor = shared.anchor_frame.load(Ordering::Relaxed);
                let anchor_time = bits_f64(shared.anchor_time.load(Ordering::Relaxed));
                let frame_next = anchor
                    + ((next_time - anchor_time) * shared.rate as f64) as i64;
                shared.anchor_frame.store(frame_next, Ordering::Relaxed);
                shared
                    .anchor_time
                    .store(f64_bits(next_time), Ordering::Relaxed);
                shared
                    .next_frame
                    .store(frame_next.max(0) as u64, Ordering::Relaxed);
                shared
                    .next_time
                    .store(f64_bits(next_time), Ordering::Relaxed);
            }
            if next_time >= horizon {
                break;
            }
            let start = shared.next_frame.load(Ordering::Relaxed) as usize;
            let samples = shared.mixer.render_window(start, CHUNK_FRAMES);
            let Ok(buffer) = shared
                .ctx
                .create_buffer(2, CHUNK_FRAMES as u32, shared.rate as f32)
            else {
                break;
            };
            for ch in 0..2usize {
                let channel: Vec<f32> = samples.iter().skip(ch).step_by(2).copied().collect();
                let _ = buffer.copy_to_channel(&channel, ch as i32);
            }
            let Ok(src) = shared.ctx.create_buffer_source() else {
                break;
            };
            src.set_buffer(Some(&buffer));
            let node: &web_sys::AudioNode = src.unchecked_ref();
            if node.connect_with_audio_node(&shared.ctx.destination()).is_err() {
                break;
            }
            if src.start_with_when(next_time).is_err() {
                break;
            }
            if let Ok(mut sources) = shared.sources.lock() {
                sources.push((
                    next_time + CHUNK_FRAMES as f64 / shared.rate as f64,
                    src,
                ));
            }
            shared
                .next_frame
                .fetch_add(CHUNK_FRAMES as u64, Ordering::Relaxed);
            shared.next_time.store(
                f64_bits(next_time + CHUNK_FRAMES as f64 / shared.rate as f64),
                Ordering::Relaxed,
            );
        }
    }

    impl AudioEngine {
        pub fn new(project: &Project) -> Result<Self, String> {
            Self::new_with_source_map(project, None)
        }

        pub fn new_with_source_map(
            project: &Project,
            source_map: Option<&HashMap<String, Vec<u8>>>,
        ) -> Result<Self, String> {
            let ctx = AudioContext::new().map_err(|e| format!("AudioContext: {}", js_err(&e)))?;
            let rate = ctx.sample_rate() as u32;
            let mixer = match RealtimeMixer::new_with_source_map(
                project,
                MixConfig {
                    sample_rate: rate,
                    channels: 2,
                },
                source_map,
            ) {
                Ok(mixer) => mixer,
                Err(e) => {
                    let _ = ctx.close();
                    return Err(format!("realtime mix build: {e}"));
                }
            };

            let shared = Arc::new(Shared {
                ctx,
                mixer,
                rate,
                anchor_frame: AtomicI64::new(0),
                anchor_time: AtomicU64::new(0),
                next_frame: AtomicU64::new(0),
                next_time: AtomicU64::new(0),
                paused_frame: AtomicI64::new(0),
                playing: AtomicBool::new(false),
                sources: Mutex::new(Vec::new()),
            });

            let weak = Arc::downgrade(&shared);
            let closure = Closure::wrap(Box::new(move || {
                if let Some(shared) = weak.upgrade() {
                    schedule_ahead(&shared);
                }
            }) as Box<dyn FnMut()>);
            let window =
                web_sys::window().ok_or_else(|| "no window".to_string())?;
            let interval_id = window
                .set_interval_with_callback_and_timeout_and_arguments_0(
                    closure.as_ref().unchecked_ref(),
                    100,
                )
                .map_err(|e| format!("set_interval: {}", js_err(&e)))?;

            Ok(Self {
                shared,
                _scheduler: closure,
                interval_id,
            })
        }

        fn position_frame(&self) -> i64 {
            if self.shared.playing.load(Ordering::Relaxed) {
                let anchor = self.shared.anchor_frame.load(Ordering::Relaxed);
                let anchor_time = bits_f64(self.shared.anchor_time.load(Ordering::Relaxed));
                let elapsed = (self.shared.ctx.current_time() - anchor_time).max(0.0);
                anchor + (elapsed * self.shared.rate as f64) as i64
            } else {
                self.shared.paused_frame.load(Ordering::Relaxed)
            }
        }

        pub fn position(&self) -> Timestamp {
            Timestamp::from_micros(frames_to_micros(
                self.position_frame(),
                self.shared.rate,
            ))
        }

        /// Stereo peaks rendered since the last call (resets trackers).
        pub fn peaks(&self) -> (f32, f32) {
            self.shared.mixer.take_peaks()
        }

        pub fn seek(&self, timestamp: Timestamp) {
            let frame = micros_to_frames(timestamp.0, self.shared.rate);
            stop_sources(&self.shared);
            self.shared.anchor_frame.store(frame, Ordering::Relaxed);
            self.shared.paused_frame.store(frame, Ordering::Relaxed);
            let now = self.shared.ctx.current_time();
            self.shared
                .anchor_time
                .store(f64_bits(now + 0.05), Ordering::Relaxed);
            self.shared.next_frame.store(frame.max(0) as u64, Ordering::Relaxed);
            self.shared
                .next_time
                .store(f64_bits(now + 0.05), Ordering::Relaxed);
            if self.shared.playing.load(Ordering::Relaxed) {
                schedule_ahead(&self.shared);
            }
        }

        pub fn play(&self) {
            let _ = self.shared.ctx.resume();
            if self.shared.playing.load(Ordering::Relaxed) {
                return;
            }
            let frame = self.shared.paused_frame.load(Ordering::Relaxed);
            let now = self.shared.ctx.current_time();
            self.shared.anchor_frame.store(frame, Ordering::Relaxed);
            self.shared
                .anchor_time
                .store(f64_bits(now + 0.05), Ordering::Relaxed);
            self.shared.next_frame.store(frame.max(0) as u64, Ordering::Relaxed);
            self.shared
                .next_time
                .store(f64_bits(now + 0.05), Ordering::Relaxed);
            self.shared.playing.store(true, Ordering::Relaxed);
            schedule_ahead(&self.shared);
        }

        pub fn pause(&self) {
            let frame = self.position_frame();
            self.shared.paused_frame.store(frame, Ordering::Relaxed);
            self.shared.playing.store(false, Ordering::Relaxed);
            stop_sources(&self.shared);
        }

        pub fn stop(&self) {
            self.pause();
            self.shared.paused_frame.store(0, Ordering::Relaxed);
            self.shared.anchor_frame.store(0, Ordering::Relaxed);
            self.shared.next_frame.store(0, Ordering::Relaxed);
        }
    }
}

#[cfg(target_arch = "wasm32")]
pub use wasm_engine::AudioEngine;
