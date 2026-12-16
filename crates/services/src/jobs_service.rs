use snapshort_infra_media::{MediaEngine, MediaError};
use snapshort_infra_store::{JobStatus, JobStore};
use snapshort_usecases::{AppEvent, AppResult, Asset, AssetId, AssetStatus, EventBus};

use std::{collections::HashMap, path::PathBuf, sync::Arc};
use tokio::{
    sync::{Mutex, RwLock, Semaphore},
    task::spawn_blocking,
};
use tokio_util::sync::CancellationToken;
use tracing::{info, instrument};
use uuid::Uuid;

#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub enum JobSpec {
    AnalyzeAsset { asset_id: AssetId },
    GenerateProxy { asset_id: AssetId },
}

#[derive(Clone)]
pub struct JobsService {
    job_store: JobStore,
    event_bus: EventBus,
    proxy_dir: PathBuf,

    assets: Arc<RwLock<HashMap<AssetId, Asset>>>,
    media: Arc<MediaEngine>,

    sem_analyze: Arc<Semaphore>,
    sem_proxy: Arc<Semaphore>,
    active: Arc<Mutex<HashMap<Uuid, CancellationToken>>>,
}

impl JobsService {
    pub fn new(store: JobStore, event_bus: EventBus, proxy_dir: PathBuf) -> Self {
        Self {
            job_store: store,
            event_bus,
            proxy_dir,
            assets: Arc::new(RwLock::new(HashMap::new())),
            media: Arc::new(MediaEngine::default()),
            sem_analyze: Arc::new(Semaphore::new(4)),
            sem_proxy: Arc::new(Semaphore::new(2)),
            active: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    pub async fn load_assets(&self, assets: Vec<Asset>) {
        let mut store = self.assets.write().await;
        store.clear();
        for asset in assets {
            store.insert(asset.id, asset);
        }
    }

    pub async fn insert_asset(&self, asset: Asset) {
        let mut store = self.assets.write().await;
        store.insert(asset.id, asset);
    }

    pub async fn recover_and_resume(&self) -> AppResult<()> {
        let recovered = self.job_store.recover_incomplete()?;
        if recovered > 0 {
            info!("Recovered {recovered} running jobs -> queued");
        }

        let pending = self.job_store.list_pending()?;
        for row in pending {
            if row.status != JobStatus::Queued {
                continue;
            }
            // One unreadable row must not stop the rest from resuming; it is
            // marked failed so it stops resurfacing at every boot.
            match serde_json::from_str::<JobSpec>(&row.payload_json) {
                Ok(spec) => {
                    if let Err(e) = self.spawn_existing(row.id, spec).await {
                        tracing::warn!("Could not resume job {}: {e}", row.id);
                    }
                }
                Err(e) => {
                    let error = format!("unreadable job payload: {e}");
                    tracing::warn!("Job {}: {error}", row.id);
                    let _ = self.job_store.set_failed(row.id, error);
                }
            }
        }
        Ok(())
    }

    #[instrument(skip(self))]
    pub async fn submit(&self, spec: JobSpec) -> AppResult<Uuid> {
        let id = Uuid::new_v4();
        let (kind, payload_json) = kind_and_payload(&spec)?;

        self.job_store.create(id, &kind, &payload_json)?;
        self.event_bus.emit(AppEvent::JobQueued {
            job_id: id,
            kind: kind.clone(),
        });

        self.spawn_existing(id, spec).await?;
        Ok(id)
    }

    #[instrument(skip(self))]
    pub async fn cancel(&self, job_id: Uuid) -> AppResult<()> {
        let mut active = self.active.lock().await;
        if let Some(token) = active.remove(&job_id) {
            token.cancel();
            // A job that just reached its terminal state is not cancellable:
            // flipping its row to canceled would erase a result that exists.
            let finished = self
                .job_store
                .get(job_id)
                .ok()
                .flatten()
                .is_some_and(|row| {
                    matches!(
                        row.status,
                        JobStatus::Succeeded | JobStatus::Failed | JobStatus::Canceled
                    )
                });
            if !finished {
                // The token already stopped the worker; a store-write failure
                // here only affects the persisted job row, so debug-log it.
                if let Err(e) = self.job_store.set_canceled(job_id) {
                    tracing::debug!("Could not record job cancellation for {job_id}: {e}");
                }
                self.event_bus.emit(AppEvent::JobCanceled { job_id });
            }
        }
        Ok(())
    }

    /// Every persisted job, newest first.
    pub async fn list(&self) -> Vec<snapshort_infra_store::JobRecord> {
        self.job_store.list().unwrap_or_default()
    }

    /// One job by id.
    pub async fn get(&self, job_id: Uuid) -> Option<snapshort_infra_store::JobRecord> {
        self.job_store.get(job_id).ok().flatten()
    }

    async fn spawn_existing(&self, job_id: Uuid, spec: JobSpec) -> AppResult<()> {
        let token = CancellationToken::new();
        self.active.lock().await.insert(job_id, token.clone());

        let me = self.clone();
        let spec_for_error = spec.clone();
        tokio::spawn(async move {
            if let Err(e) = me.run_job(job_id, spec, token).await {
                let error = e.to_string();
                let _ = me.job_store.set_failed(job_id, error.clone());
                let asset_id = match &spec_for_error {
                    JobSpec::AnalyzeAsset { asset_id } => *asset_id,
                    JobSpec::GenerateProxy { asset_id } => *asset_id,
                };
                let mut store = me.assets.write().await;
                if let Some(asset) = store.get_mut(&asset_id) {
                    asset.status = AssetStatus::Error(error.clone());
                    asset.touch();
                    me.event_bus.emit(AppEvent::AssetUpdated {
                        asset: asset.clone(),
                    });
                }
                me.event_bus.emit(AppEvent::JobFailed {
                    job_id,
                    error: error.clone(),
                });
                tracing::error!("Job {job_id} failed: {error}");
            }
            me.active.lock().await.remove(&job_id);
        });

        Ok(())
    }

    async fn run_job(
        &self,
        job_id: Uuid,
        spec: JobSpec,
        cancel: CancellationToken,
    ) -> AppResult<()> {
        self.event_bus.emit(AppEvent::JobStarted { job_id });
        self.job_store.set_running(job_id)?;

        match spec {
            JobSpec::AnalyzeAsset { asset_id } => {
                let _permit = self.sem_analyze.acquire().await.map_err(|e| {
                    snapshort_usecases::AppError::Other(format!("Analyze lane unavailable: {e}"))
                })?;

                if cancel.is_cancelled() {
                    self.job_store.set_canceled(job_id)?;
                    self.event_bus.emit(AppEvent::JobCanceled { job_id });
                    // The asset was left "Analyzing" at import: mark it
                    // pending and tell the UI, or it stays analyzing forever.
                    {
                        let mut store = self.assets.write().await;
                        if let Some(asset) = store.get_mut(&asset_id) {
                            asset.status = AssetStatus::Pending;
                            asset.touch();
                            self.event_bus.emit(AppEvent::AssetUpdated {
                                asset: asset.clone(),
                            });
                        }
                    }
                    return Ok(());
                }

                self.job_store.set_progress(job_id, 5)?;
                self.event_bus.emit(AppEvent::JobProgress {
                    job_id,
                    progress: 5,
                    message: Some("Analyzing…".into()),
                });

                let asset = {
                    let store = self.assets.read().await;
                    store.get(&asset_id).cloned()
                };

                let Some(mut asset) = asset else {
                    self.job_store
                        .set_failed(job_id, format!("Asset not found: {asset_id}"))?;
                    self.event_bus.emit(AppEvent::JobFailed {
                        job_id,
                        error: "Asset not found".into(),
                    });
                    return Ok(());
                };

                asset.status = AssetStatus::Analyzing { progress: 5 };
                asset.touch();
                {
                    let mut store = self.assets.write().await;
                    store.insert(asset.id, asset.clone());
                }
                self.event_bus.emit(AppEvent::AssetUpdated {
                    asset: asset.clone(),
                });

                let media = self.media.clone();
                let path = asset.path.clone();
                let probe = tokio::task::spawn_blocking(move || media.probe(&path))
                    .await
                    .map_err(|e| snapshort_usecases::AppError::Other(format!("Join error: {e}")))?;
                let info = match probe {
                    Ok(info) => info,
                    // The file vanished mid-pipeline: honest Offline state
                    // with a relink path, not a generic error.
                    Err(MediaError::NotFound(missing)) => {
                        self.fail_offline(job_id, asset, missing).await;
                        return Ok(());
                    }
                    Err(e) => {
                        return Err(snapshort_usecases::AppError::Other(format!(
                            "Media probe failed: {e}"
                        )));
                    }
                };

                asset.status = AssetStatus::Analyzing { progress: 80 };
                asset.touch();
                {
                    let mut store = self.assets.write().await;
                    store.insert(asset.id, asset.clone());
                }
                self.event_bus.emit(AppEvent::AssetUpdated {
                    asset: asset.clone(),
                });
                self.job_store.set_progress(job_id, 80)?;
                self.event_bus.emit(AppEvent::JobProgress {
                    job_id,
                    progress: 80,
                    message: Some("Finalizing…".into()),
                });

                asset.media_info = Some(info);
                asset.status = AssetStatus::Ready;
                asset.touch();
                {
                    let mut store = self.assets.write().await;
                    store.insert(asset.id, asset.clone());
                }

                self.event_bus.emit(AppEvent::AssetAnalyzed {
                    asset: asset.clone(),
                });
                self.job_store.set_succeeded(job_id, None)?;
                self.event_bus.emit(AppEvent::JobFinished { job_id });
                Ok(())
            }

            JobSpec::GenerateProxy { asset_id } => {
                let _permit = self.sem_proxy.acquire().await.map_err(|e| {
                    snapshort_usecases::AppError::Other(format!("Proxy lane unavailable: {e}"))
                })?;

                let asset = {
                    let store = self.assets.read().await;
                    store.get(&asset_id).cloned()
                };

                let Some(mut asset) = asset else {
                    self.job_store
                        .set_failed(job_id, format!("Asset not found: {asset_id}"))?;
                    self.event_bus.emit(AppEvent::JobFailed {
                        job_id,
                        error: "Asset not found".into(),
                    });
                    return Ok(());
                };

                asset.status = AssetStatus::ProxyGenerating { progress: 0 };
                asset.touch();
                {
                    let mut store = self.assets.write().await;
                    store.insert(asset.id, asset.clone());
                }
                self.event_bus.emit(AppEvent::AssetUpdated {
                    asset: asset.clone(),
                });

                std::fs::create_dir_all(&self.proxy_dir).ok();

                if cancel.is_cancelled() {
                    self.job_store.set_canceled(job_id)?;
                    self.event_bus.emit(AppEvent::JobCanceled { job_id });

                    {
                        let mut store = self.assets.write().await;
                        if let Some(asset) = store.get_mut(&asset_id) {
                            asset.status = AssetStatus::Error("Proxy canceled".into());
                            asset.touch();
                            self.event_bus.emit(AppEvent::AssetUpdated {
                                asset: asset.clone(),
                            });
                        }
                    }
                    return Ok(());
                }

                let media = self.media.clone();
                let out_dir = self.proxy_dir.clone();
                let asset_uuid = asset.id.0;
                let input_path = asset.path.clone();
                let progress_assets = self.assets.clone();
                let progress_bus = self.event_bus.sender();
                let progress_store = self.job_store.clone();
                let report: std::sync::Arc<dyn Fn(u8) + Send + Sync> =
                    std::sync::Arc::new(move |pct| {
                        if let Ok(mut guard) = progress_assets.try_write() {
                            if let Some(a) = guard.get_mut(&asset_id) {
                                a.status = AssetStatus::ProxyGenerating { progress: pct };
                                a.touch();
                                let snapshot = a.clone();
                                drop(guard);
                                progress_bus
                                    .send(AppEvent::AssetUpdated { asset: snapshot })
                                    .ok();
                            }
                        }
                        let _ = progress_store.set_progress(job_id, pct);
                        progress_bus
                            .send(AppEvent::JobProgress {
                                job_id,
                                progress: pct,
                                message: Some("Generating proxy…".into()),
                            })
                            .ok();
                    });
                let proxy_result = spawn_blocking(move || {
                    media.create_proxy(asset_uuid, &input_path, &out_dir, Some(report))
                })
                .await
                .map_err(|e| snapshort_usecases::AppError::Other(format!("Join error: {e}")))?;
                let proxy = match proxy_result {
                    Ok(proxy) => proxy,
                    Err(MediaError::NotFound(missing)) => {
                        self.fail_offline(job_id, asset, missing).await;
                        return Ok(());
                    }
                    Err(e) => {
                        return Err(snapshort_usecases::AppError::Other(format!(
                            "Proxy generation failed: {e}"
                        )));
                    }
                };

                asset.proxy = Some(proxy);
                asset.status = AssetStatus::ProxyReady;
                asset.touch();
                {
                    let mut store = self.assets.write().await;
                    store.insert(asset.id, asset.clone());
                }

                self.event_bus.emit(AppEvent::AssetProxyComplete {
                    asset: asset.clone(),
                });
                self.job_store.set_succeeded(job_id, None)?;
                self.event_bus.emit(AppEvent::JobFinished { job_id });
                Ok(())
            }
        }
    }

    /// Mark an asset offline (its source file is gone) and fail the job
    /// with an actionable message. The asset keeps its id, so timeline
    /// references and snapshots stay valid for a later relink.
    async fn fail_offline(&self, job_id: Uuid, mut asset: Asset, missing: String) {
        asset.status = AssetStatus::Offline;
        asset.touch();
        {
            let mut store = self.assets.write().await;
            store.insert(asset.id, asset.clone());
        }
        self.event_bus.emit(AppEvent::AssetUpdated {
            asset: asset.clone(),
        });
        if let Err(e) = self
            .job_store
            .set_failed(job_id, format!("Media file not found: {missing}"))
        {
            tracing::warn!("Could not record offline job failure for {job_id}: {e}");
        }
        self.event_bus.emit(AppEvent::JobFailed {
            job_id,
            error: format!("Media file not found: {missing}"),
        });
    }
}

fn kind_and_payload(spec: &JobSpec) -> AppResult<(String, String)> {
    let kind = match spec {
        JobSpec::AnalyzeAsset { .. } => "analyze_asset".to_string(),
        JobSpec::GenerateProxy { .. } => "generate_proxy".to_string(),
    };
    let payload_json = serde_json::to_string(spec)?;
    Ok((kind, payload_json))
}

#[cfg(test)]
mod offline_tests {
    use super::*;
    use snapshort_usecases::AssetType;

    #[tokio::test]
    async fn analyze_missing_file_marks_asset_offline() {
        let dir = tempfile::tempdir().unwrap();
        let bus = EventBus::new();
        let rx = bus.receiver();
        let jobs = JobsService::new(
            JobStore::new(dir.path().join("jobs")),
            bus,
            dir.path().join("proxies"),
        );
        let asset = Asset::new(dir.path().join("gone.mp4"), AssetType::Video);
        let id = asset.id;
        jobs.insert_asset(asset).await;
        jobs.submit(JobSpec::AnalyzeAsset { asset_id: id })
            .await
            .unwrap();

        // The background job probes, finds nothing, and reports Offline.
        let mut saw_offline = false;
        let mut saw_failed = false;
        let deadline = tokio::time::Instant::now() + web_time::Duration::from_secs(5);
        while !(saw_offline && saw_failed) {
            let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
            assert!(
                !remaining.is_zero(),
                "timed out waiting for offline marking"
            );
            match tokio::time::timeout(remaining, rx.recv_async()).await {
                Ok(Ok(AppEvent::AssetUpdated { asset }))
                    if asset.id == id && matches!(asset.status, AssetStatus::Offline) =>
                {
                    saw_offline = true;
                }
                Ok(Ok(AppEvent::JobFailed { error, .. }))
                    if error.contains("Media file not found") =>
                {
                    saw_failed = true;
                }
                Ok(Ok(_)) => {}
                _ => panic!("event channel closed before offline marking"),
            }
        }
    }
}
