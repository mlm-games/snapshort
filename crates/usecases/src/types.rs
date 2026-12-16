use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct AssetId(pub uuid::Uuid);

impl AssetId {
    pub fn new() -> Self {
        Self(uuid::Uuid::new_v4())
    }
}

impl std::fmt::Display for AssetId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.0)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum AssetType {
    Video,
    Audio,
    Image,
    Sequence,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum AssetStatus {
    Pending,
    Analyzing { progress: u8 },
    Ready,
    ProxyReady,
    Offline,
    ProxyGenerating { progress: u8 },
    Error(String),
}

impl AssetStatus {
    pub fn is_usable(&self) -> bool {
        matches!(self, AssetStatus::Ready | AssetStatus::ProxyReady)
    }

    pub fn is_error(&self) -> bool {
        matches!(self, AssetStatus::Error(_))
    }

    pub fn error_message(&self) -> Option<&str> {
        match self {
            AssetStatus::Error(msg) => Some(msg),
            _ => None,
        }
    }
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Marker {
    pub frame: i64,
    pub label: String,
    pub color: String,
}

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct Asset {
    pub id: AssetId,
    pub name: String,
    pub path: PathBuf,
    pub asset_type: AssetType,
    pub status: AssetStatus,
    pub media_info: Option<snapshort_infra_media::MediaInfo>,
    pub proxy: Option<snapshort_infra_media::ProxyInfo>,
    pub imported_at: chrono::DateTime<chrono::Utc>,
    pub modified_at: chrono::DateTime<chrono::Utc>,
    pub tags: Vec<String>,
    pub notes: String,
    pub rating: Option<u8>,
    pub markers: Vec<Marker>,
}

impl Asset {
    pub fn new(path: PathBuf, asset_type: AssetType) -> Self {
        let now = chrono::Utc::now();
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("unknown")
            .to_string();

        Self {
            id: AssetId::new(),
            name,
            path,
            asset_type,
            status: AssetStatus::Pending,
            media_info: None,
            proxy: None,
            imported_at: now,
            modified_at: now,
            tags: Vec::new(),
            notes: String::new(),
            rating: None,
            markers: Vec::new(),
        }
    }

    pub fn effective_path(&self) -> &PathBuf {
        self.proxy.as_ref().map(|p| &p.path).unwrap_or(&self.path)
    }

    pub fn touch(&mut self) {
        self.modified_at = chrono::Utc::now();
    }
}

/// Proxy generation policy: when the pipeline creates lightweight stand-ins
/// automatically. Proxies speed up preview (and thumbnails); export always
/// uses full-resolution sources.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProxyPolicy {
    /// Auto-submit proxy jobs after analysis.
    pub auto_generate: bool,
    /// Generate when the primary video width is at or above this (pixels).
    pub min_width: u32,
}

impl Default for ProxyPolicy {
    fn default() -> Self {
        Self {
            auto_generate: true,
            min_width: 1920,
        }
    }
}

/// Pure auto-proxy decision: video at/above the threshold, policy on, and no
/// proxy yet. Headless-testable; the service only executes the verdict.
pub fn should_auto_proxy(policy: &ProxyPolicy, asset: &Asset) -> bool {
    if !policy.auto_generate || asset.asset_type != AssetType::Video || asset.proxy.is_some() {
        return false;
    }
    asset
        .media_info
        .as_ref()
        .and_then(|info| info.primary_video())
        .map(|stream| stream.width >= policy.min_width)
        .unwrap_or(false)
}

/// One effect on the master audio chain: a DSP registry id (`"denoise"`,
/// `"limiter"`, …) with parameter overrides; unset parameters keep defaults.
#[derive(Debug, Clone, Default, serde::Serialize, serde::Deserialize)]
pub struct AudioEffectData {
    pub effect: String,
    #[serde(default)]
    pub params: std::collections::BTreeMap<String, f32>,
}

/// The master mix: one gain per track plus the master, for save/open
/// round-trips. Track ids are serialized as strings so the file stays readable.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct MixerState {
    #[serde(default)]
    pub track_gains: std::collections::BTreeMap<String, f32>,
    #[serde(default = "unity_gain")]
    pub master_gain: f32,
}

fn unity_gain() -> f32 {
    1.0
}

impl Default for MixerState {
    fn default() -> Self {
        Self {
            track_gains: Default::default(),
            master_gain: unity_gain(),
        }
    }
}

/// A timeline marker for save/open round-trips. Lives in types (not services)
/// so the wasm shell can build Save/SaveAs commands without the native backend.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct TimelineMarkerData {
    pub timestamp_us: i64,
    pub label: String,
    /// ARGB hex (`FFFFC428`), or empty for the default marker colour.
    #[serde(default)]
    pub color: String,
    /// How long the marker covers, in microseconds (0 = a point marker).
    #[serde(default)]
    pub duration_us: i64,
}

/// Versioned project file. Lives in types so every platform shell can
/// serialize/parse snapshots; only the file IO stays in services.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct ProjectSnapshot {
    pub schema_version: u32,
    pub project: miniter_domain::Project,
    pub assets: Vec<Asset>,
    #[serde(default)]
    pub timeline_markers: Vec<TimelineMarkerData>,
    /// Master audio chain applied to the mix, in order.
    #[serde(default)]
    pub audio_chain: Vec<AudioEffectData>,
    /// Track gains and the master gain, saved with the project.
    #[serde(default)]
    pub mixer: MixerState,
    /// Non-active sequences (the active sequence's timeline lives in
    /// `project.timeline`), in list order.
    #[serde(default)]
    pub sequences: Vec<StoredSequence>,
    /// Name of the active sequence; empty means the default first sequence.
    #[serde(default)]
    pub active_sequence: String,
}

/// One named sequence's timeline, stored in the snapshot.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct StoredSequence {
    pub name: String,
    pub timeline: miniter_domain::Timeline,
}

pub const DEFAULT_SEQUENCE_NAME: &str = "Sequence 1";

/// The project's sequences: every name in list order, plus which one is
/// active. The active sequence's live timeline lives in the editor's
/// project; this store holds its last-stashed copy and all others.
#[derive(Debug, Clone)]
pub struct SequenceStore {
    active: String,
    list: Vec<StoredSequence>,
}

impl Default for SequenceStore {
    fn default() -> Self {
        Self::new()
    }
}

impl SequenceStore {
    pub fn new() -> Self {
        Self {
            active: DEFAULT_SEQUENCE_NAME.to_string(),
            list: vec![StoredSequence {
                name: DEFAULT_SEQUENCE_NAME.to_string(),
                timeline: miniter_domain::Timeline::with_defaults(),
            }],
        }
    }

    pub fn from_snapshot_fields(stored: Vec<StoredSequence>, active: String) -> Self {
        let active = if active.trim().is_empty() {
            DEFAULT_SEQUENCE_NAME.to_string()
        } else {
            active
        };
        let mut list = stored;
        if !list.iter().any(|s| s.name == active) {
            list.push(StoredSequence {
                name: active.clone(),
                timeline: miniter_domain::Timeline::with_defaults(),
            });
        }
        Self { active, list }
    }

    pub fn to_snapshot_fields(
        &self,
        active_timeline: &miniter_domain::Timeline,
    ) -> (Vec<StoredSequence>, String) {
        let mut list = self.list.clone();
        if let Some(entry) = list.iter_mut().find(|s| s.name == self.active) {
            entry.timeline = active_timeline.clone();
        }
        list.retain(|s| s.name != self.active);
        (list, self.active.clone())
    }

    pub fn active(&self) -> &str {
        &self.active
    }

    pub fn names(&self) -> Vec<String> {
        self.list.iter().map(|s| s.name.clone()).collect()
    }

    fn clean_name(&self, name: &str) -> Result<String, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("sequence name is empty".to_string());
        }
        Ok(name.to_string())
    }

    pub fn stash(&mut self, active_timeline: &miniter_domain::Timeline) {
        if let Some(entry) = self.list.iter_mut().find(|s| s.name == self.active) {
            entry.timeline = active_timeline.clone();
        }
    }

    pub fn create(&mut self, name: &str) -> Result<(), String> {
        let name = self.clean_name(name)?;
        if self.list.iter().any(|s| s.name == name) {
            return Err(format!("sequence `{name}` already exists"));
        }
        self.list.push(StoredSequence {
            name,
            timeline: miniter_domain::Timeline::with_defaults(),
        });
        Ok(())
    }

    pub fn duplicate(
        &mut self,
        source: &str,
        new_name: &str,
        active_timeline: &miniter_domain::Timeline,
    ) -> Result<(), String> {
        let new_name = self.clean_name(new_name)?;
        if self.list.iter().any(|s| s.name == new_name) {
            return Err(format!("sequence `{new_name}` already exists"));
        }
        let timeline = if source == self.active {
            active_timeline.clone()
        } else {
            self.list
                .iter()
                .find(|s| s.name == source)
                .map(|s| s.timeline.clone())
                .ok_or_else(|| format!("no sequence `{source}`"))?
        };
        self.list.push(StoredSequence {
            name: new_name,
            timeline,
        });
        Ok(())
    }

    pub fn delete(&mut self, name: &str) -> Result<(), String> {
        if name == self.active {
            return Err("the active sequence cannot be deleted".to_string());
        }
        let before = self.list.len();
        self.list.retain(|s| s.name != name);
        if self.list.len() == before {
            return Err(format!("no sequence `{name}`"));
        }
        Ok(())
    }

    pub fn rename(&mut self, old: &str, new_name: &str) -> Result<(), String> {
        let new_name = self.clean_name(new_name)?;
        if self.list.iter().any(|s| s.name == new_name) {
            return Err(format!("sequence `{new_name}` already exists"));
        }
        let Some(entry) = self.list.iter_mut().find(|s| s.name == old) else {
            return Err(format!("no sequence `{old}`"));
        };
        entry.name = new_name.clone();
        if self.active == old {
            self.active = new_name;
        }
        Ok(())
    }

    pub fn switch(
        &mut self,
        name: &str,
        active_timeline: &miniter_domain::Timeline,
    ) -> Result<miniter_domain::Timeline, String> {
        if name == self.active {
            return Ok(active_timeline.clone());
        }
        let target = self
            .list
            .iter()
            .find(|s| s.name == name)
            .map(|s| s.timeline.clone())
            .ok_or_else(|| format!("no sequence `{name}`"))?;
        self.stash(active_timeline);
        self.active = name.to_string();
        Ok(target)
    }
}

impl ProjectSnapshot {
    pub const SCHEMA_VERSION: u32 = 4;

    pub fn new(
        project: miniter_domain::Project,
        assets: Vec<Asset>,
        timeline_markers: Vec<TimelineMarkerData>,
    ) -> Self {
        Self {
            schema_version: Self::SCHEMA_VERSION,
            project,
            assets,
            timeline_markers,
            audio_chain: Vec::new(),
            mixer: MixerState::default(),
            sequences: Vec::new(),
            active_sequence: String::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use snapshort_infra_media::{MediaInfo, ProxyInfo, VideoStream};

    fn video_asset(width: u32) -> Asset {
        let mut asset = Asset::new(std::path::PathBuf::from("/tmp/clip.mp4"), AssetType::Video);
        asset.media_info = Some(MediaInfo {
            container: "mp4".into(),
            duration_ms: 10_000,
            file_size: 1_000_000,
            video_streams: vec![VideoStream {
                codec_name: "h264".into(),
                codec_profile: "high".into(),
                bit_depth: Some(8),
                chroma_subsampling: Some("4:2:0".into()),
                width,
                height: 1080,
                fps: 30.0,
                duration_frames: 300,
                pixel_format: "yuv420p".into(),
                color_space: "bt709".into(),
                hdr: false,
            }],
            audio_streams: vec![],
            waveform: None,
        });
        asset
    }

    #[test]
    fn sequence_store_switch_stashes_and_restores() {
        let mut store = SequenceStore::new();
        assert_eq!(store.active(), "Sequence 1");
        assert_eq!(store.names(), vec!["Sequence 1".to_string()]);

        store.create("B-roll").unwrap();
        assert!(store.create("B-roll").is_err());
        assert!(store.create("  ").is_err());

        let active_tl = miniter_domain::Timeline {
            tracks: vec![miniter_domain::Track::new(
                miniter_domain::TrackKind::Video,
                "V",
            )],
        };
        let blank = store.switch("B-roll", &active_tl).unwrap();
        assert_eq!(blank.tracks.len(), 3);
        assert_eq!(store.active(), "B-roll");

        let back = store.switch("Sequence 1", &blank).unwrap();
        assert_eq!(back.tracks.len(), 1);
        assert_eq!(back.tracks[0].name, "V");

        assert!(store.delete("Sequence 1").is_err());
        store.delete("B-roll").unwrap();
        assert_eq!(store.names(), vec!["Sequence 1".to_string()]);

        store.rename("Sequence 1", "Main").unwrap();
        assert_eq!(store.active(), "Main");
        let (extras, active) = store.to_snapshot_fields(&back);
        assert!(extras.is_empty());
        assert_eq!(active, "Main");

        let restored = SequenceStore::from_snapshot_fields(extras, active);
        assert_eq!(restored.active(), "Main");
        assert_eq!(restored.names(), vec!["Main".to_string()]);
    }

    #[test]
    fn proxy_policy_triggers_only_for_qualifying_video() {
        let policy = ProxyPolicy::default();
        assert!(policy.auto_generate);

        // At/above threshold with no proxy: generate.
        assert!(should_auto_proxy(&policy, &video_asset(1920)));
        assert!(should_auto_proxy(&policy, &video_asset(3840)));

        // Below threshold: skip.
        assert!(!should_auto_proxy(&policy, &video_asset(1280)));

        // Policy off: skip everything.
        let off = ProxyPolicy {
            auto_generate: false,
            min_width: 1,
        };
        assert!(!should_auto_proxy(&off, &video_asset(7680)));

        // Non-video never qualifies…
        let mut audio = video_asset(3840);
        audio.asset_type = AssetType::Audio;
        assert!(!should_auto_proxy(&policy, &audio));

        // …nor analyzed assets without stream info…
        let mut unknown = video_asset(3840);
        unknown.media_info = None;
        assert!(!should_auto_proxy(&policy, &unknown));

        // …nor assets that already have a proxy.
        let mut proxied = video_asset(3840);
        proxied.proxy = Some(ProxyInfo {
            path: std::path::PathBuf::from("/tmp/proxy.mp4"),
            codec: "h264".into(),
            bitrate_kbps: 2000,
            fps: 30.0,
            width: 960,
            height: 540,
            created_at: chrono::Utc::now(),
        });
        assert!(!should_auto_proxy(&policy, &proxied));
    }
}
