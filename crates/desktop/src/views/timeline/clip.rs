//! Clip rendering: body, previews, trim handles, indicators, drag source.

use crate::state::Store;
use crate::state::TimelineTool;
use crate::views::dnd::{ClipDragPayload, RollPayload, SlipPayload, TrimPayload, as_drag_payload};
use crate::views::timeline::geometry::{
    MIN_CLIP_WIDTH, TRACK_HEADER_WIDTH, TRACK_HEIGHT, TRIM_HANDLE_WIDTH, TimelineScale, clip_label,
    px_to_points,
};
use miniter_domain::{Clip, ClipId, ClipKind, TrackId, TrackKind};
use miniter_usecases::EditCommand;
use repose_core::{
    CursorIcon, Modifier, Vec2, View,
    dnd::{DragPayload, DragStart},
    input::{PointerButton, PointerEventKind},
    remember_with_key,
};
use repose_core::{Dp, Sp};
use repose_material::Icon as IconView;
use repose_material::material3::{TooltipBox, TooltipConfig, TooltipState};
use repose_ui::{
    Box, Column, Image, ImageExt, Row, Text, TextStyle, ViewExt, ZStack, scroll::ScrollStateXY,
};
use snapshort_ui_core::{Icons, audio_waveform, colors};
use snapshort_usecases::{AssetStatus, PreviewCommand};
use std::cell::RefCell;
use std::rc::Rc;

/// The asset a clip's source path came from: the original path or the proxy,
/// so projects saved when clips baked proxies in still resolve.
fn asset_for_path(
    assets: &[snapshort_usecases::Asset],
    path: &str,
) -> Option<snapshort_usecases::Asset> {
    assets
        .iter()
        .find(|a| a.path.to_string_lossy() == path || a.effective_path().to_string_lossy() == path)
        .cloned()
}

/// Drag payload for a grab on a clip edge: a roll when the Roll tool is
/// active and a contiguous neighbour shares the cut, otherwise a trim.
/// Used by the edge handle overlays and by the body drag start (the
/// overlays are absolute-positioned and do not reliably win hit-testing,
/// so the body itself must recognise edge grabs).
fn edge_drag_payload(store: &Store, clip_id: ClipId, is_start: bool) -> Option<DragPayload> {
    if store.state.timeline_tool.get() == TimelineTool::Roll
        && let Some(timeline) = store.state.timeline.get()
        && let Some((left_id, right_id)) =
            super::geometry::contiguous_neighbor(&timeline, clip_id, is_start)
    {
        let cut_us = if is_start {
            timeline
                .tracks
                .iter()
                .find_map(|t| t.clip_by_id(right_id))
                .map(|c| c.timeline_start.0)
                .unwrap_or(0)
        } else {
            timeline
                .tracks
                .iter()
                .find_map(|t| t.clip_by_id(left_id))
                .map(|c| c.timeline_end().0)
                .unwrap_or(0)
        };
        return Some(as_drag_payload(RollPayload {
            left_id,
            right_id,
            cut_us,
        }));
    }
    Some(as_drag_payload(TrimPayload { clip_id, is_start }))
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

fn clip_fill(
    kind: TrackKind,
    selected: bool,
    muted: bool,
) -> (repose_core::Color, repose_core::Color) {
    let base = match kind {
        TrackKind::Video => {
            if selected {
                colors::VIDEO_TRACK
            } else {
                colors::VIDEO_TRACK_DIM
            }
        }
        TrackKind::Audio => {
            if selected {
                colors::AUDIO_TRACK
            } else {
                colors::AUDIO_TRACK_DIM
            }
        }
        TrackKind::Text => colors::TEXT_TRACK,
        TrackKind::Subtitle => colors::SUBTITLE_TRACK,
        _ => colors::BG_LIGHT,
    };
    let bg = if muted {
        colors::with_alpha(base, 120)
    } else {
        base
    };
    let border = if selected {
        colors::ACCENT_CYAN
    } else {
        colors::with_alpha(base, 220)
    };
    (bg, border)
}

fn clip_height() -> f32 {
    TRACK_HEIGHT - 6.0
}

fn trim_handle(
    store: &Rc<Store>,
    clip_id: ClipId,
    clip_h: f32,
    is_start: bool,
    offset_x: Dp,
    locked: bool,
    selected: bool,
) -> View {
    let drag_store = store.clone();
    let end_store = store.clone();
    Box(Modifier::new()
        .width(Dp(TRIM_HANDLE_WIDTH))
        .height(Dp(clip_h))
        .background(if selected {
            colors::ACCENT_CYAN
        } else {
            colors::TRANSPARENT
        })
        .cursor(if locked {
            CursorIcon::Default
        } else {
            CursorIcon::EwResize
        })
        .on_drag_start(move |_: DragStart| -> Option<DragPayload> {
            if locked {
                return None;
            }
            edge_drag_payload(&drag_store, clip_id, is_start)
        })
        .on_drag_end(move |_| {
            end_store.state.timeline_snap_indicator.set(None);
        })
        .absolute()
        .offset_left(offset_x)
        .offset_top(Dp(0.0))
        .z_index(10.0))
}

#[allow(clippy::too_many_arguments)]
pub fn clip_view(
    store: Rc<Store>,
    clip: &Clip,
    kind: TrackKind,
    scale: TimelineScale,
    scroll_state_xy: Rc<ScrollStateXY>,
    panel_origin: Vec2,
    selected_clip: Option<ClipId>,
    track_id: TrackId,
    locked: bool,
) -> View {
    let dur_us = clip.timeline_duration.as_micros().max(1);
    let render_w = (dur_us as f32 * scale.dp_per_us).max(MIN_CLIP_WIDTH);
    let x = scale.us_to_x(clip.timeline_start.0);

    let is_selected = selected_clip == Some(clip.id)
        || (selected_clip.is_some()
            && store.state.timeline_linkage.get()
            && store
                .state
                .timeline
                .get()
                .and_then(|tl| super::geometry::linked_twin(&tl, selected_clip.unwrap()))
                == Some(clip.id));
    let clip_id = clip.id;
    let original_start = clip.timeline_start;
    let original_track = track_id;
    let clip_h = clip_height();
    let show_details = render_w >= 64.0;

    let (bg, border) = clip_fill(kind, is_selected, clip.muted);

    let store_for_click = store.clone();
    let store_for_menu = store.clone();
    let store_for_thumb = store.clone();
    let store_for_drag = store.clone();
    let store_for_body_drag = store.clone();
    let store_for_axis = store.clone();
    let store_for_axis_leave = store.clone();
    let scroll_for_axis = scroll_state_xy.clone();
    let scroll_for_drag = scroll_state_xy.clone();
    let scroll_for_blade = scroll_for_drag.clone();
    let store_for_blade = store.clone();

    let readiness =
        source_asset_status(&store, clip).map(|status| readiness_badge(clip_id, &status));

    // The clip body's laid-out left edge (window dp), captured on layout so
    // grab offsets are measured against the rendered clip, not a formula
    // reconstruction (panel origin + header width drift by tens of dp).
    let clip_rect_x = remember_with_key(format!("clip_rect_{clip_id:?}"), || {
        RefCell::new(None::<f32>)
    });
    let clip_rect_for_pos = clip_rect_x.clone();
    let clip_rect_for_drag = clip_rect_x.clone();

    let body = Box(Modifier::new()
        .width(Dp(render_w))
        .height(Dp(clip_h))
        .background(bg)
        .border(Dp(if is_selected { 2.0 } else { 1.0 }), border, Dp(8.0))
        .clip_rounded(Dp(8.0))
        .cursor(if locked {
            CursorIcon::Default
        } else {
            CursorIcon::Grab
        })
        .on_globally_positioned(move |rect| {
            *clip_rect_for_pos.borrow_mut() = Some(px_to_points(rect.x));
        })
        .on_drag_start(move |event: DragStart| -> Option<DragPayload> {
            if locked {
                return None;
            }
            let tool = store_for_body_drag.state.timeline_tool.get();
            if tool == TimelineTool::Blade {
                return None;
            }
            // `DragStart.position` is window physical px; the clip's leading
            // edge and the offset derived from it are logical points.
            let (scroll_x, _) = scroll_for_drag.get();
            let pointer_dp = px_to_points(event.position.x);
            let clip_window_dp = clip_rect_for_drag.borrow().unwrap_or_else(|| {
                panel_origin.x + TRACK_HEADER_WIDTH + x - px_to_points(scroll_x)
            });
            let grab_dp = (pointer_dp - clip_window_dp).max(0.0);
            let grab_offset_us = scale.x_to_us(grab_dp);
            let edge_zone = (render_w * 0.20).clamp(12.0, 40.0);
            if grab_dp <= edge_zone {
                return edge_drag_payload(&store_for_body_drag, clip_id, true);
            }
            if grab_dp >= render_w - edge_zone {
                return edge_drag_payload(&store_for_body_drag, clip_id, false);
            }
            if tool == TimelineTool::Roll {
                return None;
            }
            if store_for_body_drag.state.timeline_tool.get() == TimelineTool::Slip {
                return Some(as_drag_payload(SlipPayload {
                    clip_id,
                    original_start,
                    grab_offset_us,
                }));
            }
            Some(as_drag_payload(ClipDragPayload {
                clip_id,
                original_start,
                original_track,
                grab_offset_us,
            }))
        })
        .on_pointer_move(move |event| {
            super::ruler::axis_hover(
                &store_for_axis,
                scale,
                panel_origin,
                &scroll_for_axis,
                &event,
            );
        })
        .on_pointer_leave(move |_| {
            store_for_axis_leave.axis_leave();
        })
        .on_drag_end(move |_| {
            store_for_drag.state.timeline_snap_indicator.set(None);
        }))
    .child(
        Box(Modifier::new().padding(Dp(6.0))).child(
            Column(Modifier::new().fill_max_width()).child((
                Row(Modifier::new().fill_max_width()).child((
                    Text(clip_label(clip))
                        .size(Sp(11.0))
                        .color(colors::TEXT_PRIMARY)
                        .single_line()
                        .overflow_ellipsize(),
                    Box(Modifier::new().flex_grow(1.0)),
                    speed_badge(clip),
                    filters_badge(clip),
                    readiness.unwrap_or_else(invisible_slot),
                    mute_icon(clip),
                )),
                if show_details {
                    preview_content(store_for_thumb, clip, kind, render_w, clip_h)
                } else {
                    Box(Modifier::new().width(Dp(1.0)).height(Dp(1.0)))
                },
            )),
        ),
    );

    let left_handle = trim_handle(&store, clip_id, clip_h, true, Dp(0.0), locked, is_selected);
    let right_handle = trim_handle(
        &store,
        clip_id,
        clip_h,
        false,
        Dp(render_w - TRIM_HANDLE_WIDTH),
        locked,
        is_selected,
    );

    let mut stack_children: Vec<View> = vec![body, left_handle, right_handle];

    if clip.transition_in.is_some() {
        stack_children.push(transition_indicator(render_w, clip_h, true));
    }
    if clip.transition_out.is_some() {
        stack_children.push(transition_indicator(render_w, clip_h, false));
    }

    if !clip.keyframes.keyframes.is_empty() {
        stack_children.push(keyframe_indicator(render_w));
    }

    stack_children.push(
        Box(Modifier::new()
            .absolute()
            .offset_left(Dp(2.0))
            .offset_top(Dp(clip_h - 14.0))
            .width(Dp(14.0))
            .height(Dp(12.0))
            .z_index(11.0)
            .hit_passthrough())
        .child(
            IconView(kind_icon(kind))
                .size(Sp(11.0))
                .color(colors::TEXT_MUTED),
        ),
    );

    let view = ZStack(
        Modifier::new()
            .size(Dp(render_w), Dp(clip_h))
            .on_pointer_down(move |event| {
                event.consume();
                if !locked
                    && matches!(&event.event, PointerEventKind::Down(PointerButton::Primary))
                    && store_for_blade.state.timeline_tool.get() == TimelineTool::Blade
                {
                    let (scroll_x, _) = scroll_for_blade.get();
                    let at_us = super::geometry::window_px_to_us(
                        event.position_in_window().x,
                        panel_origin,
                        scroll_x,
                        scale,
                    );
                    let at = miniter_domain::Timestamp(at_us);
                    let inside = store_for_blade
                        .state
                        .timeline
                        .get()
                        .map(|tl| {
                            tl.tracks
                                .iter()
                                .find_map(|t| t.clip_by_id(clip_id))
                                .map(|c| at_us > c.timeline_start.0 && at_us < c.timeline_end().0)
                                .unwrap_or(false)
                        })
                        .unwrap_or(false);
                    if inside {
                        store_for_blade.dispatch_edit(EditCommand::SplitClip {
                            clip_id,
                            at,
                            new_clip_id: miniter_domain::ClipId::new(),
                        });
                        store_for_blade.state.selected_clip_id.set(Some(clip_id));
                        return;
                    }
                }
                store_for_click.state.selected_clip_id.set(Some(clip_id));
                store_for_click.state.selected_asset_id.set(None);
                if matches!(
                    &event.event,
                    PointerEventKind::Down(PointerButton::Secondary)
                ) {
                    let window_pos = event.position_in_window();
                    store_for_menu.state.selected_clip_id.set(Some(clip_id));
                    store_for_menu.open_clip_menu(window_pos, clip_id, track_id);
                }
            })
            .on_action({
                let store = store.clone();
                move |action| {
                    if let repose_core::shortcuts::Action::Custom(name) = action {
                        if name.as_ref() == "timeline:delete" {
                            store.dispatch_edit(EditCommand::RemoveClip { clip_id });
                            store.state.selected_clip_id.set(None);
                            return true;
                        }
                    }
                    false
                }
            }),
    )
    .child(stack_children);

    Box(Modifier::new()
        .width(Dp(render_w))
        .height(Dp(clip_h))
        .absolute()
        .offset_left(Dp(x))
        .offset_top(Dp(3.0))
        .z_index(2.0))
    .child(view)
}

fn speed_badge(clip: &Clip) -> View {
    let speed = clip.speed;
    if (speed - 1.0).abs() < 0.001 {
        return Box(Modifier::new().width(Dp(1.0)).height(Dp(1.0)));
    }
    Box(Modifier::new()
        .padding_values(repose_core::PaddingValues {
            left: Dp(3.0),
            right: Dp(3.0),
            top: Dp(0.0),
            bottom: Dp(0.0),
        })
        .background(colors::TEXT_ACCENT)
        .clip_rounded(Dp(3.0)))
    .child(
        Text(format!("{:.1}×", speed))
            .size(Sp(8.0))
            .color(colors::BG_DARK)
            .single_line(),
    )
}

fn filters_badge(clip: &Clip) -> View {
    let n = match &clip.kind {
        ClipKind::Video(v) => v.filters.len() + v.audio_filters.len(),
        ClipKind::Audio(a) => a.filters.len(),
        _ => 0,
    };
    if n == 0 {
        return Box(Modifier::new().width(Dp(1.0)).height(Dp(1.0)));
    }
    Box(Modifier::new()
        .size(Dp(14.0), Dp(14.0))
        .background(colors::PLAYHEAD)
        .clip_rounded(Dp(999.0))
        .align_items(repose_core::AlignItems::CENTER)
        .justify_content(repose_core::AlignContent::CENTER))
    .child(
        Text(n.to_string())
            .size(Sp(8.0))
            .color(colors::BG_DARK)
            .single_line(),
    )
}

fn mute_icon(clip: &Clip) -> View {
    if !clip.muted {
        return Box(Modifier::new().width(Dp(1.0)).height(Dp(1.0)));
    }
    Box(Modifier::new().padding_values(repose_core::PaddingValues {
        left: Dp(3.0),
        right: Dp(3.0),
        top: Dp(0.0),
        bottom: Dp(0.0),
    }))
    .child(
        IconView(Icons::volume_off)
            .size(Sp(10.0))
            .color(colors::WARNING),
    )
}

/// Zero-size slot that keeps the header row layout stable when no badge shows.
fn invisible_slot() -> View {
    Box(Modifier::new().width(Dp(1.0)).height(Dp(1.0)))
}

/// The library status of the media file a clip points at, if it is tracked.
/// Text clips (no file) and Ready/ProxyReady assets return `Some`, so the
/// caller can decide; unknown files return `None`.
fn source_asset_status(store: &Store, clip: &Clip) -> Option<AssetStatus> {
    let path = match &clip.kind {
        ClipKind::Video(v) => v.source_path.as_str(),
        ClipKind::Audio(a) => a.source_path.as_str(),
        ClipKind::Subtitle(s) => s.source_path.as_str(),
        _ => return None,
    };
    let assets = store.state.assets.get();
    asset_for_path(&assets, path).map(|a| a.status)
}

/// Readiness badge for clips whose source is not export-ready yet.
/// Ready assets show nothing; everything else gets an icon whose tooltip
/// names the exact state (progress included).
fn readiness_badge(clip_id: ClipId, status: &AssetStatus) -> View {
    let (icon, color, tip) = match status {
        AssetStatus::Pending => (
            Icons::sync,
            colors::TEXT_MUTED,
            "Queued for analysis - not ready yet".to_string(),
        ),
        AssetStatus::Analyzing { progress } => (
            Icons::sync,
            colors::WARNING,
            format!("Analyzing {progress}% - not ready yet"),
        ),
        AssetStatus::ProxyGenerating { progress } => (
            Icons::sync,
            colors::WARNING,
            format!("Generating proxy {progress}%"),
        ),
        AssetStatus::Offline => (
            Icons::cloud_off,
            colors::WARNING,
            "Source file is missing - relink it in the Assets panel".to_string(),
        ),
        AssetStatus::Error(e) => (Icons::error, colors::ERROR, format!("Media error: {e}")),
        AssetStatus::Ready | AssetStatus::ProxyReady => return invisible_slot(),
    };
    let tip_state = remember_with_key(format!("clip_ready_{clip_id:?}"), TooltipState::new);
    TooltipBox(
        tip,
        tip_state,
        Modifier::new(),
        IconView(icon).size(Sp(10.0)).color(color),
        TooltipConfig::default(),
    )
}

fn argb_hex_color(hex: &str, fallback: repose_core::Color) -> repose_core::Color {
    let s = hex.trim().trim_start_matches('#');
    if s.len() == 8
        && let Ok(v) = u32::from_str_radix(s, 16)
    {
        return repose_core::Color(
            ((v >> 16) & 0xFF) as u8,
            ((v >> 8) & 0xFF) as u8,
            (v & 0xFF) as u8,
            ((v >> 24) & 0xFF) as u8,
        );
    }
    fallback
}

fn preview_content(
    store: Rc<Store>,
    clip: &Clip,
    kind: TrackKind,
    render_w: f32,
    clip_h: f32,
) -> View {
    if let ClipKind::Shape(s) = &clip.kind {
        let fill = if matches!(s.style.kind, miniter_domain::ShapeKind::Line) {
            argb_hex_color(
                s.style
                    .stroke_color
                    .as_deref()
                    .unwrap_or(&s.style.fill_color),
                colors::ACCENT_CYAN,
            )
        } else {
            argb_hex_color(&s.style.fill_color, colors::ACCENT_CYAN)
        };
        return Box(Modifier::new()
            .fill_max_width()
            .height(Dp((clip_h - 22.0).max(8.0)))
            .background(fill)
            .clip_rounded(Dp(3.0)));
    }
    if kind == TrackKind::Audio {
        let waveform_width = (render_w - 24.0).max(10.0);
        let waveform_height = (clip_h - 22.0).clamp(8.0, 18.0);
        let wave_data: Vec<f32> = match &clip.kind {
            ClipKind::Audio(a) => {
                let assets = store.state.assets.get();
                asset_for_path(&assets, a.source_path.as_str())
                    .and_then(|asset| asset.media_info.and_then(|m| m.waveform))
                    .unwrap_or_default()
            }
            _ => Vec::new(),
        };
        return audio_waveform(
            waveform_width,
            waveform_height,
            if wave_data.is_empty() {
                None
            } else {
                Some(wave_data.as_slice())
            },
            colors::AUDIO_TRACK,
        );
    }

    clip_thumbnails(store, clip, render_w, clip_h)
}

fn clip_thumbnails(store: Rc<Store>, clip: &Clip, width: f32, clip_h: f32) -> View {
    let Some(asset_id) = (|| {
        let source_path = match &clip.kind {
            ClipKind::Video(v) => v.source_path.as_str(),
            _ => return None,
        };
        let assets = store.state.assets.get();
        asset_for_path(&assets, source_path).map(|asset| asset.id)
    })() else {
        return Box(Modifier::new().width(Dp(width)).height(Dp(1.0)));
    };

    let num_thumbnails = ((width / 100.0).ceil() as usize).clamp(2, 20);
    let timeline_dur_us = clip.timeline_duration.as_micros().max(1);
    let source_start_us = clip.source_start.as_micros();
    let source_dur_us = (clip.source_end.as_micros() - source_start_us).max(1);
    let speed = clip.speed.max(0.01);
    let thumb_height = (clip_h - 22.0).max(8.0);

    let mut children: Vec<View> = Vec::new();
    for i in 0..num_thumbnails {
        let t = (i as f64 + 0.5) / num_thumbnails as f64;
        // Walk source by timeline progress scaled through playback speed, so
        // sped-up / trimmed clips sample the correct source region. Rounded,
        // not truncated — matches the reducer's speed conversions.
        let source_time = (source_start_us as f64 + t * timeline_dur_us as f64 * speed)
            .min(source_start_us as f64 + source_dur_us as f64)
            .max(source_start_us as f64)
            .round() as i64;
        let key = (asset_id, source_time);
        let slot_width = width / num_thumbnails as f32;

        let cached = store
            .timeline_thumb_cache
            .lock()
            .ok()
            .and_then(|cache| cache.get(&key).copied());

        // Each slot is always reserved so the row doesn't jump while the
        let placeholder = Box(Modifier::new()
            .width(Dp(slot_width))
            .height(Dp(thumb_height))
            .background(colors::BG_DARK));

        if let Some(handle) = cached {
            children.push(
                Image(
                    Modifier::new()
                        .width(Dp(slot_width))
                        .height(Dp(thumb_height)),
                    handle,
                )
                .image_fit(repose_core::ImageFit::Cover),
            );
        } else {
            let failed = store
                .timeline_thumb_failed
                .lock()
                .map(|failed| failed.contains(&key))
                .unwrap_or(false);
            let requested = store
                .timeline_thumb_pending
                .lock()
                .map(|pending| pending.contains(&key))
                .unwrap_or(false);
            if !failed && !requested {
                store
                    .timeline_thumb_pending
                    .lock()
                    .map(|mut pending| pending.insert(key))
                    .ok();
                store.dispatch_preview(PreviewCommand::RequestTimelineThumbnail {
                    asset_id,
                    source_time,
                });
            }
            children.push(placeholder);
        }
    }

    Row(Modifier::new().width(Dp(width)).height(Dp(thumb_height))).child(children)
}

fn transition_indicator(render_w: f32, clip_h: f32, is_in: bool) -> View {
    let x = if is_in { 0.0 } else { render_w - 4.0 };
    Box(Modifier::new()
        .width(Dp(4.0))
        .height(Dp(clip_h * 0.5))
        .background(colors::ACCENT)
        .absolute()
        .offset_left(Dp(x))
        .offset_top(Dp(clip_h * 0.25))
        .z_index(12.0))
}

fn keyframe_indicator(render_w: f32) -> View {
    Box(Modifier::new()
        .size(Dp(6.0), Dp(6.0))
        .background(colors::WARNING)
        .border(Dp(1.0), colors::BG_DARK, Dp(1.0))
        .absolute()
        .offset_left(Dp(render_w / 2.0 - 3.0))
        .offset_top(Dp(2.0))
        .z_index(13.0))
}
