use crate::control::UiChannel;
use crate::views::timeline::menus::{MenuTarget, TopMenus};
use flume::Sender;
use miniter_domain::filter::{AudioFilter, VideoEffect, VideoFilter};
use miniter_domain::{
    BlendMode, Clip, ClipId, ClipKind, MediaDuration, TextOverlay, TextStyle, Timestamp, TrackId,
};
use miniter_usecases::EditCommand;
use repose_core::request_frame;
use repose_core::signal::signal;
use repose_docking::DockState;
use repose_platform::RenderContext;
use repose_ui::overlay::OverlayHandle;
use snapshort_usecases::QualityPreset;
use snapshort_usecases::{
    AppEvent, Asset, AssetCommand, AssetId, AssetStatus, PlaybackCommand, PreviewCommand,
    ProjectCommand, RenderCommand,
};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::{Arc, Mutex};

#[derive(Debug, Clone)]
pub struct ClipboardContent {
    pub clip: Clip,
}

#[derive(Debug, Clone)]
pub struct ClipAttributes {
    pub blend_mode: BlendMode,
    pub volume: f32,
    pub opacity: f32,
    pub speed: f64,
    pub video_filters: Vec<VideoEffect>,
    pub audio_filters: Vec<AudioFilter>,
    pub has_video_filters: bool,
    pub has_audio_filters: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlayRangeMode {
    #[default]
    Off,
    Loop,
    Once,
}

/// A clip waiting to be placed on an auto-created track. Set when the user
/// quick-adds or pastes a clip but no unlocked track of the matching kind
/// exists; flushed on the next `TimelineUpdated` once the track appears.
#[derive(Debug, Clone)]
pub struct PendingClipAdd {
    pub kind: miniter_domain::TrackKind,
    pub clip: Clip,
}

#[derive(Clone)]
pub struct AppState {
    pub project: repose_core::signal::Signal<Option<miniter_domain::Project>>,
    pub assets: repose_core::signal::Signal<Vec<Asset>>,
    pub timeline: repose_core::signal::Signal<Option<miniter_domain::Timeline>>,
    pub status_msg: repose_core::signal::Signal<String>,
    /// A genuinely blocking operation is in progress (full-screen overlay).
    pub blocking_operation: repose_core::signal::Signal<Option<String>>,
    /// Number of background jobs (analyze / proxy) running; shown in the
    /// status bar instead of blocking the editor.
    pub background_jobs: repose_core::signal::Signal<u32>,
    pub can_undo: repose_core::signal::Signal<bool>,
    pub can_redo: repose_core::signal::Signal<bool>,
    /// Next undo/redo step labels (for "Undo Trim" tooltips).
    pub undo_label: repose_core::signal::Signal<Option<String>>,
    pub redo_label: repose_core::signal::Signal<Option<String>>,
    pub playback_state: repose_core::signal::Signal<String>,
    pub shuttle_rate: repose_core::signal::Signal<i32>,
    pub play_range_mode: repose_core::signal::Signal<PlayRangeMode>,
    pub play_range_wrapped_at: std::rc::Rc<std::cell::RefCell<Option<web_time::Instant>>>,
    pub shuttle_last: std::rc::Rc<std::cell::RefCell<Option<web_time::Instant>>>,
    pub last_error: repose_core::signal::Signal<Option<String>>,
    pub selected_asset_id: repose_core::signal::Signal<Option<AssetId>>,
    /// Source-monitor scrub position (microseconds into the selected asset).
    pub source_position_us: repose_core::signal::Signal<i64>,
    /// Last (asset, position) the source monitor requested a thumbnail for.
    pub source_requested_asset: repose_core::signal::Signal<Option<AssetId>>,
    pub source_requested_us: repose_core::signal::Signal<i64>,
    pub source_in_us: repose_core::signal::Signal<Option<i64>>,
    pub source_out_us: repose_core::signal::Signal<Option<i64>>,
    pub source_range_asset: repose_core::signal::Signal<Option<AssetId>>,
    pub selected_clip_id: repose_core::signal::Signal<Option<ClipId>>,
    pub target_track_id: repose_core::signal::Signal<Option<TrackId>>,
    /// Active timeline tool (Concat tray: select / razor; slip/roll are
    /// the same drags with the content/edit-point handles).
    pub timeline_tool: repose_core::signal::Signal<TimelineTool>,
    /// Magnetic timeline: deletes and trims ripple-close the lane
    /// (Concat's magnetic switch; off leaves gaps).
    pub timeline_magnetic: repose_core::signal::Signal<bool>,
    /// Linkage: split video+audio twins select, move, trim and delete
    /// together (Concat's Linkage switch, on by default).
    pub timeline_linkage: repose_core::signal::Signal<bool>,
    /// Template library names, refreshed by `template.list` and friends.
    pub templates: repose_core::signal::Signal<Vec<String>>,
    pub templates_requested: repose_core::signal::Signal<bool>,
    /// Selected Whisper model id for ASR (Captions panel).
    pub asr_model: repose_core::signal::Signal<String>,
    /// Transcript word count (ASR / derive / import), 0 = no transcript.
    pub transcript_count: repose_core::signal::Signal<usize>,
    /// Voiceover panel: selected TTS voice id and speaking pace.
    pub tts_voice: repose_core::signal::Signal<String>,
    pub tts_pace: repose_core::signal::Signal<f32>,
    /// Sequence list + active sequence (Sequences panel).
    pub sequences: repose_core::signal::Signal<Vec<String>>,
    pub active_sequence: repose_core::signal::Signal<String>,
    pub sequences_requested: repose_core::signal::Signal<bool>,
    /// Downloaded catalogue sound ids (Sounds panel).
    pub sounds_downloaded: repose_core::signal::Signal<Vec<String>>,
    pub sounds_requested: repose_core::signal::Signal<bool>,
    /// Latest stereo peaks (linear) with decay, for the timeline VU meter.
    pub meters: repose_core::signal::Signal<(f32, f32)>,
    pub timeline_meters: repose_core::signal::Signal<bool>,
    /// Preview Axis: while on, hovering the ruler/lanes previews that
    /// position on the program monitor without moving the playhead.
    pub preview_axis: repose_core::signal::Signal<bool>,
    pub preview_axis_us: repose_core::signal::Signal<Option<i64>>,
    /// True while preview-axis hover is driving audio playback (scrub burst).
    pub axis_burst: repose_core::signal::Signal<bool>,
    /// Last preview-axis hover time; the burst watchdog restores + pauses
    /// when hover motion stops (pointer-leave alone proved unreliable
    /// across hit regions).
    pub axis_last_move: std::rc::Rc<std::cell::RefCell<Option<web_time::Instant>>>,
    /// Playhead to restore when an axis burst ends.
    pub axis_burst_restore_us: repose_core::signal::Signal<i64>,
    /// Speed graph measured size in physical px (written by the draw pass).
    pub speed_graph_px: Rc<std::cell::RefCell<(f32, f32)>>,
    /// Speed graph editor drag in flight: (clip, key offset being dragged).
    pub speed_drag: Rc<std::cell::RefCell<Option<(ClipId, i64)>>>,
    /// Selected speed keyframe offset (clip-relative microseconds).
    pub speed_selected_offset: repose_core::signal::Signal<Option<i64>>,
    pub curve_graph_px: Rc<std::cell::RefCell<(f32, f32)>>,
    pub curve_drag: Rc<std::cell::RefCell<Option<(ClipId, String, i64)>>>,
    pub curve_selected: Rc<std::cell::RefCell<Option<(String, i64)>>>,
    pub curve_handle_drag: Rc<std::cell::RefCell<Option<(String, i64, bool)>>>,
    /// Export range in/out points (microseconds), set with I/O keys.
    pub export_in_us: repose_core::signal::Signal<Option<i64>>,
    pub export_out_us: repose_core::signal::Signal<Option<i64>>,
    /// Timeline viewport width in logical points, for zoom-to-fit.
    pub timeline_viewport_dp: std::rc::Rc<std::cell::RefCell<f32>>,
    pub timeline_zoom: repose_core::signal::Signal<f32>,
    pub timeline_snap: repose_core::signal::Signal<bool>,
    pub timeline_snap_indicator: repose_core::signal::Signal<Option<Timestamp>>,
    pub last_render_plan_summary: repose_core::signal::Signal<Option<String>>,
    pub export_output_path: repose_core::signal::Signal<Option<PathBuf>>,
    pub export_quality: repose_core::signal::Signal<QualityPreset>,
    pub export_format: repose_core::signal::Signal<snapshort_usecases::OutputFormat>,
    pub last_render_result: repose_core::signal::Signal<Option<String>>,
    /// Latest export percent (0–100) while an export runs; cleared on finish.
    pub render_progress: repose_core::signal::Signal<Option<u32>>,
    /// Monitor decodes proxies when available (default) or originals.
    pub prefer_proxy: repose_core::signal::Signal<bool>,
    /// Auto-submit proxy jobs for qualifying video after analysis.
    pub auto_proxy: repose_core::signal::Signal<bool>,
    pub preview_image_handle: repose_core::signal::Signal<repose_core::ImageHandle>,
    pub trim_left_handle: repose_core::signal::Signal<repose_core::ImageHandle>,
    pub trim_right_handle: repose_core::signal::Signal<repose_core::ImageHandle>,
    pub trim_left_us: repose_core::signal::Signal<i64>,
    pub trim_right_us: repose_core::signal::Signal<i64>,
    pub preview_has_frame: repose_core::signal::Signal<bool>,
    /// Last playhead position we requested a preview frame for, so the monitor
    /// doesn't re-request the same frame every render.
    pub last_requested_preview_us: repose_core::signal::Signal<Option<i64>>,
    pub playhead: repose_core::signal::Signal<Timestamp>,
    pub project_path: repose_core::signal::Signal<Option<PathBuf>>,
    pub drag_hover_track: repose_core::signal::Signal<Option<TrackId>>,
    pub project_dirty: repose_core::signal::Signal<bool>,
    pub asset_search_query: repose_core::signal::Signal<String>,
    pub timeline_markers: repose_core::signal::Signal<Vec<TimelineMarker>>,
    pub audio_chain: repose_core::signal::Signal<Vec<AudioChainEntry>>,
    pub mixer: repose_core::signal::Signal<MixerView>,
    pub track_volumes: repose_core::signal::Signal<HashMap<TrackId, f32>>,
    pub track_solos: repose_core::signal::Signal<HashSet<TrackId>>,
    pub master_volume: repose_core::signal::Signal<f32>,
    pub panel_origin: std::rc::Rc<std::cell::RefCell<Option<repose_core::Vec2>>>,
    /// The timeline's current scroll offset in logical points (the scroll
    /// state itself is in physical px), so control-channel hit tests land
    /// where a pointer at the same window point would.
    pub timeline_scroll: std::rc::Rc<std::cell::RefCell<(f32, f32)>>,
    pub clip_menu: MenuTarget,
    pub clip_menu_target: repose_core::signal::Signal<Option<(ClipId, TrackId)>>,
    pub track_menu: MenuTarget,
    pub track_menu_target: repose_core::signal::Signal<Option<TrackId>>,
    pub add_track_menu: MenuTarget,
    pub top_menus: TopMenus,
    pub pending_clip_add: repose_core::signal::Signal<Option<PendingClipAdd>>,
    pub confirm_discard: repose_core::signal::Signal<Option<DiscardPending>>,
    /// Crash-recovery offer from the boot autosave check (resolved through
    /// the recovery dialog into Restore/Discard/Fresh commands).
    pub recovery_prompt: repose_core::signal::Signal<Option<RecoveryInfo>>,
    /// In-flight file picker, polled each frame from the UI pump (yadaw
    /// `Picker::poll` pattern). Lives outside signals: outcomes apply on the
    /// UI thread, so no Send bounds leak into view code.
    pub active_picker: std::rc::Rc<std::cell::RefCell<Option<crate::pickers::ActivePicker>>>,
    /// Inspector expand/collapse and transient string state, keyed by
    /// (clip-id, param) so it survives recomposition without leaking through
    /// process-wide thread-locals.
    pub inspector_flags: std::rc::Rc<std::cell::RefCell<HashMap<String, bool>>>,
    pub inspector_strings: std::rc::Rc<std::cell::RefCell<HashMap<String, String>>>,
}

fn t_is_locked(timeline: &miniter_domain::Timeline, clip_id: ClipId) -> bool {
    timeline
        .tracks
        .iter()
        .any(|t| t.locked && t.clip_by_id(clip_id).is_some())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineTool {
    Select,
    Blade,
    Slip,
    Roll,
}

#[derive(Debug, Clone)]
pub struct TimelineMarker {
    pub timestamp_us: i64,
    pub label: String,
    /// ARGB hex, or empty for the default marker colour.
    pub color: String,
}

/// One effect on the master audio chain.
#[derive(Debug, Clone, PartialEq)]
pub struct AudioChainEntry {
    pub effect: String,
    pub params: std::collections::BTreeMap<String, f32>,
}

/// One track or master gain in the mixer.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MixerGain {
    pub gain: f32,
}

/// The mixer as the UI mirrors it: a gain per track plus the master.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MixerView {
    pub tracks: std::collections::BTreeMap<String, f32>,
    pub master: f32,
}

/// Crash-recovery offer staged for the recovery dialog.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoveryInfo {
    pub project_name: String,
    pub saved_at_ms: i64,
}

/// A destructive project action (New / Open) deferred behind the in-app
/// unsaved-changes dialog. Replaces the old blocking `rfd::MessageDialog`
/// confirm: menus stage the intent here, the M3 dialog resolves it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DiscardPending {
    New,
    Open,
}

pub struct Store {
    pub state: AppState,
    cmd_tx: Sender<BackendCommand>,
    clipboard: Rc<RefCell<Option<ClipboardContent>>>,
    attributes_clipboard: Rc<RefCell<Option<ClipAttributes>>>,
    pub dock_state: Rc<RefCell<DockState>>,
    pub dock_bucket: Rc<std::cell::Cell<u8>>,
    /// The control channel's UI half: drained by the view pump.
    pub ui: UiChannel,
    pub render_ctx: RefCell<Option<RenderContext>>,
    pub overlay: OverlayHandle,
    pub timeline_thumb_cache: Arc<Mutex<HashMap<(AssetId, i64), repose_core::ImageHandle>>>,
    pub timeline_thumb_pending: Arc<Mutex<HashSet<(AssetId, i64)>>>,
    /// Thumbnails whose decode failed; not asked for again until their asset
    /// changes.
    pub timeline_thumb_failed: Arc<Mutex<HashSet<(AssetId, i64)>>>,
    /// Set by a project load; its first `TimelineUpdated` installs the loaded
    /// timeline, so that update must not mark the project dirty.
    suppress_dirty_once: Rc<std::cell::Cell<bool>>,
}

impl Clone for Store {
    fn clone(&self) -> Self {
        Self {
            state: self.state.clone(),
            cmd_tx: self.cmd_tx.clone(),
            clipboard: self.clipboard.clone(),
            attributes_clipboard: self.attributes_clipboard.clone(),
            dock_state: self.dock_state.clone(),
            dock_bucket: self.dock_bucket.clone(),
            ui: self.ui.clone(),
            render_ctx: RefCell::new(self.render_ctx.borrow().clone()),
            overlay: self.overlay.clone(),
            timeline_thumb_cache: self.timeline_thumb_cache.clone(),
            timeline_thumb_pending: self.timeline_thumb_pending.clone(),
            timeline_thumb_failed: self.timeline_thumb_failed.clone(),
            suppress_dirty_once: self.suppress_dirty_once.clone(),
        }
    }
}

/// The command the UI sends the backend: the engine's own command, so the UI,
/// the CLI and an agent all speak the same language.
pub type BackendCommand = snapshort_usecases::SessionCommand;

impl Store {
    pub fn new(cmd_tx: Sender<BackendCommand>, dock_state: DockState) -> Self {
        Self {
            state: AppState {
                project: signal(None),
                assets: signal(vec![]),
                timeline: signal(None),
                status_msg: signal("Ready".to_string()),
                blocking_operation: signal(None),
                background_jobs: signal(0),
                can_undo: signal(false),
                can_redo: signal(false),
                undo_label: signal(None),
                redo_label: signal(None),
                playback_state: signal("Stopped".to_string()),
                shuttle_rate: signal(0),
                play_range_mode: signal(PlayRangeMode::Off),
                play_range_wrapped_at: Rc::new(RefCell::new(None)),
                shuttle_last: Rc::new(RefCell::new(None)),
                last_error: signal(None),
                selected_asset_id: signal(None),
                source_position_us: signal(0),
                source_requested_asset: signal(None),
                source_requested_us: signal(-1),
                source_in_us: signal(None),
                source_out_us: signal(None),
                source_range_asset: signal(None),
                selected_clip_id: signal(None),
                target_track_id: signal(None),
                timeline_tool: signal(TimelineTool::Select),
                timeline_magnetic: signal(false),
                timeline_linkage: signal(true),
                templates: signal(Vec::new()),
                templates_requested: signal(false),
                asr_model: signal("whisper-tiny".to_string()),
                transcript_count: signal(0),
                tts_voice: signal(snapshort_tts::default_voice_id().to_string()),
                tts_pace: signal(1.0),
                sequences: signal(Vec::new()),
                active_sequence: signal(String::new()),
                sequences_requested: signal(false),
                sounds_downloaded: signal(Vec::new()),
                sounds_requested: signal(false),
                meters: signal((0.0, 0.0)),
                timeline_meters: signal(true),
                preview_axis: signal(false),
                preview_axis_us: signal(None),
                axis_burst: signal(false),
                axis_burst_restore_us: signal(0),
                axis_last_move: Rc::new(RefCell::new(None)),
                speed_graph_px: Rc::new(RefCell::new((0.0, 0.0))),
                speed_drag: Rc::new(RefCell::new(None)),
                speed_selected_offset: signal(None),
                curve_graph_px: Rc::new(RefCell::new((0.0, 0.0))),
                curve_drag: Rc::new(RefCell::new(None)),
                curve_selected: Rc::new(RefCell::new(None)),
                curve_handle_drag: Rc::new(RefCell::new(None)),
                export_in_us: signal(None),
                export_out_us: signal(None),
                timeline_viewport_dp: Rc::new(RefCell::new(0.0)),
                timeline_zoom: signal(2.0),
                timeline_snap: signal(true),
                timeline_snap_indicator: signal(None),
                last_render_plan_summary: signal(None),
                export_output_path: signal(None),
                export_quality: signal(QualityPreset::Standard),
                export_format: signal(snapshort_usecases::OutputFormat::default()),
                last_render_result: signal(None),
                render_progress: signal(None),
                prefer_proxy: signal(true),
                auto_proxy: signal(true),
                preview_image_handle: signal(0),
                trim_left_handle: signal(0),
                trim_right_handle: signal(0),
                trim_left_us: signal(-1),
                trim_right_us: signal(-1),
                preview_has_frame: signal(false),
                last_requested_preview_us: signal(None),
                playhead: signal(Timestamp::ZERO),
                project_path: signal(None),
                drag_hover_track: signal(None),
                project_dirty: signal(false),
                asset_search_query: signal(String::new()),
                timeline_markers: signal(Vec::new()),
                audio_chain: signal(Vec::new()),
                mixer: signal(MixerView::default()),
                track_volumes: signal(HashMap::new()),
                track_solos: signal(HashSet::new()),
                master_volume: signal(1.0),
                panel_origin: Rc::new(RefCell::new(None)),
                timeline_scroll: Rc::new(RefCell::new((0.0, 0.0))),
                clip_menu: MenuTarget::new(),
                clip_menu_target: signal(None),
                track_menu: MenuTarget::new(),
                track_menu_target: signal(None),
                add_track_menu: MenuTarget::new(),
                top_menus: TopMenus::new(),
                pending_clip_add: signal(None),
                confirm_discard: signal(None),
                recovery_prompt: signal(None),
                active_picker: Rc::new(RefCell::new(None)),
                inspector_flags: Rc::new(RefCell::new(HashMap::new())),
                inspector_strings: Rc::new(RefCell::new(HashMap::new())),
            },
            cmd_tx,
            clipboard: Rc::new(RefCell::new(None)),
            attributes_clipboard: Rc::new(RefCell::new(None)),
            dock_state: Rc::new(RefCell::new(dock_state)),
            dock_bucket: Rc::new(std::cell::Cell::new(255)),
            ui: UiChannel::new(),
            render_ctx: RefCell::new(None),
            overlay: OverlayHandle::new(),
            timeline_thumb_cache: Arc::new(Mutex::new(HashMap::new())),
            timeline_thumb_pending: Arc::new(Mutex::new(HashSet::new())),
            timeline_thumb_failed: Arc::new(Mutex::new(HashSet::new())),
            suppress_dirty_once: Rc::new(std::cell::Cell::new(false)),
        }
    }

    pub fn ensure_render_context(&self, rc: &RenderContext) {
        if self.render_ctx.borrow().is_some() {
            return;
        }
        let handle = rc.alloc_image_handle();
        self.state.preview_image_handle.set(handle);
        rc.set_image_rgba8(handle, 1, 1, vec![0, 0, 0, 255], true);
        let trim_left = rc.alloc_image_handle();
        rc.set_image_rgba8(trim_left, 1, 1, vec![0, 0, 0, 255], true);
        self.state.trim_left_handle.set(trim_left);
        let trim_right = rc.alloc_image_handle();
        rc.set_image_rgba8(trim_right, 1, 1, vec![0, 0, 0, 255], true);
        self.state.trim_right_handle.set(trim_right);
        *self.render_ctx.borrow_mut() = Some(rc.clone());
    }

    pub fn dispatch_project(&self, cmd: ProjectCommand) {
        let _ = self.cmd_tx.send(BackendCommand::Project(cmd));
    }
    pub fn dispatch_edit(&self, cmd: EditCommand) {
        let _ = self.cmd_tx.send(BackendCommand::Edit {
            cmd: Box::new(cmd),
            label: String::new(),
        });
    }
    /// Dispatch with a gesture label so consecutive same-label edits
    /// (slider ticks, keystrokes) fold into one undo step.
    pub fn dispatch_edit_labeled(&self, label: impl Into<String>, cmd: EditCommand) {
        let _ = self.cmd_tx.send(BackendCommand::Edit {
            cmd: Box::new(cmd),
            label: label.into(),
        });
    }
    pub fn dispatch_asset(&self, cmd: AssetCommand) {
        let _ = self.cmd_tx.send(BackendCommand::Asset(cmd));
    }
    /// Preview-axis hover audio: seek+play the audio at the axis time so
    /// scrubbing the timeline is audible. Throttled to 40 ms axis steps and
    /// suppressed while the transport is already playing.
    pub fn axis_audio_hover(&self, us: i64) {
        *self.state.axis_last_move.borrow_mut() = Some(web_time::Instant::now());
        if self.state.playback_state.get() == "Playing" && !self.state.axis_burst.get() {
            return;
        }
        if self.state.axis_burst.get()
            && let Some(prev) = self.state.preview_axis_us.get()
            && (us - prev).abs() < 40_000
        {
            return;
        }
        if !self.state.axis_burst.get() {
            self.state
                .axis_burst_restore_us
                .set(self.state.playhead.get().0);
            self.state.axis_burst.set(true);
        }
        self.dispatch_playback(PlaybackCommand::Seek {
            timestamp: Timestamp(us),
        });
        self.dispatch_playback(PlaybackCommand::Play);
    }

    /// Stop the burst when hover motion has been still for a while.
    pub fn axis_burst_watchdog(&self) {
        if !self.state.axis_burst.get() {
            return;
        }
        let stale = self
            .state
            .axis_last_move
            .borrow()
            .is_some_and(|t| t.elapsed() > std::time::Duration::from_millis(500));
        if stale {
            self.axis_leave();
        }
    }

    /// Preview-axis pointer left: stop the burst and restore the playhead.
    pub fn axis_leave(&self) {
        *self.state.axis_last_move.borrow_mut() = None;
        self.state.preview_axis_us.set(None);
        if self.state.axis_burst.get() {
            self.state.axis_burst.set(false);
            self.dispatch_playback(PlaybackCommand::Pause);
            self.dispatch_playback(PlaybackCommand::Seek {
                timestamp: Timestamp(self.state.axis_burst_restore_us.get()),
            });
        }
    }

    pub fn dispatch_playback(&self, cmd: PlaybackCommand) {
        let _ = self.cmd_tx.send(BackendCommand::Playback(cmd));
    }
    /// Run an engine command by id. Used where a UI action is really an
    /// engine command (adding a caption file, say): the backend runs it on its
    /// own thread and reports the result in the status line.
    pub fn run_engine_command(&self, id: &str, params: serde_json::Value) {
        use snapshort_usecases::SessionCommand;
        let _ = self.cmd_tx.send(SessionCommand::RunJson {
            id: id.to_string(),
            params,
        });
    }

    /// Set the editor selection (clips and/or tracks) from the UI.
    pub fn dispatch_selection(&self, clips: Vec<ClipId>, tracks: Vec<TrackId>) {
        let _ = self.cmd_tx.send(BackendCommand::Select { clips, tracks });
    }
    pub fn dispatch_render(&self, cmd: RenderCommand) {
        let _ = self.cmd_tx.send(BackendCommand::Render(cmd));
    }
    pub fn dispatch_preview(&self, cmd: PreviewCommand) {
        let _ = self.cmd_tx.send(BackendCommand::Preview(cmd));
    }
    pub fn dispatch_undo(&self) {
        let _ = self.cmd_tx.send(BackendCommand::Undo);
    }
    pub fn dispatch_redo(&self) {
        let _ = self.cmd_tx.send(BackendCommand::Redo);
    }

    pub fn open_clip_menu(
        &self,
        window_pos: repose_core::Vec2,
        clip_id: ClipId,
        track_id: TrackId,
    ) {
        self.state.clip_menu.open_at_window(window_pos);
        self.state.clip_menu_target.set(Some((clip_id, track_id)));
    }

    pub fn open_track_menu(&self, window_pos: repose_core::Vec2, track_id: TrackId) {
        self.state.track_menu.open_at_window(window_pos);
        self.state.track_menu_target.set(Some(track_id));
    }

    pub fn open_add_track_menu(&self, window_pos: repose_core::Vec2) {
        self.state.add_track_menu.open_at_window(window_pos);
    }

    pub fn copy_selected_clip(&self) {
        if let Some(clip_id) = self.state.selected_clip_id.get() {
            if let Some(timeline) = self.state.timeline.get() {
                let found = timeline.tracks.iter().find_map(|t| t.clip_by_id(clip_id));
                if let Some(clip) = found {
                    *self.clipboard.borrow_mut() = Some(ClipboardContent { clip: clip.clone() });
                    self.state.status_msg.set("Clip copied".into());
                }
            }
        } else {
            self.state.status_msg.set("No clip selected".into());
        }
    }

    pub fn cut_selected_clip(&self) {
        if let Some(clip_id) = self.state.selected_clip_id.get() {
            if let Some(timeline) = self.state.timeline.get() {
                let found = timeline.tracks.iter().find_map(|t| t.clip_by_id(clip_id));
                if let Some(clip) = found {
                    *self.clipboard.borrow_mut() = Some(ClipboardContent { clip: clip.clone() });
                    self.dispatch_edit(EditCommand::RemoveClip { clip_id });
                    self.state.selected_clip_id.set(None);
                    self.state.status_msg.set("Clip cut".into());
                }
            }
        } else {
            self.state.status_msg.set("No clip selected".into());
        }
    }

    pub fn paste_clip(&self) {
        let clipboard = self.clipboard.borrow();
        if let Some(content) = clipboard.as_ref() {
            let playhead = self.state.playhead.get();
            let mut clip = content.clip.clone();
            clip.timeline_start = playhead;
            // Use a new clip ID to avoid conflicts.
            clip.id = ClipId::new();
            self.add_clip_to_preferred_track(clip);
            self.state.status_msg.set("Clip pasted".into());
        } else {
            self.state.status_msg.set("Clipboard is empty".into());
        }
    }

    pub fn has_clipboard(&self) -> bool {
        self.clipboard.borrow().is_some()
    }

    /// Place a clip on the preferred track for its kind (first unlocked track
    /// of the matching kind). When no such track exists, auto-create one and
    /// place the clip as soon as it appears (`pending_clip_add`).
    pub fn add_clip_to_preferred_track(&self, clip: Clip) {
        let Some(timeline) = self.state.timeline.get() else {
            return;
        };
        let kind = crate::views::timeline::track_kind_for_clip(&clip);
        if let Some(track_id) = crate::views::timeline::preferred_track_for_kind(&timeline, kind) {
            // Linkage on: a video asset with sound lands as a split twin
            // (video + audio clips sharing source and timeline start).
            if self.state.timeline_linkage.get() && matches!(clip.kind, ClipKind::Video(_)) {
                if let Some((audio_track_id, twin)) = self.audio_twin_for(&timeline, &clip) {
                    crate::views::timeline::geometry::dispatch_batch(
                        self,
                        "Add clip",
                        vec![
                            EditCommand::AddClip {
                                track_id,
                                clip: clip.clone(),
                            },
                            EditCommand::AddClip {
                                track_id: audio_track_id,
                                clip: twin,
                            },
                        ],
                    );
                    return;
                }
            }
            self.dispatch_edit(EditCommand::AddClip { track_id, clip });
            return;
        }
        self.state
            .pending_clip_add
            .set(Some(PendingClipAdd { kind, clip }));
        let name = crate::views::timeline::next_track_name(&timeline, kind);
        self.dispatch_edit(EditCommand::AddTrack {
            kind,
            name,
            track_id: None,
        });
    }

    fn selected_clip_and_timeline(&self) -> Option<(ClipId, miniter_domain::Timeline)> {
        let clip_id = self.state.selected_clip_id.get()?;
        let timeline = self.state.timeline.get()?;
        Some((clip_id, timeline))
    }

    /// Delete the selected clip; with `ripple` the lane closes up behind it
    /// (Concat's magnetic delete; Shift+Delete always ripples).
    /// The linked twin of `clip_id` when linkage is on.
    pub fn linked_twin_id(&self, clip_id: ClipId) -> Option<ClipId> {
        if !self.state.timeline_linkage.get() {
            return None;
        }
        let timeline = self.state.timeline.get()?;
        crate::views::timeline::geometry::linked_twin(&timeline, clip_id)
    }

    pub fn delete_selected_clip(&self, ripple: bool) {
        let Some((clip_id, timeline)) = self.selected_clip_and_timeline() else {
            self.state.status_msg.set("No clip selected".into());
            return;
        };
        let twin_id = crate::views::timeline::geometry::linked_twin(&timeline, clip_id)
            .filter(|_| self.state.timeline_linkage.get());
        let mut cmds = if ripple {
            match crate::views::timeline::geometry::ripple_delete_commands(&timeline, clip_id) {
                Some(cmds) => cmds,
                None => return,
            }
        } else {
            vec![EditCommand::RemoveClip { clip_id }]
        };
        if let Some(twin_id) = twin_id {
            if ripple {
                if let Some(twin_cmds) =
                    crate::views::timeline::geometry::ripple_delete_commands(&timeline, twin_id)
                {
                    cmds.extend(twin_cmds);
                }
            } else {
                cmds.push(EditCommand::RemoveClip {
                    clip_id: twin_id,
                });
            }
        }
        crate::views::timeline::geometry::dispatch_batch(
            self,
            if ripple { "Ripple delete" } else { "Delete" },
            cmds,
        );
        self.state.selected_clip_id.set(None);
    }

    pub fn delete_left_of_playhead(&self, ripple: bool) {
        let Some((clip_id, timeline)) = self.selected_clip_and_timeline() else {
            self.state.status_msg.set("No clip selected".into());
            return;
        };
        let at_us = self.state.playhead.get().0;
        let Some(cmds) =
            crate::views::timeline::geometry::delete_left_commands(&timeline, clip_id, at_us, ripple)
        else {
            return;
        };
        if cmds.is_empty() {
            self.state
                .status_msg
                .set("Nothing left of the playhead in this clip".into());
            return;
        }
        let removed = matches!(cmds.first(), Some(EditCommand::RemoveClip { .. }));
        let mut cmds = cmds;
        if self.state.timeline_linkage.get()
            && let Some(twin_id) =
                crate::views::timeline::geometry::linked_twin(&timeline, clip_id)
            && let Some(twin_cmds) = crate::views::timeline::geometry::delete_left_commands(
                &timeline,
                twin_id,
                at_us,
                ripple,
            )
        {
            cmds.extend(twin_cmds);
        }
        crate::views::timeline::geometry::dispatch_batch(self, "Delete left", cmds);
        if removed {
            self.state.selected_clip_id.set(None);
        }
    }

    pub fn delete_right_of_playhead(&self, ripple: bool) {
        let Some((clip_id, timeline)) = self.selected_clip_and_timeline() else {
            self.state.status_msg.set("No clip selected".into());
            return;
        };
        let at_us = self.state.playhead.get().0;
        let Some(cmds) = crate::views::timeline::geometry::delete_right_commands(
            &timeline,
            clip_id,
            at_us,
            ripple,
        ) else {
            return;
        };
        if cmds.is_empty() {
            self.state
                .status_msg
                .set("Nothing right of the playhead in this clip".into());
            return;
        }
        let removed = matches!(cmds.first(), Some(EditCommand::RemoveClip { .. }));
        let mut cmds = cmds;
        if self.state.timeline_linkage.get()
            && let Some(twin_id) =
                crate::views::timeline::geometry::linked_twin(&timeline, clip_id)
            && let Some(twin_cmds) = crate::views::timeline::geometry::delete_right_commands(
                &timeline,
                twin_id,
                at_us,
                ripple,
            )
        {
            cmds.extend(twin_cmds);
        }
        crate::views::timeline::geometry::dispatch_batch(self, "Delete right", cmds);
        if removed {
            self.state.selected_clip_id.set(None);
        }
    }

    fn playhead_track(&self, timeline: &miniter_domain::Timeline) -> Option<usize> {
        if let Some(target_id) = self.state.target_track_id.get()
            && let Some(idx) = timeline.tracks.iter().position(|t| t.id == target_id)
        {
            return Some(idx);
        }
        let playhead = self.state.playhead.get().0;
        if let Some(sel) = self.state.selected_clip_id.get()
            && let Some(idx) = timeline
                .tracks
                .iter()
                .position(|t| t.clip_by_id(sel).is_some())
        {
            return Some(idx);
        }
        timeline.tracks.iter().position(|t| {
            t.clips
                .iter()
                .any(|c| playhead >= c.timeline_start.0 && playhead < c.timeline_end().0)
        })
    }

    pub fn select_at_playhead(&self) {
        let Some(timeline) = self.state.timeline.get() else {
            return;
        };
        let playhead = self.state.playhead.get().0;
        let found = timeline.tracks.iter().find_map(|t| {
            t.clips
                .iter()
                .find(|c| playhead >= c.timeline_start.0 && playhead < c.timeline_end().0)
        });
        match found {
            Some(clip) => {
                self.state.selected_clip_id.set(Some(clip.id));
                self.state.status_msg.set(format!(
                    "Selected {}",
                    crate::views::timeline::geometry::clip_label(clip)
                ));
            }
            None => self
                .state
                .status_msg
                .set("No clip at the playhead".into()),
        }
    }

    pub fn select_adjacent_clip(&self, forward: bool) {
        let Some(timeline) = self.state.timeline.get() else {
            return;
        };
        let Some(track_idx) = self.playhead_track(&timeline) else {
            return;
        };
        let track = &timeline.tracks[track_idx];
        let mut clips: Vec<_> = track.clips.iter().collect();
        clips.sort_by_key(|c| c.timeline_start.0);
        let current_start = self
            .state
            .selected_clip_id
            .get()
            .and_then(|id| clips.iter().find(|c| c.id == id).map(|c| c.timeline_start.0))
            .unwrap_or(self.state.playhead.get().0);
        let target = if forward {
            clips
                .iter()
                .find(|c| c.timeline_start.0 > current_start)
                .or_else(|| clips.last())
        } else {
            clips
                .iter()
                .rev()
                .find(|c| c.timeline_start.0 < current_start)
                .or_else(|| clips.first())
        };
        match target {
            Some(clip) => {
                self.state.selected_clip_id.set(Some(clip.id));
                self.state.status_msg.set(format!(
                    "Selected {}",
                    crate::views::timeline::geometry::clip_label(clip)
                ));
            }
            None => self.state.status_msg.set("No clips on this track".into()),
        }
    }

    /// FilmCraft/Premiere "extend edit to playhead": move the nearest edit
    /// point before (`forward == false`, Shift+Q) or after (`true`, Shift+W)
    /// the playhead to the playhead, rippling the track behind it.
    pub fn extend_edit_to_playhead(&self, forward: bool) {
        let Some(timeline) = self.state.timeline.get() else {
            return;
        };
        let playhead = self.state.playhead.get().0;
        let Some(track_idx) = self.playhead_track(&timeline) else {
            self.state
                .status_msg
                .set("No clip at the playhead".into());
            return;
        };
        let track = &timeline.tracks[track_idx];
        let mut boundaries: Vec<(i64, ClipId, bool)> = Vec::new();
        for c in &track.clips {
            boundaries.push((c.timeline_start.0, c.id, true));
            boundaries.push((c.timeline_end().0, c.id, false));
        }
        let target = if forward {
            boundaries
                .iter()
                .filter(|(t, _, _)| *t > playhead)
                .min_by_key(|b| b.0)
        } else {
            boundaries
                .iter()
                .filter(|(t, _, _)| *t < playhead)
                .max_by_key(|b| b.0)
        };
        let Some(&(boundary_us, clip_id, is_start)) = target else {
            self.state.status_msg.set(
                if forward {
                    "No next edit point".into()
                } else {
                    "No previous edit point".into()
                },
            );
            return;
        };
        let Some(clip) = track.clips.iter().find(|c| c.id == clip_id).cloned() else {
            return;
        };
        let delta_us = playhead - boundary_us;
        if delta_us == 0 {
            return;
        }
        let twin = if self.state.timeline_linkage.get() {
            crate::views::timeline::geometry::linked_twin(&timeline, clip_id)
                .and_then(|tid| timeline.tracks.iter().find_map(|t| t.clip_by_id(tid)).cloned())
        } else {
            None
        };
        let mut cmds: Vec<EditCommand> = Vec::new();
        if is_start {
            let speed = clip.speed.max(0.01);
            let max_extend_left_us =
                miniter_domain::time::unscale_us_round(clip.source_start.as_micros(), speed);
            let min_start_us = (clip.timeline_start.0 - max_extend_left_us).max(0);
            let new_start_us = playhead.clamp(min_start_us, clip.timeline_end().0.saturating_sub(1));
            let applied_delta = new_start_us - clip.timeline_start.0;
            if applied_delta == 0 {
                return;
            }
            let new_source_start = miniter_domain::MediaDuration::from_micros(
                (clip.source_start.as_micros()
                    + miniter_domain::time::scale_us_round(applied_delta, speed))
                .max(0),
            );
            let Some(mut built) = crate::views::timeline::geometry::ripple_trim_start_commands(
                &timeline,
                clip_id,
                new_start_us,
                new_source_start.as_micros(),
            ) else {
                return;
            };
            cmds.append(&mut built);
            if let Some(twin) = twin {
                let twin_speed = twin.speed.max(0.01);
                cmds.push(EditCommand::TrimClipStart {
                    clip_id: twin.id,
                    new_start: miniter_domain::Timestamp(
                        (twin.timeline_start.0 + applied_delta).max(0),
                    ),
                    new_source_start: miniter_domain::MediaDuration::from_micros(
                        (twin.source_start.as_micros()
                            + miniter_domain::time::scale_us_round(applied_delta, twin_speed))
                        .max(0),
                    ),
                });
            }
        } else {
            let new_duration_us = (playhead - clip.timeline_start.0).max(1);
            if new_duration_us == clip.timeline_duration.as_micros() {
                return;
            }
            let Some(mut built) = crate::views::timeline::geometry::ripple_trim_end_commands(
                &timeline,
                clip_id,
                new_duration_us,
            ) else {
                return;
            };
            cmds.append(&mut built);
            if let Some(twin) = twin {
                cmds.push(EditCommand::TrimClipEnd {
                    clip_id: twin.id,
                    new_duration: miniter_domain::MediaDuration::from_micros(
                        (twin.timeline_duration.as_micros() + delta_us).max(1),
                    ),
                });
            }
        }
        if !cmds.is_empty() {
            let dynamic = self.state.shuttle_rate.get() != 0
                || self.state.playback_state.get() == "Playing";
            if dynamic {
                crate::views::timeline::geometry::dispatch_batch_labeled(
                    self,
                    "Dynamic trim",
                    cmds,
                );
            } else {
                crate::views::timeline::geometry::dispatch_batch(
                    self,
                    "Extend edit to playhead",
                    cmds,
                );
            }
        }
    }

    pub fn set_source_point(&self, is_in: bool) {
        let assets = self.state.assets.get();
        let Some(asset) = assets
            .iter()
            .find(|a| Some(a.id) == self.state.selected_asset_id.get())
        else {
            self.state
                .status_msg
                .set("Select an asset in the Source Monitor first".into());
            return;
        };
        let duration_us = asset
            .media_info
            .as_ref()
            .map(|m| m.duration_ms as i64 * 1000)
            .unwrap_or(0);
        if duration_us <= 0 {
            self.state
                .status_msg
                .set("Asset has no duration to mark".into());
            return;
        }
        let pos_us = self.state.source_position_us.get().clamp(0, duration_us);
        self.state.source_range_asset.set(Some(asset.id));
        if is_in {
            if self
                .state
                .source_out_us
                .get()
                .is_some_and(|out| out <= pos_us)
            {
                self.state.source_out_us.set(None);
            }
            self.state.source_in_us.set(Some(pos_us));
        } else {
            if self
                .state
                .source_in_us
                .get()
                .is_some_and(|in_us| in_us >= pos_us)
            {
                self.state.source_in_us.set(None);
            }
            self.state.source_out_us.set(Some(pos_us));
        }
        self.state.status_msg.set(format!(
            "Source {} {}",
            if is_in { "In" } else { "Out" },
            crate::views::timeline::geometry::format_ruler_time(pos_us)
        ));
    }

    pub fn clear_source_range(&self) {
        self.state.source_in_us.set(None);
        self.state.source_out_us.set(None);
        self.state.source_range_asset.set(None);
        self.state.status_msg.set("Source range cleared".into());
    }

    pub fn resolved_source_range(&self, duration_us: i64) -> (i64, i64) {
        if duration_us <= 0
            || self.state.source_range_asset.get() != self.state.selected_asset_id.get()
        {
            return (0, duration_us.max(0));
        }
        let in_us = self
            .state
            .source_in_us
            .get()
            .unwrap_or(0)
            .clamp(0, duration_us);
        let out_us = self
            .state
            .source_out_us
            .get()
            .unwrap_or(duration_us)
            .clamp(in_us, duration_us);
        (in_us, out_us)
    }

    pub fn insert_overwrite_clip(&self, clip: Clip, overwrite: bool) {
        let Some(timeline) = self.state.timeline.get() else {
            self.state.status_msg.set("No project loaded".into());
            return;
        };
        let kind = crate::views::timeline::track_kind_for_clip(&clip);
        let targeted = self
            .state
            .target_track_id
            .get()
            .filter(|id| {
                timeline
                    .tracks
                    .iter()
                    .any(|t| t.id == *id && t.kind == kind && !t.locked)
            });
        let Some(track_id) = targeted
            .or_else(|| crate::views::timeline::preferred_track_for_kind(&timeline, kind))
        else {
            let clip_id = clip.id;
            self.add_clip_to_preferred_track(clip);
            self.state.selected_clip_id.set(Some(clip_id));
            self.state.status_msg.set(
                if overwrite {
                    "Source range placed at the playhead".into()
                } else {
                    "Source range inserted at the playhead".into()
                },
            );
            return;
        };
        let at_us = clip.timeline_start.0;
        let len_us = clip.timeline_duration.as_micros();
        if len_us <= 0 {
            self.state
                .status_msg
                .set("Source range is empty".into());
            return;
        }
        let twin = if self.state.timeline_linkage.get() {
            self.audio_twin_for(&timeline, &clip)
        } else {
            None
        };
        let build = |timeline: &miniter_domain::Timeline, target: TrackId| {
            if overwrite {
                crate::views::timeline::geometry::overwrite_commands(timeline, target, at_us, len_us)
            } else {
                crate::views::timeline::geometry::insert_commands(timeline, target, at_us, len_us)
            }
        };
        let Some(mut cmds) = build(&timeline, track_id) else {
            self.state
                .status_msg
                .set("Target track is locked".into());
            return;
        };
        cmds.push(EditCommand::AddClip {
            track_id,
            clip: clip.clone(),
        });
        if let Some((audio_track_id, twin_clip)) = twin {
            let Some(mut twin_cmds) = build(&timeline, audio_track_id) else {
                self.state
                    .status_msg
                    .set("Target audio track is locked".into());
                return;
            };
            twin_cmds.push(EditCommand::AddClip {
                track_id: audio_track_id,
                clip: twin_clip,
            });
            cmds.extend(twin_cmds);
        }
        let clip_id = clip.id;
        crate::views::timeline::geometry::dispatch_batch(
            self,
            if overwrite {
                "Overwrite source range"
            } else {
                "Insert source range"
            },
            cmds,
        );
        self.state.selected_clip_id.set(Some(clip_id));
        self.state.status_msg.set(
            if overwrite {
                format!(
                    "Overwrote {} at {}",
                    crate::views::timeline::geometry::clip_label(&clip),
                    crate::views::timeline::geometry::format_ruler_time(at_us)
                )
            } else {
                format!(
                    "Inserted {} at {}",
                    crate::views::timeline::geometry::clip_label(&clip),
                    crate::views::timeline::geometry::format_ruler_time(at_us)
                )
            },
        );
    }

    pub fn toggle_target_track(&self, index1: usize) {
        let Some(timeline) = self.state.timeline.get() else {
            return;
        };
        let Some(track) = timeline.tracks.get(index1.saturating_sub(1)) else {
            self.state
                .status_msg
                .set(format!("No track {index1}"));
            return;
        };
        self.toggle_target_id(track.id, &track.name);
    }

    pub fn toggle_target_id(&self, track_id: TrackId, name: &str) {
        if self.state.target_track_id.get() == Some(track_id) {
            self.state.target_track_id.set(None);
            self.state.status_msg.set("Track targeting cleared".into());
        } else {
            self.state.target_track_id.set(Some(track_id));
            self.state.status_msg.set(format!("Target: {name}"));
        }
    }

    pub fn clear_target(&self) {
        self.state.target_track_id.set(None);
        self.state.status_msg.set("Track targeting cleared".into());
    }

    pub fn clip_edge_us(&self, end: bool) -> i64 {
        let Some(timeline) = self.state.timeline.get() else {
            return 0;
        };
        let fallback = if end { timeline.duration_end().0 } else { 0 };
        let Some(clip_id) = self.state.selected_clip_id.get() else {
            return fallback;
        };
        timeline
            .tracks
            .iter()
            .find_map(|t| t.clip_by_id(clip_id))
            .map(|c| if end { c.timeline_end().0 } else { c.timeline_start.0 })
            .unwrap_or(fallback)
    }

    pub fn seek_playhead_us(&self, us: i64) {
        let target = Timestamp(us.max(0));
        self.state.playhead.set(target);
        self.dispatch_playback(PlaybackCommand::Seek { timestamp: target });
        self.state
            .status_msg
            .set(format!("Playhead: {}", target.0));
    }

    pub fn close_gap_at_playhead(&self) {
        let Some(timeline) = self.state.timeline.get() else {
            return;
        };
        let at_us = self.state.playhead.get().0;
        let Some(track_idx) = self.playhead_track(&timeline) else {
            self.state.status_msg.set("No track at the playhead".into());
            return;
        };
        let track_id = timeline.tracks[track_idx].id;
        let Some(mut cmds) = crate::views::timeline::geometry::close_gap_commands(
            &timeline,
            track_id,
            at_us,
        ) else {
            self.state.status_msg.set("No gap at the playhead".into());
            return;
        };
        if self.state.timeline_linkage.get() {
            let follower = timeline.tracks[track_idx]
                .clips
                .iter()
                .filter(|c| c.timeline_start.0 > at_us)
                .min_by_key(|c| c.timeline_start.0);
            if let Some(clip) = follower
                && let Some(twin_id) =
                    crate::views::timeline::geometry::linked_twin(&timeline, clip.id)
                && let Some(twin_track) = timeline
                    .tracks
                    .iter()
                    .find(|t| t.clip_by_id(twin_id).is_some())
                && let Some(mut twin_cmds) =
                    crate::views::timeline::geometry::close_gap_commands(
                        &timeline,
                        twin_track.id,
                        at_us,
                    )
            {
                cmds.append(&mut twin_cmds);
            }
        }
        crate::views::timeline::geometry::dispatch_batch(self, "Close gap", cmds);
        self.state.status_msg.set("Gap closed".into());
    }

    pub fn trim_context(&self) -> Option<(i64, String, Option<Clip>, Option<Clip>)> {
        let timeline = self.state.timeline.get()?;
        let track_idx = self.playhead_track(&timeline)?;
        let track = &timeline.tracks[track_idx];
        if track.clips.is_empty() {
            return None;
        }
        let mut boundaries: Vec<i64> = Vec::new();
        for clip in &track.clips {
            boundaries.push(clip.timeline_start.0);
            boundaries.push(clip.timeline_end().0);
        }
        boundaries.sort_unstable();
        boundaries.dedup();
        let playhead = self.state.playhead.get().0;
        let boundary = boundaries
            .iter()
            .rev()
            .find(|&&b| b <= playhead)
            .copied()
            .or_else(|| boundaries.first().copied())?;
        let left = track
            .clips
            .iter()
            .find(|c| c.timeline_end().0 == boundary)
            .cloned();
        let right = track
            .clips
            .iter()
            .find(|c| c.timeline_start.0 == boundary)
            .cloned();
        Some((boundary, track.name.clone(), left, right))
    }

    pub fn seek_trim_edit(&self, forward: bool) {
        let Some((boundary, _, _, _)) = self.trim_context() else {
            return;
        };
        let Some(timeline) = self.state.timeline.get() else {
            return;
        };
        let Some(track_idx) = self.playhead_track(&timeline) else {
            return;
        };
        let mut boundaries: Vec<i64> = Vec::new();
        for clip in &timeline.tracks[track_idx].clips {
            boundaries.push(clip.timeline_start.0);
            boundaries.push(clip.timeline_end().0);
        }
        boundaries.sort_unstable();
        boundaries.dedup();
        let target = if forward {
            boundaries.into_iter().find(|&b| b > boundary)
        } else {
            boundaries.into_iter().rev().find(|&b| b < boundary)
        };
        if let Some(us) = target {
            self.seek_playhead_us(us);
        }
    }

    pub fn lift_extract_range(&self, ripple: bool) {
        let (Some(from_us), Some(to_us)) = (
            self.state.export_in_us.get(),
            self.state.export_out_us.get(),
        ) else {
            self.state
                .status_msg
                .set("Mark In and Out first (I/O)".into());
            return;
        };
        if to_us <= from_us {
            self.state
                .status_msg
                .set("Range Out must be after In".into());
            return;
        }
        let Some(timeline) = self.state.timeline.get() else {
            return;
        };
        let Some(track_idx) = self.playhead_track(&timeline) else {
            self.state.status_msg.set("No clip at the playhead".into());
            return;
        };
        let track_id = timeline.tracks[track_idx].id;
        let Some(mut cmds) = crate::views::timeline::geometry::range_remove_commands(
            &timeline,
            track_id,
            from_us,
            to_us,
            ripple,
        ) else {
            self.state.status_msg.set("Target track is locked".into());
            return;
        };
        if self.state.timeline_linkage.get() {
            let overlapped = timeline.tracks[track_idx]
                .clips
                .iter()
                .find(|c| c.timeline_start.0 < to_us && c.timeline_end().0 > from_us);
            if let Some(clip) = overlapped
                && let Some(twin_id) =
                    crate::views::timeline::geometry::linked_twin(&timeline, clip.id)
                && let Some(twin_track) = timeline
                    .tracks
                    .iter()
                    .find(|t| t.clip_by_id(twin_id).is_some())
            {
                let Some(mut twin_cmds) =
                    crate::views::timeline::geometry::range_remove_commands(
                        &timeline,
                        twin_track.id,
                        from_us,
                        to_us,
                        ripple,
                    )
                else {
                    self.state
                        .status_msg
                        .set("Target audio track is locked".into());
                    return;
                };
                cmds.append(&mut twin_cmds);
            }
        }
        crate::views::timeline::geometry::dispatch_batch(
            self,
            if ripple {
                "Extract range"
            } else {
                "Lift range"
            },
            cmds,
        );
        self.state.status_msg.set(
            if ripple {
                format!(
                    "Extracted {}–{}",
                    crate::views::timeline::geometry::format_ruler_time(from_us),
                    crate::views::timeline::geometry::format_ruler_time(to_us)
                )
            } else {
                format!(
                    "Lifted {}–{} (gap left)",
                    crate::views::timeline::geometry::format_ruler_time(from_us),
                    crate::views::timeline::geometry::format_ruler_time(to_us)
                )
            },
        );
    }

    pub fn paste_insert(&self) {
        let clipboard = self.clipboard.borrow();
        let Some(content) = clipboard.as_ref() else {
            self.state.status_msg.set("Clipboard is empty".into());
            return;
        };
        let mut clip = content.clip.clone();
        clip.id = ClipId::new();
        clip.timeline_start = self.state.playhead.get();
        self.insert_overwrite_clip(clip, false);
    }

    pub fn split_all_at_playhead(&self) {
        let Some(timeline) = self.state.timeline.get() else {
            return;
        };
        let at = self.state.playhead.get();
        let target_id = self.state.target_track_id.get();
        let mut cmds: Vec<EditCommand> = Vec::new();
        for track in &timeline.tracks {
            if track.locked || target_id.is_some_and(|t| t != track.id) {
                continue;
            }
            for clip in &track.clips {
                if matches!(clip.kind, ClipKind::Video(_) | ClipKind::Audio(_))
                    && at.0 > clip.timeline_start.0
                    && at.0 < clip.timeline_end().0
                {
                    cmds.push(EditCommand::SplitClip {
                        clip_id: clip.id,
                        at,
                        new_clip_id: ClipId::new(),
                    });
                }
            }
        }
        if cmds.is_empty() {
            self.state
                .status_msg
                .set("No clip under the playhead to split".into());
            return;
        }
        let count = cmds.len();
        crate::views::timeline::geometry::dispatch_batch(self, "Add edit", cmds);
        self.state
            .status_msg
            .set(format!("Add edit at the playhead ({count} track(s))"));
    }

    pub fn adjust_clip_volume_db(&self, db: f32) {
        let Some(clip_id) = self.state.selected_clip_id.get() else {
            self.state.status_msg.set("No clip selected".into());
            return;
        };
        let Some(timeline) = self.state.timeline.get() else {
            return;
        };
        let Some(clip) = timeline
            .tracks
            .iter()
            .find_map(|t| t.clip_by_id(clip_id))
        else {
            return;
        };
        let factor = 10f32.powf(db / 20.0);
        let mut cmds = vec![EditCommand::SetClipVolume {
            clip_id,
            volume: (clip.volume * factor).clamp(0.0, 2.0),
        }];
        if self.state.timeline_linkage.get()
            && let Some(twin_id) =
                crate::views::timeline::geometry::linked_twin(&timeline, clip_id)
            && let Some(twin) = timeline.tracks.iter().find_map(|t| t.clip_by_id(twin_id))
        {
            cmds.push(EditCommand::SetClipVolume {
                clip_id: twin_id,
                volume: (twin.volume * factor).clamp(0.0, 2.0),
            });
        }
        if cmds.len() == 1 {
            self.dispatch_edit_labeled("Volume", cmds.remove(0));
        } else {
            crate::views::timeline::geometry::dispatch_batch(self, "Volume", cmds);
        }
        self.state
            .status_msg
            .set(format!("Volume {db:+.0} dB"));
    }

    pub fn has_attributes(&self) -> bool {
        self.attributes_clipboard.borrow().is_some()
    }

    pub fn copy_attributes(&self) {
        let Some((clip_id, timeline)) = self.selected_clip_and_timeline() else {
            self.state.status_msg.set("No clip selected".into());
            return;
        };
        let Some(clip) = timeline.tracks.iter().find_map(|t| t.clip_by_id(clip_id)) else {
            return;
        };
        let (video_filters, audio_filters, has_video, has_audio) = match &clip.kind {
            ClipKind::Video(v) => (v.filters.clone(), v.audio_filters.clone(), true, true),
            ClipKind::Audio(a) => (Vec::new(), a.filters.clone(), false, true),
            ClipKind::Adjustment(adj) => (adj.filters.clone(), Vec::new(), true, false),
            _ => (Vec::new(), Vec::new(), false, false),
        };
        *self.attributes_clipboard.borrow_mut() = Some(ClipAttributes {
            blend_mode: clip.blend_mode,
            volume: clip.volume,
            opacity: clip.opacity,
            speed: clip.speed,
            video_filters,
            audio_filters,
            has_video_filters: has_video,
            has_audio_filters: has_audio,
        });
        self.state.status_msg.set("Attributes copied".into());
    }

    pub fn paste_attributes(&self) {
        let Some(snap) = self.attributes_clipboard.borrow().clone() else {
            self.state.status_msg.set("No attributes copied".into());
            return;
        };
        let Some((clip_id, timeline)) = self.selected_clip_and_timeline() else {
            self.state.status_msg.set("No clip selected".into());
            return;
        };
        let Some(clip) = timeline.tracks.iter().find_map(|t| t.clip_by_id(clip_id)) else {
            return;
        };
        let mut cmds: Vec<EditCommand> = vec![
            EditCommand::SetClipBlendMode {
                clip_id,
                blend_mode: snap.blend_mode,
            },
            EditCommand::SetClipVolume {
                clip_id,
                volume: snap.volume,
            },
            EditCommand::SetClipOpacity {
                clip_id,
                opacity: snap.opacity,
            },
        ];
        let mut speed_note = "";
        if matches!(clip.kind, ClipKind::Video(_) | ClipKind::Audio(_))
            && (snap.speed - clip.speed).abs() > f64::EPSILON
        {
            let src_len = clip.source_end.as_micros() - clip.source_start.as_micros();
            let new_dur =
                miniter_domain::time::unscale_us_round(src_len, snap.speed.max(0.01)).max(1);
            let new_end = clip.timeline_start.0 + new_dur;
            let overlaps = timeline
                .tracks
                .iter()
                .find(|t| t.clip_by_id(clip_id).is_some())
                .map(|t| {
                    t.clips.iter().any(|other| {
                        other.id != clip_id
                            && new_end > other.timeline_start.0
                            && clip.timeline_start.0 < other.timeline_end().0
                    })
                })
                .unwrap_or(false);
            if overlaps {
                speed_note = " (speed skipped: no room)";
            } else {
                cmds.push(EditCommand::SetClipSpeed {
                    clip_id,
                    speed: snap.speed,
                });
            }
        }
        match &clip.kind {
            ClipKind::Video(v) => {
                if snap.has_video_filters {
                    for index in (0..v.filters.len()).rev() {
                        cmds.push(EditCommand::RemoveVideoFilter { clip_id, index });
                    }
                    for (i, filter) in snap.video_filters.iter().enumerate() {
                        cmds.push(EditCommand::AddVideoFilter {
                            clip_id,
                            filter: filter.clone(),
                            index: Some(i),
                        });
                    }
                }
                if snap.has_audio_filters {
                    for index in (0..v.audio_filters.len()).rev() {
                        cmds.push(EditCommand::RemoveAudioFilter { clip_id, index });
                    }
                    for (i, filter) in snap.audio_filters.iter().enumerate() {
                        cmds.push(EditCommand::AddAudioFilter {
                            clip_id,
                            filter: filter.clone(),
                            index: Some(i),
                        });
                    }
                }
            }
            ClipKind::Audio(a) => {
                if snap.has_audio_filters {
                    for index in (0..a.filters.len()).rev() {
                        cmds.push(EditCommand::RemoveAudioFilter { clip_id, index });
                    }
                    for (i, filter) in snap.audio_filters.iter().enumerate() {
                        cmds.push(EditCommand::AddAudioFilter {
                            clip_id,
                            filter: filter.clone(),
                            index: Some(i),
                        });
                    }
                }
            }
            ClipKind::Adjustment(adj) => {
                if snap.has_video_filters {
                    for index in (0..adj.filters.len()).rev() {
                        cmds.push(EditCommand::RemoveVideoFilter { clip_id, index });
                    }
                    for (i, filter) in snap.video_filters.iter().enumerate() {
                        cmds.push(EditCommand::AddVideoFilter {
                            clip_id,
                            filter: filter.clone(),
                            index: Some(i),
                        });
                    }
                }
            }
            _ => {}
        }
        crate::views::timeline::geometry::dispatch_batch(self, "Paste Attributes", cmds);
        self.state
            .status_msg
            .set(format!("Attributes pasted{speed_note}"));
    }

    fn play_range(&self) -> Option<(i64, i64)> {
        let in_us = self.state.export_in_us.get()?;
        let out_us = self.state.export_out_us.get()?;
        (out_us > in_us).then_some((in_us, out_us))
    }

    fn seek_quiet(&self, us: i64) {
        let target = Timestamp(us.max(0));
        self.state.playhead.set(target);
        self.dispatch_playback(PlaybackCommand::Seek { timestamp: target });
    }

    pub fn toggle_play_loop(&self) {
        if self.state.play_range_mode.get() == PlayRangeMode::Loop {
            self.state.play_range_mode.set(PlayRangeMode::Off);
            self.state.status_msg.set("Range loop off".into());
            return;
        }
        let Some((in_us, out_us)) = self.play_range() else {
            self.state
                .status_msg
                .set("Mark In and Out first (I/O)".into());
            return;
        };
        if self.state.axis_burst.get() {
            self.axis_leave();
        }
        self.state.play_range_mode.set(PlayRangeMode::Loop);
        self.state.shuttle_rate.set(0);
        *self.state.play_range_wrapped_at.borrow_mut() = None;
        let playhead = self.state.playhead.get().0;
        if playhead < in_us || playhead >= out_us {
            self.seek_quiet(in_us);
        }
        if self.state.playback_state.get() != "Playing" {
            self.dispatch_playback(PlaybackCommand::Play);
        }
        self.state.status_msg.set("Playing range loop".into());
    }

    pub fn play_range_once(&self) {
        let Some((in_us, _)) = self.play_range() else {
            self.state
                .status_msg
                .set("Mark In and Out first (I/O)".into());
            return;
        };
        if self.state.axis_burst.get() {
            self.axis_leave();
        }
        self.state.play_range_mode.set(PlayRangeMode::Once);
        self.state.shuttle_rate.set(0);
        *self.state.play_range_wrapped_at.borrow_mut() = None;
        self.seek_quiet(in_us);
        self.dispatch_playback(PlaybackCommand::Play);
        self.state.status_msg.set("Playing to Out".into());
    }

    pub fn play_range_watchdog(&self) {
        let mode = self.state.play_range_mode.get();
        if mode == PlayRangeMode::Off {
            return;
        }
        if self.state.shuttle_rate.get() != 0 {
            self.state.play_range_mode.set(PlayRangeMode::Off);
            return;
        }
        let Some((in_us, out_us)) = self.play_range() else {
            self.state.play_range_mode.set(PlayRangeMode::Off);
            return;
        };
        if self.state.playhead.get().0 < out_us {
            return;
        }
        match mode {
            PlayRangeMode::Loop => {
                let mut wrapped = self.state.play_range_wrapped_at.borrow_mut();
                if let Some(at) = *wrapped
                    && at.elapsed() < std::time::Duration::from_millis(500)
                {
                    return;
                }
                *wrapped = Some(web_time::Instant::now());
                drop(wrapped);
                self.seek_quiet(in_us);
            }
            PlayRangeMode::Once => {
                self.state.play_range_mode.set(PlayRangeMode::Off);
                if self.state.playback_state.get() == "Playing" {
                    self.dispatch_playback(PlaybackCommand::Pause);
                }
                self.state.status_msg.set("Reached Out point".into());
            }
            PlayRangeMode::Off => {}
        }
    }

    pub fn shuttle_step(&self, direction: i32) {
        self.state.play_range_mode.set(PlayRangeMode::Off);
        let cur = self.state.shuttle_rate.get();
        let next = if cur == 0 || cur.signum() != direction.signum() {
            direction
        } else if direction > 0 {
            (cur * 2).min(8)
        } else {
            (cur * 2).max(-8)
        };
        self.state.shuttle_rate.set(next);
        *self.state.shuttle_last.borrow_mut() = None;
        if cur == 0 {
            self.dispatch_playback(PlaybackCommand::Pause);
        }
        self.state
            .status_msg
            .set(format!("Shuttle {next}x"));
    }

    pub fn shuttle_stop(&self) {
        self.state.play_range_mode.set(PlayRangeMode::Off);
        if self.state.shuttle_rate.get() != 0 {
            self.state.shuttle_rate.set(0);
            *self.state.shuttle_last.borrow_mut() = None;
            self.dispatch_playback(PlaybackCommand::Pause);
            self.state.status_msg.set("Stopped".into());
        } else if self.state.playback_state.get() == "Playing" {
            self.dispatch_playback(PlaybackCommand::Pause);
        }
    }

    pub fn shuttle_watchdog(&self) {
        let rate = self.state.shuttle_rate.get();
        if rate == 0 {
            return;
        }
        let mut last = self.state.shuttle_last.borrow_mut();
        let now = web_time::Instant::now();
        let Some(prev) = *last else {
            *last = Some(now);
            return;
        };
        let elapsed_us = prev.elapsed().as_micros() as i64;
        if elapsed_us < 100_000 {
            return;
        }
        *last = Some(now);
        drop(last);
        let end_us = self
            .state
            .timeline
            .get()
            .map(|tl| tl.duration_end().0)
            .unwrap_or(0);
        let step_us = i64::from(rate) * elapsed_us;
        let next_us = (self.state.playhead.get().0 + step_us).clamp(0, end_us.max(0));
        if next_us == 0 || next_us == end_us {
            self.state.shuttle_rate.set(0);
            *self.state.shuttle_last.borrow_mut() = None;
        }
        let target = Timestamp(next_us);
        self.state.playhead.set(target);
        self.dispatch_playback(PlaybackCommand::Seek { timestamp: target });
    }

    pub fn split_clip_at(&self, clip_id: ClipId, at: Timestamp) {
        let Some(timeline) = self.state.timeline.get() else {
            return;
        };
        let mut cmds: Vec<EditCommand> = Vec::new();
        if crate::views::timeline::can_split_clip(&timeline, clip_id, at) {
            cmds.push(EditCommand::SplitClip {
                clip_id,
                at,
                new_clip_id: ClipId::new(),
            });
        }
        if self.state.timeline_linkage.get()
            && let Some(twin_id) =
                crate::views::timeline::geometry::linked_twin(&timeline, clip_id)
        {
            let twin_inside = timeline
                .tracks
                .iter()
                .find_map(|t| t.clip_by_id(twin_id))
                .map(|c| {
                    at.0 > c.timeline_start.0 && at.0 < c.timeline_end().0 && !t_is_locked(&timeline, twin_id)
                })
                .unwrap_or(false);
            if twin_inside {
                cmds.push(EditCommand::SplitClip {
                    clip_id: twin_id,
                    at,
                    new_clip_id: ClipId::new(),
                });
            }
        }
        crate::views::timeline::geometry::dispatch_batch(self, "Split clip", cmds);
    }

    pub fn duplicate_selected_clip(&self) {
        let Some((clip_id, timeline)) = self.selected_clip_and_timeline() else {
            return;
        };
        let Some((clip, track)) = timeline
            .tracks
            .iter()
            .find_map(|t| t.clip_by_id(clip_id).map(|c| (c, t)))
        else {
            return;
        };
        let mut cmds = vec![EditCommand::DuplicateClip {
            source_clip_id: clip_id,
            new_clip_id: ClipId::new(),
            target_track_id: track.id,
            target_start: clip.timeline_end(),
        }];
        if self.state.timeline_linkage.get()
            && let Some(twin_id) =
                crate::views::timeline::geometry::linked_twin(&timeline, clip_id)
            && let Some((twin, twin_track)) = timeline
                .tracks
                .iter()
                .find_map(|t| t.clip_by_id(twin_id).map(|c| (c, t)))
        {
            cmds.push(EditCommand::DuplicateClip {
                source_clip_id: twin_id,
                new_clip_id: ClipId::new(),
                target_track_id: twin_track.id,
                target_start: twin.timeline_end(),
            });
        }
        crate::views::timeline::geometry::dispatch_batch(self, "Duplicate", cmds);
    }

    pub fn set_clip_muted_both(&self, clip_id: ClipId, muted: bool) {
        let mut cmds = vec![EditCommand::SetClipMuted { clip_id, muted }];
        if self.state.timeline_linkage.get()
            && let Some(timeline) = self.state.timeline.get()
            && let Some(twin_id) =
                crate::views::timeline::geometry::linked_twin(&timeline, clip_id)
        {
            cmds.push(EditCommand::SetClipMuted {
                clip_id: twin_id,
                muted,
            });
        }
        crate::views::timeline::geometry::dispatch_batch(self, "Mute", cmds);
    }

    pub fn freeze_selected_at_playhead(&self) {
        let Some((clip_id, timeline)) = self.selected_clip_and_timeline() else {
            self.state.status_msg.set("No clip selected".into());
            return;
        };
        let at_us = self.state.playhead.get().0;
        match crate::views::timeline::geometry::freeze_commands(&timeline, clip_id, at_us, 1_000_000)
        {
            Some(cmds) => {
                crate::views::timeline::geometry::dispatch_batch(self, "Freeze frame", cmds);
                self.state
                    .status_msg
                    .set("Frame frozen for 1s at the playhead".into());
            }
            None => self.state.status_msg.set(
                "Freeze needs the playhead inside a video clip (not speed-ramped)".into(),
            ),
        }
    }

    pub fn toggle_reverse_selected(&self) {
        let Some((clip_id, timeline)) = self.selected_clip_and_timeline() else {
            self.state.status_msg.set("No clip selected".into());
            return;
        };
        let Some(clip) = timeline
            .tracks
            .iter()
            .find_map(|t| t.clip_by_id(clip_id))
        else {
            return;
        };
        match &clip.kind {
            ClipKind::Video(v) => {
                if let Some(idx) = v
                    .filters
                    .iter()
                    .position(|e| matches!(e.filter, VideoFilter::Reverse))
                {
                    self.dispatch_edit(EditCommand::RemoveVideoFilter {
                        clip_id,
                        index: idx,
                    });
                    self.state.status_msg.set("Reverse off".into());
                } else {
                    self.dispatch_edit(EditCommand::AddVideoFilter {
                        clip_id,
                        filter: VideoEffect::new(VideoFilter::Reverse),
                        index: None,
                    });
                    self.state.status_msg.set("Reversed".into());
                }
            }
            ClipKind::Audio(a) => {
                if let Some(idx) = a
                    .filters
                    .iter()
                    .position(|f| matches!(f, AudioFilter::Reverse))
                {
                    self.dispatch_edit(EditCommand::RemoveAudioFilter {
                        clip_id,
                        index: idx,
                    });
                    self.state.status_msg.set("Reverse off".into());
                } else {
                    self.dispatch_edit(EditCommand::AddAudioFilter {
                        clip_id,
                        filter: AudioFilter::Reverse,
                        index: None,
                    });
                    self.state.status_msg.set("Reversed".into());
                }
            }
            ClipKind::Adjustment(adj) => {
                if let Some(idx) = adj
                    .filters
                    .iter()
                    .position(|e| matches!(e.filter, VideoFilter::Reverse))
                {
                    self.dispatch_edit(EditCommand::RemoveVideoFilter {
                        clip_id,
                        index: idx,
                    });
                    self.state.status_msg.set("Reverse off".into());
                } else {
                    self.dispatch_edit(EditCommand::AddVideoFilter {
                        clip_id,
                        filter: VideoEffect::new(VideoFilter::Reverse),
                        index: None,
                    });
                    self.state.status_msg.set("Reversed".into());
                }
            }
            _ => self
                .state
                .status_msg
                .set("Reverse needs a video or audio clip".into()),
        }
    }

    pub fn add_text_clip_at_playhead(&self) {
        self.add_text_clip_with_style(TextStyle::default(), "Text");
    }

    pub fn add_text_clip_with_style(&self, style: TextStyle, text: &str) {
        let duration = MediaDuration::from_secs(5.0);
        let clip = Clip {
            id: ClipId::new(),
            timeline_start: self.state.playhead.get(),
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
                text: text.to_string(),
                style,
            }),
            keyframes: Default::default(),
            blend_mode: BlendMode::Normal,
        };
        let clip_id = clip.id;
        self.add_clip_to_preferred_track(clip);
        self.state.selected_clip_id.set(Some(clip_id));
        self.state
            .status_msg
            .set("Text clip added — edit it in the Inspector".into());
    }

    pub fn add_shape_clip_with_style(&self, style: miniter_domain::ShapeStyle) {
        let duration = MediaDuration::from_secs(5.0);
        let clip = Clip {
            id: ClipId::new(),
            timeline_start: self.state.playhead.get(),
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
            kind: ClipKind::Shape(miniter_domain::ShapeClip { style }),
            keyframes: Default::default(),
            blend_mode: BlendMode::Normal,
        };
        let clip_id = clip.id;
        self.add_clip_to_preferred_track(clip);
        self.state.selected_clip_id.set(Some(clip_id));
        self.state
            .status_msg
            .set("Shape clip added — edit it in the Inspector".into());
    }

    fn audio_twin_for(
        &self,
        timeline: &miniter_domain::Timeline,
        clip: &Clip,
    ) -> Option<(TrackId, Clip)> {
        let ClipKind::Video(video) = &clip.kind else {
            return None;
        };
        let assets = self.state.assets.get();
        let asset = assets.iter().find(|a| {
            a.path.to_string_lossy() == video.source_path
                || a.effective_path().to_string_lossy() == video.source_path
        })?;
        let audio = asset.media_info.as_ref().and_then(|m| m.primary_audio())?;
        let track_id = crate::views::timeline::preferred_track_for_kind(
            timeline,
            miniter_domain::TrackKind::Audio,
        )?;
        let twin = Clip {
            id: ClipId::new(),
            timeline_start: clip.timeline_start,
            timeline_duration: clip.timeline_duration,
            source_start: clip.source_start,
            source_end: clip.source_end,
            source_total_duration: clip.source_total_duration,
            speed: clip.speed,
            volume: clip.volume,
            opacity: 1.0,
            muted: false,
            transition_in: None,
            transition_out: None,
            kind: ClipKind::Audio(miniter_domain::AudioClip {
                source_path: video.source_path.clone(),
                sample_rate: audio.sample_rate,
                channels: audio.channels,
                filters: Vec::new(),
            }),
            keyframes: Default::default(),
            blend_mode: BlendMode::Normal,
        };
        Some((track_id, twin))
    }

    pub fn handle_event(&self, event: AppEvent) {
        match event {
            AppEvent::ProjectCreated { project } => {
                self.state.project.set(Some(project));
                self.state.project_path.set(None);
                self.state.playhead.set(Timestamp::ZERO);
                self.state.project_dirty.set(false);
                self.suppress_dirty_once.set(true);
                self.state.pending_clip_add.set(None);
                self.state.preview_has_frame.set(false);
                self.state.selected_clip_id.set(None);
                self.state.selected_asset_id.set(None);
                self.state.status_msg.set("Project initialized".into());
            }
            AppEvent::ProjectOpened {
                project,
                timeline_markers,
            } => {
                self.state.project.set(Some(project));
                self.state.playhead.set(Timestamp::ZERO);
                self.state.project_dirty.set(false);
                self.state.preview_has_frame.set(false);
                self.suppress_dirty_once.set(true);
                self.state.timeline_markers.set(
                    timeline_markers
                        .into_iter()
                        .map(|m| TimelineMarker {
                            timestamp_us: m.timestamp_us,
                            label: m.label,
                            color: m.color,
                        })
                        .collect(),
                );
                self.state.status_msg.set("Project opened".into());
            }
            AppEvent::ProjectSaved { path } => {
                self.state.project_path.set(Some(path));
                self.state.project_dirty.set(false);
                self.state.status_msg.set("Project saved".into());
            }
            AppEvent::AutosaveFound {
                project_name,
                saved_at_ms,
            } => {
                self.state.recovery_prompt.set(Some(RecoveryInfo {
                    project_name: project_name.clone(),
                    saved_at_ms,
                }));
                self.state.status_msg.set("Crash recovery available".into());
            }
            AppEvent::ProjectClosed => {
                self.state.project.set(None);
                self.state.timeline.set(None);
                self.state.assets.set(vec![]);
                self.state.selected_asset_id.set(None);
                self.state.selected_clip_id.set(None);
                self.state.last_render_result.set(None);
                self.state.project_dirty.set(false);
                self.state.asset_search_query.set(String::new());
                self.state.timeline_markers.set(Vec::new());
                self.state.pending_clip_add.set(None);
                self.state.blocking_operation.set(None);
                self.state.background_jobs.set(0);
                self.state.can_undo.set(false);
                self.state.can_redo.set(false);
                self.state.undo_label.set(None);
                self.state.redo_label.set(None);
                self.state.last_requested_preview_us.set(None);
                self.state.drag_hover_track.set(None);
                self.state.timeline_snap_indicator.set(None);
                self.state.playhead.set(Timestamp::ZERO);
                self.state.status_msg.set("Project closed".into());
                if let Ok(mut cache) = self.timeline_thumb_cache.lock() {
                    cache.clear();
                }
                if let Ok(mut pending) = self.timeline_thumb_pending.lock() {
                    pending.clear();
                }
                if let Ok(mut failed) = self.timeline_thumb_failed.lock() {
                    failed.clear();
                }
            }

            AppEvent::TimelineUpdated { timeline } => {
                // If a clip is queued for an auto-created track, place it now
                // that the track exists.
                if let Some(pending) = self.state.pending_clip_add.get() {
                    if let Some(track_id) =
                        crate::views::timeline::preferred_track_for_kind(&timeline, pending.kind)
                    {
                        self.state.pending_clip_add.set(None);
                        self.dispatch_edit(EditCommand::AddClip {
                            track_id,
                            clip: pending.clip,
                        });
                    }
                }
                self.state.timeline.set(Some(timeline));
                // A freshly created or opened project emits its first
                // `TimelineUpdated` right after loading; that is not an edit.
                if !self.suppress_dirty_once.replace(false) {
                    self.state.project_dirty.set(true);
                }
            }

            AppEvent::PlayheadMoved {
                timestamp,
                dropped_total: _,
            } => {
                self.state.playhead.set(timestamp);
                self.state
                    .status_msg
                    .set(format!("Playhead: {}", timestamp.0));
                request_frame();
            }

            AppEvent::PlaybackStarted => {
                self.state.playback_state.set("Playing".into());
                self.state.status_msg.set("Playing".into());
            }
            AppEvent::PlaybackPaused => {
                if self.state.play_range_mode.get() == PlayRangeMode::Once {
                    self.state.play_range_mode.set(PlayRangeMode::Off);
                }
                self.state.playback_state.set("Paused".into());
                self.state.status_msg.set("Paused".into());
                let (l, r) = self.state.meters.get();
                self.state.meters.set((l * 0.3, r * 0.3));
            }
            AppEvent::PlaybackStopped => {
                if self.state.play_range_mode.get() == PlayRangeMode::Once {
                    self.state.play_range_mode.set(PlayRangeMode::Off);
                }
                self.state.playback_state.set("Stopped".into());
                self.state.status_msg.set("Stopped".into());
                let (l, r) = self.state.meters.get();
                self.state.meters.set((l * 0.3, r * 0.3));
            }
            AppEvent::TemplatesChanged { names, message } => {
                self.state.templates.set(names);
                if !message.is_empty() {
                    self.state.status_msg.set(message);
                }
            }
            AppEvent::SoundsChanged { downloaded } => {
                self.state.sounds_downloaded.set(downloaded);
            }
            AppEvent::SequencesChanged { names, active } => {
                self.state.sequences.set(names);
                self.state.active_sequence.set(active);
            }
            AppEvent::TranscriptChanged { count } => {
                self.state.transcript_count.set(count);
            }
            AppEvent::Meters { left, right } => {
                let (pl, pr) = self.state.meters.get();
                self.state.meters.set((
                    left.max(pl * 0.98).clamp(0.0, 1.5),
                    right.max(pr * 0.98).clamp(0.0, 1.5),
                ));
            }

            AppEvent::PreviewFrameReady {
                timestamp,
                png_bytes,
            } => {
                if let Some(render_ctx) = self.render_ctx.borrow().clone() {
                    if let Ok(image) = image::load_from_memory(&png_bytes) {
                        let rgba = image.to_rgba8();
                        let (w, h) = rgba.dimensions();
                        let pixels = rgba.into_raw();
                        let mut targets = vec![self.state.preview_image_handle.get()];
                        if timestamp.0 == self.state.trim_left_us.get() {
                            targets.push(self.state.trim_left_handle.get());
                        } else if timestamp.0 == self.state.trim_right_us.get() {
                            targets.push(self.state.trim_right_handle.get());
                        }
                        for target in targets {
                            render_ctx.set_image_rgba8(target, w, h, pixels.clone(), true);
                        }
                        self.state.preview_has_frame.set(true);
                        request_frame();
                    }
                }
            }
            AppEvent::PreviewFrameFailed {
                timestamp: _,
                error,
            } => {
                self.state.status_msg.set(format!("Preview error: {error}"));
            }
            AppEvent::TimelineThumbnailReady {
                asset_id,
                source_time,
                png_bytes,
            } => {
                if let Some(render_ctx) = self.render_ctx.borrow().clone() {
                    if let Ok(image) = image::load_from_memory(&png_bytes) {
                        let rgba = image.to_rgba8();
                        let (w, h) = rgba.dimensions();
                        let handle = render_ctx.alloc_image_handle();
                        render_ctx.set_image_rgba8(handle, w, h, rgba.into_raw(), true);
                        if let Ok(mut cache) = self.timeline_thumb_cache.lock() {
                            cache.insert((asset_id, source_time), handle);
                        }
                        if let Ok(mut pending) = self.timeline_thumb_pending.lock() {
                            pending.remove(&(asset_id, source_time));
                        }
                        request_frame();
                    }
                }
            }
            AppEvent::TimelineThumbnailFailed {
                asset_id,
                source_time,
                ..
            } => {
                if let Ok(mut pending) = self.timeline_thumb_pending.lock() {
                    pending.remove(&(asset_id, source_time));
                }
                // Remember the failure: without this the next redraw asks for
                // the same broken thumbnail again, forever.
                if let Ok(mut failed) = self.timeline_thumb_failed.lock() {
                    failed.insert((asset_id, source_time));
                }
            }

            AppEvent::RenderPlanReady { plan } => {
                let summary = if plan.issues.is_empty() {
                    format!(
                        "Render plan ready: {} frames, {} layers",
                        plan.total_frames, plan.max_layers
                    )
                } else {
                    format!(
                        "Render plan: {} frames, {} issue(s), first: {}",
                        plan.total_frames,
                        plan.issues.len(),
                        plan.issues.first().map(String::as_str).unwrap_or("?")
                    )
                };
                self.state.last_render_plan_summary.set(Some(summary));
                self.state.status_msg.set(if plan.issues.is_empty() {
                    "Render plan ready".into()
                } else {
                    "Render plan has issues".into()
                });
            }
            AppEvent::RenderStarted { settings } => {
                self.state.blocking_operation.set(Some(format!(
                    "Exporting to {}…",
                    settings.output_path.display()
                )));
                self.state
                    .status_msg
                    .set(format!("Exporting to {}…", settings.output_path.display()));
                self.state.last_render_result.set(None);
                self.state.render_progress.set(Some(0));
            }
            AppEvent::RenderProgress { percent } => {
                self.state.render_progress.set(Some(percent.min(100)));
            }
            AppEvent::RenderFinished { result } => {
                self.state.blocking_operation.set(None);
                self.state.render_progress.set(None);
                self.state.status_msg.set("Export complete".into());
                self.state.last_render_result.set(Some(format!(
                    "Exported to {}",
                    result.output_path.display()
                )));
            }
            AppEvent::RenderFailed { error } => {
                self.state.blocking_operation.set(None);
                self.state.render_progress.set(None);
                self.state.status_msg.set("Export failed".into());
                self.state
                    .last_render_result
                    .set(Some(format!("Export failed: {error}")));
            }

            AppEvent::AssetsLoaded { assets } => {
                self.state.assets.set(assets);
                self.state.asset_search_query.set(String::new());
            }

            AppEvent::AssetImported { asset } => {
                let mut list = self.state.assets.get();
                list.push(asset);
                self.state.assets.set(list);
                self.state.project_dirty.set(true);
            }
            AppEvent::AssetUpdated { asset }
            | AppEvent::AssetAnalyzed { asset }
            | AppEvent::AssetProxyComplete { asset } => {
                // The source may be readable now: let its thumbnails be asked
                // for again.
                if let Ok(mut failed) = self.timeline_thumb_failed.lock() {
                    failed.retain(|(id, _)| *id != asset.id);
                }
                let mut list = self.state.assets.get();
                if let Some(i) = list.iter().position(|a| a.id == asset.id) {
                    list[i] = asset;
                    self.state.assets.set(list);
                }
            }
            AppEvent::AssetDeleted { asset_id } => {
                let mut list = self.state.assets.get();
                list.retain(|a| a.id != asset_id);
                self.state.assets.set(list);
                self.state.project_dirty.set(true);

                if self.state.selected_asset_id.get() == Some(asset_id) {
                    self.state.selected_asset_id.set(None);
                }
            }
            AppEvent::AssetProxyProgress { asset_id, progress } => {
                let mut list = self.state.assets.get();
                if let Some(i) = list.iter().position(|a| a.id == asset_id) {
                    let mut a = list[i].clone();
                    a.status = AssetStatus::ProxyGenerating { progress };
                    list[i] = a;
                    self.state.assets.set(list);
                }
            }
            AppEvent::EffectsStripped {
                filters,
                clips,
                transitions,
            } => {
                // The in-memory project no longer matches the file: a save
                // persists the stripped form, so the project is dirty.
                self.state.project_dirty.set(true);
                let mut parts = Vec::new();
                if filters > 0 {
                    parts.push(if filters == 1 {
                        "1 effect".to_string()
                    } else {
                        format!("{filters} effects")
                    });
                }
                if clips > 0 {
                    parts.push(if clips == 1 {
                        "1 clip".to_string()
                    } else {
                        format!("{clips} clips")
                    });
                }
                if transitions > 0 {
                    parts.push(if transitions == 1 {
                        "1 transition".to_string()
                    } else {
                        format!("{transitions} transitions")
                    });
                }
                self.state.status_msg.set(format!(
                    "Opened with {} from a newer version stripped — media and cuts intact",
                    parts.join(", ")
                ));
            }
            AppEvent::AssetsRelinked { relinked, dir } => {
                self.state.project_dirty.set(true);
                let n = relinked.len();
                self.state.status_msg.set(if n == 0 {
                    let folder = dir.file_name().and_then(|f| f.to_str()).unwrap_or("?");
                    format!("No offline media found in {folder}")
                } else if n == 1 {
                    "Relinked 1 media file".into()
                } else {
                    format!("Relinked {n} media files")
                });
            }

            // Analyze / proxy jobs are background work: bump a counter shown in
            // the status bar rather than blocking the editor with an overlay.
            AppEvent::JobQueued { kind, .. } => {
                // Only genuinely blocking operations warrant the overlay;
                // analyze/proxy (the current jobs) are handled by the
                // started/finished handlers below.
                self.state.status_msg.set(format!("Queued: {kind}"));
            }
            AppEvent::JobStarted { .. } => {
                self.state
                    .background_jobs
                    .set(self.state.background_jobs.get() + 1);
            }
            AppEvent::JobProgress { progress, .. } => {
                self.state
                    .status_msg
                    .set(format!("Background job… {progress}%"));
            }
            AppEvent::JobFinished { .. }
            | AppEvent::JobFailed { .. }
            | AppEvent::JobCanceled { .. } => {
                let n = self.state.background_jobs.get().saturating_sub(1);
                self.state.background_jobs.set(n);
                if n == 0 {
                    self.state.status_msg.set("Ready".into());
                }
            }

            AppEvent::MarkersChanged { markers } => {
                self.state.timeline_markers.set(
                    markers
                        .into_iter()
                        .map(|m| TimelineMarker {
                            timestamp_us: m.timestamp_us,
                            label: m.label,
                            color: m.color,
                        })
                        .collect(),
                );
            }

            AppEvent::MixerChanged { mixer } => {
                self.state.mixer.set(MixerView {
                    tracks: mixer.track_gains.clone(),
                    master: mixer.master_gain,
                });
                // The export reads the panel's volumes, so a project's saved
                // mix must land in them; otherwise an export renders every
                // track at unity gain.
                let mut volumes = HashMap::new();
                for (track, gain) in &mixer.track_gains {
                    if let Ok(id) = uuid::Uuid::parse_str(track) {
                        volumes.insert(TrackId(id), *gain);
                    }
                }
                self.state.track_volumes.set(volumes);
                self.state.master_volume.set(mixer.master_gain);
            }

            AppEvent::AudioChainChanged { chain } => {
                self.state.audio_chain.set(
                    chain
                        .into_iter()
                        .map(|effect| AudioChainEntry {
                            effect: effect.effect,
                            params: effect.params,
                        })
                        .collect(),
                );
            }

            AppEvent::UndoStackChanged {
                can_undo,
                can_redo,
                undo_label,
                redo_label,
            } => {
                self.state.can_undo.set(can_undo);
                self.state.can_redo.set(can_redo);
                self.state.undo_label.set(undo_label.clone());
                self.state.redo_label.set(redo_label.clone());
            }

            AppEvent::Error { message } => {
                self.state.last_error.set(Some(message.clone()));
                self.state.status_msg.set(format!("Error: {}", message));
            }
        }
    }
}

#[cfg(test)]
mod axis_burst_tests {
    use super::*;

    fn test_store() -> (
        std::rc::Rc<Store>,
        flume::Receiver<BackendCommand>,
    ) {
        let (tx, rx) = flume::bounded(16);
        (
            std::rc::Rc::new(Store::new(
                tx,
                repose_docking::DockState::new_with_tabs(vec![]),
            )),
            rx,
        )
    }

    #[test]
    fn watchdog_restores_playhead_after_idle() {
        let (store, rx) = test_store();
        store.state.playhead.set(Timestamp(9_000_000));
        store.axis_audio_hover(2_000_000);
        assert!(store.state.axis_burst.get(), "burst should engage");
        let first: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        assert_eq!(first.len(), 2, "seek+play dispatched: {first:?}");

        // Fresh hover stamp: watchdog must not fire.
        store.axis_burst_watchdog();
        assert!(store.state.axis_burst.get());

        // Stale stamp: watchdog pauses and seeks back to the restore point.
        *store.state.axis_last_move.borrow_mut() =
            Some(web_time::Instant::now() - std::time::Duration::from_millis(600));
        store.axis_burst_watchdog();
        assert!(!store.state.axis_burst.get(), "burst should end");
        let second: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        assert_eq!(second.len(), 2, "pause+restore dispatched: {second:?}");
        assert!(matches!(
            second[0],
            BackendCommand::Playback(PlaybackCommand::Pause)
        ));
        assert!(matches!(
            &second[1],
            BackendCommand::Playback(PlaybackCommand::Seek { timestamp })
                if timestamp.0 == 9_000_000
        ));
    }

    #[test]
    fn burst_continues_while_its_own_playback_is_playing() {
        let (store, rx) = test_store();
        store.state.playhead.set(Timestamp(9_000_000));
        store.axis_audio_hover(2_000_000);
        assert!(store.state.axis_burst.get());
        // The burst's own Play flips the transport to Playing; further
        // hover must still stamp (feeding the watchdog) and re-seek.
        store.state.playback_state.set("Playing".to_string());
        *store.state.axis_last_move.borrow_mut() =
            Some(web_time::Instant::now() - std::time::Duration::from_millis(600));
        store.axis_audio_hover(3_000_000);
        assert!(store.state.axis_burst.get());
        store.axis_burst_watchdog();
        assert!(store.state.axis_burst.get(), "fresh stamp must not fire");
        let cmds: Vec<_> = std::iter::from_fn(|| rx.try_recv().ok()).collect();
        assert_eq!(cmds.len(), 4, "engage seek+play, follow seek+play: {cmds:?}");
    }

    #[test]
    fn burst_suppressed_while_transport_playing() {
        let (store, rx) = test_store();
        store.state.playback_state.set("Playing".to_string());
        store.axis_audio_hover(1_000_000);
        assert!(!store.state.axis_burst.get());
        assert!(rx.try_recv().is_err());
    }
}
