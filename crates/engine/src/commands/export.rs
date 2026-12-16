//! Interchange commands: write a cut out for another tool, bring captions in.

use std::path::PathBuf;

use serde_json::{Value, json};
use snapshort_interchange::{self, Rate};

use crate::commands::cmd;
use crate::params::{self, require_str};
use crate::{EngineError, Session};

use super::{RunFuture, has_project, query};

pub fn specs() -> Vec<crate::commands::CommandSpec> {
    vec![
        cmd!(
            "export.fcpxml",
            "Export FCPXML",
            ["File", "Export", "FCPXML"],
            None::<&'static str>,
            "{\"path\": string}",
            has_project,
            run_fcpxml
        ),
        cmd!(
            "export.edl",
            "Export EDL",
            ["File", "Export", "EDL"],
            None::<&'static str>,
            "{\"path\": string}",
            has_project,
            run_edl
        ),
        cmd!(
            "export.srt",
            "Export Captions",
            ["File", "Export", "SRT"],
            None::<&'static str>,
            "{\"path\": string}",
            has_project,
            run_srt
        ),
        cmd!(
            "captions.import",
            "Import Captions",
            ["File", "Import", "Captions"],
            None::<&'static str>,
            "{\"path\": string, \"track\"?: id, \"start\"?: time}",
            has_project,
            run_import_captions
        ),
        cmd!(
            "export.otio",
            "Export OpenTimelineIO",
            ["File", "Export", "OpenTimelineIO"],
            None::<&'static str>,
            "{\"path\": string}",
            has_project,
            run_otio
        ),
        cmd!(
            "export.fcp7",
            "Export FCP7 XML",
            ["File", "Export", "FCP7 XML"],
            None::<&'static str>,
            "{\"path\": string}",
            has_project,
            run_fcp7
        ),
        cmd!(
            "export.aaf",
            "Export AAF",
            ["File", "Export", "AAF"],
            None::<&'static str>,
            "{\"path\": string}",
            has_project,
            run_aaf
        ),
        cmd!(
            "export.omf",
            "Export OMF",
            ["File", "Export", "OMF"],
            None::<&'static str>,
            "{\"path\": string}",
            has_project,
            run_omf
        ),
        cmd!(
            "export.frame",
            "Export Frame",
            ["File", "Export", "Frame"],
            None::<&'static str>,
            "{\"path\": string, \"at\"?: time}",
            has_project,
            run_export_frame
        ),
        cmd!(
            "timeline.import",
            "Import Timeline",
            ["File", "Import", "Timeline"],
            None::<&'static str>,
            "{\"path\": string, \"mode\"?: \"merge\" | \"replace\", \"format\"?: string}",
            has_project,
            run_import_timeline
        ),
        query!("export.formats", "Export Formats", "{}", run_formats),
    ]
}

/// The sequence frame rate: the first video clip's, else the session's.
fn rate_of(session: &Session, timeline: &miniter_domain::Timeline) -> Rate {
    let fps = timeline
        .tracks
        .iter()
        .flat_map(|t| &t.clips)
        .find_map(|c| match &c.kind {
            miniter_domain::ClipKind::Video(v) if v.fps > 0.0 => Some(v.fps),
            _ => None,
        })
        .unwrap_or(session.fps() as f64);
    Rate::from_f64(fps)
}

/// An asset's file stem, for clip names in exported documents.
fn source_name(path: &str) -> String {
    std::path::Path::new(path)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("clip")
        .to_string()
}

fn output_path(p: &Value, cmd: &str) -> Result<PathBuf, EngineError> {
    params::require_file(p, "path", cmd)
}

fn write_out(path: &std::path::Path, body: &str, cmd: &str) -> Result<Value, EngineError> {
    std::fs::write(path, body)
        .map_err(|e| EngineError::bad(cmd, format!("cannot write {}: {e}", path.display())))?;
    Ok(json!({
        "ok": true,
        "path": path.display().to_string(),
        "bytes": body.len(),
    }))
}

fn run_fcpxml<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let path = output_path(p, "export.fcpxml")?;
        let timeline = s
            .services()
            .project
            .current_timeline()
            .await
            .ok_or(EngineError::NoProject)?;
        let name = s
            .services()
            .project
            .current_project()
            .await
            .map(|project| project.meta.name)
            .unwrap_or_else(|| "Snapshort".into());
        let rate = rate_of(s, &timeline);
        let xml = snapshort_interchange::export_fcpxml(&name, &timeline, rate, &|path: &str| {
            source_name(path)
        });
        write_out(&path, &xml, "export.fcpxml")
    })
}

fn run_edl<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let path = output_path(p, "export.edl")?;
        let timeline = s
            .services()
            .project
            .current_timeline()
            .await
            .ok_or(EngineError::NoProject)?;
        let name = s
            .services()
            .project
            .current_project()
            .await
            .map(|project| project.meta.name)
            .unwrap_or_else(|| "Snapshort".into());
        let rate = rate_of(s, &timeline);
        let edl = snapshort_interchange::export_edl(&name, &timeline, rate);
        write_out(&path, &edl, "export.edl")
    })
}

async fn current(s: &Session) -> Result<(miniter_domain::Timeline, String), EngineError> {
    let timeline = s
        .services()
        .project
        .current_timeline()
        .await
        .ok_or(EngineError::NoProject)?;
    let name = s
        .services()
        .project
        .current_project()
        .await
        .map(|project| project.meta.name)
        .unwrap_or_else(|| "Snapshort".into());
    Ok((timeline, name))
}

fn run_otio<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let path = output_path(p, "export.otio")?;
        let (timeline, name) = current(s).await?;
        let rate = rate_of(s, &timeline);
        let doc = snapshort_interchange::export_otio(&name, &timeline, rate, &|path: &str| {
            source_name(path)
        })
        .map_err(|e| EngineError::bad("export.otio", e.to_string()))?;
        write_out(&path, &doc, "export.otio")
    })
}

fn run_fcp7<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let path = output_path(p, "export.fcp7")?;
        let (timeline, _) = current(s).await?;
        let rate = rate_of(s, &timeline);
        let xml = snapshort_interchange::fcp7::export(&timeline, rate);
        write_out(&path, &xml, "export.fcp7")
    })
}

fn run_aaf<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let path = output_path(p, "export.aaf")?;
        let (timeline, _) = current(s).await?;
        let rate = rate_of(s, &timeline);
        let bytes = snapshort_interchange::export_aaf(&timeline, rate);
        std::fs::write(&path, &bytes).map_err(|e| {
            EngineError::bad(
                "export.aaf",
                format!("cannot write {}: {e}", path.display()),
            )
        })?;
        Ok(json!({"ok": true, "path": path.display().to_string(), "bytes": bytes.len()}))
    })
}

fn run_omf<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let path = output_path(p, "export.omf")?;
        let (timeline, _) = current(s).await?;
        let rate = rate_of(s, &timeline);
        let bytes = snapshort_interchange::export_omf(&timeline, rate);
        std::fs::write(&path, &bytes).map_err(|e| {
            EngineError::bad(
                "export.omf",
                format!("cannot write {}: {e}", path.display()),
            )
        })?;
        Ok(json!({"ok": true, "path": path.display().to_string(), "bytes": bytes.len()}))
    })
}

fn run_export_frame<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let path = output_path(p, "export.frame")?;
        let at = params::time_at(p, "at", s.fps());
        let png = s.render_frame_png(at, 0).await?;
        std::fs::write(&path, &png).map_err(|e| {
            EngineError::bad(
                "export.frame",
                format!("cannot write {}: {e}", path.display()),
            )
        })?;
        Ok(json!({"ok": true, "path": path.display().to_string(), "bytes": png.len()}))
    })
}

fn run_import_timeline<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let path = params::require_file(p, "path", "timeline.import")?;
        let mode = params::str_p(p, "mode").unwrap_or("merge").to_string();
        let forced = params::str_p(p, "format").map(str::to_string);
        let ext = forced
            .clone()
            .or_else(|| {
                path.extension()
                    .and_then(|e| e.to_str())
                    .map(str::to_string)
            })
            .unwrap_or_default()
            .to_ascii_lowercase();
        let rate = Rate::from_f64(s.fps() as f64);
        let read_bytes = |p: &std::path::Path| -> Result<Vec<u8>, EngineError> {
            std::fs::read(p).map_err(|e| {
                EngineError::bad(
                    "timeline.import",
                    format!("cannot read {}: {e}", p.display()),
                )
            })
        };
        let imported: miniter_domain::Timeline = match ext.as_str() {
            "otio" => {
                let bytes = read_bytes(&path)?;
                let text = String::from_utf8_lossy(&bytes);
                snapshort_interchange::import_otio(&text)
                    .map_err(|e| EngineError::bad("timeline.import", e.to_string()))?
            }
            "xml" | "xmeml" => {
                let bytes = read_bytes(&path)?;
                let text = String::from_utf8_lossy(&bytes);
                match snapshort_interchange::fcp7::import(&text) {
                    Ok(tl) => tl,
                    Err(_) => snapshort_interchange::import_fcpxml(&text)
                        .map_err(|e| EngineError::bad("timeline.import", e.to_string()))?,
                }
            }
            "fcpxml" => {
                let bytes = read_bytes(&path)?;
                let text = String::from_utf8_lossy(&bytes);
                snapshort_interchange::import_fcpxml(&text)
                    .map_err(|e| EngineError::bad("timeline.import", e.to_string()))?
            }
            "edl" => {
                let bytes = read_bytes(&path)?;
                let text = String::from_utf8_lossy(&bytes);
                snapshort_interchange::import_edl(&text, rate)
                    .map_err(|e| EngineError::bad("timeline.import", e.to_string()))?
            }
            "aaf" => {
                let bytes = read_bytes(&path)?;
                snapshort_interchange::import_aaf(&bytes)
                    .map_err(|e| EngineError::bad("timeline.import", e.to_string()))?
            }
            "omf" => {
                let bytes = read_bytes(&path)?;
                snapshort_interchange::import_omf(&bytes)
                    .map_err(|e| EngineError::bad("timeline.import", e.to_string()))?
            }
            other => {
                return Err(EngineError::bad(
                    "timeline.import",
                    format!(
                        "unknown timeline format `.{other}` (otio, xml/xmeml, fcpxml, edl, aaf, omf)"
                    ),
                ));
            }
        };

        if mode == "replace" {
            let existing = s
                .services()
                .project
                .current_timeline()
                .await
                .ok_or(EngineError::NoProject)?;
            let mut cmds: Vec<miniter_usecases::EditCommand> = Vec::new();
            for track in &existing.tracks {
                cmds.push(miniter_usecases::EditCommand::RemoveTrack { track_id: track.id });
            }
            for track in &imported.tracks {
                cmds.push(miniter_usecases::EditCommand::AddTrack {
                    kind: track.kind,
                    name: track.name.clone(),
                    track_id: Some(track.id),
                });
            }
            let clip_total: usize = imported.tracks.iter().map(|t| t.clips.len()).sum();
            let track_total = imported.tracks.len();
            for track in &imported.tracks {
                for clip in &track.clips {
                    cmds.push(miniter_usecases::EditCommand::AddClip {
                        track_id: track.id,
                        clip: clip.clone(),
                    });
                }
            }
            crate::commands::apply_batch(s, cmds, "Import Timeline").await?;
            return Ok(
                json!({"ok": true, "mode": "replace", "clips": clip_total, "tracks": track_total}),
            );
        }
        merge_import(s, imported).await
    })
}

async fn merge_import(
    s: &Session,
    imported: miniter_domain::Timeline,
) -> Result<Value, EngineError> {
    let current = s
        .services()
        .project
        .current_timeline()
        .await
        .ok_or(EngineError::NoProject)?;
    let mut cmds: Vec<miniter_usecases::EditCommand> = Vec::new();
    let offset_us = current
        .tracks
        .iter()
        .flat_map(|t| &t.clips)
        .map(|c| c.timeline_end().0)
        .max()
        .unwrap_or(0);
    let mut id_map: std::collections::HashMap<miniter_domain::TrackId, miniter_domain::TrackId> =
        std::collections::HashMap::new();
    for track in &imported.tracks {
        let existing = current
            .tracks
            .iter()
            .find(|t| t.kind == track.kind && !t.locked)
            .map(|t| t.id);
        let target = match existing {
            Some(id) => id,
            None => {
                cmds.push(miniter_usecases::EditCommand::AddTrack {
                    kind: track.kind,
                    name: track.name.clone(),
                    track_id: Some(track.id),
                });
                track.id
            }
        };
        id_map.insert(track.id, target);
    }
    let mut clip_total = 0usize;
    for track in &imported.tracks {
        let Some(&target) = id_map.get(&track.id) else {
            continue;
        };
        for clip in &track.clips {
            let mut shifted = clip.clone();
            shifted.id = miniter_domain::ClipId::new();
            shifted.timeline_start =
                miniter_domain::Timestamp(shifted.timeline_start.0 + offset_us);
            cmds.push(miniter_usecases::EditCommand::AddClip {
                track_id: target,
                clip: shifted,
            });
            clip_total += 1;
        }
    }
    if cmds.is_empty() {
        return Ok(json!({"ok": true, "mode": "merge", "clips": 0}));
    }
    crate::commands::apply_batch(s, cmds, "Import Timeline (merge)").await?;
    Ok(json!({"ok": true, "mode": "merge", "clips": clip_total, "offsetUs": offset_us}))
}

fn run_srt<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let path = output_path(p, "export.srt")?;
        let timeline = s
            .services()
            .project
            .current_timeline()
            .await
            .ok_or(EngineError::NoProject)?;
        let srt = snapshort_interchange::export_srt(&timeline);
        write_out(&path, &srt, "export.srt")
    })
}

/// Bring an SRT file in as timed text clips on a text track.
fn run_import_captions<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let path = params::require_file(p, "path", "captions.import")?;
        let bytes = std::fs::read(&path).map_err(|e| {
            EngineError::bad(
                "captions.import",
                format!("cannot read {}: {e}", path.display()),
            )
        })?;
        let format = params::str_p(p, "format")
            .and_then(snapshort_captions::Format::from_name)
            .or_else(|| {
                snapshort_captions::detect(&bytes, path.extension().and_then(|e| e.to_str()))
            })
            .or_else(|| {
                path.extension()
                    .and_then(|e| e.to_str())
                    .and_then(snapshort_captions::Format::from_name)
            })
            .ok_or_else(|| {
                EngineError::bad(
                    "captions.import",
                    format!("cannot tell the caption format of {}", path.display()),
                )
            })?;
        let document = snapshort_captions::parse(&bytes, format).map_err(|why| {
            EngineError::bad(
                "captions.import",
                format!(
                    "no cues found in {} (not {}): {why}",
                    path.display(),
                    format.name()
                ),
            )
        })?;
        if document.cues.is_empty() {
            return Err(EngineError::bad(
                "captions.import",
                format!("no cues found in {}", path.display()),
            ));
        }
        let cues: Vec<snapshort_interchange::Cue> = document
            .cues
            .iter()
            .enumerate()
            .map(|(index, cue)| snapshort_interchange::Cue {
                index,
                start_us: cue.start,
                end_us: cue.end,
                text: cue.text.clone(),
            })
            .collect();
        let fps = s.fps();
        let start = params::time_at(p, "start", fps).unwrap_or(miniter_domain::Timestamp::ZERO);
        let clips =
            snapshort_interchange::clips_from_cues(&cues, miniter_domain::TextStyle::default());
        let timeline = s
            .services()
            .project
            .current_timeline()
            .await
            .ok_or(EngineError::NoProject)?;
        let track_id = match params::track_p(p, "track") {
            Some(id) => id,
            None => timeline
                .tracks
                .iter()
                .find(|t| t.kind == miniter_domain::TrackKind::Text && !t.locked)
                .map(|t| t.id)
                .ok_or_else(|| EngineError::bad("captions.import", "no unlocked text track"))?,
        };
        let commands: Vec<miniter_usecases::EditCommand> = clips
            .into_iter()
            .map(|mut clip| {
                clip.timeline_start = miniter_domain::Timestamp::from_micros(
                    clip.timeline_start.as_micros() + start.as_micros(),
                );
                miniter_usecases::EditCommand::AddClip { track_id, clip }
            })
            .collect();
        let cues_seen = commands.len();
        crate::commands::apply_batch(s, commands, "Import Captions").await?;
        Ok(json!({
            "ok": true,
            "cues": cues_seen,
            "track": track_id.0.to_string(),
        }))
    })
}

fn run_formats<'a>(s: &'a Session, _p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let timeline = s.services().project.current_timeline().await;
        let rate = timeline
            .as_ref()
            .map(|timeline| rate_of(s, timeline).as_f64())
            .unwrap_or(s.fps() as f64);
        Ok(json!({
            "export": {
                "fcpxml": {"extension": "fcpxml", "label": "Final Cut Pro XML"},
                "fcp7": {"extension": "xml", "label": "FCP7 XML (xmeml)"},
                "otio": {"extension": "otio", "label": "OpenTimelineIO"},
                "edl": {"extension": "edl", "label": "CMX3600 EDL"},
                "aaf": {"extension": "aaf", "label": "AAF (Edit Protocol)"},
                "omf": {"extension": "omf", "label": "OMF 2.0"},
                "srt": {"extension": "srt", "label": "SubRip captions"},
                "frame": {"extension": "png", "label": "PNG frame"},
            },
            "import": ["otio", "xml", "xmeml", "fcpxml", "edl", "aaf", "omf"],
            "frameRate": rate,
        }))
    })
}

/// Names a source after its stem, for tooltips and exports.
pub fn describe_source(path: &str) -> String {
    require_str(&json!({}), "path", "export.fcpxml")
        .map(|_| source_name(path))
        .unwrap_or_else(|_| source_name(path))
}
