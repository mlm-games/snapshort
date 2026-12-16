pub mod assets;
pub mod chrome;
pub mod dnd;
pub mod editor;
pub mod inspector;
pub mod panels;
pub mod timeline;

use crate::state::Store;
use miniter_domain::ExportRange;
use miniter_usecases::EditCommand;
use repose_core::input::Key;
use repose_core::locals::set_theme_default;
use repose_core::prelude::{Theme, theme};
use repose_core::{Color, ColorScheme};
use repose_core::{Dispose, Modifier, View, scoped_effect, shortcuts};
use repose_material::material3::MaterialTheme;
use repose_ui::Box;
use repose_ui::ViewExt;
use snapshort_usecases::{PlaybackCommand, ProjectCommand};
use std::rc::Rc;

fn snapshort_theme() -> Theme {
    let colors = ColorScheme {
        primary: Color::from_hex("#CDB4FF"),
        on_primary: Color::from_hex("#2A1458"),
        primary_container: Color::from_hex("#3B2A63"),
        on_primary_container: Color::from_hex("#E9DEFF"),

        secondary: Color::from_hex("#B4A6D6"),
        on_secondary: Color::from_hex("#241A3F"),
        secondary_container: Color::from_hex("#2B2440"),
        on_secondary_container: Color::from_hex("#E4DBFF"),

        tertiary: Color::from_hex("#7DDAA0"),
        on_tertiary: Color::from_hex("#00391F"),
        tertiary_container: Color::from_hex("#0A4A2E"),
        on_tertiary_container: Color::from_hex("#B8F5D0"),

        error: Color::from_hex("#FF6B7A"),
        on_error: Color::from_hex("#3B0008"),
        error_container: Color::from_hex("#8C1D18"),
        on_error_container: Color::from_hex("#FFDAD6"),

        background: Color::from_hex("#12141A"),
        on_background: Color::from_hex("#E8EAED"),
        surface: Color::from_hex("#1A1D24"),
        on_surface: Color::from_hex("#E8EAED"),
        surface_variant: Color::from_hex("#2A2F3A"),
        on_surface_variant: Color::from_hex("#A8B0BD"),
        surface_container_lowest: Color::from_hex("#0C0E12"),
        surface_container_low: Color::from_hex("#161920"),
        surface_container: Color::from_hex("#1C2028"),
        surface_container_high: Color::from_hex("#242933"),
        surface_container_highest: Color::from_hex("#2E3440"),
        surface_bright: Color::from_hex("#2A303C"),
        surface_dim: Color::from_hex("#12141A"),
        surface_tint: Color::from_hex("#CDB4FF"),

        inverse_surface: Color::from_hex("#E8EAED"),
        inverse_on_surface: Color::from_hex("#1A1D24"),
        inverse_primary: Color::from_hex("#7B61C9"),

        outline: Color::from_hex("#3D4450"),
        outline_variant: Color::from_hex("#2A2F3A"),

        scrim: Color::from_hex("#000000"),
        shadow: Color::from_hex("#000000"),
        focus: Color::from_hex("#CDB4FF"),
        ..Default::default()
    };

    let mut theme = Theme::default().with_colors(colors);
    theme.typography.body_medium = repose_core::Sp(15.0);
    theme.typography.body_small = repose_core::Sp(13.0);
    theme.typography.label_large = repose_core::Sp(14.5);
    theme.typography.label_medium = repose_core::Sp(12.5);
    theme.typography.title_small = repose_core::Sp(14.5);
    theme
}

pub(crate) fn frame_us(store: &Store) -> i64 {
    let fps = store
        .state
        .project
        .get()
        .map(|p| p.export_profile.fps)
        .unwrap_or(24.0);
    if fps.is_finite() && fps > 0.0 {
        (1_000_000.0 / fps).round().clamp(1.0, 1_000_000.0) as i64
    } else {
        41_667
    }
}

pub(crate) fn nudge_selected(store: &Store, frames: i64) {
    let Some(clip_id) = store.state.selected_clip_id.get() else {
        return;
    };
    let Some(timeline) = store.state.timeline.get() else {
        return;
    };
    let Some((track_id, clip)) = timeline
        .tracks
        .iter()
        .find_map(|t| t.clip_by_id(clip_id).map(|c| (t.id, c)))
    else {
        return;
    };
    let new_start = clip.timeline_start.0 + frames * frame_us(store);
    let cmds = crate::views::timeline::geometry::move_commands(
        &timeline,
        clip_id,
        track_id,
        new_start.max(0),
        store.state.timeline_magnetic.get(),
        store.state.timeline_linkage.get(),
    );
    crate::views::timeline::geometry::dispatch_batch(store, "Nudge clip", cmds);
}

fn seek_to(store: &Store, us: i64) {
    store
        .state
        .play_range_mode
        .set(crate::state::PlayRangeMode::Off);
    let target = miniter_domain::Timestamp(us.max(0));
    store.state.playhead.set(target);
    store.dispatch_playback(PlaybackCommand::Seek { timestamp: target });
}

fn step_frames(store: &Store, frames: i64) {
    let next = store.state.playhead.get().0 + frames * frame_us(store);
    seek_to(store, next);
}

pub(crate) fn step_edit(store: &Store, forward: bool) {
    let Some(timeline) = store.state.timeline.get() else {
        return;
    };
    let playhead = store.state.playhead.get().0;
    let target_id = store.state.target_track_id.get();
    let mut edges: Vec<i64> = vec![0, timeline.duration_end().0];
    for track in &timeline.tracks {
        if target_id.is_some_and(|id| id != track.id) {
            continue;
        }
        for clip in &track.clips {
            edges.push(clip.timeline_start.0);
            edges.push(clip.timeline_end().0);
        }
    }
    edges.sort_unstable();
    edges.dedup();
    let target = if forward {
        edges.into_iter().find(|e| *e > playhead)
    } else {
        edges.into_iter().rev().find(|e| *e < playhead)
    };
    if let Some(us) = target {
        seek_to(store, us);
    }
}

fn toggle_tool(store: &Store, tool: crate::state::TimelineTool) {
    let current = store.state.timeline_tool.get();
    store.state.timeline_tool.set(if current == tool {
        crate::state::TimelineTool::Select
    } else {
        tool
    });
}

fn duplicate_selected(store: &Store) {
    store.duplicate_selected_clip();
}
fn zoom_by(store: &Store, factor: f32) {
    let zoom = store.state.timeline_zoom.get();
    store
        .state
        .timeline_zoom
        .set((zoom * factor).clamp(0.5, 12.0));
}

pub(crate) fn zoom_fit(store: &Store) {
    let viewport = *store.state.timeline_viewport_dp.borrow();
    let Some(timeline) = store.state.timeline.get() else {
        return;
    };
    let duration_us = timeline.duration_end().0;
    if viewport > 200.0 && duration_us > 0 {
        let usable = viewport - crate::views::timeline::geometry::TRACK_HEADER_WIDTH - 24.0;
        let dp_per_us = usable / duration_us as f32;
        let zoom = (dp_per_us * 10_000.0).clamp(0.5, 12.0);
        store.state.timeline_zoom.set(zoom);
    }
}

pub(crate) fn set_export_point(store: &Store, is_in: bool, clear: bool) {
    let playhead = store.state.playhead.get().0;
    if is_in {
        store
            .state
            .export_in_us
            .set(if clear { None } else { Some(playhead) });
    } else {
        store
            .state
            .export_out_us
            .set(if clear { None } else { Some(playhead) });
    }
    let range = ExportRange {
        start: store
            .state
            .export_in_us
            .get()
            .map(miniter_domain::Timestamp),
        end: store
            .state
            .export_out_us
            .get()
            .map(miniter_domain::Timestamp),
    };
    let label = match (range.start, range.end) {
        (Some(s), Some(e)) => format!(
            "Export range {}–{}",
            crate::views::timeline::geometry::format_ruler_time(s.0),
            crate::views::timeline::geometry::format_ruler_time(e.0)
        ),
        (Some(s), None) => format!(
            "Export in-point {}",
            crate::views::timeline::geometry::format_ruler_time(s.0)
        ),
        (None, Some(e)) => format!(
            "Export out-point {}",
            crate::views::timeline::geometry::format_ruler_time(e.0)
        ),
        (None, None) => "Export range cleared".to_string(),
    };
    store.dispatch_edit(EditCommand::SetExportRange { range: Some(range) });
    store.state.status_msg.set(label);
}

pub fn root_view(store: Rc<Store>) -> View {
    let store_for_shortcuts = store.clone();
    scoped_effect(move || {
        let handler_scope =
            shortcuts::InstallShortcutHandler(Rc::new(move |action| match action {
                shortcuts::Action::Save => {
                    let markers: Vec<_> = store_for_shortcuts
                        .state
                        .timeline_markers
                        .get()
                        .into_iter()
                        .map(|m| snapshort_usecases::TimelineMarkerData {
                            timestamp_us: m.timestamp_us,
                            label: m.label,
                            color: String::new(),
                            duration_us: 0,
                        })
                        .collect();
                    store_for_shortcuts.dispatch_project(ProjectCommand::Save { markers });
                    true
                }
                shortcuts::Action::Undo => {
                    store_for_shortcuts.dispatch_undo();
                    true
                }
                shortcuts::Action::Redo => {
                    store_for_shortcuts.dispatch_redo();
                    true
                }
                shortcuts::Action::Copy => {
                    store_for_shortcuts.copy_selected_clip();
                    true
                }
                shortcuts::Action::Cut => {
                    store_for_shortcuts.cut_selected_clip();
                    true
                }
                shortcuts::Action::Paste => {
                    store_for_shortcuts.paste_clip();
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:delete" => {
                    let ripple = store_for_shortcuts.state.timeline_magnetic.get();
                    store_for_shortcuts.delete_selected_clip(ripple);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:ripple-delete" => {
                    store_for_shortcuts.delete_selected_clip(true);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:delete-left" => {
                    let ripple = store_for_shortcuts.state.timeline_magnetic.get();
                    store_for_shortcuts.delete_left_of_playhead(ripple);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:delete-right" => {
                    let ripple = store_for_shortcuts.state.timeline_magnetic.get();
                    store_for_shortcuts.delete_right_of_playhead(ripple);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:extend-prev" => {
                    store_for_shortcuts.extend_edit_to_playhead(false);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:extend-next" => {
                    store_for_shortcuts.extend_edit_to_playhead(true);
                    true
                }
                shortcuts::Action::Custom(name)
                    if name.as_ref() == "timeline:select-at-playhead" =>
                {
                    store_for_shortcuts.select_at_playhead();
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:select-next-clip" => {
                    store_for_shortcuts.select_adjacent_clip(true);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:select-prev-clip" => {
                    store_for_shortcuts.select_adjacent_clip(false);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:source-in" => {
                    store_for_shortcuts.set_source_point(true);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:source-out" => {
                    store_for_shortcuts.set_source_point(false);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:insert-source" => {
                    crate::views::panels::insert_source_range(&store_for_shortcuts, false);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:overwrite-source" => {
                    crate::views::panels::insert_source_range(&store_for_shortcuts, true);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:lift-range" => {
                    store_for_shortcuts.lift_extract_range(false);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:extract-range" => {
                    store_for_shortcuts.lift_extract_range(true);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:paste-insert" => {
                    store_for_shortcuts.paste_insert();
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:add-edit" => {
                    store_for_shortcuts.split_all_at_playhead();
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:shuttle-back" => {
                    store_for_shortcuts.shuttle_step(-1);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:shuttle-stop" => {
                    store_for_shortcuts.shuttle_stop();
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:shuttle-fwd" => {
                    store_for_shortcuts.shuttle_step(1);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:volume-up" => {
                    store_for_shortcuts.adjust_clip_volume_db(1.0);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:volume-down" => {
                    store_for_shortcuts.adjust_clip_volume_db(-1.0);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:volume-up-many" => {
                    store_for_shortcuts.adjust_clip_volume_db(6.0);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:volume-down-many" => {
                    store_for_shortcuts.adjust_clip_volume_db(-6.0);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:nudge-left5" => {
                    nudge_selected(&store_for_shortcuts, -5);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:nudge-right5" => {
                    nudge_selected(&store_for_shortcuts, 5);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:target-clear" => {
                    store_for_shortcuts.clear_target();
                    true
                }
                shortcuts::Action::Custom(name)
                    if name.as_ref().starts_with("timeline:target-") =>
                {
                    if let Ok(n) = name["timeline:target-".len()..].parse::<usize>() {
                        store_for_shortcuts.toggle_target_track(n);
                    }
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:clip-start" => {
                    let us = store_for_shortcuts.clip_edge_us(false);
                    seek_to(&store_for_shortcuts, us);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:clip-end" => {
                    let us = store_for_shortcuts.clip_edge_us(true);
                    seek_to(&store_for_shortcuts, us);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:play-loop" => {
                    store_for_shortcuts.toggle_play_loop();
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:play-range-once" => {
                    store_for_shortcuts.play_range_once();
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:copy-attributes" => {
                    store_for_shortcuts.copy_attributes();
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:paste-attributes" => {
                    store_for_shortcuts.paste_attributes();
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:play-toggle" => {
                    store_for_shortcuts
                        .state
                        .play_range_mode
                        .set(crate::state::PlayRangeMode::Off);
                    if store_for_shortcuts.state.playback_state.get() == "Playing" {
                        store_for_shortcuts.dispatch_playback(PlaybackCommand::Pause);
                    } else {
                        store_for_shortcuts.dispatch_playback(PlaybackCommand::Play);
                    }
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:frame-back" => {
                    step_frames(&store_for_shortcuts, -1);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:frame-fwd" => {
                    step_frames(&store_for_shortcuts, 1);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:frame-back10" => {
                    step_frames(&store_for_shortcuts, -10);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:frame-fwd10" => {
                    step_frames(&store_for_shortcuts, 10);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:start" => {
                    seek_to(&store_for_shortcuts, 0);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:end" => {
                    let end = store_for_shortcuts
                        .state
                        .timeline
                        .get()
                        .map(|tl| tl.duration_end().0)
                        .unwrap_or(0);
                    seek_to(&store_for_shortcuts, end);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:prev-edit" => {
                    step_edit(&store_for_shortcuts, false);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:next-edit" => {
                    step_edit(&store_for_shortcuts, true);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:tool-blade" => {
                    toggle_tool(&store_for_shortcuts, crate::state::TimelineTool::Blade);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:tool-slip" => {
                    toggle_tool(&store_for_shortcuts, crate::state::TimelineTool::Slip);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:tool-roll" => {
                    toggle_tool(&store_for_shortcuts, crate::state::TimelineTool::Roll);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:tool-select" => {
                    store_for_shortcuts
                        .state
                        .timeline_tool
                        .set(crate::state::TimelineTool::Select);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:nudge-left" => {
                    nudge_selected(&store_for_shortcuts, -1);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:nudge-right" => {
                    nudge_selected(&store_for_shortcuts, 1);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:preview-axis" => {
                    let on = store_for_shortcuts.state.preview_axis.get();
                    store_for_shortcuts.state.preview_axis.set(!on);
                    if on {
                        store_for_shortcuts.state.preview_axis_us.set(None);
                    }
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:snap-toggle" => {
                    let on = store_for_shortcuts.state.timeline_snap.get();
                    store_for_shortcuts.state.timeline_snap.set(!on);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:mute" => {
                    if let Some(clip_id) = store_for_shortcuts.state.selected_clip_id.get() {
                        let muted = store_for_shortcuts
                            .state
                            .timeline
                            .get()
                            .and_then(|tl| {
                                tl.tracks
                                    .iter()
                                    .find_map(|t| t.clip_by_id(clip_id))
                                    .map(|c| !c.muted)
                            })
                            .unwrap_or(true);
                        store_for_shortcuts.set_clip_muted_both(clip_id, muted);
                    }
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:freeze" => {
                    store_for_shortcuts.freeze_selected_at_playhead();
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:duplicate" => {
                    duplicate_selected(&store_for_shortcuts);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:zoom-in" => {
                    zoom_by(&store_for_shortcuts, 1.25);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:zoom-out" => {
                    zoom_by(&store_for_shortcuts, 1.0 / 1.25);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:zoom-fit" => {
                    zoom_fit(&store_for_shortcuts);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:mark-in" => {
                    set_export_point(&store_for_shortcuts, true, false);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:mark-out" => {
                    set_export_point(&store_for_shortcuts, false, false);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:clear-in" => {
                    set_export_point(&store_for_shortcuts, true, true);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:clear-out" => {
                    set_export_point(&store_for_shortcuts, false, true);
                    true
                }
                shortcuts::Action::Custom(name) if name.as_ref() == "timeline:split" => {
                    if let Some(clip_id) = store_for_shortcuts.state.selected_clip_id.get() {
                        let at = store_for_shortcuts.state.playhead.get();
                        store_for_shortcuts.split_clip_at(clip_id, at);
                    }
                    true
                }
                _ => false,
            }));

        let ctrl = repose_core::input::Modifiers {
            ctrl: true,
            command: true,
            ..Default::default()
        };
        let cmd = repose_core::input::Modifiers {
            meta: true,
            command: true,
            ..Default::default()
        };
        let shift = repose_core::input::Modifiers {
            shift: true,
            ..Default::default()
        };
        let alt = repose_core::input::Modifiers {
            alt: true,
            ..Default::default()
        };
        let alt_shift = repose_core::input::Modifiers {
            alt: true,
            shift: true,
            ..Default::default()
        };
        let ctrl_shift = repose_core::input::Modifiers {
            ctrl: true,
            command: true,
            shift: true,
            ..Default::default()
        };
        let cmd_shift = repose_core::input::Modifiers {
            meta: true,
            command: true,
            shift: true,
            ..Default::default()
        };
        let cmd_alt = repose_core::input::Modifiers {
            meta: true,
            command: true,
            alt: true,
            ..Default::default()
        };
        let ctrl_alt = repose_core::input::Modifiers {
            ctrl: true,
            command: true,
            alt: true,
            ..Default::default()
        };
        let none = repose_core::input::Modifiers::default();
        let custom = |name: &str| shortcuts::Action::Custom(name.into());
        let delete_map = shortcuts::ShortcutMap::new()
            .bind(Key::Delete, none, custom("timeline:delete"))
            .bind(Key::Backspace, none, custom("timeline:delete"))
            .bind(Key::Delete, shift, custom("timeline:ripple-delete"))
            .bind(Key::Backspace, shift, custom("timeline:ripple-delete"))
            .bind(Key::Character('b'), ctrl, custom("timeline:split"))
            .bind(Key::Character('b'), cmd, custom("timeline:split"))
            .bind(Key::Space, none, custom("timeline:play-toggle"))
            .bind(Key::ArrowLeft, none, custom("timeline:frame-back"))
            .bind(Key::ArrowRight, none, custom("timeline:frame-fwd"))
            .bind(Key::ArrowLeft, shift, custom("timeline:frame-back10"))
            .bind(Key::ArrowRight, shift, custom("timeline:frame-fwd10"))
            .bind(Key::ArrowUp, none, custom("timeline:prev-edit"))
            .bind(Key::ArrowDown, none, custom("timeline:next-edit"))
            .bind(Key::Home, none, custom("timeline:start"))
            .bind(Key::End, none, custom("timeline:end"))
            .bind(Key::Character('b'), none, custom("timeline:tool-blade"))
            .bind(Key::Character('y'), none, custom("timeline:tool-slip"))
            .bind(Key::Character('u'), none, custom("timeline:tool-roll"))
            .bind(Key::Character('v'), none, custom("timeline:tool-select"))
            .bind(Key::Character('n'), none, custom("timeline:snap-toggle"))
            .bind(Key::Character('s'), none, custom("timeline:preview-axis"))
            .bind(Key::Character(','), alt, custom("timeline:nudge-left"))
            .bind(Key::Character('.'), alt, custom("timeline:nudge-right"))
            .bind(Key::Character('m'), none, custom("timeline:mute"))
            .bind(Key::Character('f'), none, custom("timeline:freeze"))
            .bind(Key::Character('q'), none, custom("timeline:delete-left"))
            .bind(Key::Character('w'), none, custom("timeline:delete-right"))
            .bind(Key::Character('Q'), shift, custom("timeline:extend-prev"))
            .bind(Key::Character('W'), shift, custom("timeline:extend-next"))
            .bind(Key::Character('q'), shift, custom("timeline:extend-prev"))
            .bind(Key::Character('w'), shift, custom("timeline:extend-next"))
            .bind(
                Key::Character('d'),
                none,
                custom("timeline:select-at-playhead"),
            )
            .bind(Key::ArrowDown, cmd, custom("timeline:select-next-clip"))
            .bind(Key::ArrowUp, cmd, custom("timeline:select-prev-clip"))
            .bind(Key::ArrowDown, ctrl, custom("timeline:select-next-clip"))
            .bind(Key::ArrowUp, ctrl, custom("timeline:select-prev-clip"))
            .bind(Key::Character('d'), ctrl, custom("timeline:duplicate"))
            .bind(Key::Character('d'), cmd, custom("timeline:duplicate"))
            .bind(Key::Character('='), ctrl, custom("timeline:zoom-in"))
            .bind(Key::Character('='), cmd, custom("timeline:zoom-in"))
            .bind(Key::Character('+'), ctrl, custom("timeline:zoom-in"))
            .bind(Key::Character('+'), cmd, custom("timeline:zoom-in"))
            .bind(Key::Character('-'), ctrl, custom("timeline:zoom-out"))
            .bind(Key::Character('-'), cmd, custom("timeline:zoom-out"))
            .bind(Key::Character('0'), ctrl, custom("timeline:zoom-fit"))
            .bind(Key::Character('0'), cmd, custom("timeline:zoom-fit"))
            .bind(Key::Character('i'), none, custom("timeline:mark-in"))
            .bind(Key::Character('o'), none, custom("timeline:mark-out"))
            .bind(Key::Character('i'), alt, custom("timeline:clear-in"))
            .bind(Key::Character('o'), alt, custom("timeline:clear-out"))
            .bind(Key::Character('I'), shift, custom("timeline:source-in"))
            .bind(Key::Character('i'), shift, custom("timeline:source-in"))
            .bind(Key::Character('O'), shift, custom("timeline:source-out"))
            .bind(Key::Character('o'), shift, custom("timeline:source-out"))
            .bind(Key::Character(','), none, custom("timeline:insert-source"))
            .bind(
                Key::Character('.'),
                none,
                custom("timeline:overwrite-source"),
            )
            .bind(Key::Space, shift, custom("timeline:play-loop"))
            .bind(Key::Space, ctrl, custom("timeline:play-range-once"))
            .bind(Key::Space, cmd, custom("timeline:play-range-once"))
            .bind(
                Key::Character('c'),
                ctrl_alt,
                custom("timeline:copy-attributes"),
            )
            .bind(
                Key::Character('C'),
                ctrl_alt,
                custom("timeline:copy-attributes"),
            )
            .bind(
                Key::Character('c'),
                cmd_alt,
                custom("timeline:copy-attributes"),
            )
            .bind(
                Key::Character('C'),
                cmd_alt,
                custom("timeline:copy-attributes"),
            )
            .bind(
                Key::Character('v'),
                ctrl_alt,
                custom("timeline:paste-attributes"),
            )
            .bind(
                Key::Character('V'),
                ctrl_alt,
                custom("timeline:paste-attributes"),
            )
            .bind(
                Key::Character('v'),
                cmd_alt,
                custom("timeline:paste-attributes"),
            )
            .bind(
                Key::Character('V'),
                cmd_alt,
                custom("timeline:paste-attributes"),
            )
            .bind(Key::Character(';'), none, custom("timeline:lift-range"))
            .bind(Key::Character('\''), none, custom("timeline:extract-range"))
            .bind(
                Key::Character('v'),
                ctrl_shift,
                custom("timeline:paste-insert"),
            )
            .bind(
                Key::Character('V'),
                ctrl_shift,
                custom("timeline:paste-insert"),
            )
            .bind(
                Key::Character('v'),
                cmd_shift,
                custom("timeline:paste-insert"),
            )
            .bind(
                Key::Character('V'),
                cmd_shift,
                custom("timeline:paste-insert"),
            )
            .bind(Key::Character('k'), cmd, custom("timeline:add-edit"))
            .bind(Key::Character('k'), ctrl, custom("timeline:add-edit"))
            .bind(Key::Character('j'), none, custom("timeline:shuttle-back"))
            .bind(Key::Character('k'), none, custom("timeline:shuttle-stop"))
            .bind(Key::Character('l'), none, custom("timeline:shuttle-fwd"))
            .bind(Key::Character(']'), none, custom("timeline:volume-up"))
            .bind(Key::Character('['), none, custom("timeline:volume-down"))
            .bind(
                Key::Character('}'),
                shift,
                custom("timeline:volume-up-many"),
            )
            .bind(
                Key::Character(']'),
                shift,
                custom("timeline:volume-up-many"),
            )
            .bind(
                Key::Character('{'),
                shift,
                custom("timeline:volume-down-many"),
            )
            .bind(
                Key::Character('['),
                shift,
                custom("timeline:volume-down-many"),
            )
            .bind(
                Key::Character(','),
                alt_shift,
                custom("timeline:nudge-left5"),
            )
            .bind(
                Key::Character('<'),
                alt_shift,
                custom("timeline:nudge-left5"),
            )
            .bind(
                Key::Character('.'),
                alt_shift,
                custom("timeline:nudge-right5"),
            )
            .bind(
                Key::Character('>'),
                alt_shift,
                custom("timeline:nudge-right5"),
            )
            .bind(Key::Home, shift, custom("timeline:clip-start"))
            .bind(Key::End, shift, custom("timeline:clip-end"))
            .bind(Key::Character('0'), alt, custom("timeline:target-clear"));
        let delete_map = (1..=9).fold(delete_map, |map, d| {
            let ch = char::from_digit(d, 10).unwrap();
            let name = format!("timeline:target-{d}");
            map.bind(Key::Character(ch), alt, custom(&name)).bind(
                Key::Character(ch),
                cmd_alt,
                custom(&name),
            )
        });
        let map_scope = shortcuts::InstallShortcutMap(delete_map);

        Dispose::new(move || {
            map_scope.run();
            handler_scope.run();
        })
    });

    let app_theme = snapshort_theme();
    set_theme_default(app_theme.clone());

    let overlay = store.overlay.clone();

    // MaterialTheme installs LocalIndication (M3 ripples) + theme locals for
    // the whole tree; Scaffold alone is not enough for plain clickables.
    let content = MaterialTheme(app_theme, || {
        Box(Modifier::new()
            .fill_max_size()
            .background(theme().surface_container_lowest))
        .child(editor::editor_screen(store))
    });

    overlay.host(Modifier::new().fill_max_size(), content)
}
