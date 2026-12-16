//! Timeline panel: fixed ruler above a vertically-scrolling track list, with
//! geometry-driven clips, Miniter-style playhead and snap guide, compact
//! headers and context menus.

pub mod clip;
pub mod geometry;
pub mod menus;
pub mod ruler;
pub mod track;

use crate::state::Store;
use geometry::{
    ADD_TRACK_ROW_HEIGHT, TRACK_HEADER_WIDTH, TimelineScale, points_to_px, px_to_points,
    timeline_width,
};
use menus::{add_track_menu_items, clip_menu_items, popover_view, track_menu_items};
use miniter_domain::{Clip, ClipId, ClipKind, Timestamp, Track, TrackId, TrackKind};
use repose_core::prelude::theme;
use repose_core::{Dp, Px, Sp};
use repose_core::{Modifier, Vec2, View};
use repose_material::Icon;
use repose_ui::scroll::{
    ScrollArea, ScrollAreaXY, remember_scroll_state, remember_scroll_state_xy,
};
use repose_ui::{Box, Column, Row, Text, TextStyle, ViewExt, ZStack};
use snapshort_ui_core::{Icons, colors};
use std::rc::Rc;

/// Single source of truth for whether a clip can be split at the playhead.
pub fn can_split_clip(
    timeline: &miniter_domain::Timeline,
    clip_id: ClipId,
    playhead: Timestamp,
) -> bool {
    let Some((clip, track)) = timeline
        .tracks
        .iter()
        .find_map(|t| t.clip_by_id(clip_id).map(|c| (c, t)))
    else {
        return false;
    };

    !track.locked
        && matches!(clip.kind, ClipKind::Video(_))
        && playhead.0 > clip.timeline_start.0
        && playhead.0 < clip.timeline_end().as_micros()
}

/// The track kind a clip belongs on, based on its clip kind.
pub fn track_kind_for_clip(clip: &Clip) -> TrackKind {
    match clip.kind {
        ClipKind::Video(_) => TrackKind::Video,
        ClipKind::Audio(_) => TrackKind::Audio,
        ClipKind::Text(_) => TrackKind::Text,
        ClipKind::Shape(_) => TrackKind::Text,
        ClipKind::Subtitle(_) => TrackKind::Subtitle,
        _ => TrackKind::Video,
    }
}

/// The next auto-generated name for a new track of `kind` (V1, A2, …), so
/// auto-created tracks follow the same naming as the add-track menu.
pub fn next_track_name(timeline: &miniter_domain::Timeline, kind: TrackKind) -> String {
    let prefix = match kind {
        TrackKind::Video => "V",
        TrackKind::Audio => "A",
        TrackKind::Text => "T",
        TrackKind::Subtitle => "S",
        _ => "V",
    };
    let count = timeline.tracks.iter().filter(|t| t.kind == kind).count() + 1;
    format!("{prefix}{count}")
}

/// The preferred track for a clip: the first unlocked track of the matching
/// kind. Returns `None` when the timeline has no such track (caller may
/// auto-create one).
pub fn preferred_track_for_kind(
    timeline: &miniter_domain::Timeline,
    kind: TrackKind,
) -> Option<TrackId> {
    timeline
        .tracks
        .iter()
        .find(|t| t.kind == kind && !t.locked)
        .map(|t| t.id)
}

pub fn timeline_panel(store: Rc<Store>) -> View {
    store.axis_burst_watchdog();
    store.shuttle_watchdog();
    store.play_range_watchdog();
    let timeline = store.state.timeline.get();
    let zoom = store.state.timeline_zoom.get();
    let scale = TimelineScale::new(zoom);

    let Some(timeline_ref) = timeline.as_ref() else {
        return empty_state("No project loaded");
    };

    let header_scroll = remember_scroll_state("timeline_headers_y");
    let body_scroll = remember_scroll_state_xy("timeline_tracks_xy");
    // The scroll state stores physical px (taffy's space). Timeline math and
    // the control channel work in logical points: convert once, here.
    let (scroll_x_px, scroll_y_px) = body_scroll.get();
    let scroll_x = px_to_points(scroll_x_px);
    let scroll_y = px_to_points(scroll_y_px);
    header_scroll.set_offset(scroll_y_px);
    *store.state.timeline_scroll.borrow_mut() = (scroll_x, scroll_y);

    if store.state.playback_state.get() == "Playing" {
        let playhead_dp = scale.us_to_x(store.state.playhead.get().0);
        let vp_w = (repose_core::get_window_container_width() - TRACK_HEADER_WIDTH).max(200.0);
        let margin = vp_w * 0.33;
        let target = playhead_dp - margin;
        if target > scroll_x + 20.0 || target < scroll_x - vp_w * 0.5 {
            // `set_offset_xy` takes physical px, so convert back.
            body_scroll.set_offset_xy(points_to_px(target.max(0.0)), scroll_y_px);
        }
    }

    let store_for_origin = store.clone();
    let origin_box = Box(Modifier::new()
        .absolute()
        .offset_left(Dp(0.0))
        .offset_top(Dp(0.0))
        .width(Dp(1.0))
        .height(Dp(1.0))
        .on_globally_positioned(move |rect| {
            *store_for_origin.state.panel_origin.borrow_mut() = Some(Vec2 {
                x: px_to_points(rect.x),
                y: px_to_points(rect.y),
            });
        }));

    let panel_origin = match *store.state.panel_origin.borrow() {
        Some(o) => o,
        None => Vec2 { x: 0.0, y: 0.0 },
    };

    let tracks: Vec<&Track> = timeline_ref.tracks.iter().collect();

    let content_w = timeline_width(Some(timeline_ref), scale);

    // Header column: track headers, then the Miniter-style add-track `+` cell.
    let mut header_views: Vec<View> = Vec::new();
    if tracks.is_empty() {
        // Visual placeholders so empty project still looks like a timeline
        header_views.push(empty_header_cell(TrackKind::Video));
        header_views.push(empty_header_cell(TrackKind::Audio));
    } else {
        for track in &tracks {
            header_views.push(track::track_header(store.clone(), track));
        }
    }
    header_views.push(track::add_track_header_cell(store.clone()));

    // Content column: real lanes only, plus a blank full-width add-track row.
    let mut content_views: Vec<View> = Vec::new();
    if tracks.is_empty() {
        content_views.push(track::empty_drop_lane(
            store.clone(),
            TrackKind::Video,
            scale,
            body_scroll.clone(),
            panel_origin,
            content_w,
        ));
        content_views.push(track::empty_drop_lane(
            store.clone(),
            TrackKind::Audio,
            scale,
            body_scroll.clone(),
            panel_origin,
            content_w,
        ));
    } else {
        for track in &tracks {
            content_views.push(track::track_lane(
                store.clone(),
                track,
                scale,
                body_scroll.clone(),
                panel_origin,
            ));
        }
    }
    content_views.push(Box(Modifier::new()
        .fill_max_width()
        .height(Dp(ADD_TRACK_ROW_HEIGHT))
        .background(colors::BG_TRACK)
        .border(Dp(1.0), colors::BORDER, Dp(0.0))));

    let header_pane = ScrollArea(
        Modifier::new()
            .width(Dp(TRACK_HEADER_WIDTH))
            .fill_max_height(),
        header_scroll,
        Column(Modifier::new().width(Dp(TRACK_HEADER_WIDTH))).child(header_views),
    );

    let body_pane = ScrollAreaXY(
        Modifier::new().fill_max_size(),
        body_scroll.clone(),
        Column(Modifier::new().width(Dp(content_w.max(1.0)))).child(content_views),
    );

    // Fixed ruler row above the body, sharing only horizontal scroll.
    let ruler = ruler::ruler_row(store.clone(), body_scroll.clone(), scale, panel_origin);

    let store_for_vp = store.clone();
    let body_stack = ZStack(
        Modifier::new()
            .fill_max_size()
            .flex_grow(1.0)
            .on_globally_positioned(move |rect| {
                *store_for_vp.state.timeline_viewport_dp.borrow_mut() = px_to_points(rect.w);
            }),
    )
    .child((
        body_pane,
        playhead_overlay(store.clone(), scale, scroll_x),
        snap_guide_overlay(store.clone(), scale, scroll_x),
        axis_overlay(store.clone(), scale, scroll_x),
    ));

    let mut content_children: Vec<View> = vec![header_pane, body_stack];
    if store.state.timeline_meters.get() && repose_core::get_window_container_width() >= 700.0 {
        content_children.push(meter_pane(store.clone()));
    }
    let content = Row(Modifier::new().fill_max_size().flex_grow(1.0)).child(content_children);

    let main =
        Column(Modifier::new().fill_max_size().background(colors::BG_DARK)).child((ruler, content));

    // Context menu popovers, anchored in the overlay layer.
    let mut overlays: Vec<View> = Vec::new();
    overlays.push(popover_view(
        store.overlay.clone(),
        &store.state.add_track_menu,
        add_track_menu_items(&store),
    ));

    if let Some((clip_id, track_id)) = store.state.clip_menu_target.get() {
        if let Some(clip) = timeline_ref
            .tracks
            .iter()
            .find_map(|t| t.clip_by_id(clip_id))
        {
            overlays.push(popover_view(
                store.overlay.clone(),
                &store.state.clip_menu,
                clip_menu_items(&store, clip, track_id),
            ));
        }
    }

    if let Some(track_id) = store.state.track_menu_target.get() {
        if let Some(track) = timeline_ref.track(track_id) {
            overlays.push(popover_view(
                store.overlay.clone(),
                &store.state.track_menu,
                track_menu_items(&store, track),
            ));
        }
    }

    Column(Modifier::new().fill_max_size()).child((ZStack(Modifier::new().fill_max_size()).child(
        (
            main,
            origin_box,
            // Menus float above content; empty menus are 1×1 anchors.
            Box(Modifier::new()
                .fill_max_size()
                .absolute()
                .offset_left(Dp(0.0))
                .offset_top(Dp(0.0))
                .hit_passthrough())
            .child(Column(Modifier::new().fill_max_size()).child(overlays)),
        ),
    ),))
}

/// Full-height playhead line drawn over the body pane (lanes only), in the
/// same coordinate space as the ruler head. `scroll_dp` is the body scroll in
/// logical points.
fn playhead_overlay(store: Rc<Store>, scale: TimelineScale, scroll_dp: f32) -> View {
    let playhead_x = scale.us_to_x(store.state.playhead.get().0) - scroll_dp;

    repose_canvas::Canvas(
        Modifier::new()
            .width(Dp(2.0))
            .fill_max_height()
            .absolute()
            .offset_left(Dp(playhead_x - 1.0))
            .offset_top(Dp(0.0))
            .z_index(90.0)
            .hit_passthrough(),
        move |scope: &mut repose_canvas::DrawScope| {
            let height = scope.size.height;
            scope.draw_rect(
                repose_core::Rect {
                    x: 0.0,
                    y: 0.0,
                    w: 2.0,
                    h: height,
                },
                colors::PLAYHEAD,
                Px(0.0),
            );
        },
    )
}

/// Preview Axis hover line (cyan), shown while hovering the ruler/lanes
/// with Preview Axis on. The playhead itself does not move.
fn axis_overlay(store: Rc<Store>, scale: TimelineScale, scroll_dp: f32) -> View {
    let axis_us = store
        .state
        .preview_axis_us
        .get()
        .filter(|_| store.state.preview_axis.get());
    let Some(axis_us) = axis_us else {
        return Box(Modifier::new()
            .width(Dp(1.0))
            .height(Dp(1.0))
            .hit_passthrough());
    };
    let x = scale.us_to_x(axis_us) - scroll_dp;
    Box(Modifier::new()
        .width(Dp(2.0))
        .fill_max_height()
        .background(colors::ACCENT_CYAN)
        .absolute()
        .offset_left(Dp(x - 1.0))
        .offset_top(Dp(0.0))
        .z_index(88.0)
        .hit_passthrough())
}

/// Dashed cyan snap guide, full lane-stack height, drawn while dragging; in
/// the same points space as the playhead overlay.
fn snap_guide_overlay(store: Rc<Store>, scale: TimelineScale, scroll_dp: f32) -> View {
    let Some(guide_us) = store.state.timeline_snap_indicator.get() else {
        return Box(Modifier::new()
            .width(Dp(1.0))
            .height(Dp(1.0))
            .hit_passthrough());
    };

    let x = scale.us_to_x(guide_us.0) - scroll_dp;

    repose_canvas::Canvas(
        Modifier::new()
            .width(Dp(1.0))
            .fill_max_height()
            .absolute()
            .offset_left(Dp(x))
            .offset_top(Dp(0.0))
            .z_index(85.0)
            .hit_passthrough(),
        move |scope: &mut repose_canvas::DrawScope| {
            let height = scope.size.height;
            // Dashed vertical line: 6px on, 4px off.
            let mut y = 0.0;
            while y < height {
                let h = (height - y).min(6.0);
                scope.draw_rect(
                    repose_core::Rect {
                        x: 0.0,
                        y,
                        w: 1.0,
                        h,
                    },
                    colors::ACCENT_CYAN,
                    Px(0.0),
                );
                y += 10.0;
            }
        },
    )
}

/// Stereo VU meter column at the timeline's right edge: peak bars on a
/// -60..0 dB scale with a held-peak line (Concat's tray meters).
fn meter_pane(store: Rc<Store>) -> View {
    let th = theme();
    let (left, right) = store.state.meters.get();
    let peak_db = |p: f32| -> f32 {
        if p <= 0.001 {
            -60.0
        } else {
            (20.0 * p.log10()).max(-60.0)
        }
    };
    let frac = |p: f32| -> f32 { ((peak_db(p) + 60.0) / 60.0).clamp(0.0, 1.0) };
    let (fl, fr) = (frac(left), frac(right));
    let readout = if left.max(right) <= 0.001 {
        "-60 dB".to_string()
    } else {
        format!("{:.0} dB", peak_db(left.max(right)))
    };
    Column(
        Modifier::new()
            .width(Dp(64.0))
            .fill_max_height()
            .background(colors::BG_PANEL)
            .border(Dp(1.0), colors::BORDER, Dp(0.0)),
    )
    .child((
        repose_canvas::Canvas(
            Modifier::new().fill_max_width().flex_grow(1.0),
            move |scope: &mut repose_canvas::DrawScope| {
                let w = scope.size.width;
                let h = scope.size.height;
                let y_top = 6.0;
                let y_bot = (h - 6.0).max(y_top + 1.0);
                let span = y_bot - y_top;
                let bar_w = w * 0.20;
                let xs = [w * 0.14, w * 0.40];
                let frac_y = |f: f32| y_bot - f * span;
                for (i, f) in [fl, fr].into_iter().enumerate() {
                    let x = xs[i];
                    scope.draw_rect(
                        repose_core::Rect {
                            x,
                            y: y_top,
                            w: bar_w,
                            h: span,
                        },
                        th.surface_container_highest,
                        repose_core::Px(0.0),
                    );
                    let mut seg = |from: f32, to: f32, color| {
                        if f > from {
                            let hi = f.min(to);
                            scope.draw_rect(
                                repose_core::Rect {
                                    x,
                                    y: frac_y(hi),
                                    w: bar_w,
                                    h: frac_y(from) - frac_y(hi),
                                },
                                color,
                                repose_core::Px(0.0),
                            );
                        }
                    };
                    seg(0.0, 0.7, colors::SUCCESS);
                    seg(0.7, 0.9, colors::WARNING);
                    seg(0.9, 1.0, colors::ERROR);
                    if f > 0.0 {
                        scope.draw_rect(
                            repose_core::Rect {
                                x: x - 2.0,
                                y: frac_y(f),
                                w: bar_w + 4.0,
                                h: 2.0,
                            },
                            th.on_surface,
                            repose_core::Px(0.0),
                        );
                    }
                }
                for (label, f) in [("0", 1.0f32), ("-18", 0.7), ("-60", 0.0)] {
                    let ly = if f >= 1.0 {
                        y_top + 14.0
                    } else if f <= 0.0 {
                        y_bot - 8.0
                    } else {
                        frac_y(f) - 4.0
                    };
                    scope.draw_text(
                        label,
                        repose_core::Vec2 { x: w * 0.64, y: ly },
                        th.on_surface_variant,
                        repose_core::Px(14.0),
                    );
                }
            },
        ),
        Text(readout)
            .size(th.typography.label_small)
            .color(th.on_surface_variant)
            .text_align(repose_core::text::TextAlign::Center)
            .modifier(Modifier::new().fill_max_width().height(Dp(18.0))),
    ))
}

fn empty_state(message: &str) -> View {
    let th = theme();
    Box(Modifier::new()
        .fill_max_size()
        .background(th.surface_container_lowest)
        .align_items(repose_core::AlignItems::CENTER)
        .justify_content(repose_core::AlignContent::CENTER))
    .child(
        Column(
            Modifier::new()
                .align_items(repose_core::AlignItems::CENTER)
                .gap(Dp(8.0))
                .padding(Dp(24.0)),
        )
        .child((
            Icon(Icons::movie)
                .size(Sp(28.0))
                .color(th.on_surface_variant),
            Text(message).size(Sp(13.0)).color(th.on_surface),
            Text("Create or open a project to edit.")
                .size(Sp(11.0))
                .color(th.on_surface_variant),
        )),
    )
}

fn empty_header_cell(kind: TrackKind) -> View {
    use repose_material::Icon;
    use snapshort_ui_core::Icons;
    let (icon, color, label) = match kind {
        TrackKind::Video => (Icons::movie, colors::VIDEO_TRACK, "Video"),
        TrackKind::Audio => (Icons::music_note, colors::AUDIO_TRACK, "Audio"),
        _ => (Icons::movie, colors::TEXT_MUTED, "Track"),
    };
    Row(Modifier::new()
        .width(Dp(TRACK_HEADER_WIDTH))
        .height(Dp(geometry::TRACK_HEIGHT))
        .background(colors::BG_PANEL)
        .border(Dp(1.0), colors::BORDER, Dp(0.0))
        .align_items(repose_core::AlignItems::CENTER))
    .child((
        Box(Modifier::new()
            .width(Dp(3.0))
            .fill_max_height()
            .background(color)),
        Box(Modifier::new().width(Dp(7.0))),
        Icon(icon).size(Sp(14.0)).color(color.with_alpha(120)),
        Box(Modifier::new().width(Dp(5.0))),
        Text(label).size(Sp(11.0)).color(colors::TEXT_DISABLED),
        Box(Modifier::new().flex_grow(1.0)),
    ))
}
