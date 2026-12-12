#![cfg(target_arch = "wasm32")]
//! Browser persistence for the web shell (yadaw `wasm_persist.rs` pattern).
//!
//! OPFS is the web counterpart of the native file stores
//! (`snapshort-infra-store`): project snapshots, autosave, recents as JSON.

pub mod keys {
    pub const DIR_PROJECTS: &str = "projects";
    pub const DIR_TEMPLATES: &str = "templates";
    pub const FILE_AUTOSAVE: &str = "autosave.json";
    pub const FILE_RECENT: &str = "recent.json";

    pub fn project_key(name: &str) -> String {
        format!("{DIR_PROJECTS}/{name}")
    }

    pub fn template_key(name: &str) -> String {
        format!("{DIR_TEMPLATES}/{name}.snap")
    }

    pub fn sound_key(name: &str) -> String {
        format!("sounds/{name}")
    }

    pub fn model_key(id: &str, name: &str) -> String {
        format!("models/{id}/{name}")
    }
}

/// Create the OPFS project directories. Call once at startup.
/// Read a downloaded speech-model file, if present.
pub async fn read_model_file(id: &str, name: &str) -> Option<Vec<u8>> {
    ropfs::read(&keys::model_key(id, name)).await.ok()
}

/// Byte length of a stored model file (0 when absent).
pub async fn model_file_len(id: &str, name: &str) -> u64 {
    ropfs::metadata(&keys::model_key(id, name))
        .await
        .ok()
        .and_then(|m| m.len)
        .unwrap_or(0)
}

/// Store a downloaded speech-model file.
pub async fn write_model_file(id: &str, name: &str, data: &[u8]) -> Result<(), String> {
    ropfs::ensure_dir(&format!("models/{id}"))
        .await
        .map_err(|e| format!("OPFS mkdir models/{id}: {e}"))?;
    ropfs::write(&keys::model_key(id, name), data)
        .await
        .map_err(|e| format!("OPFS write model {id}/{name}: {e}"))
}

/// Read a downloaded catalogue sound file, if present.
pub async fn read_sound(name: &str) -> Option<Vec<u8>> {
    ropfs::read(&keys::sound_key(name)).await.ok()
}

/// Byte length of a stored sound file (0 when absent).
pub async fn sound_len(name: &str) -> u64 {
    ropfs::metadata(&keys::sound_key(name))
        .await
        .ok()
        .and_then(|m| m.len)
        .unwrap_or(0)
}

/// Store a downloaded catalogue sound file.
pub async fn write_sound(name: &str, data: &[u8]) -> Result<(), String> {
    ropfs::ensure_dir("sounds")
        .await
        .map_err(|e| format!("OPFS mkdir sounds: {e}"))?;
    ropfs::write(&keys::sound_key(name), data)
        .await
        .map_err(|e| format!("OPFS write sound {name}: {e}"))
}

/// Stored sound file names (empty when the catalogue dir does not exist yet).
pub async fn list_sound_files() -> Vec<String> {
    ropfs::list_dir("sounds").await.unwrap_or_default()
}

pub async fn init() -> Result<(), String> {
    ropfs::ensure_dir(keys::DIR_PROJECTS)
        .await
        .map_err(|e| format!("OPFS init: {e}"))?;
    ropfs::ensure_dir(keys::DIR_TEMPLATES)
        .await
        .map_err(|e| format!("OPFS init: {e}"))?;
    Ok(())
}

/// Write a named project template snapshot.
pub async fn save_template(name: &str, data: &[u8]) -> Result<(), String> {
    let key = keys::template_key(name);
    ropfs::write(&key, data)
        .await
        .map_err(|e| format!("OPFS write {key}: {e}"))
}

/// Read a named template snapshot, if any.
pub async fn load_template(name: &str) -> Option<Vec<u8>> {
    ropfs::read(&keys::template_key(name)).await.ok()
}

/// Template names (file stems), sorted.
pub async fn list_templates() -> Vec<String> {
    let Ok(entries) = ropfs::list_dir(keys::DIR_TEMPLATES).await else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .into_iter()
        .filter_map(|e| e.strip_suffix(".snap").map(str::to_string))
        .collect();
    names.sort();
    names
}

/// Delete a named template.
pub async fn delete_template(name: &str) -> Result<(), String> {
    ropfs::remove(&keys::template_key(name))
        .await
        .map_err(|e| format!("OPFS remove template {name}: {e}"))
}

/// Write a project snapshot to browser storage.
pub async fn save_project(name: &str, data: &[u8]) -> Result<(), String> {
    let key = keys::project_key(name);
    ropfs::write(&key, data)
        .await
        .map_err(|e| format!("OPFS write {key}: {e}"))?;
    remember_recent(name).await;
    Ok(())
}

/// Write the autosave snapshot.
pub async fn save_autosave(data: &[u8]) -> Result<(), String> {
    ropfs::write(keys::FILE_AUTOSAVE, data)
        .await
        .map_err(|e| format!("OPFS autosave: {e}"))?;
    // Rolling versions, mirroring the desktop store's keep-newest-5 pruning,
    // so a corrupt or truncated latest autosave still has recent fallbacks.
    let secs = web_time::SystemTime::now()
        .duration_since(web_time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);
    if ropfs::ensure_dir("autosaves").await.is_ok() {
        let version_key = format!("autosaves/autosave-{secs}.json");
        if ropfs::write(&version_key, data).await.is_ok() {
            let mut versions = ropfs::list_dir("autosaves").await.unwrap_or_default();
            versions.sort();
            let keep = 5usize;
            if versions.len() > keep {
                for old in &versions[..versions.len() - keep] {
                    let _ = ropfs::remove(&format!("autosaves/{old}")).await;
                }
            }
        }
    }
    Ok(())
}

/// Read the autosave snapshot, if any.
pub async fn load_autosave() -> Option<Vec<u8>> {
    ropfs::read(keys::FILE_AUTOSAVE).await.ok()
}

/// Recent project names, most recent first.
pub async fn load_recent() -> Vec<String> {
    ropfs::read(keys::FILE_RECENT)
        .await
        .ok()
        .and_then(|b: Vec<u8>| serde_json::from_slice::<Vec<String>>(&b).ok())
        .unwrap_or_default()
}

async fn remember_recent(name: &str) {
    let mut recent = load_recent().await;
    recent.retain(|n| n != name);
    recent.insert(0, name.to_string());
    recent.truncate(8);
    if let Ok(bytes) = serde_json::to_vec(&recent) {
        let _ = ropfs::write(keys::FILE_RECENT, &bytes).await;
    }
}
