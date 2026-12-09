//! Multiple sequences per project: create, switch, duplicate, rename, delete.
//!
//! The active sequence's timeline lives in the editor project; the others
//! ride along in the snapshot as stored sequences.

use serde_json::{Value, json};

use crate::commands::cmd;
use crate::params;
use crate::{EngineError, Session};

use super::{RunFuture, has_project, query};

pub fn specs() -> Vec<crate::commands::CommandSpec> {
    vec![
        query!("sequence.list", "List Sequences", "{}", run_list),
        cmd!(
            "sequence.create",
            "New Sequence",
            ["Sequence"],
            None::<&'static str>,
            "{\"name\": string}",
            has_project,
            run_create
        ),
        cmd!(
            "sequence.switch",
            "Switch Sequence",
            [],
            None::<&'static str>,
            "{\"name\": string}",
            has_project,
            run_switch
        ),
        cmd!(
            "sequence.duplicate",
            "Duplicate Sequence",
            [],
            None::<&'static str>,
            "{\"newName\": string, \"name\"?: string}",
            has_project,
            run_duplicate
        ),
        cmd!(
            "sequence.delete",
            "Delete Sequence",
            [],
            None::<&'static str>,
            "{\"name\": string}",
            has_project,
            run_delete
        ),
        cmd!(
            "sequence.rename",
            "Rename Sequence",
            [],
            None::<&'static str>,
            "{\"name\": string, \"newName\": string}",
            has_project,
            run_rename
        ),
    ]
}

async fn report(s: &Session) -> Value {
    let (active, names) = s.services().project.sequence_names().await;
    json!({"active": active, "sequences": names})
}

fn run_list<'a>(s: &'a Session, _p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move { Ok(report(s).await) })
}

fn run_create<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let name = params::require_str(p, "name", "sequence.create")?;
        s.services()
            .project
            .create_sequence(name)
            .await
            .map_err(EngineError::from)?;
        Ok(report(s).await)
    })
}

fn run_switch<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let name = params::require_str(p, "name", "sequence.switch")?;
        s.services()
            .project
            .switch_sequence(name)
            .await
            .map_err(EngineError::from)?;
        s.set_timeline_fps_from_clips(
            &s.services()
                .project
                .current_timeline()
                .await
                .ok_or(EngineError::NoProject)?,
        );
        Ok(report(s).await)
    })
}

fn run_duplicate<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let new_name = params::require_str(p, "newName", "sequence.duplicate")?;
        let (active, _) = s.services().project.sequence_names().await;
        let source = params::str_p(p, "name").unwrap_or(&active);
        s.services()
            .project
            .duplicate_sequence(source, new_name)
            .await
            .map_err(EngineError::from)?;
        Ok(report(s).await)
    })
}

fn run_delete<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let name = params::require_str(p, "name", "sequence.delete")?;
        s.services()
            .project
            .delete_sequence(name)
            .await
            .map_err(EngineError::from)?;
        Ok(report(s).await)
    })
}

fn run_rename<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let name = params::require_str(p, "name", "sequence.rename")?;
        let new_name = params::require_str(p, "newName", "sequence.rename")?;
        s.services()
            .project
            .rename_sequence(name, new_name)
            .await
            .map_err(EngineError::from)?;
        Ok(report(s).await)
    })
}
