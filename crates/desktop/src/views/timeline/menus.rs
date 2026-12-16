//! Popover context menus for tracks, clips, and the add-track row.

use crate::state::{DiscardPending, Store};
use miniter_domain::{Clip, ClipId, ClipKind, Timeline, Track, TrackId, TrackKind};
use miniter_usecases::EditCommand;
use repose_core::{CursorIcon, Modifier, Vec2, View, prelude::theme};
use repose_core::{Dp, Sp};
use repose_material::{
    Icon,
    material3::{DropdownMenu, DropdownMenuConfig, DropdownMenuEntry, DropdownMenuItem, MenuState},
};
use repose_ui::{Box, Text, TextStyle, ViewExt, overlay::OverlayHandle};
use snapshort_ui_core::Icons;
use snapshort_usecases::PlaybackCommand;
use std::rc::Rc;

use super::geometry::px_to_points;

/// Anchor state for a single popover menu.
///
/// The menu is cursor-anchored: `open_at_window` pins it at the click point
/// via `MenuState::open_at` (window-space Dp), so no panel-origin tracking
/// is needed. Previously this went through a 1×1 trigger + `panel_origin`
/// subtraction, which mixed physical pixels (`position_in_window`) with Dp
/// and raced the trigger measurement — parking the menu at stale/wrong
/// coordinates (e.g. top-right for the add-track `+` button).
#[derive(Clone)]
pub struct MenuTarget {
    pub state: Rc<MenuState>,
}

impl MenuTarget {
    pub fn new() -> Self {
        Self {
            state: Rc::new(MenuState::new()),
        }
    }

    /// Open the menu at a window position in physical pixels, as returned by
    /// `PointerEvent::position_in_window`; `px_to_points` is the shared
    /// conversion to the logical-point space menus are placed in.
    pub fn open_at_window(&self, window_pos_px: Vec2) {
        let x = px_to_points(window_pos_px.x);
        let y = px_to_points(window_pos_px.y);
        self.state.open_at(Vec2 { x, y });
    }
}

impl Default for MenuTarget {
    fn default() -> Self {
        Self::new()
    }
}

/// Render the cursor-anchored dropdown for `target`. The trigger is a hidden
/// 1×1 box — the visible position comes from the `MenuState` anchor set by
/// `MenuTarget::open_at_window`, not from trigger measurement.
pub fn popover_view(
    _overlay: OverlayHandle,
    target: &MenuTarget,
    items: Vec<DropdownMenuEntry>,
) -> View {
    let state = target.state.clone();

    let trigger = Box(Modifier::new().width(Dp(1.0)).height(Dp(1.0)));

    DropdownMenu(
        state,
        Modifier::new(),
        trigger,
        items,
        DropdownMenuConfig::default(),
    )
}

fn icon_view(symbol: repose_material::Symbol) -> View {
    let th = theme();
    Icon(symbol).size(Sp(16.0)).color(th.on_surface_variant)
}

fn clip_reversed(clip: &Clip) -> bool {
    use miniter_domain::filter::{AudioFilter, VideoFilter};
    match &clip.kind {
        ClipKind::Video(v) => v
            .filters
            .iter()
            .any(|e| matches!(e.filter, VideoFilter::Reverse)),
        ClipKind::Audio(a) => a.filters.iter().any(|f| matches!(f, AudioFilter::Reverse)),
        ClipKind::Adjustment(adj) => adj
            .filters
            .iter()
            .any(|e| matches!(e.filter, VideoFilter::Reverse)),
        _ => false,
    }
}

fn joinable_right(timeline: &Timeline, clip_id: ClipId) -> Option<ClipId> {
    let track = timeline
        .tracks
        .iter()
        .find(|t| t.clips.iter().any(|c| c.id == clip_id))?;
    let left = track.clips.iter().find(|c| c.id == clip_id)?;
    let right = track
        .clips
        .iter()
        .find(|c| c.timeline_start == left.timeline_end())?;
    if right.speed != left.speed || !left.speed.is_finite() {
        return None;
    }
    let continuous = if left.speed < 0.0 {
        right.source_end == left.source_start
    } else {
        right.source_start == left.source_end
    };
    if !continuous {
        return None;
    }
    let has_speed_keys = |c: &Clip| c.keyframes.keyframes.iter().any(|k| k.param == "speed");
    if has_speed_keys(left) || has_speed_keys(right) {
        return None;
    }
    Some(right.id)
}

fn join_action(store: &Store, clip_id: ClipId) {
    let Some(timeline) = store.state.timeline.get() else {
        return;
    };
    let Some(right_id) = joinable_right(&timeline, clip_id) else {
        return;
    };
    let mut commands = vec![EditCommand::JoinClips {
        left_id: clip_id,
        right_id,
    }];
    if store.state.timeline_linkage.get() {
        if let Some(twin_id) = super::geometry::linked_twin(&timeline, clip_id) {
            if let Some(twin_right) = joinable_right(&timeline, twin_id) {
                commands.push(EditCommand::JoinClips {
                    left_id: twin_id,
                    right_id: twin_right,
                });
            }
        }
    }
    if commands.len() == 1 {
        store.dispatch_edit(EditCommand::JoinClips {
            left_id: clip_id,
            right_id,
        });
    } else {
        store.dispatch_edit(EditCommand::Batch {
            label: "Join clips".into(),
            commands,
        });
    }
}

fn join_menu_item(store: &Store, clip_id: ClipId) -> DropdownMenuEntry {
    let enabled = store
        .state
        .timeline
        .get()
        .as_ref()
        .map(|tl| joinable_right(tl, clip_id).is_some())
        .unwrap_or(false);
    DropdownMenuEntry::Item(
        DropdownMenuItem::new("Join with Next Clip", {
            let store = store.clone();
            move || join_action(&store, clip_id)
        })
        .leading_icon(icon_view(Icons::layers))
        .let_enabled(enabled),
    )
}

fn freeze_menu_item(store: &Store) -> DropdownMenuEntry {
    let enabled = store
        .state
        .selected_clip_id
        .get()
        .zip(store.state.timeline.get())
        .map(|(id, tl)| super::can_split_clip(&tl, id, store.state.playhead.get()))
        .unwrap_or(false);
    DropdownMenuEntry::Item(
        DropdownMenuItem::new("Freeze Frame at Playhead", {
            let store = store.clone();
            move || store.freeze_selected_at_playhead()
        })
        .leading_icon(icon_view(Icons::pause))
        .let_enabled(enabled),
    )
}

fn reverse_menu_item(store: &Store, reversed: bool) -> DropdownMenuEntry {
    DropdownMenuEntry::Item(
        DropdownMenuItem::new("Reverse", {
            let store = store.clone();
            move || store.toggle_reverse_selected()
        })
        .leading_icon(icon_view(if reversed { Icons::check } else { Icons::sync })),
    )
}

fn delete_variants(store: &Store) -> Vec<DropdownMenuEntry> {
    vec![
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Delete Left of Playhead", {
                let store = store.clone();
                move || {
                    let ripple = store.state.timeline_magnetic.get();
                    store.delete_left_of_playhead(ripple);
                }
            })
            .leading_icon(icon_view(Icons::arrow_upward)),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Delete Right of Playhead", {
                let store = store.clone();
                move || {
                    let ripple = store.state.timeline_magnetic.get();
                    store.delete_right_of_playhead(ripple);
                }
            })
            .leading_icon(icon_view(Icons::arrow_downward)),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Ripple Delete", {
                let store = store.clone();
                move || store.delete_selected_clip(true)
            })
            .leading_icon(icon_view(Icons::bolt)),
        ),
    ]
}

pub fn clip_menu_items(store: &Store, clip: &Clip, track_id: TrackId) -> Vec<DropdownMenuEntry> {
    let clip_id = clip.id;
    let split_enabled = store
        .state
        .timeline
        .get()
        .as_ref()
        .map(|tl| super::can_split_clip(tl, clip.id, store.state.playhead.get()))
        .unwrap_or(false);

    let mut items: Vec<DropdownMenuEntry> = Vec::new();

    items.push(DropdownMenuEntry::Item(
        DropdownMenuItem::new("Set Playhead Here", {
            let store = store.clone();
            let ts = clip.timeline_start;
            move || {
                store.dispatch_playback(PlaybackCommand::Seek { timestamp: ts });
            }
        })
        .leading_icon(icon_view(Icons::play_arrow)),
    ));

    items.push(DropdownMenuEntry::Item(
        DropdownMenuItem::new("Split at Playhead", {
            let store = store.clone();
            move || {
                let at = store.state.playhead.get();
                store.split_clip_at(clip_id, at);
            }
        })
        .leading_icon(icon_view(Icons::content_cut))
        .let_enabled(split_enabled),
    ));

    items.push(DropdownMenuEntry::Item(
        DropdownMenuItem::new("Duplicate", {
            let store = store.clone();
            move || store.duplicate_selected_clip()
        })
        .leading_icon(icon_view(Icons::layers)),
    ));

    items.push(join_menu_item(store, clip_id));

    items.push(DropdownMenuEntry::Divider);

    items.push(DropdownMenuEntry::Item(
        DropdownMenuItem::new(if clip.muted { "Unmute" } else { "Mute" }, {
            let store = store.clone();
            let muted = !clip.muted;
            move || store.set_clip_muted_both(clip_id, muted)
        })
        .leading_icon(icon_view(if clip.muted {
            Icons::volume_up
        } else {
            Icons::volume_off
        })),
    ));

    items.push(freeze_menu_item(store));
    items.push(reverse_menu_item(store, clip_reversed(clip)));
    items.push(DropdownMenuEntry::Divider);
    items.extend(delete_variants(store));
    items.push(DropdownMenuEntry::Divider);

    items.push(DropdownMenuEntry::Item(
        DropdownMenuItem::new("Delete", {
            let store = store.clone();
            move || {
                let ripple = store.state.timeline_magnetic.get();
                store.delete_selected_clip(ripple);
            }
        })
        .leading_icon(icon_view(Icons::delete)),
    ));

    items
}

pub fn track_menu_items(store: &Store, track: &Track) -> Vec<DropdownMenuEntry> {
    let track_id = track.id;
    let timeline = store.state.timeline.get();
    let is_last_video = matches!(track.kind, TrackKind::Video)
        && timeline
            .as_ref()
            .map(|tl| {
                tl.tracks
                    .iter()
                    .filter(|t| t.kind == TrackKind::Video)
                    .count()
                    <= 1
            })
            .unwrap_or(true);

    let mut items: Vec<DropdownMenuEntry> = Vec::new();

    items.push(DropdownMenuEntry::Item(
        DropdownMenuItem::new(if track.muted { "Unmute" } else { "Mute" }, {
            let store = store.clone();
            let muted = !track.muted;
            move || {
                store.dispatch_edit(EditCommand::SetTrackMuted { track_id, muted });
            }
        })
        .leading_icon(icon_view(if track.muted {
            Icons::volume_up
        } else {
            Icons::volume_off
        })),
    ));

    items.push(DropdownMenuEntry::Item(
        DropdownMenuItem::new(if track.locked { "Unlock" } else { "Lock" }, {
            let store = store.clone();
            let locked = !track.locked;
            move || {
                store.dispatch_edit(EditCommand::SetTrackLocked { track_id, locked });
            }
        })
        .leading_icon(icon_view(if track.locked {
            Icons::lock_open
        } else {
            Icons::lock
        })),
    ));

    items.push(DropdownMenuEntry::Divider);

    if !is_last_video {
        items.push(DropdownMenuEntry::Item(
            DropdownMenuItem::new("Remove Track", {
                let store = store.clone();
                move || {
                    store.dispatch_edit(EditCommand::RemoveTrack { track_id });
                }
            })
            .leading_icon(icon_view(Icons::delete)),
        ));
    }

    items
}

pub fn add_track_menu_items(store: &Store) -> Vec<DropdownMenuEntry> {
    let v_count = store
        .state
        .timeline
        .get()
        .as_ref()
        .map(|tl| {
            tl.tracks
                .iter()
                .filter(|t| t.kind == TrackKind::Video)
                .count()
        })
        .unwrap_or(0)
        + 1;
    let a_count = store
        .state
        .timeline
        .get()
        .as_ref()
        .map(|tl| {
            tl.tracks
                .iter()
                .filter(|t| t.kind == TrackKind::Audio)
                .count()
        })
        .unwrap_or(0)
        + 1;
    let t_count = store
        .state
        .timeline
        .get()
        .as_ref()
        .map(|tl| {
            tl.tracks
                .iter()
                .filter(|t| t.kind == TrackKind::Text)
                .count()
        })
        .unwrap_or(0)
        + 1;

    vec![
        DropdownMenuEntry::Item(
            DropdownMenuItem::new(format!("Video Track (V{v_count})"), {
                let store = store.clone();
                let name = format!("V{v_count}");
                move || {
                    store.dispatch_edit(EditCommand::AddTrack {
                        kind: TrackKind::Video,
                        name: name.clone(),
                        track_id: None,
                    });
                }
            })
            .leading_icon(icon_view(Icons::movie)),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new(format!("Audio Track (A{a_count})"), {
                let store = store.clone();
                let name = format!("A{a_count}");
                move || {
                    store.dispatch_edit(EditCommand::AddTrack {
                        kind: TrackKind::Audio,
                        name: name.clone(),
                        track_id: None,
                    });
                }
            })
            .leading_icon(icon_view(Icons::music_note)),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new(format!("Text Track (T{t_count})"), {
                let store = store.clone();
                let name = format!("T{t_count}");
                move || {
                    store.dispatch_edit(EditCommand::AddTrack {
                        kind: TrackKind::Text,
                        name: name.clone(),
                        track_id: None,
                    });
                }
            })
            .leading_icon(icon_view(Icons::text_fields)),
        ),
    ]
}

/// Dropdown state for each top-level menu bar entry, so the top menus are
/// real (clicking them opens a menu with working actions) instead of inert
/// labels.
#[derive(Clone)]
pub struct TopMenus {
    pub file: Rc<MenuState>,
    pub edit: Rc<MenuState>,
    pub clip: Rc<MenuState>,
    pub sequence: Rc<MenuState>,
    pub marker: Rc<MenuState>,
    pub window: Rc<MenuState>,
    pub help: Rc<MenuState>,
}

impl Default for TopMenus {
    fn default() -> Self {
        Self::new()
    }
}

impl TopMenus {
    pub fn new() -> Self {
        Self {
            file: Rc::new(MenuState::new()),
            edit: Rc::new(MenuState::new()),
            clip: Rc::new(MenuState::new()),
            sequence: Rc::new(MenuState::new()),
            marker: Rc::new(MenuState::new()),
            window: Rc::new(MenuState::new()),
            help: Rc::new(MenuState::new()),
        }
    }
}

/// A top menu bar entry: a clickable label that opens a DropdownMenu anchored
/// to its own global rect (no panel_origin needed).
pub fn top_menu_dropdown(
    store: &Store,
    label: &str,
    state: Rc<MenuState>,
    items: Vec<DropdownMenuEntry>,
) -> View {
    let th = theme();
    let state_for_click = state.clone();
    let trigger = Box(Modifier::new()
        .height(Dp(28.0))
        .padding_values(repose_core::PaddingValues {
            left: Dp(10.0),
            right: Dp(10.0),
            top: Dp(0.0),
            bottom: Dp(0.0),
        })
        .clip_rounded(Dp(6.0))
        .align_items(repose_core::AlignItems::CENTER)
        .justify_content(repose_core::AlignContent::CENTER)
        .clickable()
        .cursor(CursorIcon::Pointer)
        .on_pointer_down(move |_| state_for_click.open())
        .background(th.surface_container))
    .child(Text(label).size(Sp(12.0)).color(th.on_surface));

    DropdownMenu(
        state,
        Modifier::new(),
        trigger,
        items,
        DropdownMenuConfig::default(),
    )
}

pub fn file_menu_items(store: &Store) -> Vec<DropdownMenuEntry> {
    vec![
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("New Project", {
                let store = store.clone();
                move || {
                    if store.state.project_dirty.get() {
                        // Stage behind the in-app M3 discard dialog.
                        store.state.confirm_discard.set(Some(DiscardPending::New));
                    } else {
                        store.dispatch_project(crate::views::editor::project_command_create());
                    }
                }
            })
            .leading_icon(icon_view(Icons::add)),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Open Project…", {
                let store = store.clone();
                move || {
                    if store.state.project_dirty.get() {
                        store.state.confirm_discard.set(Some(DiscardPending::Open));
                    } else {
                        crate::pickers::start_picker(
                            &store,
                            crate::pickers::ActivePicker::OpenProject(
                                crate::pickers::pick_open_project(),
                            ),
                        );
                    }
                }
            })
            .leading_icon(icon_view(Icons::folder_open)),
        ),
        DropdownMenuEntry::Divider,
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Import Media…", {
                let store = store.clone();
                move || {
                    crate::pickers::start_picker(
                        &store,
                        crate::pickers::ActivePicker::ImportMedia(
                            crate::pickers::pick_media_files(),
                        ),
                    );
                }
            })
            .leading_icon(icon_view(Icons::upload)),
        ),
        DropdownMenuEntry::Divider,
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Save", {
                let store = store.clone();
                move || {
                    store.dispatch_project(crate::views::editor::project_command_save(&store));
                }
            })
            .leading_icon(icon_view(Icons::save)),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Save As…", {
                let store = store.clone();
                move || {
                    crate::views::editor::start_save_as_picker(&store);
                }
            })
            .leading_icon(icon_view(Icons::save)),
        ),
        DropdownMenuEntry::Divider,
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Export FCPXML…", {
                let store = store.clone();
                move || {
                    crate::pickers::start_picker(
                        &store,
                        crate::pickers::ActivePicker::ExportCommand(
                            crate::pickers::pick_export_path_named(
                                "export.fcpxml",
                                "fcpxml",
                                "Export FCPXML",
                            ),
                            "export.fcpxml".into(),
                        ),
                    );
                }
            })
            .leading_icon(icon_view(Icons::upload)),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Export FCP7 XML…", {
                let store = store.clone();
                move || {
                    crate::pickers::start_picker(
                        &store,
                        crate::pickers::ActivePicker::ExportCommand(
                            crate::pickers::pick_export_path_named(
                                "export.xml",
                                "xml",
                                "Export FCP7 XML",
                            ),
                            "export.fcp7".into(),
                        ),
                    );
                }
            })
            .leading_icon(icon_view(Icons::upload)),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Export OpenTimelineIO…", {
                let store = store.clone();
                move || {
                    crate::pickers::start_picker(
                        &store,
                        crate::pickers::ActivePicker::ExportCommand(
                            crate::pickers::pick_export_path_named(
                                "export.otio",
                                "otio",
                                "Export OpenTimelineIO",
                            ),
                            "export.otio".into(),
                        ),
                    );
                }
            })
            .leading_icon(icon_view(Icons::upload)),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Export EDL…", {
                let store = store.clone();
                move || {
                    crate::pickers::start_picker(
                        &store,
                        crate::pickers::ActivePicker::ExportCommand(
                            crate::pickers::pick_export_path_named(
                                "export.edl",
                                "edl",
                                "Export EDL",
                            ),
                            "export.edl".into(),
                        ),
                    );
                }
            })
            .leading_icon(icon_view(Icons::upload)),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Export AAF…", {
                let store = store.clone();
                move || {
                    crate::pickers::start_picker(
                        &store,
                        crate::pickers::ActivePicker::ExportCommand(
                            crate::pickers::pick_export_path_named(
                                "export.aaf",
                                "aaf",
                                "Export AAF",
                            ),
                            "export.aaf".into(),
                        ),
                    );
                }
            })
            .leading_icon(icon_view(Icons::upload)),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Export OMF…", {
                let store = store.clone();
                move || {
                    crate::pickers::start_picker(
                        &store,
                        crate::pickers::ActivePicker::ExportCommand(
                            crate::pickers::pick_export_path_named(
                                "export.omf",
                                "omf",
                                "Export OMF",
                            ),
                            "export.omf".into(),
                        ),
                    );
                }
            })
            .leading_icon(icon_view(Icons::upload)),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Export Frame…", {
                let store = store.clone();
                move || {
                    crate::pickers::start_picker(
                        &store,
                        crate::pickers::ActivePicker::ExportCommand(
                            crate::pickers::pick_export_path_named(
                                "frame.png",
                                "png",
                                "Export Frame",
                            ),
                            "export.frame".into(),
                        ),
                    );
                }
            })
            .leading_icon(icon_view(Icons::image)),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Import Timeline…", {
                let store = store.clone();
                move || {
                    crate::pickers::start_picker(
                        &store,
                        crate::pickers::ActivePicker::ImportTimeline(
                            crate::pickers::pick_media_files(),
                        ),
                    );
                }
            })
            .leading_icon(icon_view(Icons::folder_open)),
        ),
    ]
}

pub fn edit_menu_items(store: &Store) -> Vec<DropdownMenuEntry> {
    let can_undo = store.state.can_undo.get();
    let can_redo = store.state.can_redo.get();
    let has_clip = store.state.selected_clip_id.get().is_some();
    let has_clipboard = store.has_clipboard();

    vec![
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Undo", {
                let store = store.clone();
                move || store.dispatch_undo()
            })
            .leading_icon(icon_view(Icons::undo))
            .let_enabled(can_undo),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Redo", {
                let store = store.clone();
                move || store.dispatch_redo()
            })
            .leading_icon(icon_view(Icons::redo))
            .let_enabled(can_redo),
        ),
        DropdownMenuEntry::Divider,
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Cut", {
                let store = store.clone();
                move || store.cut_selected_clip()
            })
            .leading_icon(icon_view(Icons::content_cut))
            .let_enabled(has_clip),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Copy", {
                let store = store.clone();
                move || store.copy_selected_clip()
            })
            .leading_icon(icon_view(Icons::content_copy))
            .let_enabled(has_clip),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Paste", {
                let store = store.clone();
                move || store.paste_clip()
            })
            .leading_icon(icon_view(Icons::content_paste))
            .let_enabled(has_clipboard),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Paste Insert", {
                let store = store.clone();
                move || store.paste_insert()
            })
            .leading_icon(icon_view(Icons::content_paste))
            .let_enabled(has_clipboard),
        ),
        DropdownMenuEntry::Divider,
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Snap to Edges", {
                let store = store.clone();
                move || {
                    let on = store.state.timeline_snap.get();
                    store.state.timeline_snap.set(!on);
                }
            })
            .leading_icon(icon_view(if store.state.timeline_snap.get() {
                Icons::check
            } else {
                Icons::straighten
            })),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Magnetic Timeline", {
                let store = store.clone();
                move || {
                    let on = store.state.timeline_magnetic.get();
                    store.state.timeline_magnetic.set(!on);
                }
            })
            .leading_icon(icon_view(if store.state.timeline_magnetic.get() {
                Icons::check
            } else {
                Icons::bolt
            })),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Linkage", {
                let store = store.clone();
                move || {
                    let on = store.state.timeline_linkage.get();
                    store.state.timeline_linkage.set(!on);
                }
            })
            .leading_icon(icon_view(if store.state.timeline_linkage.get() {
                Icons::check
            } else {
                Icons::sync
            })),
        ),
    ]
}

pub fn clip_top_menu_items(store: &Store) -> Vec<DropdownMenuEntry> {
    let Some(clip_id) = store.state.selected_clip_id.get() else {
        return vec![DropdownMenuEntry::Item(
            DropdownMenuItem::new("No clip selected", || {}).disabled(),
        )];
    };

    let split_enabled = store
        .state
        .timeline
        .get()
        .as_ref()
        .map(|tl| super::can_split_clip(tl, clip_id, store.state.playhead.get()))
        .unwrap_or(false);

    vec![
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Split at Playhead", {
                let store = store.clone();
                move || {
                    let at = store.state.playhead.get();
                    let Some(timeline) = store.state.timeline.get() else {
                        return;
                    };
                    store.split_clip_at(clip_id, at);
                }
            })
            .leading_icon(icon_view(Icons::content_cut))
            .let_enabled(split_enabled),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Duplicate", {
                let store = store.clone();
                move || store.duplicate_selected_clip()
            })
            .leading_icon(icon_view(Icons::layers)),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Copy Attributes", {
                let store = store.clone();
                move || store.copy_attributes()
            })
            .leading_icon(icon_view(Icons::content_copy)),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Paste Attributes", {
                let store = store.clone();
                move || store.paste_attributes()
            })
            .leading_icon(icon_view(Icons::content_paste))
            .let_enabled(store.has_attributes()),
        ),
        join_menu_item(store, clip_id),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Freeze Frame at Playhead", {
                let store = store.clone();
                move || store.freeze_selected_at_playhead()
            })
            .leading_icon(icon_view(Icons::pause))
            .let_enabled(split_enabled),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Reverse", {
                let store = store.clone();
                move || store.toggle_reverse_selected()
            })
            .leading_icon(icon_view(Icons::sync)),
        ),
        DropdownMenuEntry::Divider,
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Delete Left of Playhead", {
                let store = store.clone();
                move || {
                    let ripple = store.state.timeline_magnetic.get();
                    store.delete_left_of_playhead(ripple);
                }
            })
            .leading_icon(icon_view(Icons::arrow_upward)),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Delete Right of Playhead", {
                let store = store.clone();
                move || {
                    let ripple = store.state.timeline_magnetic.get();
                    store.delete_right_of_playhead(ripple);
                }
            })
            .leading_icon(icon_view(Icons::arrow_downward)),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Ripple Delete", {
                let store = store.clone();
                move || store.delete_selected_clip(true)
            })
            .leading_icon(icon_view(Icons::bolt)),
        ),
        DropdownMenuEntry::Divider,
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Delete", {
                let store = store.clone();
                move || {
                    let ripple = store.state.timeline_magnetic.get();
                    store.delete_selected_clip(ripple);
                }
            })
            .leading_icon(icon_view(Icons::delete)),
        ),
    ]
}

pub fn sequence_menu_items(store: &Store) -> Vec<DropdownMenuEntry> {
    let mut items = add_track_menu_items(store);
    items.push(DropdownMenuEntry::Divider);
    items.push(DropdownMenuEntry::Item(
        DropdownMenuItem::new("Lift Range", {
            let store = store.clone();
            move || store.lift_extract_range(false)
        })
        .leading_icon(icon_view(Icons::arrow_upward)),
    ));
    items.push(DropdownMenuEntry::Item(
        DropdownMenuItem::new("Extract Range", {
            let store = store.clone();
            move || store.lift_extract_range(true)
        })
        .leading_icon(icon_view(Icons::bolt)),
    ));
    items.push(DropdownMenuEntry::Item(
        DropdownMenuItem::new("Close Gap at Playhead", {
            let store = store.clone();
            move || store.close_gap_at_playhead()
        })
        .leading_icon(icon_view(Icons::sync)),
    ));
    items.push(DropdownMenuEntry::Item(
        DropdownMenuItem::new("Add Edit at Playhead", {
            let store = store.clone();
            move || store.split_all_at_playhead()
        })
        .leading_icon(icon_view(Icons::content_cut)),
    ));
    items
}

pub fn marker_menu_items(store: &Store) -> Vec<DropdownMenuEntry> {
    let playhead = store.state.playhead.get().0;
    vec![
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Add Marker at Playhead", {
                let store = store.clone();
                let ts = playhead;
                move || {
                    let mut list = store.state.timeline_markers.get();
                    if !list.iter().any(|m| m.timestamp_us == ts) {
                        list.push(crate::state::TimelineMarker {
                            timestamp_us: ts,
                            label: format!("M{}", list.len() + 1),
                            color: String::new(),
                        });
                        store.state.timeline_markers.set(list);
                    }
                }
            })
            .leading_icon(icon_view(Icons::bookmark_add)),
        ),
        DropdownMenuEntry::Item(
            DropdownMenuItem::new("Clear All Markers", {
                let store = store.clone();
                move || {
                    store.state.timeline_markers.set(Vec::new());
                }
            })
            .leading_icon(icon_view(Icons::bookmark_remove)),
        ),
    ]
}

fn dock_contains(node: &repose_docking::DockNode, pid: repose_docking::PanelId) -> bool {
    match &node.kind {
        repose_docking::DockKind::Tabs { tabs, .. } => tabs.contains(&pid),
        repose_docking::DockKind::Split { a, b, .. } => {
            dock_contains(a, pid) || dock_contains(b, pid)
        }
        repose_docking::DockKind::Empty => false,
    }
}

fn find_tabs_with(
    node: &repose_docking::DockNode,
    sibling: repose_docking::PanelId,
) -> Option<u64> {
    match &node.kind {
        repose_docking::DockKind::Tabs { tabs, .. } if tabs.contains(&sibling) => Some(node.id),
        repose_docking::DockKind::Split { a, b, .. } => {
            find_tabs_with(a, sibling).or_else(|| find_tabs_with(b, sibling))
        }
        _ => None,
    }
}

fn find_first_tabs(node: &repose_docking::DockNode) -> Option<u64> {
    match &node.kind {
        repose_docking::DockKind::Tabs { .. } => Some(node.id),
        repose_docking::DockKind::Split { a, b, .. } => {
            find_first_tabs(a).or_else(|| find_first_tabs(b))
        }
        repose_docking::DockKind::Empty => None,
    }
}

fn is_active_panel(node: &repose_docking::DockNode, pid: repose_docking::PanelId) -> bool {
    match &node.kind {
        repose_docking::DockKind::Tabs { active, .. } => *active == Some(pid),
        repose_docking::DockKind::Split { a, b, .. } => {
            is_active_panel(a, pid) || is_active_panel(b, pid)
        }
        repose_docking::DockKind::Empty => false,
    }
}

fn toggle_panel(
    store: &Store,
    pid: repose_docking::PanelId,
    host_sibling: repose_docking::PanelId,
) {
    let mut dock = store.dock_state.borrow_mut();
    if let Some(host_id) = find_tabs_with(&dock.root, pid) {
        if is_active_panel(&dock.root, pid) {
            dock.remove_panel(pid);
        } else {
            dock.set_active(host_id, pid);
        }
        return;
    }
    let host = find_tabs_with(&dock.root, host_sibling)
        .or_else(|| find_tabs_with(&dock.root, crate::views::panels::PANEL_INSPECTOR))
        .or_else(|| find_first_tabs(&dock.root));
    if let Some(host_id) = host
        && dock.dock_panel(host_id, repose_docking::DropZone::Center, pid)
    {
        dock.set_active(host_id, pid);
    }
}

pub fn window_menu_items(store: &Store) -> Vec<DropdownMenuEntry> {
    use crate::views::panels::*;
    use repose_docking::PanelId;

    // (label, panel, icon, sibling panel whose tabs group hosts it)
    let panels: [(&str, PanelId, repose_material::Symbol, PanelId); 23] = [
        ("Project", PANEL_PROJECT, Icons::folder_open, PANEL_PROJECT),
        (
            "Media Browser",
            PANEL_MEDIA_BROWSER,
            Icons::search,
            PANEL_PROJECT,
        ),
        (
            "Source Monitor",
            PANEL_SOURCE_MONITOR,
            Icons::visibility,
            PANEL_PROJECT,
        ),
        (
            "Program Monitor",
            PANEL_PROGRAM_MONITOR,
            Icons::movie,
            PANEL_PROGRAM_MONITOR,
        ),
        (
            "Trim Monitor",
            PANEL_TRIM_MONITOR,
            Icons::content_cut,
            PANEL_PROGRAM_MONITOR,
        ),
        (
            "Timeline",
            PANEL_TIMELINE,
            Icons::view_quilt,
            PANEL_TIMELINE,
        ),
        ("Effects", PANEL_EFFECTS, Icons::auto_fix, PANEL_INSPECTOR),
        ("Inspector", PANEL_INSPECTOR, Icons::tune, PANEL_INSPECTOR),
        ("History", PANEL_HISTORY, Icons::undo, PANEL_INSPECTOR),
        (
            "Audio Mixer",
            PANEL_AUDIO_MIXER,
            Icons::equalizer,
            PANEL_INSPECTOR,
        ),
        ("Export", PANEL_EXPORT, Icons::upload, PANEL_INSPECTOR),
        (
            "Keyframes",
            PANEL_KEYFRAMES,
            Icons::diamond,
            PANEL_INSPECTOR,
        ),
        ("Captions", PANEL_CAPTIONS, Icons::subtitle, PANEL_PROJECT),
        ("Markers", PANEL_MARKERS, Icons::flag, PANEL_TIMELINE),
        (
            "Transitions",
            PANEL_TRANSITIONS,
            Icons::sync,
            PANEL_TIMELINE,
        ),
        (
            "Text Styles",
            PANEL_TEXT_STYLES,
            Icons::text_fields,
            PANEL_PROJECT,
        ),
        ("Speed", PANEL_SPEED, Icons::speed, PANEL_INSPECTOR),
        ("Sounds", PANEL_SOUNDS, Icons::music_note, PANEL_TIMELINE),
        (
            "Stickers",
            PANEL_STICKERS,
            Icons::burst_mode,
            PANEL_TIMELINE,
        ),
        (
            "Templates",
            PANEL_TEMPLATES,
            Icons::bookmark_add,
            PANEL_PROJECT,
        ),
        ("Voiceover", PANEL_VOICEOVER, Icons::mic, PANEL_PROJECT),
        ("Sequences", PANEL_SEQUENCES, Icons::layers, PANEL_PROJECT),
        (
            "Animations",
            PANEL_ANIMATIONS,
            Icons::transition,
            PANEL_INSPECTOR,
        ),
    ];

    let mut items: Vec<DropdownMenuEntry> = Vec::with_capacity(panels.len() + 2);
    for (label, pid, icon, host_sibling) in panels {
        let open = dock_contains(&store.dock_state.borrow().root, pid);
        let store_c = store.clone();
        items.push(DropdownMenuEntry::Item(
            DropdownMenuItem::new(label, move || {
                toggle_panel(&store_c, pid, host_sibling);
            })
            .leading_icon(icon_view(if open { Icons::check } else { icon })),
        ));
    }
    items.push(DropdownMenuEntry::Divider);
    items.push(DropdownMenuEntry::Item(
        DropdownMenuItem::new("Reset Layout", {
            let store = store.clone();
            move || {
                *store.dock_state.borrow_mut() = crate::views::panels::create_default_layout();
            }
        })
        .leading_icon(icon_view(Icons::view_quilt)),
    ));
    items
}

pub fn help_menu_items(store: &Store) -> Vec<DropdownMenuEntry> {
    vec![DropdownMenuEntry::Item(
        DropdownMenuItem::new("About Snapshort", {
            let store = store.clone();
            move || {
                // In-app feedback instead of a native OS dialog.
                store
                    .state
                    .status_msg
                    .set("Snapshort — a Miniter-based timeline editor.".into());
            }
        })
        .leading_icon(icon_view(Icons::info)),
    )]
}

trait LetEnabled: Sized {
    fn let_enabled(self, enabled: bool) -> Self;
}

impl LetEnabled for DropdownMenuItem {
    fn let_enabled(self, enabled: bool) -> Self {
        if enabled { self } else { self.disabled() }
    }
}
