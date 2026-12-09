//! Project templates: named snapshots saved from the current project and
//! instantiated later as a fresh project (the desktop counterpart of the
//! web OPFS template store).

use serde_json::{Value, json};

use crate::commands::cmd;
use crate::params;
use crate::{EngineError, Session};

use super::{RunFuture, always, has_project, query};

pub fn specs() -> Vec<crate::commands::CommandSpec> {
    vec![
        query!("template.list", "List Templates", "{}", run_list),
        cmd!(
            "template.save",
            "Save Template",
            ["File"],
            None::<&'static str>,
            "{\"name\": string}",
            has_project,
            run_save
        ),
        cmd!(
            "template.instantiate",
            "Instantiate Template",
            ["File"],
            None::<&'static str>,
            "{\"name\": string}",
            always,
            run_instantiate
        ),
        cmd!(
            "template.delete",
            "Delete Template",
            [],
            None::<&'static str>,
            "{\"name\": string}",
            always,
            run_delete
        ),
    ]
}

fn clean_name(name: &str) -> Result<String, EngineError> {
    let name = name.trim();
    if name.is_empty()
        || name.contains('/')
        || name.contains('\\')
        || name.contains("..")
        || name.contains('\0')
    {
        return Err(EngineError::bad(
            "template",
            "template name must be a plain file name",
        ));
    }
    Ok(name.to_string())
}

fn list_names(s: &Session) -> Vec<String> {
    let dir = s.templates_dir();
    let Ok(entries) = std::fs::read_dir(&dir) else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().into_owned();
            name.strip_suffix(".snap").map(str::to_string)
        })
        .collect();
    names.sort();
    names
}

fn template_path(s: &Session, name: &str) -> std::path::PathBuf {
    s.templates_dir().join(format!("{name}.snap"))
}

fn run_list<'a>(s: &'a Session, _p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let names = list_names(s);
        s.emit_templates_changed(names.clone(), String::new());
        Ok(json!({"templates": names, "count": names.len()}))
    })
}

fn run_save<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let name = clean_name(params::require_str(p, "name", "template.save")?)?;
        let project = s
            .services()
            .project
            .current_project()
            .await
            .ok_or(EngineError::NoProject)?;
        let assets = s.services().project.list_assets().await;
        let markers = s.markers().clone();
        let snapshot =
            snapshort_usecases::ProjectSnapshot::new(project, assets, markers);
        let bytes = serde_json::to_vec_pretty(&snapshot)
            .map_err(|e| EngineError::Other(e.to_string()))?;
        let dir = s.templates_dir();
        std::fs::create_dir_all(&dir).map_err(|e| EngineError::Other(e.to_string()))?;
        std::fs::write(template_path(s, &name), bytes)
            .map_err(|e| EngineError::Other(e.to_string()))?;
        let names = list_names(s);
        s.emit_templates_changed(names, format!("Template saved: {name}"));
        Ok(json!({"ok": true, "name": name}))
    })
}

fn run_instantiate<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let name = clean_name(params::require_str(p, "name", "template.instantiate")?)?;
        let path = template_path(s, &name);
        if !path.exists() {
            return Err(EngineError::bad(
                "template.instantiate",
                format!("no template `{name}`"),
            ));
        }
        s.dispatch(crate::SessionCommand::Project(
            snapshort_usecases::ProjectCommand::Open { path },
        ))
        .await?;
        s.set_timeline_fps_from_clips(
            &s.services()
                .project
                .current_timeline()
                .await
                .ok_or(EngineError::NoProject)?,
        );
        s.emit_templates_changed(list_names(s), format!("Template loaded: {name}"));
        Ok(json!({"ok": true, "name": name}))
    })
}

fn run_delete<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let name = clean_name(params::require_str(p, "name", "template.delete")?)?;
        let path = template_path(s, &name);
        if !path.exists() {
            return Err(EngineError::bad(
                "template.delete",
                format!("no template `{name}`"),
            ));
        }
        std::fs::remove_file(&path).map_err(|e| EngineError::Other(e.to_string()))?;
        s.emit_templates_changed(list_names(s), format!("Template deleted: {name}"));
        Ok(json!({"ok": true, "deleted": name}))
    })
}
