//! Track headers, lanes, and the add-track row.

use crate::state::Store;
use crate::views::dnd::{AssetDragPayload, ClipDragPayload, RollPayload, SlipPayload, TrimPayload};
use crate::views::timeline::clip::clip_view;
use crate::views::timeline::geometry::{
    ADD_TRACK_ROW_HEIGHT, TRACK_HEADER_WIDTH, TRACK_HEIGHT, TimelineScale, snap_candidates,
    snap_edge, snap_moving_clip, window_px_to_us,
};
use miniter_domain::time::{scale_us_round, unscale_us_round};
use miniter_domain::{Clip, ClipId, ClipKind, MediaDuration, Timestamp, Track, TrackId, TrackKind};
use miniter_usecases::EditCommand;
use repose_core::{
    CursorIcon, Modifier, Vec2, View,
    dnd::{DragOver, DropEvent},
    input::{PointerButton, PointerEventKind},
};
use repose_core::{Dp, Sp};
use repose_material::Icon;
use repose_ui::{Box, Column, Row, Text, TextStyle, ViewExt, scroll::ScrollStateXY};
use snapshort_ui_core::{Icons, colors};
use snapshort_usecases::{AssetType, PlaybackCommand};
use std::rc::Rc;

fn kind_color(kind: TrackKind) -> repose_core::Color {
    match kind {
        TrackKind::Video => colors::VIDEO_TRACK,
        TrackKind::Audio => colors::AUDIO_TRACK,
        TrackKind::Text => colors::ACCENT,
        _ => colors::TEXT_MUTED,
    }
}

fn kind_icon(kind: TrackKind) -> repose_material::Symbol {
    match kind {
        TrackKind::Video => Icons::movie,
        TrackKind::Audio => Icons::music_note,
        TrackKind::Text => Icons::text_fields,
        TrackKind::Subtitle => Icons::subtitle,
        _ => Icons::movie,
    }
}

/// Miniter-style compact header: type icon (dimmed when muted) + small lock
/// badge. All actions live in the right-click menu.
pub fn track_header(store: Rc<Store>, track: &Track) -> View {
    let track_id = track.id;
    let muted = track.muted;
    let locked = track.locked;
    let name = track.name.clone();
    let store_for_menu = store.clone();
    let store_for_mute = store.clone();
    let store_for_solo = store.clone();
    let store_for_lock = store.clone();
    let soloed = track.solo;

    let icon = kind_icon(track.kind);
    let icon_color = if muted {
        colors::TEXT_DISABLED
    } else {
        kind_color(track.kind)
    };

    // Left accent bar by kind (Resolve/Premiere cue)
    let accent = Box(Modifier::new()
        .width(Dp(3.0))
        .fill_max_height()
        .background(if muted {
            colors::TEXT_DISABLED
        } else {
            kind_color(track.kind)
        }));

    let mute_chip = Box(Modifier::new()
        .size(Dp(22.0), Dp(18.0))
        .clip_rounded(Dp(4.0))
        .background(if muted {
            colors::ACCENT.with_alpha(180)
        } else {
            colors::BG_LIGHT
        })
        .align_items(repose_core::AlignItems::CENTER)
        .justify_content(repose_core::AlignContent::CENTER)
        .cursor(CursorIcon::Pointer)
        .clickable()
        .on_pointer_down(move |_| {
            store_for_mute.dispatch_edit(EditCommand::SetTrackMuted {
                track_id,
                muted: !muted,
            });
        }))
    .child(Text("M").size(Sp(9.0)).color(if muted {
        colors::TEXT_PRIMARY
    } else {
        colors::TEXT_MUTED
    }));

    let solo_chip = Box(Modifier::new()
        .size(Dp(22.0), Dp(18.0))
        .clip_rounded(Dp(4.0))
        .background(if soloed {
            colors::WARNING.with_alpha(200)
        } else {
            colors::BG_LIGHT
        })
        .align_items(repose_core::AlignItems::CENTER)
        .justify_content(repose_core::AlignContent::CENTER)
        .cursor(CursorIcon::Pointer)
        .clickable()
        .on_pointer_down(move |_| {
            store_for_solo.dispatch_edit(EditCommand::SetTrackSolo {
                track_id,
                solo: !soloed,
            });
        }))
    .child(Text("S").size(Sp(9.0)).color(if soloed {
        colors::TEXT_PRIMARY
    } else {
        colors::TEXT_MUTED
    }));

    let lock_chip = Box(Modifier::new()
        .size(Dp(22.0), Dp(18.0))
        .clip_rounded(Dp(4.0))
        .background(if locked {
            colors::WARNING.with_alpha(200)
        } else {
            colors::BG_LIGHT
        })
        .align_items(repose_core::AlignItems::CENTER)
        .justify_content(repose_core::AlignContent::CENTER)
        .cursor(CursorIcon::Pointer)
        .clickable()
        .on_pointer_down(move |_| {
            store_for_lock.dispatch_edit(EditCommand::SetTrackLocked {
                track_id,
                locked: !locked,
            });
        }))
    .child(
        Icon(if locked {
            Icons::lock
        } else {
            Icons::lock_open
        })
        .size(Sp(11.0))
        .color(if locked {
            colors::BG_DARK
        } else {
            colors::TEXT_MUTED
        }),
    );

    Row(Modifier::new()
        .width(Dp(TRACK_HEADER_WIDTH))
        .height(Dp(TRACK_HEIGHT))
        .background(colors::BG_PANEL)
        .border(Dp(1.0), colors::BORDER, Dp(0.0))
        .align_items(repose_core::AlignItems::CENTER)
        .cursor(CursorIcon::Pointer)
        .on_pointer_down(move |event| {
            if matches!(
                &event.event,
                PointerEventKind::Down(PointerButton::Secondary)
            ) {
                let window_pos = event.position_in_window();
                store_for_menu.open_track_menu(window_pos, track_id);
            }
        }))
    .child((
        accent,
        Box(Modifier::new().width(Dp(6.0))),
        Column(Modifier::new().flex_grow(1.0).gap(Dp(4.0))).child((
            Row(Modifier::new()
                .align_items(repose_core::AlignItems::CENTER)
                .gap(Dp(4.0)))
            .child((
                Icon(icon).size(Sp(14.0)).color(icon_color),
                Text(name)
                    .size(Sp(11.0))
                    .color(if muted {
                        colors::TEXT_DISABLED
                    } else {
                        colors::TEXT_PRIMARY
                    })
                    .single_line()
                    .overflow_ellipsize(),
            )),
            Row(Modifier::new().gap(Dp(4.0))).child((mute_chip, solo_chip, lock_chip)),
        )),
        Box(Modifier::new().width(Dp(4.0))),
    ))
}

/// Miniter-style add-track cell in the fixed 48px header column: a compact
/// `+` button that opens the add-track menu.
pub fn add_track_header_cell(store: Rc<Store>) -> View {
    let store_for_menu = store.clone();

    Box(Modifier::new()
        .width(Dp(TRACK_HEADER_WIDTH))
        .height(Dp(ADD_TRACK_ROW_HEIGHT))
        .background(colors::BG_PANEL)
        .border(Dp(1.0), colors::BORDER, Dp(0.0))
        .align_items(repose_core::AlignItems::CENTER)
        .justify_content(repose_core::AlignContent::CENTER)
        .clickable()
        .on_pointer_down(move |event| {
            let window_pos = event.position_in_window();
            store_for_menu.open_add_track_menu(window_pos);
        })
        .cursor(CursorIcon::Pointer))
    .child(Icon(Icons::add).size(Sp(16.0)).color(colors::TEXT_ACCENT))
}

/// Drop target used when the timeline has no real tracks yet.
/// Dropping an asset auto-creates a matching track via `add_clip_to_preferred_track`.
pub fn empty_drop_lane(
    store: Rc<Store>,
    kind: TrackKind,
    scale: TimelineScale,
    scroll_state_xy: Rc<ScrollStateXY>,
    panel_origin: Vec2,
    content_w: f32,
) -> View {
    let label = match kind {
        TrackKind::Video => "Drop video here",
        TrackKind::Audio => "Drop audio here",
        _ => "Drop media here",
    };

    Box(Modifier::new()
        .width(Dp(content_w.max(1.0)))
        .height(Dp(TRACK_HEIGHT))
        .background(colors::BG_TRACK)
        .border(Dp(1.0), colors::BORDER, Dp(0.0))
        .align_items(repose_core::AlignItems::CENTER)
        .justify_content(repose_core::AlignContent::CENTER)
        .on_drag_enter({
            let store = store.clone();
            move |_| {
                // No real track id; just clear selection noise
                store.state.drag_hover_track.set(None);
            }
        })
        .on_drop({
            let store = store.clone();
            let scroll_state_xy = scroll_state_xy.clone();
            move |event: DropEvent| {
                store.state.timeline_snap_indicator.set(None);
                let (scroll_x, _) = scroll_state_xy.get();

                if let Some(payload) = event.payload.downcast_ref::<AssetDragPayload>() {
                    let payload = payload.clone();
                    // Build clip then auto-create preferred track
                    let assets = store.state.assets.get();
                    let Some(asset) = assets.iter().find(|a| a.id == payload.asset_id) else {
                        return false;
                    };
                    if !asset.status.is_usable() {
                        store
                            .state
                            .status_msg
                            .set(format!("{} is not ready yet", asset.name));
                        return false;
                    }
                    let allowed = match kind {
                        TrackKind::Video => matches!(
                            asset.asset_type,
                            AssetType::Video | AssetType::Image | AssetType::Sequence
                        ),
                        TrackKind::Audio => matches!(asset.asset_type, AssetType::Audio),
                        _ => false,
                    };
                    if !allowed {
                        return false;
                    }

                    let mut start_us =
                        window_px_to_us(event.position.x, panel_origin, scroll_x, scale).max(0);
                    if store.state.timeline_snap.get() {
                        if let Some(timeline) = store.state.timeline.get() {
                            let candidates = snap_candidates(
                                &timeline,
                                ClipId::new(),
                                store.state.playhead.get().0,
                                store
                                    .state
                                    .timeline_markers
                                    .get()
                                    .iter()
                                    .map(|m| m.timestamp_us),
                            );
                            start_us = snap_edge(candidates.into_iter(), start_us, scale).value_us;
                        }
                    }

                    let duration_us = asset
                        .media_info
                        .as_ref()
                        .map(|m| (m.duration_ms as i64 * 1000).max(1))
                        .unwrap_or(1_000_000);
                    // The clip stores the original source: the monitor
                    // substitutes proxies itself, and the export must never
                    // encode a proxy.
                    let source_path = asset.path.to_string_lossy().to_string();
                    let (width, height, fps) = asset
                        .media_info
                        .as_ref()
                        .and_then(|m| m.primary_video().map(|v| (v.width, v.height, v.fps)))
                        .unwrap_or((1920, 1080, 30.0));
                    let (sample_rate, channels) = asset
                        .media_info
                        .as_ref()
                        .and_then(|m| m.primary_audio().map(|a| (a.sample_rate, a.channels)))
                        .unwrap_or((48000, 2));

                    let clip_kind = match kind {
                        TrackKind::Audio => ClipKind::Audio(miniter_domain::AudioClip {
                            source_path,
                            sample_rate,
                            channels,
                            filters: vec![],
                        }),
                        _ => ClipKind::Video(miniter_domain::VideoClip {
                            source_path,
                            width,
                            height,
                            fps,
                            filters: vec![],
                            audio_filters: vec![],
                            masks: vec![],
                        }),
                    };

                    let clip = Clip {
                        id: ClipId::new(),
                        timeline_start: Timestamp(start_us),
                        timeline_duration: MediaDuration::from_micros(duration_us),
                        source_start: MediaDuration::ZERO,
                        source_end: MediaDuration::from_micros(duration_us),
                        source_total_duration: MediaDuration::from_micros(duration_us),
                        speed: 1.0,
                        volume: 1.0,
                        opacity: 1.0,
                        muted: false,
                        transition_in: None,
                        transition_out: None,
                        kind: clip_kind,
                        keyframes: Default::default(),
                        blend_mode: Default::default(),
                    };
                    store.add_clip_to_preferred_track(clip);
                    return true;
                }
                false
            }
        }))
    .child(Text(label).size(Sp(10.0)).color(colors::TEXT_DISABLED))
}

pub fn track_lane(
    store: Rc<Store>,
    track: &Track,
    scale: TimelineScale,
    scroll_state_xy: Rc<ScrollStateXY>,
    panel_origin: Vec2,
) -> View {
    let track_id = track.id;
    let kind = track.kind;
    let locked = track.locked;

    let mut clips: Vec<&Clip> = track.clips.iter().collect();
    clips.sort_by_key(|c| c.timeline_start.0);
    let selected_clip = store.state.selected_clip_id.get();

    let mut children: Vec<View> = Vec::new();
    for clip in clips {
        children.push(clip_view(
            store.clone(),
            clip,
            kind,
            scale,
            scroll_state_xy.clone(),
            panel_origin,
            selected_clip,
            track_id,
            locked,
        ));
    }

    let store_for_drop = store.clone();
    let store_for_axis = store.clone();
    let store_for_axis_leave = store.clone();
    let scroll_for_axis = scroll_state_xy.clone();
    let bg = if store.state.drag_hover_track.get() == Some(track_id) {
        colors::BG_HOVER
    } else {
        colors::BG_TRACK
    };

    let lane = Box(Modifier::new()
        .fill_max_width()
        .height(Dp(TRACK_HEIGHT))
        .background(bg)
        .border(
            Dp(1.0),
            if locked {
                colors::WARNING
            } else {
                colors::BORDER
            },
            Dp(0.0),
        )
        .on_pointer_move(move |event| {
            super::ruler::axis_hover(&store_for_axis, scale, panel_origin, &scroll_for_axis, &event);
        })
        .on_pointer_leave(move |_| {
            store_for_axis_leave.state.preview_axis_us.set(None);
        })
        .on_pointer_down({
            let store = store.clone();
            let scroll_state_xy = scroll_state_xy.clone();
            move |event| {
                // Pointer positions and the raw scroll offset are physical
                // px; `window_px_to_us` is the one conversion point.
                let (scroll_x, _) = scroll_state_xy.get();
                let us = window_px_to_us(event.position_in_window().x, panel_origin, scroll_x, scale);
                store.dispatch_playback(PlaybackCommand::Seek {
                    timestamp: Timestamp(us.max(0)),
                });
                store.state.selected_clip_id.set(None);
                store.state.selected_asset_id.set(None);
            }
        })
        .on_drag_enter({
            let store = store.clone();
            move |_| {
                store.state.drag_hover_track.set(Some(track_id));
            }
        })
        .on_drag_leave({
            let store = store.clone();
            let scroll_state_xy = scroll_state_xy.clone();
            move |_| {
                store.state.drag_hover_track.set(None);
                if store.state.timeline_snap.get() {
                    store.state.timeline_snap_indicator.set(None);
                }
                let _ = scroll_state_xy;
            }
        })
        .on_drag_over({
            let store = store.clone();
            let scroll_state_xy = scroll_state_xy.clone();
            move |event: DragOver| {
                if !store.state.timeline_snap.get() || locked {
                    store.state.timeline_snap_indicator.set(None);
                    return;
                }
                let (scroll_x, _) = scroll_state_xy.get();
                let dropped_us = window_px_to_us(event.position.x, panel_origin, scroll_x, scale);

                if let Some(payload) = event.payload.downcast_ref::<ClipDragPayload>() {
                    let Some(timeline) = store.state.timeline.get() else {
                        return;
                    };
                    let Some(clip) = timeline
                        .tracks
                        .iter()
                        .find_map(|t| t.clip_by_id(payload.clip_id))
                    else {
                        return;
                    };
                    let desired_start_us = dropped_us.saturating_sub(payload.grab_offset_us).max(0);
                    let snap = snap_moving_clip(
                        &timeline,
                        clip.id,
                        desired_start_us,
                        clip.timeline_duration.as_micros(),
                        store.state.playhead.get().0,
                        store
                            .state
                            .timeline_markers
                            .get()
                            .iter()
                            .map(|m| m.timestamp_us),
                        scale,
                    );
                    store
                        .state
                        .timeline_snap_indicator
                        .set(snap.guide_us.map(Timestamp));
                } else if let Some(payload) = event.payload.downcast_ref::<TrimPayload>() {
                    let Some(timeline) = store.state.timeline.get() else {
                        return;
                    };
                    let Some(clip) = timeline
                        .tracks
                        .iter()
                        .find_map(|t| t.clip_by_id(payload.clip_id))
                    else {
                        return;
                    };
                    let candidates = snap_candidates(
                        &timeline,
                        clip.id,
                        store.state.playhead.get().0,
                        store
                            .state
                            .timeline_markers
                            .get()
                            .iter()
                            .map(|m| m.timestamp_us),
                    );
                    let snap = snap_edge(candidates.into_iter(), dropped_us, scale);
                    store
                        .state
                        .timeline_snap_indicator
                        .set(snap.guide_us.map(Timestamp));
                } else if let Some(_payload) = event.payload.downcast_ref::<AssetDragPayload>() {
                    let Some(timeline) = store.state.timeline.get() else {
                        return;
                    };
                    let candidates = snap_candidates(
                        &timeline,
                        ClipId::new(),
                        store.state.playhead.get().0,
                        store
                            .state
                            .timeline_markers
                            .get()
                            .iter()
                            .map(|m| m.timestamp_us),
                    );
                    let snap = snap_edge(candidates.into_iter(), dropped_us, scale);
                    store
                        .state
                        .timeline_snap_indicator
                        .set(snap.guide_us.map(Timestamp));
                }
            }
        })
        .on_drop({
            let store = store.clone();
            let scroll_state_xy = scroll_state_xy.clone();
            move |event: DropEvent| {
                store.state.drag_hover_track.set(None);
                let (scroll_x, _scroll_y) = scroll_state_xy.get();

                if store_for_drop.state.timeline_snap.get() {
                    store_for_drop.state.timeline_snap_indicator.set(None);
                }

                if locked {
                    return false;
                }

                if let Some(payload) = event.payload.downcast_ref::<SlipPayload>() {
                    let payload = payload.clone();
                    return handle_slip(
                        &event,
                        store_for_drop.clone(),
                        &payload,
                        track_id,
                        scale,
                        panel_origin,
                        scroll_x,
                    );
                }
                if let Some(payload) = event.payload.downcast_ref::<RollPayload>() {
                    let payload = payload.clone();
                    return handle_roll(
                        &event,
                        store_for_drop.clone(),
                        &payload,
                        scale,
                        panel_origin,
                        scroll_x,
                    );
                }
                if let Some(payload) = event.payload.downcast_ref::<TrimPayload>() {
                    let payload = payload.clone();
                    return handle_trim(
                        &event,
                        store_for_drop.clone(),
                        &payload,
                        scale,
                        panel_origin,
                        scroll_x,
                    );
                }
                if let Some(payload) = event.payload.downcast_ref::<ClipDragPayload>() {
                    let payload = payload.clone();
                    return handle_clip_move(
                        &event,
                        store_for_drop.clone(),
                        &payload,
                        track_id,
                        kind,
                        scale,
                        panel_origin,
                        scroll_x,
                    );
                }
                if let Some(payload) = event.payload.downcast_ref::<AssetDragPayload>() {
                    let payload = payload.clone();
                    return handle_asset_drop(
                        &event,
                        store_for_drop.clone(),
                        &payload,
                        track_id,
                        kind,
                        scale,
                        panel_origin,
                        scroll_x,
                    );
                }
                false
            }
        }))
    .child(children);

    lane
}

fn handle_trim(
    event: &DropEvent,
    store: Rc<Store>,
    payload: &TrimPayload,
    scale: TimelineScale,
    panel_origin: Vec2,
    scroll_x: f32,
) -> bool {
    let timeline = store.state.timeline.get();
    let Some(timeline) = timeline else {
        return false;
    };
    let Some(clip) = timeline
        .tracks
        .iter()
        .find_map(|t| t.clip_by_id(payload.clip_id))
    else {
        return false;
    };

    // Trim edges snap against other clip edges / playhead / markers / zero.
    let mut trim_us = window_px_to_us(event.position.x, panel_origin, scroll_x, scale);
    if store.state.timeline_snap.get() {
        let candidates = snap_candidates(
            &timeline,
            payload.clip_id,
            store.state.playhead.get().0,
            store
                .state
                .timeline_markers
                .get()
                .iter()
                .map(|m| m.timestamp_us),
        );
        trim_us = snap_edge(candidates.into_iter(), trim_us, scale).value_us;
    }
    store.state.timeline_snap_indicator.set(None);

    if payload.is_start {
        let old_start_us = clip.timeline_start.0;
        let end_us = clip.timeline_end().as_micros();
        let speed = clip.speed.max(0.01);

        // Limit extension left so the source never goes negative (rounded, not
        // truncated — matches the reducer's own conversion).
        let max_extend_left_us = unscale_us_round(clip.source_start.as_micros(), speed);
        let min_start_us = (old_start_us - max_extend_left_us).max(0);

        let new_start_us = trim_us.max(0).clamp(min_start_us, end_us.saturating_sub(1));
        let delta_timeline_us = new_start_us - old_start_us;
        let delta_source_us = scale_us_round(delta_timeline_us, speed);
        let new_source_start =
            MediaDuration::from_micros((clip.source_start.as_micros() + delta_source_us).max(0));

        let mut cmds: Vec<EditCommand> =
            if store.state.timeline_magnetic.get() && new_start_us != old_start_us {
                super::geometry::ripple_trim_start_commands(
                    &timeline,
                    payload.clip_id,
                    new_start_us,
                    new_source_start.as_micros(),
                )
                .unwrap_or_else(|| {
                    vec![EditCommand::TrimClipStart {
                        clip_id: payload.clip_id,
                        new_start: Timestamp(new_start_us),
                        new_source_start,
                    }]
                })
            } else {
                vec![EditCommand::TrimClipStart {
                    clip_id: payload.clip_id,
                    new_start: Timestamp(new_start_us),
                    new_source_start,
                }]
            };
        if delta_timeline_us != 0
            && store.state.timeline_linkage.get()
            && let Some(twin_id) = super::geometry::linked_twin(&timeline, payload.clip_id)
            && let Some(twin) = timeline
                .tracks
                .iter()
                .find_map(|t| t.clip_by_id(twin_id))
        {
            let twin_speed = twin.speed.max(0.01);
            cmds.push(EditCommand::TrimClipStart {
                clip_id: twin_id,
                new_start: Timestamp((twin.timeline_start.0 + delta_timeline_us).max(0)),
                new_source_start: MediaDuration::from_micros(
                    (twin.source_start.as_micros()
                        + scale_us_round(delta_timeline_us, twin_speed))
                    .max(0),
                ),
            });
        }
        super::geometry::dispatch_batch(
            &store,
            if store.state.timeline_magnetic.get() {
                "Ripple trim"
            } else {
                "Trim clip"
            },
            cmds,
        );
    } else {
        if trim_us <= clip.timeline_start.0 {
            return true;
        }
        let new_duration_us = (trim_us - clip.timeline_start.0).max(1);
        let mut cmds: Vec<EditCommand> = if store.state.timeline_magnetic.get() {
            super::geometry::ripple_trim_end_commands(
                &timeline,
                payload.clip_id,
                new_duration_us,
            )
            .unwrap_or_else(|| {
                vec![EditCommand::TrimClipEnd {
                    clip_id: payload.clip_id,
                    new_duration: MediaDuration::from_micros(new_duration_us),
                }]
            })
        } else {
            vec![EditCommand::TrimClipEnd {
                clip_id: payload.clip_id,
                new_duration: MediaDuration::from_micros(new_duration_us),
            }]
        };
        let delta_us = new_duration_us - clip.timeline_duration.as_micros();
        if delta_us != 0
            && store.state.timeline_linkage.get()
            && let Some(twin_id) = super::geometry::linked_twin(&timeline, payload.clip_id)
            && let Some(twin) = timeline
                .tracks
                .iter()
                .find_map(|t| t.clip_by_id(twin_id))
        {
            cmds.push(EditCommand::TrimClipEnd {
                clip_id: twin_id,
                new_duration: MediaDuration::from_micros(
                    (twin.timeline_duration.as_micros() + delta_us).max(1),
                ),
            });
        }
        super::geometry::dispatch_batch(
            &store,
            if store.state.timeline_magnetic.get() {
                "Ripple trim"
            } else {
                "Trim clip"
            },
            cmds,
        );
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn handle_slip(
    event: &DropEvent,
    store: Rc<Store>,
    payload: &SlipPayload,
    lane_track_id: TrackId,
    scale: TimelineScale,
    panel_origin: Vec2,
    scroll_x: f32,
) -> bool {
    let timeline = store.state.timeline.get();
    let Some(timeline) = timeline else {
        return false;
    };
    let Some((track_idx, clip)) = timeline
        .tracks
        .iter()
        .enumerate()
        .find_map(|(idx, t)| t.clip_by_id(payload.clip_id).map(|c| (idx, c)))
    else {
        return false;
    };
    if timeline.tracks[track_idx].id != lane_track_id {
        store
            .state
            .status_msg
            .set("Slip stays on its own track".into());
        return false;
    }
    let dropped_us = window_px_to_us(event.position.x, panel_origin, scroll_x, scale);
    let delta_timeline_us = dropped_us - payload.grab_offset_us - payload.original_start.0;
    let speed = clip.speed.max(0.01);
    let delta_source_us = scale_us_round(delta_timeline_us, speed);
    if delta_source_us == 0 {
        return true;
    }
    let mut cmds = vec![EditCommand::SlipClip {
        clip_id: payload.clip_id,
        delta_us: delta_source_us,
    }];
    if store.state.timeline_linkage.get()
        && let Some(twin_id) = super::geometry::linked_twin(&timeline, payload.clip_id)
        && let Some(twin) = timeline
            .tracks
            .iter()
            .find_map(|t| t.clip_by_id(twin_id))
    {
        let twin_delta = scale_us_round(delta_timeline_us, twin.speed.max(0.01));
        if twin_delta != 0 {
            cmds.push(EditCommand::SlipClip {
                clip_id: twin_id,
                delta_us: twin_delta,
            });
        }
    }
    super::geometry::dispatch_batch(&store, "Slip clip", cmds);
    true
}

#[allow(clippy::too_many_arguments)]
fn handle_roll(
    event: &DropEvent,
    store: Rc<Store>,
    payload: &RollPayload,
    scale: TimelineScale,
    panel_origin: Vec2,
    scroll_x: f32,
) -> bool {
    let timeline = store.state.timeline.get();
    let Some(timeline) = timeline else {
        return false;
    };
    let dropped_us = window_px_to_us(event.position.x, panel_origin, scroll_x, scale);
    let delta_us = dropped_us - payload.cut_us;
    match super::geometry::roll_commands(&timeline, payload.left_id, payload.right_id, delta_us) {
        Some(mut cmds) => {
            if store.state.timeline_linkage.get()
                && let Some(twin_left) = super::geometry::linked_twin(&timeline, payload.left_id)
                && let Some(twin_right) =
                    super::geometry::linked_twin(&timeline, payload.right_id)
                && twin_left != twin_right
                && let Some(twin_cmds) =
                    super::geometry::roll_commands(&timeline, twin_left, twin_right, delta_us)
            {
                cmds.extend(twin_cmds);
            }
            super::geometry::dispatch_batch(&store, "Roll edit", cmds)
        }
        None => {
            store
                .state
                .status_msg
                .set("Roll needs two touching clips".into());
            return false;
        }
    }
    true
}

#[allow(clippy::too_many_arguments)]
fn handle_clip_move(
    event: &DropEvent,
    store: Rc<Store>,
    payload: &ClipDragPayload,
    target_track_id: TrackId,
    target_kind: TrackKind,
    scale: TimelineScale,
    panel_origin: Vec2,
    scroll_x: f32,
) -> bool {
    let timeline = store.state.timeline.get();
    let Some(timeline) = timeline else {
        store.state.status_msg.set("No timeline loaded".into());
        return false;
    };

    let Some(clip) = timeline
        .tracks
        .iter()
        .find_map(|t| t.clip_by_id(payload.clip_id))
    else {
        store
            .state
            .status_msg
            .set("That clip is no longer on the timeline".into());
        return false;
    };

    if !clip_kind_matches(clip, target_kind) {
        store.state.status_msg.set(format!(
            "{} clips can't go on {} tracks",
            kind_name(&clip.kind),
            track_kind_name(target_kind),
        ));
        return false;
    }

    let dropped_us = window_px_to_us(event.position.x, panel_origin, scroll_x, scale);
    let desired_start_us = dropped_us.saturating_sub(payload.grab_offset_us).max(0);
    let duration_us = clip.timeline_duration.as_micros();

    let snap_result = if store.state.timeline_snap.get() {
        let playhead_us = store.state.playhead.get().0;
        let markers = store.state.timeline_markers.get();
        snap_moving_clip(
            &timeline,
            clip.id,
            desired_start_us,
            duration_us,
            playhead_us,
            markers.iter().map(|m| m.timestamp_us),
            scale,
        )
    } else {
        super::geometry::SnapResult {
            value_us: desired_start_us,
            guide_us: None,
        }
    };

    if payload.original_start.0 == snap_result.value_us && payload.original_track == target_track_id
    {
        return true;
    }

    let delta_us = snap_result.value_us - payload.original_start.0;
    let magnetic = store.state.timeline_magnetic.get()
        && payload.original_track == target_track_id
        && delta_us != 0;
    if magnetic {
        // Magnetic move: the clip and everything after it on the lane
        // shift together (pushing right, or closing onto the previous
        // clip when moving left). Order the moves so no intermediate
        // state overlaps a neighbour the reducer would clamp against.
        fn track_suffix(
            timeline: &miniter_domain::Timeline,
            track_id: TrackId,
            clip_id: ClipId,
            orig_start: i64,
            orig_end: i64,
            delta: i64,
        ) -> Option<Vec<EditCommand>> {
            let track = timeline.tracks.iter().find(|t| t.id == track_id)?;
            let prev_end = track
                .clips
                .iter()
                .filter(|c| c.id != clip_id && c.timeline_end().0 <= orig_start)
                .map(|c| c.timeline_end().0)
                .max()
                .unwrap_or(0);
            let clamped = delta.max(prev_end - orig_start);
            if clamped == 0 {
                return Some(Vec::new());
            }
            let primary = EditCommand::MoveClip {
                clip_id,
                new_track_id: track_id,
                new_start: Timestamp((orig_start + clamped).max(0)),
            };
            let mut followers: Vec<&Clip> = track
                .clips
                .iter()
                .filter(|c| c.id != clip_id && c.timeline_start.0 >= orig_end)
                .collect();
            followers.sort_by_key(|c| c.timeline_start.0);
            let follower_cmds: Vec<EditCommand> = followers
                .iter()
                .map(|c| EditCommand::MoveClip {
                    clip_id: c.id,
                    new_track_id: track_id,
                    new_start: Timestamp((c.timeline_start.0 + clamped).max(0)),
                })
                .collect();
            if clamped > 0 {
                let mut cmds: Vec<EditCommand> = follower_cmds.into_iter().rev().collect();
                cmds.push(primary);
                Some(cmds)
            } else {
                let mut cmds = vec![primary];
                cmds.extend(follower_cmds);
                Some(cmds)
            }
        }

        let orig_end = payload.original_start.0 + duration_us;
        let mut cmds = track_suffix(
            &timeline,
            target_track_id,
            payload.clip_id,
            payload.original_start.0,
            orig_end,
            delta_us,
        )
        .unwrap_or_default();
        if store.state.timeline_linkage.get()
            && let Some(twin_id) = super::geometry::linked_twin(&timeline, payload.clip_id)
            && let Some((twin_track_id, twin)) = timeline
                .tracks
                .iter()
                .find_map(|t| t.clip_by_id(twin_id).map(|c| (t.id, c)))
        {
            if let Some(twin_cmds) = track_suffix(
                &timeline,
                twin_track_id,
                twin_id,
                twin.timeline_start.0,
                twin.timeline_end().0,
                delta_us,
            ) {
                cmds.extend(twin_cmds);
            }
        }
        if !cmds.is_empty() {
            super::geometry::dispatch_batch(&store, "Magnetic move", cmds);
        }
        store.state.timeline_snap_indicator.set(None);
        return true;
    }

    let mut cmds = vec![EditCommand::MoveClip {
        clip_id: payload.clip_id,
        new_track_id: target_track_id,
        new_start: Timestamp(snap_result.value_us),
    }];
    if store.state.timeline_linkage.get() && delta_us != 0 {
        if let Some(twin_id) = super::geometry::linked_twin(&timeline, payload.clip_id)
            && let Some((twin_track_id, twin)) = timeline
                .tracks
                .iter()
                .find_map(|t| t.clip_by_id(twin_id).map(|c| (t.id, c)))
        {
            cmds.push(EditCommand::MoveClip {
                clip_id: twin_id,
                new_track_id: twin_track_id,
                new_start: Timestamp((twin.timeline_start.0 + delta_us).max(0)),
            });
        }
    }
    super::geometry::dispatch_batch(&store, "Move clip", cmds);

    // Guide is painted live during on_drag_over; clear it once the clip lands.
    store.state.timeline_snap_indicator.set(None);
    true
}

fn clip_kind_matches(clip: &Clip, target_kind: TrackKind) -> bool {
    let clip_kind = match &clip.kind {
        ClipKind::Video(_) => TrackKind::Video,
        ClipKind::Audio(_) => TrackKind::Audio,
        ClipKind::Text(_) => TrackKind::Text,
        ClipKind::Subtitle(_) => TrackKind::Subtitle,
        _ => return false,
    };
    clip_kind == target_kind
}

fn kind_name(kind: &ClipKind) -> &'static str {
    match kind {
        ClipKind::Video(_) => "Video",
        ClipKind::Audio(_) => "Audio",
        ClipKind::Text(_) => "Text",
        ClipKind::Subtitle(_) => "Subtitle",
        _ => "Clip",
    }
}

fn track_kind_name(kind: TrackKind) -> &'static str {
    match kind {
        TrackKind::Video => "video",
        TrackKind::Audio => "audio",
        TrackKind::Text => "text",
        TrackKind::Subtitle => "subtitle",
        _ => "other",
    }
}

#[allow(clippy::too_many_arguments)]
fn handle_asset_drop(
    event: &DropEvent,
    store: Rc<Store>,
    payload: &AssetDragPayload,
    track_id: TrackId,
    kind: TrackKind,
    scale: TimelineScale,
    panel_origin: Vec2,
    scroll_x: f32,
) -> bool {
    let drop_us = window_px_to_us(event.position.x, panel_origin, scroll_x, scale);

    let assets = store.state.assets.get();
    let Some(asset) = assets.iter().find(|a| a.id == payload.asset_id) else {
        return false;
    };

    if !asset.status.is_usable() {
        store
            .state
            .status_msg
            .set(format!("{} is not ready yet", asset.name));
        return false;
    }

    let allowed = match kind {
        TrackKind::Video => matches!(
            asset.asset_type,
            AssetType::Video | AssetType::Image | AssetType::Sequence
        ),
        TrackKind::Audio => matches!(asset.asset_type, AssetType::Audio),
        _ => false,
    };

    if !allowed {
        return false;
    }

    let mut start_us = drop_us.max(0);
    if store.state.timeline_snap.get() {
        if let Some(timeline) = store.state.timeline.get() {
            let candidates = snap_candidates(
                &timeline,
                ClipId::new(),
                store.state.playhead.get().0,
                store
                    .state
                    .timeline_markers
                    .get()
                    .iter()
                    .map(|m| m.timestamp_us),
            );
            start_us = snap_edge(candidates.into_iter(), start_us, scale).value_us;
        }
    }
    store.state.timeline_snap_indicator.set(None);

    let duration_us = asset
        .media_info
        .as_ref()
        .map(|m| (m.duration_ms as i64 * 1000).max(1))
        .unwrap_or(1_000_000);

    let source_path = asset.path.to_string_lossy().to_string();
    let (width, height, fps) = asset
        .media_info
        .as_ref()
        .and_then(|m| m.primary_video().map(|v| (v.width, v.height, v.fps)))
        .unwrap_or((1920, 1080, 30.0));

    let clip_kind = match kind {
        TrackKind::Audio => ClipKind::Audio(miniter_domain::AudioClip {
            source_path,
            sample_rate: 48000,
            channels: 2,
            filters: vec![],
        }),
        _ => ClipKind::Video(miniter_domain::VideoClip {
            source_path,
            width,
            height,
            fps,
            filters: vec![],
            audio_filters: vec![],
            masks: vec![],
        }),
    };

    let clip = Clip {
        id: ClipId::new(),
        timeline_start: Timestamp(start_us),
        timeline_duration: MediaDuration::from_micros(duration_us),
        source_start: MediaDuration::ZERO,
        source_end: MediaDuration::from_micros(duration_us),
        source_total_duration: MediaDuration::from_micros(duration_us),
        speed: 1.0,
        volume: 1.0,
        opacity: 1.0,
        muted: false,
        transition_in: None,
        transition_out: None,
        kind: clip_kind,
        keyframes: Default::default(),
        blend_mode: Default::default(),
    };

    store.dispatch_edit(EditCommand::AddClip { track_id, clip });
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::views::dnd::as_drag_payload;
    use miniter_domain::{MediaDuration, Timeline, Timestamp};
    use repose_core::dnd::DropEvent;
    use repose_core::input::Modifiers;

    fn video_clip(id: ClipId, start_us: i64, dur_us: i64) -> Clip {
        Clip {
            id,
            timeline_start: Timestamp(start_us),
            timeline_duration: MediaDuration::from_micros(dur_us),
            source_start: MediaDuration::ZERO,
            source_end: MediaDuration::from_micros(dur_us),
            source_total_duration: MediaDuration::from_micros(dur_us),
            speed: 1.0,
            volume: 1.0,
            opacity: 1.0,
            muted: false,
            transition_in: None,
            transition_out: None,
            kind: ClipKind::Video(miniter_domain::VideoClip {
                source_path: "/tmp/a.mp4".into(),
                width: 1920,
                height: 1080,
                fps: 30.0,
                filters: vec![],
                audio_filters: vec![],
                masks: vec![],
            }),
            keyframes: Default::default(),
            blend_mode: Default::default(),
        }
    }

    fn two_video_tracks() -> (
        Rc<Store>,
        flume::Receiver<crate::state::BackendCommand>,
        TrackId,
        TrackId,
        ClipId,
    ) {
        let (tx, rx) = flume::bounded(16);
        let store = Rc::new(Store::new(
            tx,
            repose_docking::DockState::new_with_tabs(vec![]),
        ));
        let v1 = TrackId::new();
        let v2 = TrackId::new();
        let clip_id = ClipId::new();
        let mut tl = Timeline::new();
        tl.add_track(Track {
            id: v1,
            name: "V1".into(),
            kind: TrackKind::Video,
            muted: false,
            solo: false,
            locked: false,
            clips: vec![video_clip(clip_id, 5_000_000, 2_000_000)],
        });
        tl.add_track(Track {
            id: v2,
            name: "V2".into(),
            kind: TrackKind::Video,
            muted: false,
            solo: false,
            locked: false,
            clips: vec![],
        });
        store.state.timeline.set(Some(tl));
        store.state.timeline_snap.set(false);
        (store, rx, v1, v2, clip_id)
    }

    /// Window x for a timeline timestamp with the given scale, assuming the
    /// panel sits at the window origin with no scroll.
    fn window_x_for(us: i64, scale: TimelineScale) -> f32 {
        TRACK_HEADER_WIDTH + scale.us_to_x(us)
    }

    #[test]
    fn cross_track_drop_dispatches_move_to_target_track() {
        let (store, rx, v1, v2, clip_id) = two_video_tracks();
        let scale = TimelineScale::new(2.0);
        let payload = ClipDragPayload {
            clip_id,
            original_start: Timestamp(5_000_000),
            original_track: v1,
            grab_offset_us: 0,
        };
        let event = DropEvent {
            source_id: 0,
            target_id: 0,
            position: Vec2 {
                x: window_x_for(10_000_000, scale),
                y: 0.0,
            },
            modifiers: Modifiers::default(),
            payload: as_drag_payload(payload.clone()),
        };
        let accepted = handle_clip_move(
            &event,
            store.clone(),
            &payload,
            v2,
            TrackKind::Video,
            scale,
            Vec2 { x: 0.0, y: 0.0 },
            0.0,
        );
        assert!(
            accepted,
            "cross-track drop onto empty lane must be accepted"
        );
        match rx.try_recv() {
            Ok(crate::state::BackendCommand::Edit { cmd, .. }) => match *cmd {
                EditCommand::MoveClip {
                    clip_id: got_clip,
                    new_track_id,
                    new_start,
                } => {
                    assert_eq!(got_clip, clip_id);
                    assert_eq!(new_track_id, v2);
                    assert_eq!(new_start, Timestamp(10_000_000));
                }
                other => panic!("expected MoveClip, got {other:?}"),
            },
            Ok(other) => panic!("expected Edit command, got {other:?}"),
            Err(_) => panic!("cross-track drop dispatched no backend command"),
        }
    }

    #[test]
    fn kind_mismatch_is_rejected_with_feedback() {
        let (store, _rx, v1, _v2, clip_id) = two_video_tracks();
        let audio_track = TrackId::new();
        let scale = TimelineScale::new(2.0);
        let payload = ClipDragPayload {
            clip_id,
            original_start: Timestamp(5_000_000),
            original_track: v1,
            grab_offset_us: 0,
        };
        let event = DropEvent {
            source_id: 0,
            target_id: 0,
            position: Vec2 {
                x: window_x_for(10_000_000, scale),
                y: 0.0,
            },
            modifiers: Modifiers::default(),
            payload: as_drag_payload(payload.clone()),
        };
        let accepted = handle_clip_move(
            &event,
            store.clone(),
            &payload,
            audio_track,
            TrackKind::Audio,
            scale,
            Vec2 { x: 0.0, y: 0.0 },
            0.0,
        );
        assert!(!accepted, "video clip must not land on an audio lane");
        let msg = store.state.status_msg.get();
        assert!(
            msg.contains("Video clips can't go on audio tracks"),
            "rejection must explain itself, got: {msg}"
        );
    }
}
