#![cfg(target_arch = "wasm32")]
//! Web backend: real in-memory editing without native services.
//!
//! Stable wasm has no threads and no media decoders, but everything
//! else is pure Rust: timeline edits apply the miniter reducer directly,
//! projects persist as JSON snapshots in OPFS (`wasm_persist`, yadaw model)
//! — the same snapshot schema the native backend writes as `.snap` files —
//! download/upload for file interchange, and playback is clocked by the
//! WebAudio output engine (the shared realtime mixer over uploaded bytes)
//! when one can be built, falling back to a wall-clock stepper otherwise. Semantics mirror `project_service`, reusing the same
//! `AppEvent`s so the UI layer can't tell the difference.
//!
//! All spawned work communicates back over flume channels (Send-safe on every
//! platform); nothing here touches `Rc<Store>` off the UI thread.

use crate::state::{BackendCommand, Store};
use miniter_domain::{
    AudioClip, AudioFilter, BlendMode, Clip, ClipKind, MediaDuration, Project, TextOverlay,
    TextStyle, Timestamp, TrackId, TrackKind, VideoFilter,
};
use miniter_usecases::reducer::{EditorState, dispatch_labeled, redo, undo};
use snapshort_usecases::{
    AppEvent, Asset, AssetId, AssetType, PreviewCommand, ProjectSnapshot, SequenceStore,
    TimelineMarkerData,
};
use std::collections::HashMap;

const PLAYBACK_FPS: f64 = 24.0;
const STEP_US: i64 = (1_000_000.0 / PLAYBACK_FPS) as i64;
const AUTOSAVE_INTERVAL_MS: u128 = 30_000;
const SUBJECT_MODEL_ID: &str = "u2netp";
const SUBJECT_MODEL_FILE: &str = "u2netp.onnx";
const SUBJECT_MODEL_URL: &str =
    "https://huggingface.co/nfa04/u2netp-onnx/resolve/main/u2netp.onnx";
const SUBJECT_MODEL_SHA256: &str =
    "309c8469258dda742793dce0ebea8e6dd393174f89934733ecc8b14c76f4ddd8";
const SUBJECT_MODEL_SIZE: u64 = 4_574_861;
const VOICE_MODEL_ID: &str = "htdemucs";
const VOICE_MODEL_FILE: &str = "htdemucs.onnx";
const VOICE_MODEL_URL: &str =
    "https://huggingface.co/StemSplitio/htdemucs-onnx/resolve/main/htdemucs.onnx";
const VOICE_MODEL_SHA256: &str =
    "68d0bf16428ef66e692cdff8a9ccf28f1ef3f69440d57e58605a4cc55fcc5e74";
const VOICE_MODEL_SIZE: u64 = 316_446_953;

fn video_ext(name: &str) -> bool {
    ["mp4", "mkv", "webm", "mov", "avi"]
        .iter()
        .any(|e| name.ends_with(e))
}

fn audio_ext(name: &str) -> bool {
    ["mp3", "flac", "wav", "ogg", "m4a", "aac"]
        .iter()
        .any(|e| name.ends_with(e))
}

fn image_ext(name: &str) -> bool {
    ["png", "jpg", "jpeg", "webp", "bmp"]
        .iter()
        .any(|e| name.ends_with(e))
}

enum TtsMsg {
    Done {
        file: String,
        bytes: Vec<u8>,
        start_us: i64,
    },
    PreviewDone(f64),
    Failed(String),
}

enum SoundsMsg {
    Listed(Vec<String>),
    Downloaded {
        id: String,
        file: String,
        bytes: Vec<u8>,
        start_us: i64,
    },
    Failed(String),
}

enum AsrMsg {
    Done(Vec<snapshort_speech::Word>),
    Failed(String),
}

enum SubjectMsg {
    Ready,
    Failed(String),
}

enum VoiceMsg {
    Ready,
    Failed(String),
}

enum TemplateMsg {
    Listed(Vec<String>),
    Saved(String),
    Deleted(String),
    Loaded(String, Option<Vec<u8>>),
    Failed(String),
}

pub struct WasmBackend {
    editor: Option<EditorState>,
    assets: HashMap<AssetId, Asset>,
    /// Uploaded media bytes keyed by registered file name — the mixer
    /// source map (clip paths on web are these names, not disk paths).
    media_bytes: HashMap<String, Vec<u8>>,
    audio: Option<snapshort_infra_audio::AudioEngine>,
    audio_dirty: bool,
    playing: bool,
    last_tick: Option<web_time::Instant>,
    tick_acc_us: i64,
    restore_rx: flume::Receiver<Vec<u8>>,
    template_tx: flume::Sender<TemplateMsg>,
    template_rx: flume::Receiver<TemplateMsg>,
    asr_tx: flume::Sender<AsrMsg>,
    asr_rx: flume::Receiver<AsrMsg>,
    transcript_words: Vec<snapshort_speech::Word>,
    narration_seq: u64,
    subject_model: u8,
    subject_tx: flume::Sender<SubjectMsg>,
    subject_rx: flume::Receiver<SubjectMsg>,
    voice_model: u8,
    voice_tx: flume::Sender<VoiceMsg>,
    voice_rx: flume::Receiver<VoiceMsg>,
    sounds_tx: flume::Sender<SoundsMsg>,
    sounds_rx: flume::Receiver<SoundsMsg>,
    tts_tx: flume::Sender<TtsMsg>,
    tts_rx: flume::Receiver<TtsMsg>,
    sequences: SequenceStore,
    status_tx: flume::Sender<String>,
    status_rx: flume::Receiver<String>,
    last_autosave: Option<web_time::Instant>,
}

impl WasmBackend {
    pub fn new(restore_rx: flume::Receiver<Vec<u8>>) -> Self {
        let (status_tx, status_rx) = flume::unbounded();
        let (template_tx, template_rx) = flume::unbounded();
        let (asr_tx, asr_rx) = flume::unbounded();
        let (sounds_tx, sounds_rx) = flume::unbounded();
        let (tts_tx, tts_rx) = flume::unbounded();
        let (subject_tx, subject_rx) = flume::unbounded();
        let (voice_tx, voice_rx) = flume::unbounded();
        Self {
            editor: None,
            assets: HashMap::new(),
            media_bytes: HashMap::new(),
            audio: None,
            audio_dirty: true,
            playing: false,
            last_tick: None,
            tick_acc_us: 0,
            restore_rx,
            template_tx,
            template_rx,
            asr_tx,
            asr_rx,
            transcript_words: Vec::new(),
            narration_seq: 0,
            subject_model: 0,
            subject_tx,
            subject_rx,
            voice_model: 0,
            voice_tx,
            voice_rx,
            sounds_tx,
            sounds_rx,
            tts_tx,
            tts_rx,
            sequences: SequenceStore::new(),
            status_tx,
            status_rx,
            last_autosave: None,
        }
    }

    /// Apply queued work: status notes, boot restore, commands, playback,
    /// autosave. Runs on the UI thread from the pump.
    pub fn drain(&mut self, store: &Store, cmd_rx: &flume::Receiver<BackendCommand>) {
        while let Ok(msg) = self.status_rx.try_recv() {
            store.state.status_msg.set(msg);
        }
        // Commands first: the boot `Create` lands before an autosave restore,
        // so the recovered project replaces it. The reverse order applied the
        // queued `Create` on top of the restore and threw the work away.
        while let Ok(cmd) = cmd_rx.try_recv() {
            self.apply(store, cmd);
        }
        while let Ok(msg) = self.subject_rx.try_recv() {
            match msg {
                SubjectMsg::Ready => {
                    self.subject_model = 2;
                    store
                        .state
                        .status_msg
                        .set("Subject segmentation ready".to_string());
                }
                SubjectMsg::Failed(message) => {
                    self.subject_model = 3;
                    store.state.status_msg.set(message);
                }
            }
        }
        self.ensure_subject_model();
        while let Ok(msg) = self.voice_rx.try_recv() {
            match msg {
                VoiceMsg::Ready => {
                    self.voice_model = 2;
                    store
                        .state
                        .status_msg
                        .set("Voice isolation ready".to_string());
                }
                VoiceMsg::Failed(message) => {
                    self.voice_model = 3;
                    store.state.status_msg.set(message);
                }
            }
        }
        self.ensure_voice_model();
        if let Ok(data) = self.restore_rx.try_recv() {
            self.open_json(store, "autosave".to_string(), &data);
        }
        while let Ok(msg) = self.template_rx.try_recv() {
            match msg {
                TemplateMsg::Listed(names) => {
                    store.handle_event(AppEvent::TemplatesChanged {
                        names,
                        message: String::new(),
                    });
                }
                TemplateMsg::Saved(name) => {
                    store.state.status_msg.set(format!("Template saved: {name}"));
                    self.spawn_template_list();
                }
                TemplateMsg::Deleted(name) => {
                    store.state.status_msg.set(format!("Template deleted: {name}"));
                    self.spawn_template_list();
                }
                TemplateMsg::Loaded(name, Some(bytes)) => {
                    self.open_json(store, name.clone(), &bytes);
                    store.state.status_msg.set(format!("Template loaded: {name}"));
                }
                TemplateMsg::Loaded(name, None) => {
                    store
                        .state
                        .status_msg
                        .set(format!("Template not found: {name}"));
                }
                TemplateMsg::Failed(message) => {
                    store.state.status_msg.set(message);
                }
            }
        }
        while let Ok(msg) = self.asr_rx.try_recv() {
            match msg {
                AsrMsg::Done(words) => {
                    let count = words.len();
                    self.transcript_words = words;
                    store.handle_event(AppEvent::TranscriptChanged { count });
                    store.state.status_msg.set(format!(
                        "Transcribed {count} words - Make captions to add them"
                    ));
                }
                AsrMsg::Failed(message) => {
                    store.state.status_msg.set(message);
                }
            }
        }
        while let Ok(msg) = self.sounds_rx.try_recv() {
            match msg {
                SoundsMsg::Listed(downloaded) => {
                    store.handle_event(AppEvent::SoundsChanged { downloaded });
                }
                SoundsMsg::Downloaded {
                    id,
                    file,
                    bytes,
                    start_us,
                } => {
                    let ext = file.rsplit('.').next().unwrap_or("ogg").to_string();
                    let meta = miniter_audio::probe::probe_audio_bytes(&bytes, Some(&ext)).ok();
                    let duration_us = meta
                        .as_ref()
                        .and_then(|m| m.duration_us)
                        .filter(|d| *d > 0)
                        .unwrap_or(2_000_000);
                    let (rate, channels) = meta
                        .as_ref()
                        .map(|m| (m.sample_rate, m.channels))
                        .unwrap_or((44_100, 1));
                    self.ingest_media_bytes(store, file.clone(), bytes);
                    let entry_name = snapshort_usecases::find_sound(&id)
                        .map(|e| e.name)
                        .unwrap_or("sound");
                    let label = format!("Add sound {entry_name}");
                    match self.add_audio_clip(
                        store,
                        &file,
                        start_us,
                        duration_us,
                        rate,
                        channels,
                        "Sounds",
                        &label,
                    ) {
                        Ok(()) => store
                            .state
                            .status_msg
                            .set(format!("Added {entry_name} at the playhead")),
                        Err(e) => store
                            .state
                            .status_msg
                            .set(format!("Sound add failed: {e}")),
                    }
                    self.spawn_sounds_list();
                }
                SoundsMsg::Failed(message) => {
                    store.state.status_msg.set(message);
                }
            }
        }
        while let Ok(msg) = self.tts_rx.try_recv() {
            match msg {
                TtsMsg::PreviewDone(seconds) => {
                    store.state.status_msg.set(format!(
                        "Voice preview: {seconds:.1}s ready - Add voiceover to place it"
                    ));
                }
                TtsMsg::Done {
                    file,
                    bytes,
                    start_us,
                } => {
                    let ext = file.rsplit('.').next().unwrap_or("wav").to_string();
                    let meta =
                        miniter_audio::probe::probe_audio_bytes(&bytes, Some(&ext)).ok();
                    let duration_us = meta
                        .as_ref()
                        .and_then(|m| m.duration_us)
                        .filter(|d| *d > 0)
                        .unwrap_or(2_000_000);
                    let (rate, channels) = meta
                        .as_ref()
                        .map(|m| (m.sample_rate, m.channels))
                        .unwrap_or((24_000, 1));
                    self.ingest_media_bytes(store, file.clone(), bytes);
                    match self.add_audio_clip(
                        store,
                        &file,
                        start_us,
                        duration_us,
                        rate,
                        channels,
                        "Narration",
                        "Add voiceover",
                    ) {
                        Ok(()) => {
                            let at = start_us.max(0);
                            store.state.status_msg.set(format!(
                                "Added {:.1}s voiceover at {}.{}s",
                                duration_us as f64 / 1e6,
                                at / 1_000_000,
                                (at % 1_000_000) / 100_000
                            ));
                        }
                        Err(e) => store
                            .state
                            .status_msg
                            .set(format!("Voiceover failed: {e}")),
                    }
                }
                TtsMsg::Failed(message) => {
                    store.state.status_msg.set(message);
                }
            }
        }
        self.advance_playback(store);
        self.maybe_autosave(store);
    }

    fn ensure_audio(&mut self, store: &Store) {
        if !self.audio_dirty && self.audio.is_some() {
            return;
        }
        let Some(editor) = self.editor.as_ref() else {
            self.audio = None;
            self.audio_dirty = false;
            return;
        };
        let project = editor.project.clone();
        match snapshort_infra_audio::AudioEngine::new_with_source_map(
            &project,
            Some(&self.media_bytes),
        ) {
            Ok(engine) => {
                self.audio = Some(engine);
                self.audio_dirty = false;
            }
            Err(e) => {
                self.audio = None;
                store
                    .state
                    .status_msg
                    .set(format!("Audio preview unavailable: {e}"));
            }
        }
    }

    /// Timeline changed under the engine. Only marks the mix stale;
    /// the rebuild runs once per pump in `advance_playback` (or at the
    /// next Play), never synchronously inside an edit.
    fn invalidate_audio(&mut self) {
        self.audio_dirty = true;
    }

    fn emit_timeline(&mut self, store: &Store) {
        if let Some(editor) = self.editor.as_ref() {
            store.handle_event(AppEvent::TimelineUpdated {
                timeline: editor.project.timeline.clone(),
            });
            store.handle_event(AppEvent::UndoStackChanged {
                can_undo: editor.history.can_undo(),
                can_redo: editor.history.can_redo(),
                undo_label: editor
                    .history
                    .undo_label()
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
                redo_label: editor
                    .history
                    .redo_label()
                    .filter(|s| !s.is_empty())
                    .map(str::to_string),
            });
            store.state.project_dirty.set(true);
        }
        self.invalidate_audio();
    }

    fn apply(&mut self, store: &Store, cmd: BackendCommand) {
        match cmd {
            BackendCommand::Project(c) => self.apply_project(store, c),
            BackendCommand::Edit { cmd, label } => {
                if let Some(editor) = self.editor.as_mut() {
                    match dispatch_labeled(editor, label, *cmd) {
                        Ok(()) => self.emit_timeline(store),
                        Err(e) => store.state.status_msg.set(format!("Edit failed: {e}")),
                    }
                } else {
                    store.state.status_msg.set("No project open".into());
                }
            }
            BackendCommand::Undo => {
                if let Some(editor) = self.editor.as_mut() {
                    match undo(editor) {
                        Ok(_) => self.emit_timeline(store),
                        Err(e) => store.state.status_msg.set(format!("Undo failed: {e}")),
                    }
                }
            }
            BackendCommand::Redo => {
                if let Some(editor) = self.editor.as_mut() {
                    match redo(editor) {
                        Ok(_) => self.emit_timeline(store),
                        Err(e) => store.state.status_msg.set(format!("Redo failed: {e}")),
                    }
                }
            }
            BackendCommand::Select { .. } => {
                // The web shell has no agent driving a selection.
            }
            BackendCommand::RunJson { id, .. } if id == "clip.stabilize" => {
                store.state.status_msg.set(
                    "Stabilization analysis needs the desktop app (no video decoder on web)"
                        .into(),
                );
            }
            BackendCommand::RunJson { id, params } if id.starts_with("sounds.") => {
                self.handle_sounds_command(store, &id, &params);
            }
            BackendCommand::RunJson { id, params } if id.starts_with("sequence.") => {
                self.handle_sequence_command(store, &id, &params);
            }
            BackendCommand::RunJson { id, params }
                if id == "tts.preview" || id == "tts.addToTimeline" =>
            {
                self.handle_tts_command(store, &id, &params);
            }
            BackendCommand::RunJson { id, params }
                if id == "transcript.asr" || id == "transcript.captions" =>
            {
                self.handle_asr_command(store, &id, &params);
            }
            BackendCommand::RunJson { id, params } if id.starts_with("template.") => {
                self.handle_template_command(store, &id, &params);
            }
            BackendCommand::RunJson { .. } => {
                // JSON commands run on the native session.
            }
            BackendCommand::Asset(c) => self.apply_asset(store, c),
            BackendCommand::Playback(c) => self.apply_playback(store, c),
            BackendCommand::Preview(cmd) => match cmd {
                PreviewCommand::RequestFrame { timestamp } => {
                    let Some(editor) = self.editor.as_ref() else {
                        return;
                    };
                    let _ = editor;
                    match self.render_preview_png(timestamp.0, 854, 480) {
                        Ok(png_bytes) => {
                            store.handle_event(AppEvent::PreviewFrameReady {
                                timestamp,
                                png_bytes,
                            });
                        }
                        Err(error) => {
                            store.handle_event(AppEvent::PreviewFrameFailed {
                                timestamp,
                                error,
                            });
                        }
                    }
                }
                PreviewCommand::RequestTimelineThumbnail {
                    asset_id,
                    source_time,
                } => {
                    let path = self
                        .assets
                        .get(&asset_id)
                        .map(|asset| asset.path.to_string_lossy().into_owned());
                    let timestamp = path.as_ref().and_then(|path| {
                        self.editor.as_ref().and_then(|editor| {
                            editor
                                .project
                                .timeline
                                .tracks
                                .iter()
                                .flat_map(|track| track.clips.iter())
                                .find_map(|clip| match &clip.kind {
                                    ClipKind::Video(video) if &video.source_path == path => {
                                        Some(clip.timeline_start.0 + source_time)
                                    }
                                    _ => None,
                                })
                        })
                    });
                    match timestamp {
                        Some(ts) => match self.render_preview_png(ts, 160, 90) {
                            Ok(png_bytes) => {
                                store.handle_event(AppEvent::TimelineThumbnailReady {
                                    asset_id,
                                    source_time,
                                    png_bytes,
                                });
                            }
                            Err(error) => {
                                store.handle_event(AppEvent::TimelineThumbnailFailed {
                                    asset_id,
                                    source_time,
                                    error,
                                });
                            }
                        },
                        None => {
                            store.handle_event(AppEvent::TimelineThumbnailFailed {
                                asset_id,
                                source_time,
                                error: "asset is not on the timeline".to_string(),
                            });
                        }
                    }
                }
                PreviewCommand::SetPreferProxy { .. } => {}
            },
            BackendCommand::Render(c) => {
                use snapshort_usecases::RenderCommand;
                match c {
                    RenderCommand::PreparePlan => store
                        .state
                        .status_msg
                        .set("Render plan needs the desktop backend.".into()),
                    RenderCommand::Export { .. } => store
                        .state
                        .status_msg
                        .set("Video export is not available on web yet.".into()),
                    // TODO: No export runs on web, so there is never anything to stop.  ( meed to look at miniter's web export logic in kotlin)
                    RenderCommand::CancelExport => {}
                }
            }
        }
    }

    fn render_preview_png(&self, timestamp_us: i64, width: u32, height: u32) -> Result<Vec<u8>, String> {
        use image::ImageEncoder as _;
        let editor = self.editor.as_ref().ok_or("no project open")?;
        let media = &self.media_bytes;
        let mut load_source = |path: &str| media.get(path).cloned();
        let rgba = miniter_media_native::wasm_export::render_preview_frame(
            &editor.project,
            timestamp_us,
            width,
            height,
            false,
            None,
            &mut load_source,
        )?;
        let mut png = Vec::new();
        image::codecs::png::PngEncoder::new(std::io::Cursor::new(&mut png))
            .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
            .map_err(|e| e.to_string())?;
        Ok(png)
    }

    fn apply_project(&mut self, store: &Store, cmd: snapshort_usecases::ProjectCommand) {
        use snapshort_usecases::ProjectCommand;
        match cmd {
            ProjectCommand::Create { name } => {
                let project = Project::new(&name);
                let timeline = project.timeline.clone();
                self.editor = Some(EditorState::new(project.clone()));
                self.sequences = SequenceStore::new();
                self.assets.clear();
                self.media_bytes.clear();
                self.audio = None;
                self.audio_dirty = true;
                self.stop_playback(store);
                store.handle_event(AppEvent::ProjectCreated { project });
                store.handle_event(AppEvent::TimelineUpdated { timeline });
                store.handle_event(AppEvent::AssetsLoaded { assets: vec![] });
            }
            ProjectCommand::Open { .. } => {
                // Web has no filesystem paths; opens arrive as JSON uploads.
                store
                    .state
                    .status_msg
                    .set("Use Open to pick a .snap file — direct paths don't exist on web.".into());
            }
            ProjectCommand::Save { markers } => {
                let name = Self::download_name(store);
                self.save_to_opfs(store, name, markers, false);
            }
            ProjectCommand::SaveAs { .. } => {
                // Save destinations resolve through the saver picker first.
                store
                    .state
                    .status_msg
                    .set("Use Save As to pick a file name, then download.".into());
            }
            ProjectCommand::Close => {
                self.editor = None;
                self.assets.clear();
                self.media_bytes.clear();
                self.audio = None;
                self.audio_dirty = true;
                self.stop_playback(store);
                store.handle_event(AppEvent::ProjectClosed);
            }
            ProjectCommand::RestoreAutosave | ProjectCommand::DiscardAutosave => {
                store
                    .state
                    .status_msg
                    .set("Crash recovery is automatic on web... nothing to resolve.".into());
            }
        }
    }

    fn apply_asset(&mut self, store: &Store, cmd: snapshort_usecases::AssetCommand) {
        use snapshort_usecases::AssetCommand;
        match cmd {
            AssetCommand::Import { .. } => {
                store.state.status_msg.set(
                    "Media decoding needs the desktop backend — register files as pending instead."
                        .into(),
                );
            }
            AssetCommand::Delete { asset_id } => {
                if let Some(asset) = self.assets.remove(&asset_id) {
                    self.media_bytes.remove(&asset.name);
                    if let Some(file_name) = asset.path.file_name().and_then(|n| n.to_str()) {
                        self.media_bytes.remove(file_name);
                    }
                    self.invalidate_audio();
                }
                store.handle_event(AppEvent::AssetDeleted { asset_id });
            }
            AssetCommand::GenerateProxy { .. } | AssetCommand::Analyze { .. } => {
                store.state.status_msg.set(
                    "Media analysis needs the desktop backend — register files as pending instead."
                        .into(),
                );
            }
            AssetCommand::UpdateMetadata { .. } => {
                store
                    .state
                    .status_msg
                    .set("Metadata editing needs the desktop backend.".into());
            }
            // No proxy engine on web; the policy only matters natively.
            AssetCommand::SetProxyPolicy { .. } => {}
            // No filesystem on web: relink is a native-only flow and its
            // buttons are hidden there; ignore if one ever arrives.
            AssetCommand::Relink { .. } | AssetCommand::RelinkInFolder { .. } => {}
        }
    }

    fn apply_playback(&mut self, store: &Store, cmd: snapshort_usecases::PlaybackCommand) {
        use snapshort_usecases::PlaybackCommand;
        match cmd {
            PlaybackCommand::Play => {
                if self.editor.is_none() {
                    store.state.status_msg.set("No project open".into());
                    return;
                }
                if let Some(editor) = self.editor.as_mut() {
                    let end_us = editor.project.timeline.duration_end().as_micros();
                    if end_us > 0 && editor.playhead.0 >= end_us {
                        editor.playhead = Timestamp::ZERO;
                    }
                }
                self.ensure_audio(store);
                if let Some(engine) = &self.audio {
                    if let Some(editor) = self.editor.as_ref() {
                        engine.seek(editor.playhead);
                    }
                    engine.play();
                }
                self.playing = true;
                self.last_tick = Some(web_time::Instant::now());
                store.handle_event(AppEvent::PlaybackStarted);
            }
            PlaybackCommand::Pause => {
                if let Some(engine) = &self.audio {
                    engine.pause();
                }
                self.playing = false;
                store.handle_event(AppEvent::PlaybackPaused);
            }
            PlaybackCommand::Stop => {
                self.stop_playback(store);
                if let Some(editor) = self.editor.as_mut() {
                    editor.playhead = Timestamp::ZERO;
                }
                store.handle_event(AppEvent::PlayheadMoved {
                    timestamp: Timestamp::ZERO,
                    dropped_total: 0,
                });
            }
            PlaybackCommand::Seek { timestamp } => {
                let clamped = timestamp.clamp_non_negative();
                if let Some(editor) = self.editor.as_mut() {
                    editor.playhead = clamped;
                }
                if let Some(engine) = &self.audio {
                    engine.seek(clamped);
                }
                store.handle_event(AppEvent::PlayheadMoved {
                    timestamp: clamped,
                    dropped_total: 0,
                });
            }
            PlaybackCommand::SetFps { .. } => {
                // Fixed 24 fps clock on web.
            }
        }
    }

    fn stop_playback(&mut self, store: &Store) {
        if let Some(engine) = &self.audio {
            engine.stop();
        }
        self.playing = false;
        self.last_tick = None;
        self.tick_acc_us = 0;
        store.handle_event(AppEvent::PlaybackStopped);
    }

    fn advance_playback(&mut self, store: &Store) {
        if !self.playing {
            return;
        }
        if self.audio_dirty {
            let playhead = self.editor.as_ref().map(|e| e.playhead);
            self.ensure_audio(store);
            if let (Some(engine), Some(playhead)) = (&self.audio, playhead) {
                engine.seek(playhead);
                engine.play();
            }
        }
        // Audio-master clock: the output device position is the playhead.
        if let Some(engine) = &self.audio {
            let pos = engine.position();
            self.last_tick = Some(web_time::Instant::now());
            let mut changed = false;
            let mut ended = false;
            if let Some(editor) = self.editor.as_mut() {
                let end_us = editor.project.timeline.duration_end().as_micros();
                let clamped = pos.0.min(end_us.max(0));
                if clamped != editor.playhead.0 {
                    editor.playhead = Timestamp(clamped);
                    changed = true;
                }
                ended = end_us <= 0 || clamped >= end_us;
            }
            if ended {
                self.stop_playback(store);
                if let Some(editor) = self.editor.as_ref() {
                    store.handle_event(AppEvent::PlayheadMoved {
                        timestamp: editor.playhead,
                        dropped_total: 0,
                    });
                }
                return;
            }
            if changed {
                if let Some(editor) = self.editor.as_ref() {
                    store.handle_event(AppEvent::PlayheadMoved {
                        timestamp: editor.playhead,
                        dropped_total: 0,
                    });
                }
            }
            if let Some(engine) = &self.audio {
                let (left, right) = engine.peaks();
                store.handle_event(AppEvent::Meters { left, right });
            }
            repose_core::request_frame();
            return;
        }
        let now = web_time::Instant::now();
        let dt_us = self
            .last_tick
            .map(|t| now.duration_since(t).as_micros() as i64)
            .unwrap_or(0)
            .max(0);
        self.last_tick = Some(now);
        self.tick_acc_us += dt_us.min(100_000);

        let mut advanced = false;
        if let Some(editor) = self.editor.as_mut() {
            while self.tick_acc_us >= STEP_US {
                self.tick_acc_us -= STEP_US;
                editor.playhead = Timestamp(editor.playhead.0 + STEP_US);
                advanced = true;
            }
            let end_us = editor.project.timeline.duration_end().as_micros();
            if end_us > 0 && editor.playhead.0 >= end_us {
                editor.playhead = Timestamp(end_us);
                self.playing = false;
                self.tick_acc_us = 0;
                store.handle_event(AppEvent::PlaybackStopped);
            }
        }
        if advanced {
            if let Some(editor) = self.editor.as_ref() {
                store.handle_event(AppEvent::PlayheadMoved {
                    timestamp: editor.playhead,
                    dropped_total: 0,
                });
            }
        }
        // Keep the frame loop alive while playing (renamite wake pattern).
        repose_core::request_frame();
    }

    fn maybe_autosave(&mut self, store: &Store) {
        if !store.state.project_dirty.get() || self.editor.is_none() {
            return;
        }
        let now = web_time::Instant::now();
        let due = self
            .last_autosave
            .map(|t| now.duration_since(t).as_millis() >= AUTOSAVE_INTERVAL_MS)
            .unwrap_or(true);
        if !due {
            return;
        }
        self.last_autosave = Some(now);
        let Some(bytes) = self.serialize_snapshot(Vec::new()) else {
            return;
        };
        // Crash-recovery copy only; explicit Save clears the dirty flag.
        web_workers::spawn_async_unified(move || async move {
            let _ = crate::wasm_persist::save_autosave(&bytes).await;
        });
    }

    /// Load a project from uploaded `.snap` JSON bytes (or boot autosave).
    pub fn open_json(&mut self, store: &Store, name: String, data: &[u8]) {
        let (snapshot, stripped) = match snapshort_usecases::parse_snapshot_bytes(data) {
            Ok(parsed) => parsed,
            Err(e) => {
                store
                    .state
                    .status_msg
                    .set(format!("Could not parse {name}: {e}"));
                return;
            }
        };
        self.sequences = SequenceStore::from_snapshot_fields(
            snapshot.sequences.clone(),
            snapshot.active_sequence.clone(),
        );
        let mut assets = HashMap::new();
        for asset in snapshot.assets {
            assets.insert(asset.id, asset);
        }
        self.assets = assets;
        let markers = snapshot.timeline_markers.clone();
        let timeline = snapshot.project.timeline.clone();
        self.editor = Some(EditorState::new(snapshot.project.clone()));
        self.media_bytes.clear();
        self.audio = None;
        self.audio_dirty = true;
        self.stop_playback(store);
        store.handle_event(AppEvent::ProjectOpened {
            project: snapshot.project,
            timeline_markers: snapshot.timeline_markers,
        });
        store.handle_event(AppEvent::TimelineUpdated { timeline });
        store.handle_event(AppEvent::AssetsLoaded {
            assets: self.assets.values().cloned().collect(),
        });
        self.emit_sequences_changed(store);
        if !stripped.is_empty() {
            store.handle_event(AppEvent::EffectsStripped {
                filters: stripped.filters,
                clips: stripped.clips,
                transitions: stripped.transitions,
            });
        }
        self.last_autosave = Some(web_time::Instant::now());
        if let Some(bytes) = self.serialize_snapshot(markers) {
            web_workers::spawn_async_unified(move || async move {
                let _ = crate::wasm_persist::save_autosave(&bytes).await;
            });
        }
    }

    /// Register uploaded media bytes. Audio (and video soundtracks) preview
    /// through the shared realtime mixer; picture decoding stays desktop-only.
    pub fn ingest_media_bytes(&mut self, store: &Store, name: String, data: Vec<u8>) {
        let lower = name.to_lowercase();
        if lower.ends_with(".srt") || lower.ends_with(".vtt") {
            self.import_caption_bytes(store, &name, data);
            return;
        }
        let asset_type = if video_ext(&lower) {
            AssetType::Video
        } else if audio_ext(&lower) {
            AssetType::Audio
        } else if image_ext(&lower) {
            AssetType::Image
        } else {
            store
                .state
                .status_msg
                .set(format!("Unsupported file type: {name}"));
            return;
        };
        let mut asset = Asset::new(std::path::PathBuf::from(name.clone()), asset_type);
        // Cheap header probe gives the duration the Source Monitor and
        // insert-to-timeline need; picture stays desktop-only regardless.
        let ext = name.rsplit('.').next().unwrap_or("").to_string();
        if let Ok(meta) = miniter_audio::probe::probe_audio_bytes(&data, Some(&ext))
            && let Some(duration_us) = meta.duration_us
            && duration_us > 0
        {
            asset.media_info = Some(snapshort_infra_media::MediaInfo {
                container: ext.clone(),
                duration_ms: (duration_us / 1000) as u64,
                file_size: data.len() as u64,
                video_streams: Vec::new(),
                audio_streams: vec![snapshort_infra_media::AudioStream {
                    codec_name: meta.codec,
                    codec_profile: String::new(),
                    bit_depth: None,
                    channels: meta.channels,
                    sample_rate: meta.sample_rate,
                    duration_samples: (duration_us as u64 * meta.sample_rate as u64)
                        / 1_000_000,
                }],
                waveform: None,
            });
        }
        let id = asset.id;
        self.assets.insert(id, asset.clone());
        if asset_type != AssetType::Image {
            self.media_bytes.insert(name.clone(), data);
        }
        self.invalidate_audio();
        store.handle_event(AppEvent::AssetImported { asset });
        store.state.status_msg.set(
            format!("{name} registered — audio previews play here; video previews need the desktop backend.").into(),
        );
    }

    /// Import a SubRip/WebVTT file as editable text clips on the captions
    /// (text) track: the web counterpart of the desktop subtitle-file clip.
    fn import_caption_bytes(&mut self, store: &Store, name: &str, data: Vec<u8>) {
        let text = match String::from_utf8(data) {
            Ok(t) => t,
            Err(_) => {
                store
                    .state
                    .status_msg
                    .set(format!("{name} is not valid UTF-8 text"));
                return;
            }
        };
        let cues = snapshort_usecases::parse_srt_cues(&text);
        if cues.is_empty() {
            store
                .state
                .status_msg
                .set(format!("No captions found in {name}"));
            return;
        }
        if self.editor.is_none() {
            store
                .state
                .status_msg
                .set("Open a project before importing captions".into());
            return;
        }
        let count = cues.len();
        let result = {
            let editor = self.editor.as_mut().expect("checked above");
            let mut cmds = Vec::with_capacity(count + 1);
            let text_track_id = editor
                .project
                .timeline
                .tracks
                .iter()
                .find(|t| t.kind == TrackKind::Text && !t.locked)
                .map(|t| t.id);
            let text_track_id = match text_track_id {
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
                        id: miniter_domain::ClipId::new(),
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
                            text: cue.text,
                            style: TextStyle::default(),
                        }),
                        keyframes: Default::default(),
                        blend_mode: BlendMode::Normal,
                    },
                });
            }
            dispatch_labeled(
                editor,
                "Import captions",
                miniter_usecases::EditCommand::Batch {
                    label: "Import captions".to_string(),
                    commands: cmds,
                },
            )
        };
        match result {
            Ok(()) => {
                self.emit_timeline(store);
                store
                    .state
                    .status_msg
                    .set(format!("Imported {count} captions from {name}"));
            }
            Err(e) => store
                .state
                .status_msg
                .set(format!("Caption import failed: {e}")),
        }
    }

    fn save_autosave_now(&self) {
        if let Some(bytes) = self.serialize_snapshot(Vec::new()) {
            web_workers::spawn_async_unified(move || async move {
                let _ = crate::wasm_persist::save_autosave(&bytes).await;
            });
        }
    }

    fn emit_sequences_changed(&self, store: &Store) {
        store.handle_event(AppEvent::SequencesChanged {
            names: self.sequences.names(),
            active: self.sequences.active().to_string(),
        });
    }

    fn sequence_fail(&self, store: &Store, msg: String) {
        store
            .state
            .status_msg
            .set(format!("Sequence failed: {msg}"));
    }

    fn handle_sequence_command(&mut self, store: &Store, id: &str, params: &serde_json::Value) {
        let name_of = |key: &str| {
            params
                .get(key)
                .and_then(|v| v.as_str())
                .unwrap_or("")
                .to_string()
        };
        match id {
            "sequence.list" => self.emit_sequences_changed(store),
            "sequence.create" => match self.sequences.create(&name_of("name")) {
                Ok(()) => {
                    self.emit_sequences_changed(store);
                    self.save_autosave_now();
                    store.state.status_msg.set(format!(
                        "Sequence created: {}",
                        self.sequences.names().last().cloned().unwrap_or_default()
                    ));
                }
                Err(e) => self.sequence_fail(store, e),
            },
            "sequence.duplicate" => {
                let new_name = name_of("newName");
                let source = {
                    let given = name_of("name");
                    if given.is_empty() {
                        self.sequences.active().to_string()
                    } else {
                        given
                    }
                };
                let Some(editor) = self.editor.as_ref() else {
                    store.state.status_msg.set("No project open".into());
                    return;
                };
                match self
                    .sequences
                    .duplicate(&source, &new_name, &editor.project.timeline)
                {
                    Ok(()) => {
                        self.emit_sequences_changed(store);
                        self.save_autosave_now();
                        store
                            .state
                            .status_msg
                            .set(format!("Sequence duplicated: {new_name}"));
                    }
                    Err(e) => self.sequence_fail(store, e),
                }
            }
            "sequence.switch" => {
                let name = name_of("name");
                let Some(editor) = self.editor.as_ref() else {
                    store.state.status_msg.set("No project open".into());
                    return;
                };
                match self
                    .sequences
                    .switch(&name, &editor.project.timeline.clone())
                {
                    Ok(target) => {
                        let mut project = editor.project.clone();
                        project.timeline = target;
                        self.editor = Some(EditorState::new(project));
                        self.audio = None;
                        self.audio_dirty = true;
                        self.stop_playback(store);
                        self.emit_timeline(store);
                        self.emit_sequences_changed(store);
                        self.save_autosave_now();
                        store
                            .state
                            .status_msg
                            .set(format!("Sequence: {name}"));
                    }
                    Err(e) => self.sequence_fail(store, e),
                }
            }
            "sequence.delete" => match self.sequences.delete(&name_of("name")) {
                Ok(()) => {
                    self.emit_sequences_changed(store);
                    self.save_autosave_now();
                    store
                        .state
                        .status_msg
                        .set(format!("Sequence deleted: {}", name_of("name")));
                }
                Err(e) => self.sequence_fail(store, e),
            },
            "sequence.rename" => {
                match self
                    .sequences
                    .rename(&name_of("name"), &name_of("newName"))
                {
                    Ok(()) => {
                        self.emit_sequences_changed(store);
                        self.save_autosave_now();
                    }
                    Err(e) => self.sequence_fail(store, e),
                }
            }
            _ => {}
        }
    }

    fn add_audio_clip(
        &mut self,
        store: &Store,
        name: &str,
        start_us: i64,
        duration_us: i64,
        sample_rate: u32,
        channels: u16,
        track_name: &str,
        label: &str,
    ) -> Result<(), String> {
        let editor = self
            .editor
            .as_mut()
            .ok_or_else(|| "No project open".to_string())?;
        let mut cmds = Vec::with_capacity(2);
        let audio_track_id = editor
            .project
            .timeline
            .tracks
            .iter()
            .find(|t| t.kind == TrackKind::Audio && !t.locked)
            .map(|t| t.id);
        let audio_track_id = match audio_track_id {
            Some(track_id) => track_id,
            None => {
                let track_id = TrackId::new();
                cmds.push(miniter_usecases::EditCommand::AddTrack {
                    kind: TrackKind::Audio,
                    name: track_name.to_string(),
                    track_id: Some(track_id),
                });
                track_id
            }
        };
        let duration = MediaDuration::from_micros(duration_us.max(1));
        cmds.push(miniter_usecases::EditCommand::AddClip {
            track_id: audio_track_id,
            clip: Clip {
                id: miniter_domain::ClipId::new(),
                timeline_start: Timestamp(start_us.max(0)),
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
                kind: ClipKind::Audio(AudioClip {
                    source_path: name.to_string(),
                    sample_rate,
                    channels,
                    filters: Vec::new(),
                }),
                keyframes: Default::default(),
                blend_mode: BlendMode::Normal,
            },
        });
        dispatch_labeled(
            editor,
            label,
            miniter_usecases::EditCommand::Batch {
                label: label.to_string(),
                commands: cmds,
            },
        )
        .map_err(|e| e.to_string())?;
        self.emit_timeline(store);
        Ok(())
    }

    fn spawn_sounds_list(&self) {
        let tx = self.sounds_tx.clone();
        web_workers::spawn_async_unified(move || async move {
            let files = crate::wasm_persist::list_sound_files().await;
            let mut downloaded: Vec<String> = files
                .iter()
                .filter_map(|f| snapshort_usecases::sound_by_file(f).map(|e| e.id.to_string()))
                .collect();
            downloaded.sort();
            let _ = tx.send(SoundsMsg::Listed(downloaded));
        });
    }

    fn handle_sounds_command(&mut self, store: &Store, id: &str, params: &serde_json::Value) {
        match id {
            "sounds.list" => self.spawn_sounds_list(),
            "sounds.add" => {
                let sound_id = params
                    .get("id")
                    .and_then(|v| v.as_str())
                    .unwrap_or("")
                    .to_string();
                let Some(entry) = snapshort_usecases::find_sound(&sound_id) else {
                    store
                        .state
                        .status_msg
                        .set(format!("Unknown sound `{sound_id}`"));
                    return;
                };
                let Some(editor) = self.editor.as_ref() else {
                    store.state.status_msg.set("No project open".into());
                    return;
                };
                let playhead_us = editor.playhead.0;
                let start_us = match params.get("start") {
                    Some(serde_json::Value::Object(o)) => o
                        .get("us")
                        .and_then(|v| v.as_i64())
                        .unwrap_or(playhead_us),
                    Some(serde_json::Value::Number(n)) => {
                        let f = n.as_f64().unwrap_or(0.0);
                        if f.abs() < 1e6 {
                            (f * 1e6) as i64
                        } else {
                            f as i64
                        }
                    }
                    _ => playhead_us,
                };
                let status_tx = self.status_tx.clone();
                let sounds_tx = self.sounds_tx.clone();
                web_workers::spawn_async_unified(move || async move {
                    let fetched = async {
                        match crate::wasm_persist::read_sound(entry.file).await {
                            Some(b) if b.len() as u64 == entry.size_bytes => Ok(b),
                            _ => {
                                let _ = status_tx
                                    .send(format!("Downloading {}...", entry.name));
                                let bytes = fetch_bytes(entry.url).await?;
                                if bytes.len() as u64 != entry.size_bytes {
                                    return Err(format!(
                                        "{} size mismatch: got {} want {}",
                                        entry.file,
                                        bytes.len(),
                                        entry.size_bytes
                                    ));
                                }
                                crate::wasm_persist::write_sound(entry.file, &bytes).await?;
                                Ok(bytes)
                            }
                        }
                    }
                    .await;
                    match fetched {
                        Ok(bytes) => {
                            let _ = sounds_tx.send(SoundsMsg::Downloaded {
                                id: entry.id.to_string(),
                                file: entry.file.to_string(),
                                bytes,
                                start_us,
                            });
                        }
                        Err(e) => {
                            let _ = sounds_tx.send(SoundsMsg::Failed(format!(
                                "Sound download failed: {e}"
                            )));
                        }
                    }
                });
            }
            _ => {}
        }
    }


    fn has_subject_blur(&self) -> bool {
        let Some(editor) = self.editor.as_ref() else {
            return false;
        };
        editor
            .project
            .timeline
            .tracks
            .iter()
            .flat_map(|track| track.clips.iter())
            .any(|clip| {
                matches!(
                    &clip.kind,
                    ClipKind::Video(video)
                        if video
                            .filters
                            .iter()
                            .any(|effect| {
                                matches!(
                                    effect.filter,
                                    VideoFilter::SubjectBlur { .. } | VideoFilter::SubjectCutout { .. }
                                )
                            })
                )
            })
    }

    fn has_voice_isolate(&self) -> bool {
        let Some(editor) = self.editor.as_ref() else {
            return false;
        };
        editor
            .project
            .timeline
            .tracks
            .iter()
            .flat_map(|track| track.clips.iter())
            .any(|clip| {
                let audio_filters: &[AudioFilter] = match &clip.kind {
                    ClipKind::Video(video) => &video.audio_filters,
                    ClipKind::Audio(audio) => &audio.filters,
                    _ => &[],
                };
                audio_filters
                    .iter()
                    .any(|filter| matches!(filter, AudioFilter::VoiceIsolate))
            })
    }

    fn ensure_voice_model(&mut self) {
        if self.voice_model != 0 || !self.has_voice_isolate() {
            return;
        }
        if miniter_media_native::voice_model_ready() {
            self.install_voice_separator();
            self.voice_model = 2;
            return;
        }
        self.voice_model = 1;
        let status_tx = self.status_tx.clone();
        let voice_tx = self.voice_tx.clone();
        let _ = status_tx.send("Downloading voice isolation model...".to_string());
        web_workers::spawn_async_unified(move || async move {
            use sha2::Digest as _;
            let fetched = async {
                match crate::wasm_persist::read_model_file(VOICE_MODEL_ID, VOICE_MODEL_FILE).await {
                    Some(bytes) if bytes.len() as u64 == VOICE_MODEL_SIZE => Ok(bytes),
                    _ => {
                        let bytes = fetch_bytes(VOICE_MODEL_URL).await?;
                        if bytes.len() as u64 != VOICE_MODEL_SIZE {
                            return Err(format!(
                                "voice model size mismatch: got {} want {}",
                                bytes.len(),
                                VOICE_MODEL_SIZE
                            ));
                        }
                        let digest = sha2::Sha256::digest(&bytes);
                        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
                        if hex != VOICE_MODEL_SHA256 {
                            return Err("voice model failed SHA-256 check".to_string());
                        }
                        crate::wasm_persist::write_model_file(
                            VOICE_MODEL_ID,
                            VOICE_MODEL_FILE,
                            &bytes,
                        )
                        .await?;
                        Ok(bytes)
                    }
                }
            }
            .await;
            let _ = match fetched {
                Ok(bytes) => {
                    if miniter_media_native::register_voice_model(bytes) {
                        let separator: miniter_audio::dsp::VoiceSeparator =
                            std::sync::Arc::new(miniter_media_native::separate_vocals);
                        miniter_audio::dsp::set_voice_separator(separator);
                        voice_tx.send(VoiceMsg::Ready)
                    } else {
                        voice_tx.send(VoiceMsg::Failed(
                            "Voice isolation model failed to load".to_string(),
                        ))
                    }
                }
                Err(e) => {
                    voice_tx.send(VoiceMsg::Failed(format!(
                        "Voice model download failed: {e}"
                    )))
                }
            };
        });
    }

    fn install_voice_separator(&self) {
        let separator: miniter_audio::dsp::VoiceSeparator =
            std::sync::Arc::new(miniter_media_native::separate_vocals);
        miniter_audio::dsp::set_voice_separator(separator);
    }

    fn ensure_subject_model(&mut self) {
        if self.subject_model != 0 || !self.has_subject_blur() {
            return;
        }
        if miniter_media_native::subject_model_ready() {
            self.subject_model = 2;
            return;
        }
        self.subject_model = 1;
        let status_tx = self.status_tx.clone();
        let subject_tx = self.subject_tx.clone();
        let _ = status_tx.send("Downloading subject segmentation model...".to_string());
        web_workers::spawn_async_unified(move || async move {
            use sha2::Digest as _;
            let fetched = async {
                match crate::wasm_persist::read_model_file(SUBJECT_MODEL_ID, SUBJECT_MODEL_FILE)
                    .await
                {
                    Some(bytes) if bytes.len() as u64 == SUBJECT_MODEL_SIZE => Ok(bytes),
                    _ => {
                        let bytes = fetch_bytes(SUBJECT_MODEL_URL).await?;
                        if bytes.len() as u64 != SUBJECT_MODEL_SIZE {
                            return Err(format!(
                                "subject model size mismatch: got {} want {}",
                                bytes.len(),
                                SUBJECT_MODEL_SIZE
                            ));
                        }
                        let digest = sha2::Sha256::digest(&bytes);
                        let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
                        if hex != SUBJECT_MODEL_SHA256 {
                            return Err("subject model failed SHA-256 check".to_string());
                        }
                        crate::wasm_persist::write_model_file(
                            SUBJECT_MODEL_ID,
                            SUBJECT_MODEL_FILE,
                            &bytes,
                        )
                        .await?;
                        Ok(bytes)
                    }
                }
            }
            .await;
            let _ = match fetched {
                Ok(bytes) => {
                    if miniter_media_native::register_subject_model(bytes) {
                        subject_tx.send(SubjectMsg::Ready)
                    } else {
                        subject_tx.send(SubjectMsg::Failed(
                            "Subject segmentation model failed to load".to_string(),
                        ))
                    }
                }
                Err(e) => {
                    subject_tx.send(SubjectMsg::Failed(format!(
                        "Subject model download failed: {e}"
                    )))
                }
            };
        });
    }

    fn spawn_neural_tts(
        &mut self,
        store: &Store,
        id: &str,
        nv: &'static snapshort_tts::catalog::NeuralVoice,
        text: String,
        tts_params: snapshort_tts::Params,
        params: &serde_json::Value,
    ) {
        use sha2::Digest as _;
        let is_preview = id == "tts.preview";
        let (file_name, start_us) = if is_preview {
            (String::new(), 0i64)
        } else {
            let Some(editor) = self.editor.as_ref() else {
                store.state.status_msg.set("No project open".into());
                return;
            };
            let playhead_us = editor.playhead.0;
            let start_us = match params.get("start") {
                Some(serde_json::Value::Object(o)) => o
                    .get("us")
                    .and_then(|v| v.as_i64())
                    .unwrap_or(playhead_us),
                Some(serde_json::Value::Number(n)) => {
                    let f = n.as_f64().unwrap_or(0.0);
                    if f.abs() < 1e6 {
                        (f * 1e6) as i64
                    } else {
                        f as i64
                    }
                }
                _ => playhead_us,
            };
            self.narration_seq += 1;
            (format!("narration-{}.wav", self.narration_seq), start_us)
        };
        let status_tx = self.status_tx.clone();
        let tts_tx = self.tts_tx.clone();
        let voice_file = nv.file.to_string();
        store.state.status_msg.set(format!(
            "Synthesizing with {}...",
            nv.info.name
        ));
        web_workers::spawn_async_unified(move || async move {
            use snapshort_tts::Voice as _;
            let fail = |msg: String| {
                let _ = tts_tx.send(TtsMsg::Failed(format!("Voiceover failed: {msg}")));
            };
            let mut pth_bytes: Vec<u8> = Vec::new();
            let mut voice_bytes: Vec<u8> = Vec::new();
            let mut dict_bytes: Vec<u8> = Vec::new();
            for f in snapshort_tts::catalog::FILES {
                let have = crate::wasm_persist::read_model_file(
                    snapshort_tts::catalog::PACKAGE_ID,
                    f.name,
                )
                .await;
                let bytes = match have {
                    Some(b) if b.len() as u64 == f.size => b,
                    _ => {
                        let _ = status_tx.send(format!(
                            "Downloading natural voices: {}...",
                            f.name
                        ));
                        let fetched = match fetch_bytes(f.url).await {
                            Ok(b) => b,
                            Err(e) => {
                                fail(e);
                                return;
                            }
                        };
                        if fetched.len() as u64 != f.size {
                            fail(format!(
                                "{} size mismatch: got {} want {}",
                                f.name,
                                fetched.len(),
                                f.size
                            ));
                            return;
                        }
                        let digest = sha2::Sha256::digest(&fetched);
                        let hex: String =
                            digest.iter().map(|b| format!("{b:02x}")).collect();
                        if hex != f.sha256 {
                            fail(format!("{} failed SHA-256 check", f.name));
                            return;
                        }
                        if let Err(e) = crate::wasm_persist::write_model_file(
                            snapshort_tts::catalog::PACKAGE_ID,
                            f.name,
                            &fetched,
                        )
                        .await
                        {
                            fail(e);
                            return;
                        }
                        fetched
                    }
                };
                match f.name {
                    "kokoro-v1_0.pth" => pth_bytes = bytes,
                    "cmudict.dict" => dict_bytes = bytes,
                    _ if f.name == voice_file.as_str() => voice_bytes = bytes,
                    _ => {}
                }
            }
            let voice = match snapshort_tts::kokoro::voice::KokoroVoice::from_bytes(
                nv.info,
                &pth_bytes,
                &voice_bytes,
                &dict_bytes,
            ) {
                Ok(v) => v,
                Err(e) => {
                    fail(e.to_string());
                    return;
                }
            };
            match voice.synthesize(&text, &tts_params) {
                Ok(audio) => {
                    if is_preview {
                        let _ = tts_tx.send(TtsMsg::PreviewDone(audio.seconds()));
                    } else {
                        let wav = encode_wav(&audio);
                        let _ = tts_tx.send(TtsMsg::Done {
                            file: file_name,
                            bytes: wav,
                            start_us,
                        });
                    }
                }
                Err(e) => fail(e.to_string()),
            }
        });
    }

    fn handle_tts_command(&mut self, store: &Store, id: &str, params: &serde_json::Value) {
        let text = params
            .get("text")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let voice_id = params
            .get("voice")
            .and_then(|v| v.as_str())
            .unwrap_or("basic-female");
        let tts_params = snapshort_tts::Params {
            semitones: params
                .get("semitones")
                .and_then(|v| v.as_f64())
                .unwrap_or(0.0),
            pace: params.get("pace").and_then(|v| v.as_f64()).unwrap_or(1.0),
        };
        let fail = |store: &Store, msg: String| {
            store.state.status_msg.set(format!("Voiceover failed: {msg}"));
        };
        if let Err(e) = tts_params.check() {
            fail(store, e.to_string());
            return;
        }
        if let Some(nv) = snapshort_tts::catalog::find(voice_id) {
            self.spawn_neural_tts(store, id, nv, text, tts_params, params);
            return;
        }
        let voice = match snapshort_tts::voice(voice_id) {
            Ok(v) => v,
            Err(e) => {
                fail(store, e.to_string());
                return;
            }
        };
        let audio = match voice.synthesize(&text, &tts_params) {
            Ok(a) => a,
            Err(e) => {
                fail(store, e.to_string());
                return;
            }
        };
        if id == "tts.preview" {
            store.state.status_msg.set(format!(
                "Voice preview: {:.1}s ready - Add voiceover to place it",
                audio.seconds()
            ));
            return;
        }
        let Some(editor) = self.editor.as_ref() else {
            store.state.status_msg.set("No project open".into());
            return;
        };
        let playhead_us = editor.playhead.0;
        let start_us = match params.get("start") {
            Some(serde_json::Value::Object(o)) => o
                .get("us")
                .and_then(|v| v.as_i64())
                .unwrap_or(playhead_us),
            Some(serde_json::Value::Number(n)) => {
                let f = n.as_f64().unwrap_or(0.0);
                if f.abs() < 1e6 {
                    (f * 1e6) as i64
                } else {
                    f as i64
                }
            }
            _ => playhead_us,
        };
        self.narration_seq += 1;
        let name = format!("narration-{}.wav", self.narration_seq);
        let duration_us = (audio.seconds() * 1e6) as i64;
        let sample_rate = audio.sample_rate;
        let wav = encode_wav(&audio);
        self.ingest_media_bytes(store, name.clone(), wav);

        match self.add_audio_clip(
            store,
            &name,
            start_us,
            duration_us,
            sample_rate,
            1,
            "Narration",
            "Add voiceover",
        ) {
            Ok(()) => {
                let at = start_us.max(0);
                store.state.status_msg.set(format!(
                    "Added {:.1}s voiceover at {}.{}s",
                    audio.seconds(),
                    at / 1_000_000,
                    (at % 1_000_000) / 100_000
                ));
            }
            Err(e) => fail(store, e),
        }
    }

    fn handle_asr_command(&mut self, store: &Store, id: &str, params: &serde_json::Value) {
        if id == "transcript.captions" {
            if self.transcript_words.is_empty() {
                store.state.status_msg.set(
                    "No transcript yet - transcribe the timeline first".into(),
                );
                return;
            }
            let cues = snapshort_usecases::words_to_cues(&self.transcript_words);
            let srt = snapshort_usecases::cues_to_srt(&cues);
            self.import_caption_bytes(store, "transcript.srt", srt.into_bytes());
            return;
        }
        let model_id = params
            .get("model")
            .and_then(|v| v.as_str())
            .map(str::to_string)
            .unwrap_or_else(|| store.state.asr_model.get());
        let Some(info) = snapshort_speech::models::find(&model_id) else {
            store
                .state
                .status_msg
                .set(format!("Unknown speech model `{model_id}`"));
            return;
        };
        let Some(editor) = self.editor.as_ref() else {
            store.state.status_msg.set("No project open".into());
            return;
        };
        let project = editor.project.clone();
        let mixer =
            match miniter_audio::mix::RealtimeMixer::new_with_source_map(
                &project,
                miniter_audio::mix::MixConfig {
                    sample_rate: 48_000,
                    channels: 2,
                },
                Some(&self.media_bytes),
            ) {
                Ok(m) => m,
                Err(e) => {
                    store.state.status_msg.set(format!("Transcribe failed: {e}"));
                    return;
                }
            };
        let frames = mixer.duration_frames();
        if frames == 0 {
            store
                .state
                .status_msg
                .set("Timeline has no audio to transcribe".into());
            return;
        }
        let samples = mixer.render_window(0, frames);
        let pcm = snapshort_speech::to_mono_16k(
            &samples,
            mixer.channels() as usize,
            mixer.sample_rate(),
        );
        if pcm.is_empty() {
            store
                .state
                .status_msg
                .set("Timeline has no audio to transcribe".into());
            return;
        }
        let language = params
            .get("language")
            .and_then(|v| v.as_str())
            .map(str::to_string);
        let diarize = params
            .get("diarize")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let status_tx = self.status_tx.clone();
        let asr_tx = self.asr_tx.clone();
        let model_id_owned = model_id.clone();
        store
            .state
            .status_msg
            .set(format!("Transcribing with {model_id}..."));
        web_workers::spawn_async_unified(move || async move {
            match transcribe_downloaded(
                &model_id_owned,
                info,
                &pcm,
                language,
                diarize,
                status_tx,
            )
            .await
            {
                Ok(words) => {
                    let _ = asr_tx.send(AsrMsg::Done(words));
                }
                Err(e) => {
                    let _ = asr_tx.send(AsrMsg::Failed(e));
                }
            }
        });
    }

    fn spawn_template_list(&self) {
        let tx = self.template_tx.clone();
        web_workers::spawn_async_unified(move || async move {
            let names = crate::wasm_persist::list_templates().await;
            let _ = tx.send(TemplateMsg::Listed(names));
        });
    }

    fn handle_template_command(
        &mut self,
        store: &Store,
        id: &str,
        params: &serde_json::Value,
    ) {
        let name = params
            .get("name")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .trim()
            .to_string();
        match id {
            "template.list" => self.spawn_template_list(),
            "template.save" => {
                if name.is_empty() || name.contains('/') || name.contains("\\") || name.contains("..") {
                    store
                        .state
                        .status_msg
                        .set("Template name must be a plain file name".into());
                    return;
                }
                if self.editor.is_none() {
                    store.state.status_msg.set("No project open".into());
                    return;
                }
                let markers: Vec<TimelineMarkerData> = store
                    .state
                    .timeline_markers
                    .get()
                    .into_iter()
                    .map(|m| TimelineMarkerData {
                        timestamp_us: m.timestamp_us,
                        label: m.label,
                        color: m.color,
                        duration_us: 0,
                    })
                    .collect();
                let Some(bytes) = self.serialize_snapshot(markers) else {
                    store.state.status_msg.set("No project open".into());
                    return;
                };
                let tx = self.template_tx.clone();
                web_workers::spawn_async_unified(move || async move {
                    match crate::wasm_persist::save_template(&name, &bytes).await {
                        Ok(()) => {
                            let _ = tx.send(TemplateMsg::Saved(name));
                        }
                        Err(e) => {
                            let _ = tx.send(TemplateMsg::Failed(format!(
                                "Template save failed: {e}"
                            )));
                        }
                    }
                });
            }
            "template.instantiate" => {
                let tx = self.template_tx.clone();
                web_workers::spawn_async_unified(move || async move {
                    let bytes = crate::wasm_persist::load_template(&name).await;
                    let _ = tx.send(TemplateMsg::Loaded(name, bytes));
                });
            }
            "template.delete" => {
                if name.is_empty() {
                    store.state.status_msg.set("Template name is empty".into());
                    return;
                }
                let tx = self.template_tx.clone();
                web_workers::spawn_async_unified(move || async move {
                    match crate::wasm_persist::delete_template(&name).await {
                        Ok(()) => {
                            let _ = tx.send(TemplateMsg::Deleted(name));
                        }
                        Err(e) => {
                            let _ = tx.send(TemplateMsg::Failed(format!(
                                "Template delete failed: {e}"
                            )));
                        }
                    }
                });
            }
            _ => {}
        }
    }

    pub fn serialize_snapshot(&self, markers: Vec<TimelineMarkerData>) -> Option<Vec<u8>> {
        let editor = self.editor.as_ref()?;
        let mut snapshot = ProjectSnapshot::new(
            editor.project.clone(),
            self.assets.values().cloned().collect(),
            markers,
        );
        let (extras, active) = self.sequences.to_snapshot_fields(&editor.project.timeline);
        snapshot.sequences = extras;
        snapshot.active_sequence = active;
        serde_json::to_vec_pretty(&snapshot).ok()
    }

    fn download_name(store: &Store) -> String {
        store
            .state
            .project
            .get()
            .map(|p| format!("{}.snap", p.meta.name))
            .unwrap_or_else(|| "project.snap".to_string())
    }

    /// Persist to browser storage; optionally also download a copy (Save As).
    pub fn save_to_opfs(
        &self,
        store: &Store,
        name: String,
        markers: Vec<TimelineMarkerData>,
        download: bool,
    ) {
        let Some(bytes) = self.serialize_snapshot(markers) else {
            store.state.status_msg.set("No project open".into());
            return;
        };
        let status_tx = self.status_tx.clone();
        let saving_name = name.clone();
        web_workers::spawn_async_unified(move || async move {
            let result = crate::wasm_persist::save_project(&name, &bytes).await;
            if download {
                let opts = rlobkit_dialogs::picker::SaveFileOptions {
                    suggested_name: Some(name.clone()),
                    extension: Some("snap".to_string()),
                    title: Some("Save Project".to_string()),
                    file_type: None,
                    initial_directory: None,
                    ..Default::default()
                };
                if let Err(e) = rlobkit_dialogs::RlobKit::save_bytes(opts, &bytes).await {
                    let _ = status_tx.send(format!("Save failed: {e}"));
                    return;
                }
            }
            let _ = match result {
                Ok(()) => status_tx.send(format!("Saved {name} to browser storage")),
                Err(e) => status_tx.send(e),
            };
        });
        store.state.status_msg.set(format!("Saving {saving_name}…"));
    }

    /// Save/SaveAs entry point from picker outcomes.
    pub fn save_download(
        &self,
        store: &Store,
        name: Option<String>,
        markers: Vec<TimelineMarkerData>,
    ) {
        let name = name.unwrap_or_else(|| Self::download_name(store));
        // Save As always leaves a download copy; plain Save persists in OPFS.
        let download = true;
        self.save_to_opfs(store, name, markers, download);
    }
}

async fn fetch_bytes(url: &str) -> Result<Vec<u8>, String> {
    use wasm_bindgen::JsCast as _;
    let window = web_sys::window().ok_or_else(|| "no window".to_string())?;
    let promise = window.fetch_with_str(url);
    let resp = wasm_bindgen_futures::JsFuture::from(promise)
        .await
        .map_err(|e| format!("fetch {url}: {e:?}"))?;
    let resp: web_sys::Response = resp
        .dyn_into()
        .map_err(|e| format!("fetch {url}: bad response {e:?}"))?;
    if !resp.ok() {
        return Err(format!("fetch {url}: HTTP {}", resp.status()));
    }
    let buf = wasm_bindgen_futures::JsFuture::from(
        resp.array_buffer()
            .map_err(|e| format!("fetch {url}: {e:?}"))?,
    )
    .await
    .map_err(|e| format!("fetch {url}: {e:?}"))?;
    Ok(js_sys::Uint8Array::new(&buf).to_vec())
}

async fn transcribe_downloaded(
    id: &str,
    info: &'static snapshort_speech::models::ModelInfo,
    pcm: &[f32],
    language: Option<String>,
    diarize: bool,
    status_tx: flume::Sender<String>,
) -> Result<Vec<snapshort_speech::Word>, String> {
    use sha2::Digest as _;
    use snapshort_speech::Transcriber as _;
    let mut parts: std::collections::HashMap<&'static str, Vec<u8>> =
        std::collections::HashMap::with_capacity(info.files.len());
    for f in info.files {
        let stored = crate::wasm_persist::read_model_file(id, f.name).await;
        let bytes = match stored {
            Some(b) if b.len() as u64 == f.size => b,
            _ => {
                let _ = status_tx.send(format!("Downloading Whisper model {id}: {}...", f.name));
                let fetched = fetch_bytes(f.url).await?;
                if fetched.len() as u64 != f.size {
                    return Err(format!(
                        "downloaded {} size mismatch: got {} want {}",
                        f.name,
                        fetched.len(),
                        f.size
                    ));
                }
                let digest = sha2::Sha256::digest(&fetched);
                let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
                if hex != f.sha256 {
                    return Err(format!("{} failed SHA-256 check", f.name));
                }
                crate::wasm_persist::write_model_file(id, f.name, &fetched).await?;
                fetched
            }
        };
        parts.insert(f.name, bytes);
    }
    let config = parts.remove("config.json").unwrap_or_default();
    let generation = parts.remove("generation_config.json").unwrap_or_default();
    let tokenizer = parts.remove("tokenizer.json").unwrap_or_default();
    let weights = parts.remove("model.safetensors").unwrap_or_default();
    let whisper = snapshort_speech::whisper::Whisper::load_from_bytes(
        id,
        &config,
        &generation,
        &tokenizer,
        weights,
    )
    .map_err(|e| e.to_string())?;
    let opts = snapshort_speech::Options {
        language,
        diarize,
        ..Default::default()
    };
    let _ = status_tx.send("Transcribing...".into());
    let mut last_pct = 0u32;
    let mut last_stage = String::new();
    let mut progress = |frac: f32, stage: &str| -> bool {
        let pct = (frac.clamp(0.0, 1.0) * 100.0) as u32;
        if pct != last_pct || stage != last_stage.as_str() {
            let _ = status_tx.send(format!("Transcribing... {pct}% {stage}"));
            last_pct = pct;
            last_stage = stage.to_string();
        }
        true
    };
    let transcript = whisper
        .transcribe(pcm, &opts, &mut progress)
        .map_err(|e| e.to_string())?;
    Ok(transcript.words)
}

fn encode_wav(audio: &snapshort_tts::Audio) -> Vec<u8> {
    let mut pcm = Vec::with_capacity(audio.samples.len() * 2);
    for sample in &audio.samples {
        let value = (sample.clamp(-1.0, 1.0) * 32_767.0) as i16;
        pcm.extend_from_slice(&value.to_le_bytes());
    }
    let rate = audio.sample_rate;
    let mut wav = Vec::with_capacity(44 + pcm.len());
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&((36 + pcm.len()) as u32).to_le_bytes());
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
    wav.extend_from_slice(&(pcm.len() as u32).to_le_bytes());
    wav.extend_from_slice(&pcm);
    wav
}

