use crate::formats::{ExportPlan, RenderResult, RenderSettings};
use crate::types::{Asset, AssetId};
use crate::types::{AudioEffectData, MixerState, TimelineMarkerData};
use miniter_domain::{Project, Timeline, Timestamp};
use std::path::PathBuf;
use uuid::Uuid;

#[derive(Debug, Clone)]
pub enum AppEvent {
    // Project events
    ProjectCreated {
        project: Project,
    },
    ProjectOpened {
        project: Project,
        timeline_markers: Vec<TimelineMarkerData>,
    },
    ProjectSaved {
        path: PathBuf,
    },
    ProjectClosed,
    /// A crash-recovery shadow copy is available (boot check). The UI
    /// resolves it through `ProjectCommand::RestoreAutosave/DiscardAutosave`.
    AutosaveFound {
        project_name: String,
        saved_at_ms: i64,
    },

    // Timeline events
    TimelineUpdated {
        timeline: Timeline,
    },

    // Asset events
    AssetImported {
        asset: Asset,
    },
    AssetUpdated {
        asset: Asset,
    },
    AssetAnalyzed {
        asset: Asset,
    },
    AssetDeleted {
        asset_id: AssetId,
    },
    AssetProxyProgress {
        asset_id: AssetId,
        progress: u8,
    },
    AssetProxyComplete {
        asset: Asset,
    },
    /// A project opened with newer-version effects stripped (forward
    /// tolerance). Media, cuts, and known effects loaded intact; the counts
    /// are toast-worthy, per-effect rows were never readable.
    EffectsStripped {
        filters: usize,
        clips: usize,
        transitions: usize,
    },
    /// One or more offline assets were relinked into `dir` (single relink
    /// auto-match included). Per-asset `AssetUpdated` events carry the rows,
    /// this one carries the toast-worthy summary.
    AssetsRelinked {
        relinked: Vec<AssetId>,
        dir: PathBuf,
    },

    // Bulk load (UI convenience)
    AssetsLoaded {
        assets: Vec<Asset>,
    },

    // Playback events
    PlaybackStarted,
    PlaybackPaused,
    PlaybackStopped,
    PlayheadMoved {
        timestamp: Timestamp,
        /// Cumulative frames the playback engine skipped to meet deadlines
        /// (0 for seeks, scrub moves, and stops).
        dropped_total: u32,
    },

    // Playback events
    /// Instantaneous stereo peaks (linear 0.0..=1.0) from the realtime
    /// mixer's rendered windows, for UI meters.
    Meters {
        left: f32,
        right: f32,
    },

    // Preview events
    PreviewFrameReady {
        timestamp: Timestamp,
        png_bytes: Vec<u8>,
    },
    PreviewFrameFailed {
        timestamp: Timestamp,
        error: String,
    },
    TimelineThumbnailReady {
        asset_id: AssetId,
        source_time: i64,
        png_bytes: Vec<u8>,
    },
    TimelineThumbnailFailed {
        asset_id: AssetId,
        source_time: i64,
        error: String,
    },

    // Render events
    RenderPlanReady {
        plan: ExportPlan,
    },
    RenderStarted {
        settings: RenderSettings,
    },
    /// Encoder progress, throttled by the backend (percent 0–100).
    RenderProgress {
        percent: u32,
    },
    RenderFinished {
        result: RenderResult,
    },
    RenderFailed {
        error: String,
    },

    /// The marker list changed (added, renamed, removed, or restored with a
    /// project). The UI mirrors it onto the ruler.
    MarkersChanged {
        markers: Vec<TimelineMarkerData>,
    },

    /// The template library changed (or was listed). `message` carries a
    /// human status line for save/delete/load, empty for a plain listing.
    TemplatesChanged {
        names: Vec<String>,
        message: String,
    },

    /// Transcript word count changed (ASR, speech-run derive, or import).
    TranscriptChanged {
        count: usize,
    },

    /// The sequence list or the active sequence changed.
    SequencesChanged {
        names: Vec<String>,
        active: String,
    },

    /// Downloaded catalogue sound ids changed (download finished or listed).
    SoundsChanged {
        downloaded: Vec<String>,
    },

    /// The master audio chain changed (effects added, reordered or cleared).
    AudioChainChanged {
        chain: Vec<AudioEffectData>,
    },

    /// A track or master gain changed. The UI mirrors it onto the mixer.
    MixerChanged {
        mixer: MixerState,
    },

    // Undo/Redo
    UndoStackChanged {
        can_undo: bool,
        can_redo: bool,
        undo_label: Option<String>,
        redo_label: Option<String>,
    },

    // Jobs
    JobQueued {
        job_id: Uuid,
        kind: String,
    },
    JobStarted {
        job_id: Uuid,
    },
    JobProgress {
        job_id: Uuid,
        progress: u8,
        message: Option<String>,
    },
    JobFinished {
        job_id: Uuid,
    },
    JobFailed {
        job_id: Uuid,
        error: String,
    },
    JobCanceled {
        job_id: Uuid,
    },

    // Error events
    Error {
        message: String,
    },
}

#[derive(Clone)]
pub struct EventBus {
    sender: flume::Sender<AppEvent>,
    receiver: flume::Receiver<AppEvent>,
}

impl EventBus {
    pub fn new() -> Self {
        let (sender, receiver) = flume::unbounded();
        Self { sender, receiver }
    }

    pub fn sender(&self) -> flume::Sender<AppEvent> {
        self.sender.clone()
    }

    pub fn receiver(&self) -> flume::Receiver<AppEvent> {
        self.receiver.clone()
    }

    pub fn emit(&self, event: AppEvent) {
        let _ = self.sender.send(event);
    }

    pub fn try_recv(&self) -> Option<AppEvent> {
        self.receiver.try_recv().ok()
    }

    pub async fn recv(&self) -> Option<AppEvent> {
        self.receiver.recv_async().await.ok()
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new()
    }
}
