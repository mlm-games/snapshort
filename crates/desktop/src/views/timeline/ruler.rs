//! Fixed ruler row: time ticks, markers, and the playhead head.

use super::geometry::{
    RULER_HEIGHT, TRACK_HEADER_WIDTH, TimelineScale, format_ruler_time, px_to_points,
    timeline_duration_us, timeline_width, window_px_to_us,
};
use crate::state::{Store, TimelineMarker};
use miniter_domain::Timestamp;
use repose_core::{Dp, Px, Sp};
use repose_core::{
    Modifier, PaintDesc, Vec2, VectorMeshData, VectorVertex, View,
    input::{PointerButton, PointerEvent, PointerEventKind},
};
use repose_ui::{Box, Column, Row, Text, TextStyle, ViewExt, scroll::ScrollStateXY};
use snapshort_ui_core::colors;
use snapshort_usecases::{PlaybackCommand, PreviewCommand};
use std::rc::Rc;
use std::sync::Arc;

/// Preview Axis hover update shared by the ruler, lanes, and clip bodies:
/// records the hovered timeline position and previews it on the monitor
/// without moving the playhead.
pub(crate) fn axis_hover(
    store: &Store,
    scale: TimelineScale,
    panel_origin: Vec2,
    scroll_state_xy: &ScrollStateXY,
    event: &PointerEvent,
) {
    if !store.state.preview_axis.get() {
        return;
    }
    let us = window_px_to_us(
        event.position_in_window().x,
        panel_origin,
        scroll_state_xy.get().0,
        scale,
    )
    .max(0);
    store.axis_audio_hover(us);
    store.state.preview_axis_us.set(Some(us));
    store.dispatch_preview(PreviewCommand::RequestFrame {
        timestamp: Timestamp(us),
    });
}

pub fn ruler_row(
    store: Rc<Store>,
    scroll_state_xy: Rc<ScrollStateXY>,
    scale: TimelineScale,
    panel_origin: Vec2,
) -> View {
    let timeline = store.state.timeline.get();
    let total_us = timeline_duration_us(timeline.as_ref());
    let total_w = timeline_width(timeline.as_ref(), scale);
    // The scroll state is in physical px; ticks and offsets are in points.
    let scroll_x = scroll_state_xy.get().0;
    let scroll_dp = px_to_points(scroll_x);
    let vp_w = (repose_core::get_window_container_width() - TRACK_HEADER_WIDTH).max(200.0);

    let mut children: Vec<View> = Vec::new();

    let major_us = scale.major_tick_us();
    let minor_us = (major_us / 5).max(1);
    let dp_per_minor = minor_us as f32 * scale.dp_per_us;

    if dp_per_minor >= 2.0 {
        let first = ((scroll_dp / dp_per_minor.max(0.001)).floor() as i64).max(0);
        let last = ((scroll_dp + vp_w) / dp_per_minor.max(0.001)).ceil() as i64;

        for i in first..=last {
            let us = i * minor_us;
            if us > total_us {
                break;
            }
            let x = us as f32 * scale.dp_per_us;

            if us % major_us == 0 {
                let label = format_ruler_time(us);
                children.push(Box(Modifier::new()
                    .absolute()
                    .offset_left(Dp(x))
                    .offset_top(Dp(4.0))
                    .width(Dp(1.0))
                    .height(Dp(6.0))
                    .background(colors::TEXT_MUTED)
                    .hit_passthrough()));
                children.push(
                    Box(Modifier::new()
                        .absolute()
                        .offset_left(Dp(x + 4.0))
                        .offset_top(Dp(10.0))
                        .z_index(2.0)
                        .hit_passthrough())
                    .child(
                        Text(label)
                            .size(Sp(8.0))
                            .color(colors::TEXT_MUTED)
                            .single_line(),
                    ),
                );
            } else {
                children.push(Box(Modifier::new()
                    .absolute()
                    .offset_left(Dp(x))
                    .offset_top(Dp(4.0))
                    .width(Dp(1.0))
                    .height(Dp(3.0))
                    .background(colors::TEXT_MUTED)
                    .hit_passthrough()));
            }
        }
    }

    for m in store.state.timeline_markers.get() {
        children.push(marker_view(store.clone(), m, scale));
    }

    children.push(playhead_head_view(store.clone(), scale));

    let store_for_seek = store.clone();
    let scroll_for_seek = scroll_state_xy.clone();
    let store_for_axis_area = store.clone();
    let store_for_axis_leave_area = store.clone();
    let scroll_for_axis_area = scroll_state_xy.clone();
    let store_for_scroll = store.clone();
    let scroll_for_scroll = scroll_state_xy.clone();

    let ruler_content = Column(
        Modifier::new()
            .width(Dp(total_w.max(1.0)))
            .height(Dp(RULER_HEIGHT)),
    )
    .child(children);

    let content_area = Box(Modifier::new()
        .fill_max_width()
        .height(Dp(RULER_HEIGHT))
        .clip_rounded(Dp(0.0))
        .on_pointer_move(move |event| {
            axis_hover(
                &store_for_axis_area,
                scale,
                panel_origin,
                &scroll_for_axis_area,
                &event,
            );
        })
        .on_pointer_leave(move |_| {
            store_for_axis_leave_area.axis_leave();
        })
        .on_pointer_down(move |event| {
            // The ruler's content is offset in points; the pointer arrives in
            // physical px and geometry converts it once.
            let scroll_x = scroll_for_seek.get().0;
            let us = window_px_to_us(event.position_in_window().x, panel_origin, scroll_x, scale);
            store_for_seek.dispatch_playback(PlaybackCommand::Seek {
                timestamp: Timestamp(us.max(0)),
            });
        })
        .on_scroll(move |delta| {
            if delta.y.abs() > delta.x.abs() {
                let factor = if delta.y > 0.0 { 1.1 } else { 1.0 / 1.1 };
                let current = store_for_scroll.state.timeline_zoom.get();
                store_for_scroll
                    .state
                    .timeline_zoom
                    .set((current * factor).clamp(0.5, 20.0));
            } else if delta.x.abs() > 0.001 {
                let (x, y) = scroll_for_scroll.get();
                scroll_for_scroll.set_offset_xy(x + delta.x, y);
            }
            Vec2::default()
        }))
    .child(
        Box(Modifier::new()
            .width(Dp(total_w.max(1.0)))
            .height(Dp(RULER_HEIGHT))
            .absolute()
            .offset_left(Dp(-scroll_dp))
            .offset_top(Dp(0.0)))
        .child(ruler_content),
    );

    Row(Modifier::new()
        .fill_max_width()
        .height(Dp(RULER_HEIGHT))
        .background(colors::BG_PANEL)
        .border(Dp(1.0), colors::BORDER, Dp(0.0)))
    .child((
        Box(Modifier::new()
            .width(Dp(TRACK_HEADER_WIDTH))
            .height(Dp(RULER_HEIGHT))
            .background(colors::BG_PANEL)
            .align_items(repose_core::AlignItems::CENTER)
            .justify_content(repose_core::AlignContent::CENTER))
        .child(
            Text("Time")
                .size(Sp(10.0))
                .color(colors::TEXT_MUTED)
                .single_line(),
        ),
        content_area,
        zoom_cluster(store.clone()),
    ))
}

fn zoom_cluster(store: Rc<Store>) -> View {
    let percent = (store.state.timeline_zoom.get() / 2.0 * 100.0).round() as i32;
    let store_out = store.clone();
    let store_in = store.clone();
    let store_fit = store.clone();
    let btn = |label: &'static str, store: Rc<Store>, factor: f32| {
        repose_material::material3::TextButton(
            Modifier::new().height(Dp(24.0)),
            move || {
                let zoom = store.state.timeline_zoom.get();
                store
                    .state
                    .timeline_zoom
                    .set((zoom * factor).clamp(0.5, 12.0));
            },
            repose_material::material3::ButtonConfig {
                height: Dp(24.0),
                ..Default::default()
            },
            move || {
                Text(label)
                    .size(Sp(12.0))
                    .color(colors::TEXT_PRIMARY)
                    .single_line()
            },
        )
    };
    Row(Modifier::new()
        .height(Dp(RULER_HEIGHT))
        .align_items(repose_core::AlignItems::CENTER)
        .gap(Dp(2.0))
        .padding_values(repose_core::PaddingValues {
            left: Dp(4.0),
            right: Dp(8.0),
            top: Dp(0.0),
            bottom: Dp(0.0),
        }))
    .child((
        btn("−", store_out, 1.0 / 1.25),
        Text(format!("{percent}%"))
            .size(Sp(11.0))
            .color(colors::TEXT_MUTED)
            .single_line(),
        btn("+", store_in, 1.25),
        repose_material::material3::TextButton(
            Modifier::new().height(Dp(24.0)),
            move || crate::views::zoom_fit(&store_fit),
            repose_material::material3::ButtonConfig {
                height: Dp(24.0),
                ..Default::default()
            },
            || {
                Text("Fit")
                    .size(Sp(11.0))
                    .color(colors::TEXT_MUTED)
                    .single_line()
            },
        ),
    ))
}

fn marker_view(store: Rc<Store>, m: TimelineMarker, scale: TimelineScale) -> View {
    let x = scale.us_to_x(m.timestamp_us);
    let ts = m.timestamp_us;
    let label = m.label.clone();
    let store_for_mk = store.clone();

    // NO hit_passthrough on the interactive root
    Column(
        Modifier::new()
            .absolute()
            .offset_left(Dp(x - 4.0))
            .offset_top(Dp(0.0))
            .width(Dp(80.0))
            .height(Dp(RULER_HEIGHT))
            .z_index(10.0),
    )
    .child((
        Box(Modifier::new()
            .width(Dp(10.0))
            .height(Dp(12.0))
            .background(colors::MARKER)
            .cursor(repose_core::CursorIcon::Pointer)
            .on_pointer_down(move |event| match &event.event {
                PointerEventKind::Down(PointerButton::Secondary) => {
                    // Removing a marker updates the ruler's marker list and
                    // the engine copy so the saved project stays in step.
                    let mut list = store_for_mk.state.timeline_markers.get();
                    list.retain(|m| m.timestamp_us != ts);
                    store_for_mk.state.timeline_markers.set(list);
                    store_for_mk
                        .run_engine_command("marker.remove", serde_json::json!({"at": {"us": ts}}));
                }
                _ => {
                    store_for_mk.dispatch_playback(PlaybackCommand::Seek {
                        timestamp: Timestamp(ts),
                    });
                }
            })),
        Box(Modifier::new()
            .absolute()
            .offset_left(Dp(12.0))
            .offset_top(Dp(0.0))
            .hit_passthrough())
        .child(
            Text(&label)
                .size(Sp(8.0))
                .color(colors::MARKER)
                .single_line(),
        ),
    ))
}

pub fn playhead_head_view(store: Rc<Store>, scale: TimelineScale) -> View {
    let x = scale.us_to_x(store.state.playhead.get().0);

    repose_canvas::Canvas(
        Modifier::new()
            .width(Dp(10.0))
            .height(Dp(RULER_HEIGHT))
            .absolute()
            .offset_left(Dp(x - 5.0))
            .offset_top(Dp(0.0))
            .z_index(100.0)
            .hit_passthrough(),
        move |scope: &mut repose_canvas::DrawScope| {
            let height = scope.size.height;
            let width = scope.size.width;
            scope.draw_rect(
                repose_core::Rect {
                    x: width / 2.0 - 0.5,
                    y: 2.0,
                    w: 1.0,
                    h: height - 2.0,
                },
                colors::PLAYHEAD,
                Px(0.0),
            );
            draw_triangle(
                scope,
                Vec2 {
                    x: width / 2.0,
                    y: 0.0,
                },
                Vec2 {
                    x: width / 2.0 - 5.0,
                    y: 8.0,
                },
                Vec2 {
                    x: width / 2.0 + 5.0,
                    y: 8.0,
                },
                colors::PLAYHEAD,
            );
        },
    )
}

fn draw_triangle(
    scope: &mut repose_canvas::DrawScope,
    a: Vec2,
    b: Vec2,
    c: Vec2,
    color: repose_core::Color,
) {
    let [r, g, bl, alpha] = color.to_linear();
    let vc = [r * alpha, g * alpha, bl * alpha, alpha];
    let mesh = VectorMeshData {
        vertices: Arc::new([
            VectorVertex {
                pos: [a.x, a.y],
                color: vc,
                uv: [0.0; 2],
            },
            VectorVertex {
                pos: [b.x, b.y],
                color: vc,
                uv: [0.0; 2],
            },
            VectorVertex {
                pos: [c.x, c.y],
                color: vc,
                uv: [0.0; 2],
            },
        ]),
        indices: Arc::new([0u32, 1, 2]),
    };
    scope.draw_vector_mesh(
        Arc::new(mesh),
        [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
        PaintDesc::Solid,
    );
}
