//! Panel definitions for the docking system

use crate::state::Store;
use miniter_domain::filter::{AudioFilter, EqPreset, ReverbPreset, VideoEffect, VideoFilter};
use miniter_domain::{
    AudioClip, BlurKind, Clip, ClipId, ClipKind, MediaDuration, ShapeKind, ShapeStyle,
    TextAlignment, TextStyle as DomainTextStyle, Timestamp, Transition, TransitionKind, VideoClip,
};
use miniter_usecases::EditCommand;
use repose_core::prelude::theme;
use repose_core::{Color, Modifier, View, remember_with_key};
use repose_core::{Dp, Sp};
use repose_docking::{DockKind, DockNode, DockPanel, DockState, PanelId, SplitDir};
use repose_material::Icon;
use repose_material::material3;
use repose_ui::scroll::{ScrollArea, remember_scroll_state};
use repose_ui::textfield::{get_textfield_state, set_textfield_state};
use repose_ui::{
    BasicTextField, Box, Column, FlowRow, Image, ImageExt, Row, Text, TextFieldConfig,
    TextFieldState, TextStyle, ViewExt, ZStack,
};
use snapshort_ui_core::{Icons, colors};
use snapshort_usecases::{OutputFormat, QualityPreset};

use super::chrome::{EmptyState, PanelSurface};
use snapshort_usecases::{PlaybackCommand, PreviewCommand, RenderCommand};
use std::cell::RefCell;
use std::rc::Rc;

use super::inspector;

/// Honest empty-panel: shared M3 empty state rather than fake interactive
/// content.
fn placeholder_panel(title: &str, description: &str, icon: repose_material::Symbol) -> View {
    EmptyState(icon, title, description)
}

// Panel IDs
pub const PANEL_PROJECT: PanelId = 1;
pub const PANEL_MEDIA_BROWSER: PanelId = 2;
pub const PANEL_EFFECTS: PanelId = 3;
pub const PANEL_PROGRAM_MONITOR: PanelId = 4;
pub const PANEL_SOURCE_MONITOR: PanelId = 5;
pub const PANEL_TIMELINE: PanelId = 6;
pub const PANEL_INSPECTOR: PanelId = 7;
pub const PANEL_HISTORY: PanelId = 8;
pub const PANEL_AUDIO_MIXER: PanelId = 9;
pub const PANEL_EXPORT: PanelId = 10;
pub const PANEL_KEYFRAMES: PanelId = 11;
pub const PANEL_CAPTIONS: PanelId = 12;
pub const PANEL_MARKERS: PanelId = 13;
pub const PANEL_TRANSITIONS: PanelId = 14;
pub const PANEL_TEXT_STYLES: PanelId = 15;
pub const PANEL_SPEED: PanelId = 16;
pub const PANEL_SOUNDS: PanelId = 17;
pub const PANEL_STICKERS: PanelId = 18;
pub const PANEL_TEMPLATES: PanelId = 19;
pub const PANEL_VOICEOVER: PanelId = 20;
pub const PANEL_SEQUENCES: PanelId = 21;
pub const PANEL_ANIMATIONS: PanelId = 22;
pub const PANEL_TRIM_MONITOR: PanelId = 23;

/// Create all dockable panels with their content factories
pub fn create_panels(store: Rc<Store>) -> Vec<DockPanel> {
    vec![
        DockPanel {
            id: PANEL_PROJECT,
            icon: Some('\u{E2C8}'),
            title: "Project".into(),
            content: {
                let store = store.clone();
                Rc::new(move || super::assets::assets_panel(store.clone()))
            },
        },
        DockPanel {
            id: PANEL_MEDIA_BROWSER,
            icon: Some('\u{E8B6}'),
            title: "Media Browser".into(),
            content: {
                let store = store.clone();
                Rc::new(move || media_browser_content(store.clone()))
            },
        },
        DockPanel {
            id: PANEL_EFFECTS,
            icon: Some('\u{E648}'),
            title: "Effects".into(),
            content: {
                let store = store.clone();
                Rc::new(move || effects_content(store.clone()))
            },
        },
        DockPanel {
            id: PANEL_PROGRAM_MONITOR,
            icon: Some('\u{E02C}'),
            title: "Program".into(),
            content: {
                let store = store.clone();
                Rc::new(move || program_monitor_content(store.clone()))
            },
        },
        DockPanel {
            id: PANEL_SOURCE_MONITOR,
            icon: Some('\u{E8F4}'),
            title: "Source".into(),
            content: {
                let store = store.clone();
                Rc::new(move || source_monitor_content(store.clone()))
            },
        },
        DockPanel {
            id: PANEL_TIMELINE,
            icon: Some('\u{E8F1}'),
            title: "Timeline".into(),
            content: {
                let store = store.clone();
                Rc::new(move || super::timeline::timeline_panel(store.clone()))
            },
        },
        DockPanel {
            id: PANEL_INSPECTOR,
            icon: Some('\u{E429}'),
            title: "Inspector".into(),
            content: {
                let store = store.clone();
                Rc::new(move || inspector_panel_content(store.clone()))
            },
        },
        DockPanel {
            id: PANEL_HISTORY,
            icon: Some('\u{E166}'),
            title: "History".into(),
            content: {
                let store = store.clone();
                Rc::new(move || history_content(store.clone()))
            },
        },
        DockPanel {
            id: PANEL_AUDIO_MIXER,
            icon: Some('\u{E01D}'),
            title: "Audio Mixer".into(),
            content: {
                let store = store.clone();
                Rc::new(move || audio_mixer_content(store.clone()))
            },
        },
        DockPanel {
            id: PANEL_EXPORT,
            icon: Some('\u{E2C6}'),
            title: "Export".into(),
            content: {
                let store = store.clone();
                Rc::new(move || export_panel_content(store.clone()))
            },
        },
        DockPanel {
            id: PANEL_KEYFRAMES,
            icon: Some('\u{E19B}'),
            title: "Keyframes".into(),
            content: {
                let store = store.clone();
                Rc::new(move || keyframes_panel_content(store.clone()))
            },
        },
        DockPanel {
            id: PANEL_CAPTIONS,
            icon: Some('\u{E061}'),
            title: "Captions".into(),
            content: {
                let store = store.clone();
                Rc::new(move || captions_panel_content(store.clone()))
            },
        },
        DockPanel {
            id: PANEL_MARKERS,
            icon: Some('\u{E153}'),
            title: "Markers".into(),
            content: {
                let store = store.clone();
                Rc::new(move || markers_panel_content(store.clone()))
            },
        },
        DockPanel {
            id: PANEL_TRANSITIONS,
            icon: Some('\u{E627}'),
            title: "Transitions".into(),
            content: {
                let store = store.clone();
                Rc::new(move || transitions_panel_content(store.clone()))
            },
        },
        DockPanel {
            id: PANEL_TEXT_STYLES,
            icon: Some('\u{E262}'),
            title: "Text Styles".into(),
            content: {
                let store = store.clone();
                Rc::new(move || text_styles_panel_content(store.clone()))
            },
        },
        DockPanel {
            id: PANEL_SPEED,
            icon: Some('\u{E9E4}'),
            title: "Speed".into(),
            content: {
                let store = store.clone();
                Rc::new(move || speed_panel_content(store.clone()))
            },
        },
        DockPanel {
            id: PANEL_SEQUENCES,
            icon: Some('\u{E53D}'),
            title: "Sequences".into(),
            content: {
                let store = store.clone();
                Rc::new(move || sequences_panel_content(store.clone()))
            },
        },
        DockPanel {
            id: PANEL_VOICEOVER,
            icon: Some('\u{E31C}'),
            title: "Voiceover".into(),
            content: {
                let store = store.clone();
                Rc::new(move || voiceover_panel_content(store.clone()))
            },
        },
        DockPanel {
            id: PANEL_TEMPLATES,
            icon: Some('\u{E598}'),
            title: "Templates".into(),
            content: {
                let store = store.clone();
                Rc::new(move || templates_panel_content(store.clone()))
            },
        },
        DockPanel {
            id: PANEL_STICKERS,
            icon: Some('\u{E43C}'),
            title: "Stickers".into(),
            content: {
                let store = store.clone();
                Rc::new(move || stickers_panel_content(store.clone()))
            },
        },
        DockPanel {
            id: PANEL_SOUNDS,
            icon: Some('\u{E405}'),
            title: "Sounds".into(),
            content: {
                let store = store.clone();
                Rc::new(move || sounds_panel_content(store.clone()))
            },
        },
        DockPanel {
            id: PANEL_ANIMATIONS,
            icon: Some('\u{E8B9}'),
            title: "Animations".into(),
            content: {
                let store = store.clone();
                Rc::new(move || animations_panel_content(store.clone()))
            },
        },
        DockPanel {
            id: PANEL_TRIM_MONITOR,
            icon: Some('\u{E14E}'),
            title: "Trim Monitor".into(),
            content: {
                let store = store.clone();
                Rc::new(move || trim_monitor_content(store.clone()))
            },
        },
    ]
}

/// Default dock layout: only finished panels get default tabs (Miniter
/// lesson, fewer tabs looks finished). Unfinished panels stay registered and
/// openable from the Window menu, but out of the default workspace.
pub fn create_default_layout() -> DockState {
    create_default_layout_for_width(1600.0)
}

pub fn create_default_layout_for_width(w: f32) -> DockState {
    if w < 700.0 {
        let program_tabs = DockNode {
            id: 2,
            kind: DockKind::Tabs {
                tabs: vec![PANEL_PROGRAM_MONITOR, PANEL_TRIM_MONITOR],
                active: Some(PANEL_PROGRAM_MONITOR),
            },
        };
        let timeline_node = DockNode {
            id: 4,
            kind: DockKind::Tabs {
                tabs: vec![PANEL_TIMELINE],
                active: Some(PANEL_TIMELINE),
            },
        };
        let bottom_tabs = DockNode {
            id: 5,
            kind: DockKind::Tabs {
                tabs: vec![PANEL_PROJECT, PANEL_INSPECTOR],
                active: Some(PANEL_PROJECT),
            },
        };
        let bottom_split = DockNode {
            id: 3,
            kind: DockKind::Split {
                dir: SplitDir::Vertical,
                ratio: 0.60,
                a: std::boxed::Box::new(timeline_node),
                b: std::boxed::Box::new(bottom_tabs),
            },
        };
        let root = DockNode {
            id: 1,
            kind: DockKind::Split {
                dir: SplitDir::Vertical,
                ratio: 0.44,
                a: std::boxed::Box::new(program_tabs),
                b: std::boxed::Box::new(bottom_split),
            },
        };
        return DockState::from_root(root, 6);
    }
    let left_ratio = if w < 1100.0 {
        (215.0 / w).clamp(0.24, 0.32)
    } else {
        0.2
    };
    let center_ratio = if w < 1100.0 {
        (1.0 - 230.0 / ((1.0 - left_ratio) * w)).clamp(0.55, 0.85)
    } else {
        0.78
    };
    let left_tabs = DockNode {
        id: 10,
        kind: DockKind::Tabs {
            tabs: vec![PANEL_PROJECT],
            active: Some(PANEL_PROJECT),
        },
    };

    let right_tabs = DockNode {
        id: 11,
        kind: DockKind::Tabs {
            tabs: vec![PANEL_INSPECTOR, PANEL_EXPORT, PANEL_HISTORY],
            active: Some(PANEL_INSPECTOR),
        },
    };

    let program_monitor = DockNode {
        id: 12,
        kind: DockKind::Tabs {
            tabs: vec![PANEL_PROGRAM_MONITOR, PANEL_TRIM_MONITOR],
            active: Some(PANEL_PROGRAM_MONITOR),
        },
    };

    let timeline = DockNode {
        id: 14,
        kind: DockKind::Tabs {
            tabs: vec![PANEL_TIMELINE],
            active: Some(PANEL_TIMELINE),
        },
    };

    let center_split = DockNode {
        id: 16,
        kind: DockKind::Split {
            dir: SplitDir::Vertical,
            ratio: 0.55,
            a: std::boxed::Box::new(program_monitor),
            b: std::boxed::Box::new(timeline),
        },
    };

    let center_right_split = DockNode {
        id: 17,
        kind: DockKind::Split {
            dir: SplitDir::Horizontal,
            ratio: center_ratio,
            a: std::boxed::Box::new(center_split),
            b: std::boxed::Box::new(right_tabs),
        },
    };

    let root = DockNode {
        id: 1,
        kind: DockKind::Split {
            dir: SplitDir::Horizontal,
            ratio: left_ratio,
            a: std::boxed::Box::new(left_tabs),
            b: std::boxed::Box::new(center_right_split),
        },
    };

    DockState::from_root(root, 17)
}

fn program_monitor_content(store: Rc<Store>) -> View {
    use miniter_domain::Timestamp;

    let th = theme();
    let narrow = repose_core::get_window_container_width() < 700.0;
    let hide_if_narrow = |view: View| {
        if narrow {
            Box(Modifier::new()
                .width(Dp(0.0))
                .height(Dp(0.0))
                .hit_passthrough())
        } else {
            view
        }
    };

    let playhead_us = store.state.playhead.get().0;
    let axis_us = if store.state.preview_axis.get() {
        store.state.preview_axis_us.get()
    } else {
        None
    };
    let effective_us = axis_us.unwrap_or(playhead_us);

    // Only re-request a frame when the displayed position actually moved,
    // instead of spamming the decoder on every render.
    if store.state.last_requested_preview_us.get() != Some(effective_us) {
        store
            .state
            .last_requested_preview_us
            .set(Some(effective_us));
        store.dispatch_preview(PreviewCommand::RequestFrame {
            timestamp: Timestamp(effective_us),
        });
    }

    let store_for_undo = store.clone();
    let store_for_redo = store.clone();
    let last_render_plan = store.state.last_render_plan_summary.get();
    let preview_handle = store.state.preview_image_handle.get();
    let preview_has_frame = store.state.preview_has_frame.get();
    let has_clips = store
        .state
        .timeline
        .get()
        .map(|t| t.tracks.iter().any(|track| !track.clips.is_empty()))
        .unwrap_or(false);
    let playback_state = store.state.playback_state.get();
    let can_undo = store.state.can_undo.get();
    let can_redo = store.state.can_redo.get();
    let is_playing = playback_state == "Playing";

    let zoom_percent = (store.state.timeline_zoom.get() / 2.0 * 100.0).round() as i32;
    let duration_us = store
        .state
        .timeline
        .get()
        .map(|t| t.duration_end().0)
        .unwrap_or(0);
    let monitor_clip = store.state.timeline.get().and_then(|tl| {
        tl.tracks.iter().find_map(|t| {
            t.clips
                .iter()
                .find(|c| {
                    effective_us >= c.timeline_start.0
                        && effective_us < c.timeline_end().0
                        && matches!(c.kind, ClipKind::Video(_))
                })
                .cloned()
        })
    });
    let speed_pill = monitor_clip
        .as_ref()
        .filter(|c| (c.speed - 1.0).abs() > 0.001)
        .map(|c| {
            if (c.speed - c.speed.round()).abs() < 0.01 {
                format!("{}x", c.speed.round() as i64)
            } else {
                format!("{:.2}x", c.speed)
            }
        });
    let filters_pill = monitor_clip.as_ref().and_then(|c| match &c.kind {
        ClipKind::Video(v) => {
            let n = v.filters.len() + v.audio_filters.len();
            (n > 0).then(|| format!("{n} filters"))
        }
        _ => None,
    });
    let pill = |text: String, left_side: bool| {
        let mut m = Modifier::new().absolute().offset_top(Dp(10.0));
        m = if left_side {
            m.offset_left(Dp(10.0))
        } else {
            m.offset_right(Dp(10.0))
        };
        Box(m
            .background(th.surface_container_highest.with_alpha(210))
            .clip_rounded(Dp(999.0))
            .padding_values(repose_core::PaddingValues {
                left: Dp(10.0),
                right: Dp(10.0),
                top: Dp(4.0),
                bottom: Dp(4.0),
            }))
        .child(
            Text(text)
                .size(th.typography.label_small)
                .color(th.on_surface),
        )
    };

    // Panel header height (44dp) + theme tokens; the timecode lives in the
    // bottom transport bar now, so the toolbar keeps undo/redo + zoom only.
    let toolbar = super::chrome::PanelHeader(
        Icons::movie,
        "Program",
        vec![
            material3::IconButton(
                Icon(Icons::undo).size(Sp(18.0)),
                {
                    let store = store_for_undo.clone();
                    move || store.dispatch_undo()
                },
                material3::IconButtonConfig {
                    enabled: can_undo,
                    container_size: Some(Dp(40.0)),
                    shape_radius: Some(Dp(12.0)),
                    ..Default::default()
                },
            ),
            material3::IconButton(
                Icon(Icons::redo).size(Sp(18.0)),
                {
                    let store = store_for_redo.clone();
                    move || store.dispatch_redo()
                },
                material3::IconButtonConfig {
                    enabled: can_redo,
                    container_size: Some(Dp(40.0)),
                    shape_radius: Some(Dp(12.0)),
                    ..Default::default()
                },
            ),
            material3::TextButton(
                Modifier::new(),
                {
                    let store = store.clone();
                    move || {
                        let next = !store.state.prefer_proxy.get();
                        store.state.prefer_proxy.set(next);
                        store.dispatch_preview(PreviewCommand::SetPreferProxy { prefer: next });
                        store.state.last_requested_preview_us.set(None);
                    }
                },
                Default::default(),
                {
                    let label = if store.state.prefer_proxy.get() {
                        "Proxy"
                    } else {
                        "Full"
                    };
                    move || Text(label)
                },
            ),
        ],
    );

    let store_for_scrub = store.clone();
    let scrub_row = Row(Modifier::new()
        .fill_max_width()
        .height(Dp(28.0))
        .align_items(repose_core::AlignItems::CENTER))
    .child(material3::Slider(
        effective_us as f32 / 1_000_000.0,
        (0.0, (duration_us as f32 / 1_000_000.0).max(0.01)),
        None,
        move |v: f32| {
            let target = Timestamp((v * 1_000_000.0) as i64);
            store_for_scrub.state.playhead.set(target);
            store_for_scrub.dispatch_playback(PlaybackCommand::Seek { timestamp: target });
        },
        material3::SliderConfig {
            modifier: Modifier::new().fill_max_width().height(Dp(28.0)),
            active_track_color: th.primary,
            inactive_track_color: th.surface_container_highest,
            thumb_color: th.primary,
            ..Default::default()
        },
    ));

    let preview = Box(Modifier::new()
        .fill_max_width()
        .flex_grow(1.0)
        .padding(Dp(10.0))
        .background(Color::BLACK))
    .child(
        Column(Modifier::new().fill_max_size()).child((
            Box(Modifier::new()
                .fill_max_width()
                .flex_grow(1.0)
                .background(th.surface_container_lowest)
                .border(Dp(1.0), th.outline_variant, Dp(12.0))
                .clip_rounded(Dp(12.0))
                .align_items(repose_core::AlignItems::CENTER)
                .justify_content(repose_core::AlignContent::CENTER))
            .child(ZStack(Modifier::new().fill_max_size()).child((
                if preview_has_frame {
                    Image(Modifier::new().fill_max_size(), preview_handle)
                        .image_fit(repose_core::ImageFit::Contain)
                } else {
                    Column(
                        Modifier::new()
                            .fill_max_size()
                            .padding(Dp(10.0))
                            .align_items(repose_core::AlignItems::CENTER)
                            .justify_content(repose_core::AlignContent::CENTER)
                            .gap(Dp(4.0)),
                    )
                    .child((
                        Icon(Icons::visibility_off)
                            .size(Sp(22.0))
                            .color(th.on_surface_variant.with_alpha(140)),
                        Text("No preview yet")
                            .size(th.typography.title_small)
                            .color(th.on_surface_variant),
                        Text(if has_clips {
                            "Import this project's media in this browser, then move the playhead."
                        } else {
                            "Add a clip to the timeline to see it here."
                        })
                        .size(th.typography.body_small)
                        .color(th.on_surface_variant.with_alpha(160))
                        .single_line()
                        .overflow_ellipsize()
                        .text_align(repose_core::text::TextAlign::Center),
                    ))
                },
                speed_pill.map(|t| pill(t, true)).unwrap_or_else(|| {
                    Box(Modifier::new()
                        .width(Dp(0.0))
                        .height(Dp(0.0))
                        .hit_passthrough())
                }),
                filters_pill.map(|t| pill(t, false)).unwrap_or_else(|| {
                    Box(Modifier::new()
                        .width(Dp(0.0))
                        .height(Dp(0.0))
                        .hit_passthrough())
                }),
            ))),
            scrub_row,
            v_spacer(8.0),
            Row(Modifier::new()
                .fill_max_width()
                .align_items(repose_core::AlignItems::CENTER))
            .child((
                Text(format!(
                    "{}% · {} ({}{})",
                    zoom_percent,
                    format_us(effective_us),
                    playback_state,
                    if axis_us.is_some() { " · AXIS" } else { "" }
                ))
                .size(th.typography.label_small)
                .color(th.on_surface_variant)
                .single_line()
                .overflow_ellipsize(),
                Box(Modifier::new().flex_grow(1.0)),
                Text(last_render_plan.unwrap_or_else(|| "Render plan not generated".into()))
                    .size(th.typography.label_small)
                    .color(th.on_surface_variant.with_alpha(160))
                    .single_line()
                    .overflow_ellipsize(),
            )),
        )),
    );

    let controls = Row(Modifier::new()
        .fill_max_width()
        .height(Dp(52.0))
        .background(th.surface_container)
        .padding_values(repose_core::PaddingValues {
            left: Dp(12.0),
            right: Dp(12.0),
            top: Dp(8.0),
            bottom: Dp(8.0),
        })
        .justify_content(repose_core::AlignContent::CENTER)
        .align_items(repose_core::AlignItems::CENTER)
        .gap(Dp(8.0)))
    .child(vec![
        hide_if_narrow(playback_button(
            store.clone(),
            Icons::skip_previous,
            PlaybackCommand::Seek {
                timestamp: Timestamp(0),
            },
        )),
        hide_if_narrow(playback_seek_rel(
            store.clone(),
            Icons::fast_rewind,
            -1_000_000,
        )),
        // Primary transport: Play when stopped/paused, Pause when playing
        if is_playing {
            material3::FilledIconButton(
                Icon(Icons::pause).size(Sp(26.0)),
                {
                    let store = store.clone();
                    move || store.dispatch_playback(PlaybackCommand::Pause)
                },
                material3::IconButtonConfig {
                    container_size: Some(Dp(56.0)),
                    colors: material3::IconButtonColors {
                        container_color: th.primary,
                        content_color: th.on_primary,
                        disabled_container_color: th.on_surface.with_alpha(30),
                        disabled_content_color: th.on_surface.with_alpha(90),
                    },
                    ..Default::default()
                },
            )
        } else {
            material3::FilledIconButton(
                Icon(Icons::play_arrow).size(Sp(26.0)),
                {
                    let store = store.clone();
                    move || store.dispatch_playback(PlaybackCommand::Play)
                },
                material3::IconButtonConfig {
                    container_size: Some(Dp(56.0)),
                    colors: material3::IconButtonColors {
                        container_color: th.primary,
                        content_color: th.on_primary,
                        disabled_container_color: th.on_surface.with_alpha(30),
                        disabled_content_color: th.on_surface.with_alpha(90),
                    },
                    ..Default::default()
                },
            )
        },
        playback_button(store.clone(), Icons::stop, PlaybackCommand::Stop),
        hide_if_narrow(playback_seek_rel(
            store.clone(),
            Icons::fast_forward,
            1_000_000,
        )),
    ]);

    PanelSurface(Column(Modifier::new().fill_max_size()).child((toolbar, preview, controls)))
}

fn trim_monitor_content(store: Rc<Store>) -> View {
    let th = theme();
    let Some((boundary, track_name, left, right)) = store.trim_context() else {
        return placeholder_panel(
            "Trim Monitor",
            "No edit point near the playhead on the targeted track.",
            Icons::content_cut,
        );
    };
    let frame_us = super::frame_us(&store);
    let left_ts = (boundary - frame_us).max(0);
    let right_ts = boundary;
    if store.state.trim_left_us.get() != left_ts {
        store.state.trim_left_us.set(left_ts);
        store.dispatch_preview(PreviewCommand::RequestFrame {
            timestamp: Timestamp(left_ts),
        });
    }
    if store.state.trim_right_us.get() != right_ts {
        store.state.trim_right_us.set(right_ts);
        store.dispatch_preview(PreviewCommand::RequestFrame {
            timestamp: Timestamp(right_ts),
        });
    }
    let left_handle = store.state.trim_left_handle.get();
    let right_handle = store.state.trim_right_handle.get();
    let left_label = match &left {
        Some(clip) => format!(
            "Out · {} · ends {}",
            super::timeline::geometry::clip_label(clip),
            format_us(clip.timeline_end().0)
        ),
        None => "Out · —".to_string(),
    };
    let right_label = match &right {
        Some(clip) => format!(
            "In · {} · starts {}",
            super::timeline::geometry::clip_label(clip),
            format_us(clip.timeline_start.0)
        ),
        None => "In · —".to_string(),
    };
    let side = |handle: repose_core::ImageHandle, label: String| {
        Column(Modifier::new().flex_grow(1.0).padding(Dp(4.0))).child((
            Box(Modifier::new()
                .fill_max_width()
                .flex_grow(1.0)
                .background(th.surface_container_lowest)
                .border(Dp(1.0), th.outline_variant, Dp(8.0))
                .clip_rounded(Dp(8.0))
                .align_items(repose_core::AlignItems::CENTER)
                .justify_content(repose_core::AlignContent::CENTER))
            .child(
                Image(Modifier::new().fill_max_size(), handle)
                    .image_fit(repose_core::ImageFit::Contain),
            ),
            Text(label)
                .size(th.typography.label_small)
                .color(th.on_surface_variant)
                .single_line(),
        ))
    };
    let store_prev = store.clone();
    let store_next = store.clone();
    let store_ext_prev = store.clone();
    let store_ext_next = store.clone();
    let store_roll_back = store.clone();
    let store_roll_fwd = store.clone();
    let roll = |store: &Store, delta_frames: i64| {
        let frame_us = super::frame_us(store);
        let Some(timeline) = store.state.timeline.get() else {
            return;
        };
        let Some((_, _, left, right)) = store.trim_context() else {
            return;
        };
        let mut cmds = Vec::new();
        if let (Some(left), Some(right)) = (left, right) {
            if let Some(mut pair) = super::timeline::geometry::roll_commands(
                &timeline,
                left.id,
                right.id,
                delta_frames * frame_us,
            ) {
                cmds.append(&mut pair);
            }
            if store.state.timeline_linkage.get() {
                let twin_of = |clip_id: ClipId| {
                    super::timeline::geometry::linked_twin(&timeline, clip_id).and_then(|id| {
                        timeline
                            .tracks
                            .iter()
                            .find_map(|t| t.clip_by_id(id).map(|c| c.id))
                    })
                };
                if let (Some(twin_left), Some(twin_right)) = (twin_of(left.id), twin_of(right.id))
                    && let Some(mut pair) = super::timeline::geometry::roll_commands(
                        &timeline,
                        twin_left,
                        twin_right,
                        delta_frames * frame_us,
                    )
                {
                    cmds.append(&mut pair);
                }
            }
        }
        super::timeline::geometry::dispatch_batch(store, "Roll edit", cmds);
    };
    PanelSurface(
        Column(Modifier::new().fill_max_size().padding(Dp(10.0))).child((
            super::chrome::PanelHeader(Icons::content_cut, "Trim Monitor", vec![]),
            Row(Modifier::new().fill_max_width().flex_grow(1.0)).child((
                side(left_handle, left_label),
                side(right_handle, right_label),
            )),
            Text(format!("Edit at {} on {}", format_us(boundary), track_name))
                .size(th.typography.label_medium)
                .color(th.on_surface),
            Row(Modifier::new()
                .fill_max_width()
                .justify_content(repose_core::AlignContent::END))
            .child((
                material3::TextButton(
                    Modifier::new(),
                    move || store_prev.seek_trim_edit(false),
                    Default::default(),
                    || Text("Prev Edit").size(th.typography.label_large),
                ),
                material3::TextButton(
                    Modifier::new(),
                    move || store_next.seek_trim_edit(true),
                    Default::default(),
                    || Text("Next Edit").size(th.typography.label_large),
                ),
                material3::TextButton(
                    Modifier::new(),
                    move || roll(&store_roll_back, -1),
                    Default::default(),
                    || Text("Roll −1f").size(th.typography.label_large),
                ),
                material3::TextButton(
                    Modifier::new(),
                    move || roll(&store_roll_fwd, 1),
                    Default::default(),
                    || Text("Roll +1f").size(th.typography.label_large),
                ),
            )),
            Row(Modifier::new()
                .fill_max_width()
                .justify_content(repose_core::AlignContent::END))
            .child((
                material3::TextButton(
                    Modifier::new(),
                    move || store_ext_prev.extend_edit_to_playhead(false),
                    Default::default(),
                    || Text("Extend Prev (Shift+Q)").size(th.typography.label_large),
                ),
                material3::TextButton(
                    Modifier::new(),
                    move || store_ext_next.extend_edit_to_playhead(true),
                    Default::default(),
                    || Text("Extend Next (Shift+W)").size(th.typography.label_large),
                ),
            )),
        )),
    )
}

fn clip_from_asset(asset: &snapshort_usecases::Asset, start_us: i64) -> Option<Clip> {
    clip_from_asset_range(asset, start_us, 0, i64::MAX)
}

fn clip_from_asset_range(
    asset: &snapshort_usecases::Asset,
    start_us: i64,
    in_us: i64,
    out_us: i64,
) -> Option<Clip> {
    let duration_us = (asset.media_info.as_ref()?.duration_ms as i64).saturating_mul(1000);
    if duration_us <= 0 {
        return None;
    }
    let in_us = in_us.clamp(0, duration_us);
    let out_us = out_us.clamp(in_us, duration_us);
    if out_us <= in_us {
        return None;
    }
    let range_us = out_us - in_us;
    let source_path = asset.path.to_string_lossy().into_owned();
    let (width, height, fps) = asset
        .media_info
        .as_ref()
        .and_then(|m| m.primary_video().map(|v| (v.width, v.height, v.fps)))
        .unwrap_or((1920, 1080, 30.0));
    let kind = if matches!(asset.asset_type, snapshort_usecases::AssetType::Audio) {
        ClipKind::Audio(AudioClip {
            source_path,
            sample_rate: 48000,
            channels: 2,
            filters: vec![],
        })
    } else {
        ClipKind::Video(VideoClip {
            source_path,
            width,
            height,
            fps,
            filters: vec![],
            audio_filters: vec![],
            masks: vec![],
        })
    };
    Some(Clip {
        id: ClipId::new(),
        timeline_start: Timestamp(start_us),
        timeline_duration: MediaDuration::from_micros(range_us),
        source_start: MediaDuration::from_micros(in_us),
        source_end: MediaDuration::from_micros(out_us),
        source_total_duration: MediaDuration::from_micros(duration_us),
        speed: 1.0,
        volume: 1.0,
        opacity: 1.0,
        muted: false,
        transition_in: None,
        transition_out: None,
        kind,
        keyframes: Default::default(),
        blend_mode: Default::default(),
    })
}

pub fn insert_source_range(store: &Store, overwrite: bool) {
    let assets = store.state.assets.get();
    let Some(asset) = assets
        .iter()
        .find(|a| Some(a.id) == store.state.selected_asset_id.get())
        .cloned()
    else {
        store
            .state
            .status_msg
            .set("Select an asset in the Source Monitor first".into());
        return;
    };
    let duration_us = asset
        .media_info
        .as_ref()
        .map(|m| m.duration_ms as i64 * 1000)
        .unwrap_or(0);
    let (in_us, out_us) = store.resolved_source_range(duration_us);
    let playhead = store.state.playhead.get().0;
    match clip_from_asset_range(&asset, playhead, in_us, out_us) {
        Some(clip) => store.insert_overwrite_clip(clip, overwrite),
        None => store.state.status_msg.set("Source range is empty".into()),
    }
}

fn request_asset_thumb(store: &Store, asset_id: snapshort_usecases::AssetId, source_time: i64) {
    let key = (asset_id, source_time);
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
            .map(|mut pending| {
                pending.insert(key);
            })
            .ok();
        store.dispatch_preview(PreviewCommand::RequestTimelineThumbnail {
            asset_id,
            source_time,
        });
    }
}

fn source_monitor_content(store: Rc<Store>) -> View {
    let th = theme();
    let assets = store.state.assets.get();
    let selected_id = store.state.selected_asset_id.get();
    let Some(asset) = assets.iter().find(|a| Some(a.id) == selected_id).cloned() else {
        return placeholder_panel(
            "Source Monitor",
            "Select an asset in the Project panel to preview it.",
            Icons::visibility,
        );
    };

    let duration_us = asset
        .media_info
        .as_ref()
        .map(|m| m.duration_ms as i64 * 1000)
        .unwrap_or(0);
    let pos_us = store
        .state
        .source_position_us
        .get()
        .clamp(0, duration_us.max(0));
    let quantized = (pos_us / 250_000) * 250_000;
    if store.state.source_requested_asset.get() != Some(asset.id)
        || store.state.source_requested_us.get() != quantized
    {
        store.state.source_requested_asset.set(Some(asset.id));
        store.state.source_requested_us.set(quantized);
        request_asset_thumb(&store, asset.id, quantized);
    }
    let handle = store
        .timeline_thumb_cache
        .lock()
        .ok()
        .and_then(|cache| cache.get(&(asset.id, quantized)).copied())
        .unwrap_or(0);

    let store_for_scrub = store.clone();
    let store_for_add = store.clone();
    let store_for_marks = store.clone();
    let store_for_out = store.clone();
    let store_for_clear = store.clone();
    let store_for_insert = store.clone();
    let store_for_overwrite = store.clone();
    let (src_in_us, src_out_us) = store.resolved_source_range(duration_us);
    let src_in_label = format_us(src_in_us);
    let src_out_label = format_us(src_out_us);
    let asset_for_add = asset.clone();
    let dur_sec = (duration_us.max(0) as f32) / 1_000_000.0;
    let pos_sec = (pos_us as f32) / 1_000_000.0;

    PanelSurface(
        Column(Modifier::new().fill_max_size().padding(Dp(10.0))).child((
            super::chrome::PanelHeader(Icons::visibility, "Source", vec![]),
            Box(Modifier::new()
                .fill_max_width()
                .flex_grow(1.0)
                .background(Color::BLACK))
            .child(
                Box(Modifier::new()
                    .fill_max_width()
                    .flex_grow(1.0)
                    .background(th.surface_container_lowest)
                    .border(Dp(1.0), th.outline_variant, Dp(12.0))
                    .clip_rounded(Dp(12.0))
                    .align_items(repose_core::AlignItems::CENTER)
                    .justify_content(repose_core::AlignContent::CENTER))
                .child(
                    Image(Modifier::new().fill_max_size(), handle)
                        .image_fit(repose_core::ImageFit::Contain),
                ),
            ),
            v_spacer(8.0),
            Text(asset.name.clone())
                .size(th.typography.body_medium)
                .color(th.on_surface)
                .single_line(),
            Row(Modifier::new()
                .fill_max_width()
                .align_items(repose_core::AlignItems::CENTER))
            .child((
                Text(format!(
                    "{} / {}",
                    format_us(pos_us),
                    format_us(duration_us)
                ))
                .size(th.typography.label_small)
                .color(th.on_surface_variant),
                material3::Slider(
                    pos_sec,
                    (0.0, dur_sec.max(0.01)),
                    None,
                    move |v: f32| {
                        store_for_scrub
                            .state
                            .source_position_us
                            .set((v * 1_000_000.0) as i64);
                    },
                    material3::SliderConfig {
                        modifier: Modifier::new().flex_grow(1.0),
                        ..Default::default()
                    },
                ),
            )),
            Text(format!("Source In {src_in_label} · Out {src_out_label}"))
                .size(th.typography.label_small)
                .color(th.on_surface_variant),
            Row(Modifier::new()
                .fill_max_width()
                .justify_content(repose_core::AlignContent::END))
            .child((
                material3::TextButton(
                    Modifier::new(),
                    move || store_for_marks.set_source_point(true),
                    Default::default(),
                    || Text("In").size(th.typography.label_large),
                ),
                material3::TextButton(
                    Modifier::new(),
                    move || store_for_out.set_source_point(false),
                    Default::default(),
                    || Text("Out").size(th.typography.label_large),
                ),
                material3::TextButton(
                    Modifier::new(),
                    move || store_for_clear.clear_source_range(),
                    Default::default(),
                    || Text("Clear").size(th.typography.label_large),
                ),
                material3::TextButton(
                    Modifier::new(),
                    move || {
                        let playhead = store_for_add.state.playhead.get().0;
                        match clip_from_asset(&asset_for_add, playhead) {
                            Some(clip) => store_for_add.add_clip_to_preferred_track(clip),
                            None => store_for_add
                                .state
                                .status_msg
                                .set("Asset has no duration to add".into()),
                        }
                    },
                    Default::default(),
                    || Text("Add to timeline").size(th.typography.label_large),
                ),
            )),
            Row(Modifier::new()
                .fill_max_width()
                .justify_content(repose_core::AlignContent::END))
            .child((
                material3::TextButton(
                    Modifier::new(),
                    move || insert_source_range(&store_for_insert, false),
                    Default::default(),
                    || Text("Insert (,)").size(th.typography.label_large),
                ),
                material3::TextButton(
                    Modifier::new(),
                    move || insert_source_range(&store_for_overwrite, true),
                    Default::default(),
                    || Text("Overwrite (.)").size(th.typography.label_large),
                ),
            )),
        )),
    )
}

fn param_range(param: &str, value: f32) -> (f32, f32) {
    let (min, max): (f32, f32) = match param {
        "speed" => (0.1, 4.0),
        "volume" => (0.0, 2.0),
        "opacity" => (0.0, 1.0),
        "text.position_x" | "text.position_y" => (0.0, 1.0),
        "text.font_size" => (6.0, 200.0),
        _ if param.contains("translate") => (-2000.0, 2000.0),
        _ if param.contains("rotate") => (-180.0, 180.0),
        _ if param.contains("scale") => (0.0, 4.0),
        _ => (0.0, 1.0),
    };
    (min.min(value), max.max(value))
}

#[derive(Clone, Copy)]
enum AnimPreset {
    FadeIn,
    FadeOut,
    Crossfade,
    SlideIn,
    SlideOut,
    ZoomIn,
    ZoomOut,
    RiseUp,
    DropIn,
    LoopPulse,
    LoopBounce,
    LoopSpin,
    LoopWiggle,
    ClearAll,
}

fn apply_animation(store: &Store, clip: &Clip, preset: AnimPreset) {
    let cid = clip.id;
    let dur = clip.timeline_duration.as_micros().max(2);
    let last = dur - 1;
    let clamp_t = |t: i64| t.clamp(0, last);
    let base_opacity = clip.opacity.clamp(0.0, 1.0);
    let (base_scale, base_tx, base_ty, base_rot) = match &clip.kind {
        ClipKind::Video(v) => v
            .filters
            .iter()
            .find_map(|e| match e.filter {
                VideoFilter::Transform {
                    scale,
                    translate_x,
                    translate_y,
                    rotate,
                    ..
                } => Some((scale, translate_x, translate_y, rotate)),
                _ => None,
            })
            .unwrap_or((1.0, 0.0, 0.0, 0.0)),
        _ => (1.0, 0.0, 0.0, 0.0),
    };
    let params: &[&str] = match preset {
        AnimPreset::FadeIn | AnimPreset::FadeOut | AnimPreset::Crossfade => &["opacity"],
        AnimPreset::SlideIn | AnimPreset::SlideOut => &["transform.translate_x", "opacity"],
        AnimPreset::ZoomIn | AnimPreset::ZoomOut => &["transform.scale", "opacity"],
        AnimPreset::RiseUp | AnimPreset::DropIn => &["transform.translate_y", "opacity"],
        AnimPreset::LoopPulse => &["transform.scale"],
        AnimPreset::LoopBounce => &["transform.translate_y"],
        AnimPreset::LoopSpin | AnimPreset::LoopWiggle => &["transform.rotate"],
        AnimPreset::ClearAll => &[],
    };
    let mut cmds: Vec<EditCommand> = Vec::new();
    let mut removals: Vec<usize> = clip
        .keyframes
        .keyframes
        .iter()
        .enumerate()
        .filter(|(_, k)| params.is_empty() || params.contains(&k.param.as_str()))
        .map(|(i, _)| i)
        .collect();
    removals.sort_unstable_by(|a, b| b.cmp(a));
    for index in removals {
        cmds.push(EditCommand::RemoveKeyframe {
            clip_id: cid,
            index,
        });
    }
    let key = |param: &str, offset: i64, value: f32, easing: miniter_domain::Easing| {
        EditCommand::AddKeyframe {
            clip_id: cid,
            keyframe: miniter_domain::Keyframe {
                param: param.to_string(),
                offset: MediaDuration::from_micros(clamp_t(offset)),
                value,
                easing,
            },
        }
    };
    let fade = 500_000i64.min(dur / 2).max(1);
    match preset {
        AnimPreset::FadeIn => {
            cmds.push(key("opacity", 0, 0.0, miniter_domain::Easing::EaseOut));
            cmds.push(key(
                "opacity",
                fade,
                base_opacity,
                miniter_domain::Easing::Linear,
            ));
        }
        AnimPreset::FadeOut => {
            cmds.push(key(
                "opacity",
                dur - fade,
                base_opacity,
                miniter_domain::Easing::EaseIn,
            ));
            cmds.push(key("opacity", last, 0.0, miniter_domain::Easing::Linear));
        }
        AnimPreset::Crossfade => {
            cmds.push(key("opacity", 0, 0.0, miniter_domain::Easing::EaseOut));
            cmds.push(key(
                "opacity",
                fade,
                base_opacity,
                miniter_domain::Easing::Linear,
            ));
            cmds.push(key(
                "opacity",
                dur - fade,
                base_opacity,
                miniter_domain::Easing::EaseIn,
            ));
            cmds.push(key("opacity", last, 0.0, miniter_domain::Easing::Linear));
        }
        AnimPreset::SlideIn => {
            cmds.push(key(
                "transform.translate_x",
                0,
                base_tx - 400.0,
                miniter_domain::Easing::EaseOut,
            ));
            cmds.push(key(
                "transform.translate_x",
                fade,
                base_tx,
                miniter_domain::Easing::Linear,
            ));
            cmds.push(key("opacity", 0, 0.0, miniter_domain::Easing::EaseOut));
            cmds.push(key(
                "opacity",
                fade,
                base_opacity,
                miniter_domain::Easing::Linear,
            ));
        }
        AnimPreset::SlideOut => {
            cmds.push(key(
                "transform.translate_x",
                dur - fade,
                base_tx,
                miniter_domain::Easing::EaseIn,
            ));
            cmds.push(key(
                "transform.translate_x",
                last,
                base_tx + 400.0,
                miniter_domain::Easing::Linear,
            ));
            cmds.push(key(
                "opacity",
                dur - fade,
                base_opacity,
                miniter_domain::Easing::EaseIn,
            ));
            cmds.push(key("opacity", last, 0.0, miniter_domain::Easing::Linear));
        }
        AnimPreset::ZoomIn => {
            cmds.push(key(
                "transform.scale",
                0,
                base_scale * 0.6,
                miniter_domain::Easing::EaseOut,
            ));
            cmds.push(key(
                "transform.scale",
                fade,
                base_scale,
                miniter_domain::Easing::Linear,
            ));
            cmds.push(key("opacity", 0, 0.0, miniter_domain::Easing::EaseOut));
            cmds.push(key(
                "opacity",
                fade,
                base_opacity,
                miniter_domain::Easing::Linear,
            ));
        }
        AnimPreset::ZoomOut => {
            cmds.push(key(
                "transform.scale",
                0,
                base_scale * 1.4,
                miniter_domain::Easing::EaseOut,
            ));
            cmds.push(key(
                "transform.scale",
                fade,
                base_scale,
                miniter_domain::Easing::Linear,
            ));
            cmds.push(key("opacity", 0, 0.0, miniter_domain::Easing::EaseOut));
            cmds.push(key(
                "opacity",
                fade,
                base_opacity,
                miniter_domain::Easing::Linear,
            ));
        }
        AnimPreset::RiseUp => {
            cmds.push(key(
                "transform.translate_y",
                0,
                base_ty + 160.0,
                miniter_domain::Easing::EaseOut,
            ));
            cmds.push(key(
                "transform.translate_y",
                fade,
                base_ty,
                miniter_domain::Easing::Linear,
            ));
            cmds.push(key("opacity", 0, 0.0, miniter_domain::Easing::EaseOut));
            cmds.push(key(
                "opacity",
                fade,
                base_opacity,
                miniter_domain::Easing::Linear,
            ));
        }
        AnimPreset::DropIn => {
            let drop_dur = 600_000i64.min(dur / 2).max(1);
            cmds.push(key(
                "transform.translate_y",
                0,
                base_ty - 320.0,
                miniter_domain::Easing::EaseIn,
            ));
            cmds.push(key(
                "transform.translate_y",
                drop_dur,
                base_ty,
                miniter_domain::Easing::Linear,
            ));
            cmds.push(key("opacity", 0, 0.0, miniter_domain::Easing::EaseOut));
            cmds.push(key(
                "opacity",
                drop_dur,
                base_opacity,
                miniter_domain::Easing::Linear,
            ));
        }
        AnimPreset::LoopPulse => {
            let mut step = 500_000i64;
            if dur / step > 120 {
                step = dur / 120;
            }
            let mut i = 0i64;
            let mut t = 0i64;
            while t < last {
                let v = base_scale * if i % 2 == 0 { 1.0 } else { 1.08 };
                cmds.push(key(
                    "transform.scale",
                    t,
                    v,
                    miniter_domain::Easing::EaseInOut,
                ));
                i += 1;
                t = i * step;
            }
            cmds.push(key(
                "transform.scale",
                last,
                base_scale,
                miniter_domain::Easing::Linear,
            ));
        }
        AnimPreset::LoopBounce => {
            let mut step = 125_000i64;
            if dur / step > 160 {
                step = dur / 160;
            }
            let mut t = 0i64;
            while t < last {
                let phase = 2.0 * std::f32::consts::PI * (t as f32 / 1_000_000.0);
                let v = base_ty - 24.0 * phase.sin();
                cmds.push(key(
                    "transform.translate_y",
                    t,
                    v,
                    miniter_domain::Easing::EaseInOut,
                ));
                t += step;
            }
            cmds.push(key(
                "transform.translate_y",
                last,
                base_ty,
                miniter_domain::Easing::Linear,
            ));
        }
        AnimPreset::LoopSpin => {
            let mut step = 250_000i64;
            if dur / step > 160 {
                step = dur / 160;
            }
            let mut t = 0i64;
            while t < last {
                let v = base_rot + 360.0 * (t as f32 / 1_000_000.0);
                cmds.push(key(
                    "transform.rotate",
                    t,
                    v,
                    miniter_domain::Easing::Linear,
                ));
                t += step;
            }
            cmds.push(key(
                "transform.rotate",
                last,
                base_rot + 360.0 * (dur as f32 / 1_000_000.0),
                miniter_domain::Easing::Linear,
            ));
        }
        AnimPreset::LoopWiggle => {
            let mut step = 125_000i64;
            if dur / step > 160 {
                step = dur / 160;
            }
            let mut t = 0i64;
            while t < last {
                let phase = 2.0 * std::f32::consts::PI * (t as f32 / 500_000.0);
                let v = base_rot + 6.0 * phase.sin();
                cmds.push(key(
                    "transform.rotate",
                    t,
                    v,
                    miniter_domain::Easing::EaseInOut,
                ));
                t += step;
            }
            cmds.push(key(
                "transform.rotate",
                last,
                base_rot,
                miniter_domain::Easing::Linear,
            ));
        }
        AnimPreset::ClearAll => {}
    }
    let label = match preset {
        AnimPreset::FadeIn => "Fade in",
        AnimPreset::FadeOut => "Fade out",
        AnimPreset::Crossfade => "Crossfade",
        AnimPreset::SlideIn => "Slide in",
        AnimPreset::SlideOut => "Slide out",
        AnimPreset::ZoomIn => "Zoom in",
        AnimPreset::ZoomOut => "Zoom out",
        AnimPreset::RiseUp => "Rise up",
        AnimPreset::DropIn => "Drop in",
        AnimPreset::LoopPulse => "Loop pulse",
        AnimPreset::LoopBounce => "Loop bounce",
        AnimPreset::LoopSpin => "Loop spin",
        AnimPreset::LoopWiggle => "Loop wiggle",
        AnimPreset::ClearAll => "Clear keyframes",
    };
    super::timeline::geometry::dispatch_batch(store, label, cmds);
}

fn animations_panel_content(store: Rc<Store>) -> View {
    let th = theme();
    let clip_id = store.state.selected_clip_id.get();
    let timeline = store.state.timeline.get();
    let clip = clip_id
        .zip(timeline.as_ref())
        .and_then(|(id, tl)| tl.tracks.iter().find_map(|t| t.clip_by_id(id)).cloned());
    let Some(clip) = clip else {
        return placeholder_panel(
            "No clip selected",
            "Select a clip to apply a preset animation.",
            Icons::transition,
        );
    };
    let presets: &[(&str, &str, repose_material::Symbol, AnimPreset)] = &[
        (
            "Fade In",
            "Opacity 0 to full over the first half second",
            Icons::visibility,
            AnimPreset::FadeIn,
        ),
        (
            "Fade Out",
            "Opacity full to 0 over the last half second",
            Icons::visibility_off,
            AnimPreset::FadeOut,
        ),
        (
            "Crossfade",
            "Fade in and out at both ends",
            Icons::transition,
            AnimPreset::Crossfade,
        ),
        (
            "Slide In",
            "Slides in from the left over the first half second",
            Icons::arrow_forward,
            AnimPreset::SlideIn,
        ),
        (
            "Slide Out",
            "Slides out to the right over the last half second",
            Icons::arrow_forward,
            AnimPreset::SlideOut,
        ),
        (
            "Zoom In",
            "Scales up from 60% over the first half second",
            Icons::search,
            AnimPreset::ZoomIn,
        ),
        (
            "Zoom Out",
            "Scales down from 140% over the first half second",
            Icons::visibility,
            AnimPreset::ZoomOut,
        ),
        (
            "Rise Up",
            "Rises from below over the first half second",
            Icons::arrow_upward,
            AnimPreset::RiseUp,
        ),
        (
            "Drop In",
            "Drops in from above over the first 0.6 seconds",
            Icons::arrow_downward,
            AnimPreset::DropIn,
        ),
        (
            "Loop Pulse",
            "Scale pulses 1.00x to 1.08x every half second",
            Icons::burst_mode,
            AnimPreset::LoopPulse,
        ),
        (
            "Loop Bounce",
            "Position bounces up and down every second",
            Icons::arrow_upward,
            AnimPreset::LoopBounce,
        ),
        (
            "Loop Spin",
            "Rotation spins a full turn every second",
            Icons::sync,
            AnimPreset::LoopSpin,
        ),
        (
            "Loop Wiggle",
            "Rotation wiggles ±6 degrees twice a second",
            Icons::transition,
            AnimPreset::LoopWiggle,
        ),
        (
            "Clear Keyframes",
            "Remove all keyframes from this clip",
            Icons::close,
            AnimPreset::ClearAll,
        ),
    ];
    let mut rows: Vec<View> = Vec::new();
    rows.push(
        Text(super::timeline::geometry::clip_label(&clip))
            .size(th.typography.title_small)
            .color(th.on_surface),
    );
    rows.push(v_spacer(4.0));
    rows.push(
        Text("Presets write keyframes you can then fine-tune in the Keyframes panel.")
            .size(th.typography.body_small)
            .color(th.on_surface_variant),
    );
    rows.push(v_spacer(10.0));
    for (name, desc, icon, preset) in presets {
        let preset = *preset;
        let store_btn = store.clone();
        let clip_btn = clip.clone();
        rows.push(
            Row(Modifier::new()
                .fill_max_width()
                .height(Dp(44.0))
                .padding_values(repose_core::PaddingValues {
                    left: Dp(10.0),
                    right: Dp(10.0),
                    top: Dp(4.0),
                    bottom: Dp(4.0),
                })
                .align_items(repose_core::AlignItems::CENTER)
                .background(th.surface_container_highest.with_alpha(120))
                .border(Dp(1.0), th.outline_variant, Dp(6.0))
                .clip_rounded(Dp(6.0))
                .cursor(repose_core::CursorIcon::Pointer)
                .clickable()
                .on_pointer_down(move |_| apply_animation(&store_btn, &clip_btn, preset)))
            .child(vec![
                Icon(*icon).size(Sp(18.0)).color(th.primary),
                h_spacer(8.0),
                Column(Modifier::new().flex_grow(1.0)).child((
                    Text(*name)
                        .size(th.typography.body_medium)
                        .color(th.on_surface),
                    Text(*desc)
                        .size(Sp(10.0))
                        .color(th.on_surface_variant)
                        .single_line()
                        .overflow_ellipsize(),
                )),
            ]),
        );
        rows.push(v_spacer(6.0));
    }
    PanelSurface(ScrollArea(
        Modifier::new().fill_max_size(),
        remember_scroll_state("animations_scroll"),
        Column(Modifier::new().fill_max_width().padding(Dp(12.0))).child(rows),
    ))
}

fn keyframes_panel_content(store: Rc<Store>) -> View {
    let th = theme();
    let clip_id = store.state.selected_clip_id.get();
    let timeline = store.state.timeline.get();
    let clip = clip_id
        .zip(timeline.as_ref())
        .and_then(|(id, tl)| tl.tracks.iter().find_map(|t| t.clip_by_id(id)).cloned());
    let Some(clip) = clip else {
        return placeholder_panel(
            "No clip selected",
            "Select a clip to see and edit its keyframes.",
            Icons::diamond,
        );
    };
    let clip_start = clip.timeline_start.0;

    let mut groups: std::collections::BTreeMap<String, Vec<(usize, miniter_domain::Keyframe)>> =
        std::collections::BTreeMap::new();
    for (idx, key) in clip.keyframes.keyframes.iter().enumerate() {
        groups
            .entry(key.param.clone())
            .or_default()
            .push((idx, key.clone()));
    }

    let mut rows: Vec<View> = Vec::new();
    rows.push(
        Text(super::timeline::geometry::clip_label(&clip))
            .size(th.typography.title_small)
            .color(th.on_surface),
    );
    rows.push(v_spacer(8.0));

    if groups.is_empty() {
        rows.push(
            Text("No keyframes yet — add one at the playhead below.")
                .size(th.typography.body_small)
                .color(th.on_surface_variant),
        );
    }

    for (param, keys) in &groups {
        rows.push(
            Text(super::inspector::param_label(param))
                .size(th.typography.label_large)
                .color(th.on_surface),
        );
        rows.push(v_spacer(2.0));
        {
            let duration_us = clip.timeline_duration.as_micros().max(1);
            let mut lo = f32::INFINITY;
            let mut hi = f32::NEG_INFINITY;
            for (_, k) in keys.iter() {
                let (a, b) = param_range(param, k.value);
                lo = lo.min(a);
                hi = hi.max(b);
            }
            if !lo.is_finite() {
                lo = 0.0;
                hi = 1.0;
            }
            if hi <= lo {
                hi = lo + 1.0;
            }
            let range_pad = (hi - lo) * 0.08;
            let (lo_p, hi_p) = (lo - range_pad, hi + range_pad);
            let playhead_local = (store.state.playhead.get().0 - clip_start).clamp(0, duration_us);
            let draw_clip_g = clip.clone();
            let param_g = param.clone();
            let param_down = param.clone();
            let param_move = param.clone();
            let down_store = store.clone();
            let move_store = store.clone();
            let up_store = store.clone();
            let draw_store = store.clone();
            let cid_g = clip.id;
            rows.push(
                Box(Modifier::new()
                    .fill_max_width()
                    .height(Dp(110.0))
                    .background(th.surface_container_highest.with_alpha(120))
                    .border(Dp(1.0), th.outline_variant, Dp(6.0))
                    .clip_rounded(Dp(6.0))
                    .on_pointer_down(move |event| {
                        let pos = event.position;
                        let (w, h) = *down_store.state.curve_graph_px.borrow();
                        if w <= 0.0 || h <= 0.0 {
                            return;
                        }
                        let (x0, y0, x1, y1) = speed_plot_rect(w, h);
                        let frac_x = ((pos.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
                        let frac_y = ((y1 - pos.y) / (y1 - y0)).clamp(0.0, 1.0);
                        let offset_us = (frac_x * duration_us as f32).round() as i64;
                        let value = lo_p + frac_y * (hi_p - lo_p);
                        let to_px = |off: i64, val: f32| -> (f32, f32) {
                            (
                                x0 + (off as f32 / duration_us.max(1) as f32) * (x1 - x0),
                                y1 - ((val - lo_p) / (hi_p - lo_p)) * (y1 - y0),
                            )
                        };
                        let group_keys: Vec<(i64, f32, miniter_domain::Easing)> = down_store
                            .state
                            .timeline
                            .get()
                            .and_then(|tl| {
                                tl.tracks.iter().find_map(|t| t.clip_by_id(cid_g).cloned())
                            })
                            .map(|now| {
                                now.keyframes
                                    .keyframes
                                    .iter()
                                    .filter(|k| k.param == param_down)
                                    .map(|k| (k.offset.as_micros(), k.value, k.easing))
                                    .collect()
                            })
                            .unwrap_or_default();
                        let selected_now = down_store
                            .state
                            .curve_selected
                            .borrow()
                            .clone()
                            .filter(|(p, _)| *p == param_down)
                            .map(|(_, off)| off);
                        if let Some(sel_off) = selected_now {
                            if let Some(pos_in_group) =
                                group_keys.iter().position(|(o, _, _)| *o == sel_off)
                            {
                                let mut handle_hit: Option<(i64, bool)> = None;
                                if pos_in_group + 1 < group_keys.len() {
                                    let (ao, av, ae) = group_keys[pos_in_group];
                                    let (bo, bv, _) = group_keys[pos_in_group + 1];
                                    let (ax, ay) = to_px(ao, av);
                                    let (bx, by) = to_px(bo, bv);
                                    let (cx1, cy1, _, _) = easing_bezier(ae);
                                    let hx = ax + (bx - ax) * cx1;
                                    let hy = ay + (by - ay) * cy1;
                                    if (hx - pos.x).hypot(hy - pos.y) <= 22.0 {
                                        handle_hit = Some((ao, true));
                                    }
                                }
                                if handle_hit.is_none() && pos_in_group > 0 {
                                    let (ao, av, ae) = group_keys[pos_in_group - 1];
                                    let (bo, bv, _) = group_keys[pos_in_group];
                                    let (ax, ay) = to_px(ao, av);
                                    let (bx, by) = to_px(bo, bv);
                                    let (_, _, cx2, cy2) = easing_bezier(ae);
                                    let hx = ax + (bx - ax) * cx2;
                                    let hy = ay + (by - ay) * cy2;
                                    if (hx - pos.x).hypot(hy - pos.y) <= 22.0 {
                                        handle_hit = Some((ao, false));
                                    }
                                }
                                if let Some((seg_off, outgoing)) = handle_hit {
                                    *down_store.state.curve_handle_drag.borrow_mut() =
                                        Some((param_down.clone(), seg_off, outgoing));
                                    return;
                                }
                            }
                        }
                        let nearest = group_keys
                            .iter()
                            .map(|(off, val, _)| (*off, *val))
                            .min_by(|a, b| {
                                let da = {
                                    let (px, py) = to_px(a.0, a.1);
                                    (px - pos.x).powi(2) + (py - pos.y).powi(2)
                                };
                                let db = {
                                    let (px, py) = to_px(b.0, b.1);
                                    (px - pos.x).powi(2) + (py - pos.y).powi(2)
                                };
                                da.partial_cmp(&db).unwrap_or(std::cmp::Ordering::Equal)
                            })
                            .and_then(|(off, val)| {
                                let (px, py) = to_px(off, val);
                                let d = ((px - pos.x).powi(2) + (py - pos.y).powi(2)).sqrt();
                                if d <= 20.0 { Some(off) } else { None }
                            });
                        match nearest {
                            Some(off) => {
                                *down_store.state.curve_selected.borrow_mut() =
                                    Some((param_down.clone(), off));
                                *down_store.state.curve_drag.borrow_mut() =
                                    Some((cid_g, param_down.clone(), off));
                            }
                            None => {
                                down_store.dispatch_edit(EditCommand::AddKeyframe {
                                    clip_id: cid_g,
                                    keyframe: miniter_domain::Keyframe {
                                        param: param_down.clone(),
                                        offset: MediaDuration::from_micros(offset_us),
                                        value,
                                        easing: Default::default(),
                                    },
                                });
                                *down_store.state.curve_selected.borrow_mut() =
                                    Some((param_down.clone(), offset_us));
                                *down_store.state.curve_drag.borrow_mut() =
                                    Some((cid_g, param_down.clone(), offset_us));
                            }
                        }
                    })
                    .on_pointer_move(move |event| {
                        if let Some((hparam, seg_off, outgoing)) =
                            move_store.state.curve_handle_drag.borrow().clone()
                        {
                            if hparam == param_move {
                                let (w, h) = *move_store.state.curve_graph_px.borrow();
                                if w <= 0.0 || h <= 0.0 {
                                    return;
                                }
                                let (x0, y0, x1, y1) = speed_plot_rect(w, h);
                                let pos = event.position;
                                let frac_x = ((pos.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
                                let frac_y = ((y1 - pos.y) / (y1 - y0)).clamp(0.0, 1.0);
                                let drag_off = (frac_x * duration_us as f32).round() as i64;
                                let drag_val = lo_p + frac_y * (hi_p - lo_p);
                                let Some(timeline_now) = move_store.state.timeline.get() else {
                                    return;
                                };
                                let Some(clip_now) = timeline_now
                                    .tracks
                                    .iter()
                                    .find_map(|t| t.clip_by_id(cid_g).cloned())
                                else {
                                    return;
                                };
                                let keys_now: Vec<(usize, i64, f32, miniter_domain::Easing)> =
                                    clip_now
                                        .keyframes
                                        .keyframes
                                        .iter()
                                        .enumerate()
                                        .filter(|(_, k)| k.param == param_move)
                                        .map(|(i, k)| (i, k.offset.as_micros(), k.value, k.easing))
                                        .collect();
                                let seg_idx =
                                    keys_now.iter().position(|(_, o, _, _)| *o == seg_off);
                                let Some(seg_idx) = seg_idx else {
                                    return;
                                };
                                let (seg_global, ao, av, ae) = keys_now[seg_idx];
                                let Some((_, bo, bv, _)) = keys_now.get(seg_idx + 1) else {
                                    return;
                                };
                                let (mut cx1, mut cy1, mut cx2, mut cy2) = easing_bezier(ae);
                                let dx_px =
                                    ((bo - ao) as f32 / duration_us.max(1) as f32) * (x1 - x0);
                                let dv = bv - av;
                                let sel_cx = if dx_px.abs() > 1.0 {
                                    Some(
                                        (((pos.x - x0)
                                            - (ao as f32 / duration_us.max(1) as f32) * (x1 - x0))
                                            / dx_px)
                                            .clamp(0.0, 1.0),
                                    )
                                } else {
                                    None
                                };
                                let sel_cy = if dv.abs() > 1.0e-6 {
                                    Some(((drag_val - av) / dv).clamp(-0.5, 1.5))
                                } else {
                                    None
                                };
                                if outgoing {
                                    if let Some(v) = sel_cx {
                                        cx1 = v;
                                    }
                                    if let Some(v) = sel_cy {
                                        cy1 = v;
                                    }
                                } else {
                                    if let Some(v) = sel_cx {
                                        cx2 = v;
                                    }
                                    if let Some(v) = sel_cy {
                                        cy2 = v;
                                    }
                                }
                                let _ = drag_off;
                                move_store.dispatch_edit_labeled(
                                    "Keyframe easing",
                                    EditCommand::UpdateKeyframe {
                                        clip_id: cid_g,
                                        index: seg_global,
                                        keyframe: miniter_domain::Keyframe {
                                            param: param_move.clone(),
                                            offset: MediaDuration::from_micros(ao),
                                            value: av,
                                            easing: miniter_domain::Easing::Bezier {
                                                x1: cx1,
                                                y1: cy1,
                                                x2: cx2,
                                                y2: cy2,
                                            },
                                        },
                                    },
                                );
                                return;
                            }
                        }
                        let drag = move_store.state.curve_drag.borrow().clone();
                        let Some((drag_clip, drag_param, drag_offset)) = drag else {
                            return;
                        };
                        if drag_clip != cid_g || drag_param != param_move {
                            return;
                        }
                        let (w, h) = *move_store.state.curve_graph_px.borrow();
                        if w <= 0.0 || h <= 0.0 {
                            return;
                        }
                        let (x0, y0, x1, y1) = speed_plot_rect(w, h);
                        let pos = event.position;
                        let frac_x = ((pos.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
                        let frac_y = ((y1 - pos.y) / (y1 - y0)).clamp(0.0, 1.0);
                        let new_offset = (frac_x * duration_us as f32).round() as i64;
                        let new_value = lo_p + frac_y * (hi_p - lo_p);
                        let Some(timeline_now) = move_store.state.timeline.get() else {
                            return;
                        };
                        let Some(clip_now) =
                            timeline_now.tracks.iter().find_map(|t| t.clip_by_id(cid_g))
                        else {
                            return;
                        };
                        let Some(index) = clip_now.keyframes.keyframes.iter().position(|k| {
                            k.param == param_move && k.offset.as_micros() == drag_offset
                        }) else {
                            return;
                        };
                        let old_easing = clip_now.keyframes.keyframes[index].easing;
                        move_store.dispatch_edit_labeled(
                            "Keyframe",
                            EditCommand::UpdateKeyframe {
                                clip_id: cid_g,
                                index,
                                keyframe: miniter_domain::Keyframe {
                                    param: param_move.clone(),
                                    offset: MediaDuration::from_micros(new_offset),
                                    value: new_value,
                                    easing: old_easing,
                                },
                            },
                        );
                        *move_store.state.curve_drag.borrow_mut() =
                            Some((cid_g, param_move.clone(), new_offset));
                        *move_store.state.curve_selected.borrow_mut() =
                            Some((param_move.clone(), new_offset));
                    })
                    .on_pointer_up(move |_| {
                        if let Some((_, p, off)) = up_store.state.curve_drag.borrow_mut().take() {
                            *up_store.state.curve_selected.borrow_mut() = Some((p, off));
                        }
                        *up_store.state.curve_handle_drag.borrow_mut() = None;
                    }))
                .child(repose_canvas::Canvas(
                    Modifier::new().fill_max_size(),
                    move |scope: &mut repose_canvas::DrawScope| {
                        *draw_store.state.curve_graph_px.borrow_mut() =
                            (scope.size.width, scope.size.height);
                        let sel_off = draw_store
                            .state
                            .curve_selected
                            .borrow()
                            .clone()
                            .filter(|(p, _)| *p == param_g)
                            .map(|(_, o)| o);
                        draw_curve_graph(
                            scope,
                            &draw_clip_g,
                            &param_g,
                            duration_us,
                            lo_p,
                            hi_p,
                            playhead_local,
                            sel_off,
                        );
                    },
                )),
            );
            rows.push(v_spacer(4.0));
        }
        for (index, key) in keys {
            let index = *index;
            let key = key.clone();
            let at_us = clip_start + key.offset.as_micros();
            let (min, max) = param_range(param, key.value);
            let store_seek = store.clone();
            let store_del = store.clone();
            let store_slider = store.clone();
            let cid = clip.id;
            rows.push(
                Row(Modifier::new()
                    .fill_max_width()
                    .height(Dp(28.0))
                    .align_items(repose_core::AlignItems::CENTER))
                .child(vec![
                    Box(Modifier::new().clickable().on_pointer_down(move |_| {
                        store_seek.state.playhead.set(Timestamp(at_us));
                        store_seek.dispatch_playback(PlaybackCommand::Seek {
                            timestamp: Timestamp(at_us),
                        });
                    }))
                    .child(
                        Text(super::timeline::geometry::format_ruler_time(at_us))
                            .size(th.typography.body_small)
                            .color(th.primary),
                    ),
                    h_spacer(8.0),
                    material3::Slider(
                        key.value,
                        (min, max),
                        None,
                        move |v| {
                            let mut updated = key.clone();
                            updated.value = v;
                            store_slider.dispatch_edit_labeled(
                                "Keyframe value",
                                EditCommand::UpdateKeyframe {
                                    clip_id: cid,
                                    index,
                                    keyframe: updated,
                                },
                            );
                        },
                        material3::SliderConfig {
                            modifier: Modifier::new().flex_grow(1.0),
                            ..Default::default()
                        },
                    ),
                    material3::IconButton(
                        Icon(Icons::close).size(Sp(14.0)),
                        move || {
                            store_del.dispatch_edit(EditCommand::RemoveKeyframe {
                                clip_id: cid,
                                index,
                            });
                        },
                        Default::default(),
                    ),
                ]),
            );
        }
        rows.push(v_spacer(8.0));
    }

    let mut add_params: Vec<&str> = groups.keys().map(|p| p.as_str()).collect();
    for common in ["opacity", "volume", "speed"] {
        if !add_params.contains(&common) {
            add_params.push(common);
        }
    }
    let mut add_row: Vec<View> = Vec::new();
    for param in add_params {
        let store_btn = store.clone();
        let cid = clip.id;
        let param_owned = param.to_string();
        add_row.push(material3::TextButton(
            Modifier::new(),
            move || super::inspector::toggle_param_keyframe(&store_btn, cid, &param_owned),
            Default::default(),
            {
                let label = super::inspector::param_label(param);
                move || {
                    Row(Modifier::new().align_items(repose_core::AlignItems::CENTER)).child((
                        Icon(Icons::diamond).size(Sp(12.0)),
                        h_spacer(4.0),
                        Text(format!("Key {label}")).size(th.typography.label_small),
                    ))
                }
            },
        ));
    }
    rows.push(
        FlowRow(
            Modifier::new().fill_max_width(),
            repose_ui::FlowRowConfig::default(),
        )
        .child(add_row),
    );
    rows.push(v_spacer(4.0));
    rows.push(
        Text("Click a time to move the playhead there. The diamond toggles a key at the playhead.")
            .size(th.typography.body_small)
            .color(th.on_surface_variant),
    );

    PanelSurface(ScrollArea(
        Modifier::new().fill_max_size(),
        remember_scroll_state("keyframes_scroll"),
        Column(Modifier::new().fill_max_width().padding(Dp(12.0))).child(rows),
    ))
}

fn collect_caption_cues(
    timeline: &miniter_domain::Timeline,
) -> Vec<snapshort_usecases::CaptionCue> {
    let mut cues = Vec::new();
    for track in &timeline.tracks {
        for clip in &track.clips {
            match &clip.kind {
                ClipKind::Text(t) => cues.push(snapshort_usecases::CaptionCue {
                    start_us: clip.timeline_start.0,
                    end_us: clip.timeline_end().0,
                    text: t.text.clone(),
                }),
                ClipKind::Subtitle(sub) => {
                    #[cfg(not(target_arch = "wasm32"))]
                    if let Ok(content) = std::fs::read_to_string(&sub.source_path) {
                        cues.extend(snapshort_usecases::parse_srt_cues(&content));
                    }
                    #[cfg(target_arch = "wasm32")]
                    let _ = sub;
                }
                _ => {}
            }
        }
    }
    cues.sort_by_key(|c| c.start_us);
    cues
}

fn captions_panel_content(store: Rc<Store>) -> View {
    let th = theme();
    let timeline = store.state.timeline.get();
    let selected_id = store.state.selected_clip_id.get();

    let mut rows: Vec<View> = Vec::new();
    rows.push(
        Row(Modifier::new()
            .fill_max_width()
            .align_items(repose_core::AlignItems::CENTER)
            .gap(Dp(6.0)))
        .child(vec![
            material3::TextButton(
                Modifier::new(),
                {
                    let store = store.clone();
                    move || {
                        crate::pickers::start_picker(
                            &store,
                            crate::pickers::ActivePicker::ImportSubtitleFile(
                                crate::pickers::pick_subtitle_file(),
                            ),
                        );
                    }
                },
                Default::default(),
                || Text("Import SRT…").size(th.typography.label_small),
            ),
            material3::TextButton(
                Modifier::new(),
                {
                    let store = store.clone();
                    move || {
                        let Some(timeline) = store.state.timeline.get() else {
                            return;
                        };
                        let cues = collect_caption_cues(&timeline);
                        if cues.is_empty() {
                            store.state.status_msg.set("No captions to export".into());
                            return;
                        }
                        let text = snapshort_usecases::cues_to_srt(&cues);
                        #[cfg(target_arch = "wasm32")]
                        {
                            let bytes = text.into_bytes();
                            web_workers::spawn_async_unified(move || async move {
                                let opts = rlobkit_dialogs::picker::SaveFileOptions {
                                    suggested_name: Some("captions.srt".to_string()),
                                    extension: Some("srt".to_string()),
                                    title: Some("Export Captions".to_string()),
                                    file_type: None,
                                    initial_directory: None,
                                    ..Default::default()
                                };
                                let _ = rlobkit_dialogs::RlobKit::save_bytes(opts, &bytes).await;
                            });
                            store
                                .state
                                .status_msg
                                .set("Downloading captions.srt".into());
                        }
                        #[cfg(not(target_arch = "wasm32"))]
                        {
                            crate::pickers::start_picker(
                                &store,
                                crate::pickers::ActivePicker::SaveText {
                                    picker: crate::pickers::pick_save_text("captions.srt"),
                                    text,
                                },
                            );
                        }
                    }
                },
                Default::default(),
                || Text("Export SRT…").size(th.typography.label_small),
            ),
        ]),
    );
    rows.push(v_spacer(8.0));

    // ASR auto-captions: Whisper over the timeline mix, then word cues
    // become caption clips. The model downloads once (151-967 MB by size)
    // and is cached (OPFS on web, data dir on desktop).
    let asr_model = store.state.asr_model.get();
    let word_count = store.state.transcript_count.get();
    rows.push(
        Text("Auto-captions (Whisper)")
            .size(th.typography.label_large)
            .color(th.on_surface),
    );
    rows.push(v_spacer(4.0));
    let mut model_chips: Vec<View> = Vec::new();
    for (id, label) in [
        ("whisper-tiny", "Tiny \u{00b7} 153 MB"),
        ("whisper-base", "Base \u{00b7} 293 MB"),
        ("whisper-small", "Small \u{00b7} 969 MB"),
    ] {
        let store_chip = store.clone();
        let chip_id = id.to_string();
        let active = asr_model == id;
        model_chips.push(material3::TextButton(
            Modifier::new(),
            move || {
                store_chip.state.asr_model.set(chip_id.clone());
            },
            Default::default(),
            move || {
                Text(if active {
                    format!("{label} \u{00b7} active")
                } else {
                    label.to_string()
                })
                .size(th.typography.label_small)
            },
        ));
    }
    rows.push(
        FlowRow(
            Modifier::new().fill_max_width(),
            repose_ui::FlowRowConfig::default(),
        )
        .child(model_chips),
    );
    rows.push(v_spacer(4.0));
    rows.push(
        FlowRow(
            Modifier::new().fill_max_width(),
            repose_ui::FlowRowConfig::default(),
        )
        .child(vec![
            material3::TextButton(
                Modifier::new(),
                {
                    let store = store.clone();
                    move || {
                        store.run_engine_command(
                            "transcript.asr",
                            serde_json::json!({ "model": store.state.asr_model.get() }),
                        );
                    }
                },
                Default::default(),
                || {
                    Row(Modifier::new().align_items(repose_core::AlignItems::CENTER)).child((
                        Icon(Icons::mic).size(Sp(14.0)),
                        h_spacer(4.0),
                        Text("Transcribe timeline audio").size(th.typography.label_small),
                    ))
                },
            ),
            material3::TextButton(
                Modifier::new(),
                {
                    let store = store.clone();
                    move || {
                        store.run_engine_command("transcript.captions", serde_json::json!({}));
                    }
                },
                Default::default(),
                || {
                    Row(Modifier::new().align_items(repose_core::AlignItems::CENTER)).child((
                        Icon(Icons::subtitle).size(Sp(14.0)),
                        h_spacer(4.0),
                        Text("Make captions").size(th.typography.label_small),
                    ))
                },
            ),
        ]),
    );
    rows.push(v_spacer(4.0));
    rows.push(
        Text(if word_count > 0 {
            format!("{word_count} transcript words ready - Make captions adds them as clips.")
        } else {
            "No transcript yet - Transcribe runs Whisper over the timeline mix.".to_string()
        })
        .size(th.typography.body_small)
        .color(th.on_surface_variant),
    );
    rows.push(v_spacer(10.0));

    let mut caption_clips: Vec<(i64, bool, Clip)> = Vec::new();
    if let Some(timeline) = &timeline {
        for track in &timeline.tracks {
            for clip in &track.clips {
                match &clip.kind {
                    ClipKind::Text(_) => {
                        caption_clips.push((clip.timeline_start.0, false, clip.clone()))
                    }
                    ClipKind::Subtitle(_) => {
                        caption_clips.push((clip.timeline_start.0, true, clip.clone()))
                    }
                    _ => {}
                }
            }
        }
    }
    caption_clips.sort_by_key(|(start, _, _)| *start);

    if caption_clips.is_empty() {
        rows.push(
            Text("No captions yet — add a text clip or import an SRT file.")
                .size(th.typography.body_small)
                .color(th.on_surface_variant),
        );
    }

    let mut selected_text_clip: Option<Clip> = None;
    for (start_us, is_subtitle, clip) in &caption_clips {
        let (label, kind_label) = match &clip.kind {
            ClipKind::Text(t) => (t.text.clone(), "Text"),
            ClipKind::Subtitle(s) => (
                s.source_path
                    .rsplit(['/', '\\'])
                    .next()
                    .unwrap_or(&s.source_path)
                    .to_string(),
                "Subtitle",
            ),
            _ => continue,
        };
        if !is_subtitle && selected_id == Some(clip.id) {
            selected_text_clip = Some(clip.clone());
        }
        let store_row = store.clone();
        let cid = clip.id;
        let at_us = *start_us;
        let selected = selected_id == Some(cid);
        rows.push(
            Row(Modifier::new()
                .fill_max_width()
                .height(Dp(28.0))
                .padding_values(repose_core::PaddingValues {
                    left: Dp(6.0),
                    right: Dp(6.0),
                    top: Dp(2.0),
                    bottom: Dp(2.0),
                })
                .background(if selected {
                    th.primary_container
                } else {
                    th.surface_container_highest.with_alpha(80)
                })
                .clip_rounded(Dp(4.0))
                .align_items(repose_core::AlignItems::CENTER)
                .clickable()
                .on_pointer_down(move |_| {
                    store_row.state.selected_clip_id.set(Some(cid));
                    store_row.state.selected_asset_id.set(None);
                    store_row.state.playhead.set(Timestamp(at_us));
                    store_row.dispatch_playback(PlaybackCommand::Seek {
                        timestamp: Timestamp(at_us),
                    });
                }))
            .child(vec![
                Icon(if *is_subtitle {
                    Icons::subtitle
                } else {
                    Icons::text_fields
                })
                .size(Sp(14.0))
                .color(th.on_surface_variant),
                h_spacer(6.0),
                Text(super::timeline::geometry::format_ruler_time(at_us))
                    .size(th.typography.body_small)
                    .color(th.primary),
                h_spacer(6.0),
                Text(kind_label)
                    .size(th.typography.label_small)
                    .color(th.on_surface_variant),
                h_spacer(6.0),
                Text(label)
                    .size(th.typography.body_small)
                    .color(th.on_surface)
                    .single_line()
                    .overflow_ellipsize()
                    .modifier(Modifier::new().flex_grow(1.0)),
            ]),
        );
        rows.push(v_spacer(3.0));
    }

    if let Some(clip) = &selected_text_clip {
        if let ClipKind::Text(t) = &clip.kind {
            rows.push(v_spacer(6.0));
            rows.push(
                Text("Caption text")
                    .size(th.typography.label_large)
                    .color(th.on_surface),
            );
            rows.push(v_spacer(4.0));
            let field_key = clip.id.0.as_bytes().iter().fold(0x43415054u64, |acc, b| {
                acc.wrapping_mul(31).wrapping_add(*b as u64)
            });
            let text_state = get_textfield_state(field_key).unwrap_or_else(|| {
                let st = Rc::new(RefCell::new(TextFieldState::new()));
                st.borrow_mut().text = t.text.clone();
                set_textfield_state(field_key, st.clone());
                st
            });
            let store_field = store.clone();
            let cid = clip.id;
            rows.push(BasicTextField(
                text_state,
                Modifier::new()
                    .fill_max_width()
                    .height(Dp(56.0))
                    .background(th.surface_variant.with_alpha(80))
                    .border(Dp(1.0), th.outline, Dp(6.0))
                    .padding(Dp(6.0)),
                "Caption text…",
                TextFieldConfig {
                    line_limits: repose_core::TextFieldLineLimits::MultiLine {
                        min_height_in_lines: 2,
                        max_height_in_lines: 6,
                    },
                    on_change: Some(Rc::new(move |v| {
                        store_field.dispatch_edit_labeled(
                            "Caption text",
                            EditCommand::UpdateTextContent {
                                clip_id: cid,
                                text: v,
                            },
                        );
                    })),
                    ..Default::default()
                },
            ));
        }
    }

    PanelSurface(ScrollArea(
        Modifier::new().fill_max_size(),
        remember_scroll_state("captions_scroll"),
        Column(Modifier::new().fill_max_width().padding(Dp(12.0))).child(rows),
    ))
}

fn markers_panel_content(store: Rc<Store>) -> View {
    let th = theme();
    let mut markers = store.state.timeline_markers.get();
    markers.sort_by_key(|m| m.timestamp_us);

    let mut rows: Vec<View> = Vec::new();
    rows.push(material3::TextButton(
        Modifier::new(),
        {
            let store = store.clone();
            move || {
                let at = store.state.playhead.get().0;
                let mut list = store.state.timeline_markers.get();
                if !list.iter().any(|m| m.timestamp_us == at) {
                    list.push(crate::state::TimelineMarker {
                        timestamp_us: at,
                        label: format!("M{}", list.len() + 1),
                        color: String::new(),
                    });
                    store.state.timeline_markers.set(list);
                }
            }
        },
        Default::default(),
        || {
            Row(Modifier::new().align_items(repose_core::AlignItems::CENTER)).child((
                Icon(Icons::add).size(Sp(14.0)),
                h_spacer(4.0),
                Text("Add marker at playhead")
                    .size(th.typography.label_small)
                    .color(th.on_surface),
            ))
        },
    ));
    rows.push(v_spacer(8.0));
    if !markers.is_empty() {
        let store_csv = store.clone();
        rows.push(material3::TextButton(
            Modifier::new(),
            move || {
                let mut list = store_csv.state.timeline_markers.get();
                list.sort_by_key(|m| m.timestamp_us);
                let mut csv = String::from("index,start_seconds,label,color\n");
                for (i, m) in list.iter().enumerate() {
                    let label = m.label.replace('"', "\"\"");
                    csv.push_str(&format!(
                        "{},{:.3},\"{}\",{}\n",
                        i + 1,
                        m.timestamp_us as f64 / 1_000_000.0,
                        label,
                        m.color
                    ));
                }
                repose_core::clipboard::copy_to_clipboard(&csv);
                store_csv.state.status_msg.set(format!(
                    "Copied {} markers as CSV to the clipboard",
                    list.len()
                ));
            },
            Default::default(),
            || {
                Text("Copy markers as CSV")
                    .size(th.typography.label_small)
                    .color(th.on_surface)
            },
        ));
        rows.push(v_spacer(8.0));
    }

    if markers.is_empty() {
        rows.push(
            Text("No markers yet.")
                .size(th.typography.body_small)
                .color(th.on_surface_variant),
        );
    }

    for marker in markers {
        let ts = marker.timestamp_us;
        let store_row = store.clone();
        let store_del = store.clone();
        rows.push(
            Row(Modifier::new()
                .fill_max_width()
                .height(Dp(28.0))
                .align_items(repose_core::AlignItems::CENTER))
            .child(vec![
                Box(Modifier::new().clickable().on_pointer_down(move |_| {
                    store_row.state.playhead.set(Timestamp(ts));
                    store_row.dispatch_playback(PlaybackCommand::Seek {
                        timestamp: Timestamp(ts),
                    });
                }))
                .child(
                    Row(Modifier::new().align_items(repose_core::AlignItems::CENTER)).child((
                        Icon(Icons::flag).size(Sp(14.0)).color(colors::MARKER),
                        h_spacer(6.0),
                        Text(super::timeline::geometry::format_ruler_time(ts))
                            .size(th.typography.body_small)
                            .color(th.primary),
                        h_spacer(6.0),
                        Text(marker.label.clone())
                            .size(th.typography.body_small)
                            .color(th.on_surface),
                    )),
                ),
                Box(Modifier::new().flex_grow(1.0)),
                material3::IconButton(
                    Icon(Icons::close).size(Sp(14.0)),
                    move || {
                        let mut list = store_del.state.timeline_markers.get();
                        list.retain(|m| m.timestamp_us != ts);
                        store_del.state.timeline_markers.set(list);
                        store_del.run_engine_command(
                            "marker.remove",
                            serde_json::json!({"at": {"us": ts}}),
                        );
                    },
                    Default::default(),
                ),
            ]),
        );
        rows.push(v_spacer(3.0));
    }

    rows.push(v_spacer(4.0));
    rows.push(
        Text("Click a marker to move the playhead there.")
            .size(th.typography.body_small)
            .color(th.on_surface_variant),
    );

    PanelSurface(ScrollArea(
        Modifier::new().fill_max_size(),
        remember_scroll_state("markers_scroll"),
        Column(Modifier::new().fill_max_width().padding(Dp(12.0))).child(rows),
    ))
}

fn apply_transition_at_nearest_cut(store: &Store, kind: TransitionKind) {
    let Some(timeline) = store.state.timeline.get() else {
        store.state.status_msg.set("No timeline loaded".into());
        return;
    };
    let playhead = store.state.playhead.get().0;
    let mut best: Option<(i64, bool, ClipId, ClipId, i64, i64)> = None;
    for track in &timeline.tracks {
        let mut clips: Vec<&Clip> = track.clips.iter().collect();
        clips.sort_by_key(|c| c.timeline_start.0);
        for pair in clips.windows(2) {
            let (left, right) = (pair[0], pair[1]);
            if left.timeline_end().0 != right.timeline_start.0 {
                continue;
            }
            let cut = left.timeline_end().0;
            let is_video = matches!(track.kind, miniter_domain::TrackKind::Video);
            let candidate = (
                (cut - playhead).abs(),
                is_video,
                left.id,
                right.id,
                left.timeline_duration.as_micros(),
                right.timeline_duration.as_micros(),
            );
            let better = match &best {
                None => true,
                Some(b) => candidate.0 < b.0 || (candidate.0 == b.0 && candidate.1 && !b.1),
            };
            if better {
                best = Some(candidate);
            }
        }
    }
    let Some((_, _, left_id, right_id, left_dur, right_dur)) = best else {
        store
            .state
            .status_msg
            .set("No cut near the playhead — place it between two touching clips".into());
        return;
    };
    let duration_us = 500_000.min(left_dur).min(right_dur).max(1);
    let transition = Transition::new(kind, MediaDuration::from_micros(duration_us));
    crate::views::timeline::geometry::dispatch_batch(
        store,
        "Add transition",
        vec![
            EditCommand::SetTransitionOut {
                clip_id: left_id,
                transition: Some(transition.clone()),
            },
            EditCommand::SetTransitionIn {
                clip_id: right_id,
                transition: Some(transition),
            },
        ],
    );
}

fn transitions_panel_content(store: Rc<Store>) -> View {
    let th = theme();
    let groups: &[(&str, &[(&str, TransitionKind)])] = &[
        (
            "Fade",
            &[
                ("Cross Fade", TransitionKind::CrossFade),
                ("Dissolve", TransitionKind::Dissolve),
                ("Fade Through Black", TransitionKind::FadeThroughBlack),
            ],
        ),
        (
            "Slide & Wipe",
            &[
                ("Slide Left", TransitionKind::SlideLeft),
                ("Slide Right", TransitionKind::SlideRight),
                ("Slide Up", TransitionKind::SlideUp),
                ("Slide Down", TransitionKind::SlideDown),
                ("Wipe From Left", TransitionKind::WipeFromLeft),
                ("Wipe From Right", TransitionKind::WipeFromRight),
                ("Wipe From Top", TransitionKind::WipeFromTop),
                ("Wipe From Bottom", TransitionKind::WipeFromBottom),
            ],
        ),
        (
            "Zoom",
            &[
                ("Zoom In", TransitionKind::ZoomIn),
                ("Zoom Out", TransitionKind::ZoomOut),
                ("Iris Open", TransitionKind::IrisOpen),
            ],
        ),
    ];

    let mut rows: Vec<View> = Vec::new();
    rows.push(
        Text("Click a transition to add it at the cut nearest the playhead.")
            .size(th.typography.body_small)
            .color(th.on_surface_variant),
    );
    rows.push(v_spacer(10.0));

    for (group_name, items) in groups {
        rows.push(
            Text(*group_name)
                .size(th.typography.label_large)
                .color(th.on_surface),
        );
        rows.push(v_spacer(4.0));
        let mut cards: Vec<View> = Vec::new();
        for (label, kind) in *items {
            let kind = *kind;
            let store_card = store.clone();
            cards.push(
                Box(Modifier::new()
                    .width(Dp(104.0))
                    .height(Dp(64.0))
                    .background(th.surface_container_highest.with_alpha(160))
                    .border(Dp(1.0), th.outline_variant, Dp(6.0))
                    .clip_rounded(Dp(6.0))
                    .clickable()
                    .on_pointer_down(move |_| {
                        apply_transition_at_nearest_cut(&store_card, kind);
                    }))
                .child(
                    Column(
                        Modifier::new()
                            .fill_max_size()
                            .align_items(repose_core::AlignItems::CENTER)
                            .justify_content(repose_core::AlignContent::CENTER)
                            .gap(Dp(4.0)),
                    )
                    .child((
                        Icon(Icons::sync).size(Sp(20.0)).color(th.primary),
                        Text(*label)
                            .size(th.typography.label_small)
                            .color(th.on_surface)
                            .max_lines(2),
                    )),
                ),
            );
        }
        rows.push(
            FlowRow(
                Modifier::new().fill_max_width(),
                repose_ui::FlowRowConfig::default(),
            )
            .child(cards),
        );
        rows.push(v_spacer(12.0));
    }

    PanelSurface(ScrollArea(
        Modifier::new().fill_max_size(),
        remember_scroll_state("transitions_scroll"),
        Column(Modifier::new().fill_max_width().padding(Dp(12.0))).child(rows),
    ))
}

fn text_style_presets() -> Vec<(&'static str, &'static str, DomainTextStyle)> {
    let base = DomainTextStyle::default();
    vec![
        (
            "Title",
            "Title",
            DomainTextStyle {
                font_size: 48.0,
                bold: true,
                position_y: 0.85,
                shadow: true,
                ..base.clone()
            },
        ),
        (
            "Lower Third",
            "Lower third",
            DomainTextStyle {
                font_size: 28.0,
                alignment: TextAlignment::Left,
                position_x: 0.08,
                position_y: 0.82,
                background_color: Some("99000000".to_string()),
                ..base.clone()
            },
        ),
        (
            "Subtitle",
            "Subtitle",
            DomainTextStyle {
                font_size: 24.0,
                position_y: 0.92,
                outline_color: Some("FF000000".to_string()),
                outline_width: 2.0,
                ..base.clone()
            },
        ),
        (
            "Caption",
            "Caption",
            DomainTextStyle {
                font_size: 22.0,
                position_y: 0.9,
                background_color: Some("CC000000".to_string()),
                ..base.clone()
            },
        ),
        (
            "Heading",
            "Heading",
            DomainTextStyle {
                font_size: 36.0,
                bold: true,
                alignment: TextAlignment::Left,
                position_x: 0.08,
                position_y: 0.15,
                ..base.clone()
            },
        ),
        (
            "Big Bold",
            "Big text",
            DomainTextStyle {
                font_size: 64.0,
                bold: true,
                color: "FFFFFF00".to_string(),
                position_y: 0.5,
                shadow: true,
                ..base.clone()
            },
        ),
        (
            "Mono",
            "Mono",
            DomainTextStyle {
                font_family: "monospace".to_string(),
                font_size: 20.0,
                alignment: TextAlignment::Left,
                position_x: 0.08,
                position_y: 0.9,
                ..base.clone()
            },
        ),
        (
            "Italic Note",
            "Note",
            DomainTextStyle {
                font_size: 20.0,
                italic: true,
                position_y: 0.88,
                ..base.clone()
            },
        ),
        (
            "Neon Glow",
            "Neon",
            DomainTextStyle {
                font_size: 44.0,
                bold: true,
                color: "FF00E5FF".to_string(),
                outline_color: Some("FF000000".to_string()),
                outline_width: 3.0,
                position_y: 0.5,
                shadow: true,
                ..base.clone()
            },
        ),
        (
            "Sunset Plate",
            "Sunset",
            DomainTextStyle {
                font_size: 38.0,
                bold: true,
                color: "FFFFFFFF".to_string(),
                background_color: Some("CCFF7A3C".to_string()),
                position_y: 0.85,
                ..base.clone()
            },
        ),
        (
            "Minimal",
            "Minimal",
            DomainTextStyle {
                font_size: 18.0,
                alignment: TextAlignment::Left,
                position_x: 0.08,
                position_y: 0.88,
                ..base.clone()
            },
        ),
        (
            "Karaoke Pop",
            "Sing it!",
            DomainTextStyle {
                font_size: 40.0,
                bold: true,
                color: "FFFFFF00".to_string(),
                outline_color: Some("FF000000".to_string()),
                outline_width: 4.0,
                position_y: 0.5,
                ..base.clone()
            },
        ),
        (
            "Retro Arcade",
            "INSERT COIN",
            DomainTextStyle {
                font_family: "monospace".to_string(),
                font_size: 26.0,
                bold: true,
                color: "FF7CFC00".to_string(),
                outline_color: Some("FF000000".to_string()),
                outline_width: 2.0,
                position_y: 0.5,
                ..base.clone()
            },
        ),
        (
            "Elegant",
            "Elegant",
            DomainTextStyle {
                font_size: 30.0,
                italic: true,
                color: "FFFFF8E7".to_string(),
                position_y: 0.2,
                shadow: true,
                ..base.clone()
            },
        ),
        (
            "Breaking News",
            "BREAKING",
            DomainTextStyle {
                font_size: 26.0,
                bold: true,
                color: "FFFFFFFF".to_string(),
                alignment: TextAlignment::Left,
                position_x: 0.05,
                position_y: 0.08,
                background_color: Some("D9CC0000".to_string()),
                ..base.clone()
            },
        ),
        (
            "Typewriter",
            "Dear diary,",
            DomainTextStyle {
                font_family: "monospace".to_string(),
                font_size: 22.0,
                color: "FF26221B".to_string(),
                alignment: TextAlignment::Left,
                position_x: 0.08,
                position_y: 0.85,
                background_color: Some("E6F5EFE0".to_string()),
                ..base.clone()
            },
        ),
        (
            "Outline Title",
            "OUTLINE",
            DomainTextStyle {
                font_size: 44.0,
                bold: true,
                color: "FF000000".to_string(),
                outline_color: Some("FFFFFFFF".to_string()),
                outline_width: 3.0,
                position_y: 0.5,
                ..base.clone()
            },
        ),
        (
            "Centered Quote",
            "“Quoted”",
            DomainTextStyle {
                font_size: 26.0,
                italic: true,
                position_y: 0.5,
                shadow: true,
                ..base.clone()
            },
        ),
        (
            "Sports Ticker",
            "LIVE 2 - 1",
            DomainTextStyle {
                font_size: 20.0,
                bold: true,
                color: "FFFFFFFF".to_string(),
                alignment: TextAlignment::Left,
                position_x: 0.05,
                position_y: 0.9,
                background_color: Some("CC111111".to_string()),
                ..base.clone()
            },
        ),
        (
            "Curved Banner",
            "Banner",
            DomainTextStyle {
                font_size: 36.0,
                bold: true,
                position_y: 0.3,
                curve_radius: 0.4,
                ..base.clone()
            },
        ),
        (
            "News Lower",
            "News",
            DomainTextStyle {
                font_size: 22.0,
                bold: true,
                color: "FFFFFFFF".to_string(),
                alignment: TextAlignment::Left,
                position_x: 0.05,
                position_y: 0.82,
                background_color: Some("CC8B0000".to_string()),
                ..base.clone()
            },
        ),
        (
            "Wedding Script",
            "Amore",
            DomainTextStyle {
                font_size: 34.0,
                italic: true,
                color: "FFFFF8E7".to_string(),
                position_y: 0.25,
                shadow: true,
                ..base.clone()
            },
        ),
        (
            "Gaming",
            "GG WP",
            DomainTextStyle {
                font_family: "monospace".to_string(),
                font_size: 28.0,
                bold: true,
                color: "FF00FF00".to_string(),
                outline_color: Some("FF000000".to_string()),
                outline_width: 2.0,
                position_y: 0.5,
                ..base.clone()
            },
        ),
        (
            "Documentary",
            "Documentary",
            DomainTextStyle {
                font_size: 18.0,
                alignment: TextAlignment::Left,
                position_x: 0.06,
                position_y: 0.9,
                background_color: Some("99000000".to_string()),
                ..base.clone()
            },
        ),
        (
            "Social Caption",
            "Caption this",
            DomainTextStyle {
                font_size: 20.0,
                bold: true,
                position_y: 0.88,
                background_color: Some("CC000000".to_string()),
                ..base.clone()
            },
        ),
        (
            "Title Card",
            "TITLE CARD",
            DomainTextStyle {
                font_size: 64.0,
                bold: true,
                position_y: 0.5,
                shadow: true,
                ..base.clone()
            },
        ),
        (
            "Small Note",
            "note",
            DomainTextStyle {
                font_size: 16.0,
                italic: true,
                alignment: TextAlignment::Left,
                position_x: 0.08,
                position_y: 0.9,
                ..base.clone()
            },
        ),
        (
            "Alert",
            "ALERT",
            DomainTextStyle {
                font_size: 24.0,
                bold: true,
                color: "FFFFFFFF".to_string(),
                position_y: 0.15,
                background_color: Some("E6FF0000".to_string()),
                ..base.clone()
            },
        ),
        (
            "Big Quote",
            "Quoted big",
            DomainTextStyle {
                font_size: 36.0,
                italic: true,
                position_y: 0.4,
                shadow: true,
                ..base.clone()
            },
        ),
        (
            "Code Block",
            "fn main()",
            DomainTextStyle {
                font_family: "monospace".to_string(),
                font_size: 18.0,
                color: "FF9CDCFE".to_string(),
                alignment: TextAlignment::Left,
                position_x: 0.08,
                position_y: 0.3,
                background_color: Some("E6111111".to_string()),
                ..base.clone()
            },
        ),
        (
            "Subtitle Yellow",
            "Subtitle",
            DomainTextStyle {
                font_size: 24.0,
                color: "FFFFFF00".to_string(),
                outline_color: Some("FF000000".to_string()),
                outline_width: 2.0,
                position_y: 0.92,
                ..base.clone()
            },
        ),
        (
            "Minimal Top",
            "Top label",
            DomainTextStyle {
                font_size: 16.0,
                alignment: TextAlignment::Left,
                position_x: 0.08,
                position_y: 0.08,
                ..base.clone()
            },
        ),
        (
            "Cinematic Bar",
            "Cinematic",
            DomainTextStyle {
                font_size: 18.0,
                position_y: 0.92,
                background_color: Some("CC000000".to_string()),
                ..base.clone()
            },
        ),
        (
            "Highlight",
            "Highlight",
            DomainTextStyle {
                font_size: 22.0,
                bold: true,
                color: "FF111111".to_string(),
                position_y: 0.5,
                background_color: Some("E6FFFF00".to_string()),
                ..base.clone()
            },
        ),
        (
            "Terminal",
            ">_",
            DomainTextStyle {
                font_family: "monospace".to_string(),
                font_size: 22.0,
                color: "FF00FF00".to_string(),
                outline_color: Some("FF000000".to_string()),
                outline_width: 2.0,
                alignment: TextAlignment::Left,
                position_x: 0.08,
                position_y: 0.3,
                ..base.clone()
            },
        ),
        (
            "Serif Elegant",
            "Serif",
            DomainTextStyle {
                font_size: 28.0,
                italic: true,
                color: "FFF5E6CC".to_string(),
                position_y: 0.3,
                shadow: true,
                ..base.clone()
            },
        ),
        (
            "Bold Impact",
            "BOOM",
            DomainTextStyle {
                font_size: 72.0,
                bold: true,
                outline_color: Some("FF000000".to_string()),
                outline_width: 4.0,
                position_y: 0.5,
                shadow: true,
                ..base.clone()
            },
        ),
        (
            "Soft Shadow",
            "Soft",
            DomainTextStyle {
                font_size: 24.0,
                position_y: 0.85,
                shadow: true,
                ..base.clone()
            },
        ),
        (
            "Warning",
            "WARNING",
            DomainTextStyle {
                font_size: 24.0,
                bold: true,
                color: "FFFFFFFF".to_string(),
                position_y: 0.15,
                background_color: Some("E6FF8800".to_string()),
                ..base.clone()
            },
        ),
        (
            "Pastel",
            "Pastel",
            DomainTextStyle {
                font_size: 26.0,
                color: "FFF7CAD9".to_string(),
                position_y: 0.5,
                background_color: Some("9935364A".to_string()),
                ..base.clone()
            },
        ),
        (
            "Ocean",
            "Ocean",
            DomainTextStyle {
                font_size: 30.0,
                bold: true,
                color: "FF00B4D8".to_string(),
                position_y: 0.7,
                shadow: true,
                ..base.clone()
            },
        ),
        (
            "Vintage Bold",
            "Vintage",
            DomainTextStyle {
                font_size: 30.0,
                bold: true,
                color: "FFE8C872".to_string(),
                position_y: 0.5,
                shadow: true,
                ..base.clone()
            },
        ),
        (
            "Minimal Center",
            "Centered",
            DomainTextStyle {
                font_size: 16.0,
                position_y: 0.5,
                ..base.clone()
            },
        ),
        (
            "Lower Third Blue",
            "Lower third",
            DomainTextStyle {
                font_size: 20.0,
                bold: true,
                color: "FFFFFFFF".to_string(),
                alignment: TextAlignment::Left,
                position_x: 0.05,
                position_y: 0.84,
                background_color: Some("CC1D4ED8".to_string()),
                ..base.clone()
            },
        ),
        (
            "Credits Small",
            "Credits",
            DomainTextStyle {
                font_size: 14.0,
                color: "99FFFFFF".to_string(),
                position_y: 0.95,
                ..base.clone()
            },
        ),
    ]
}

fn text_styles_panel_content(store: Rc<Store>) -> View {
    let th = theme();
    let mut rows: Vec<View> = Vec::new();
    rows.push(
        Text("Click a style to add a text clip at the playhead, then edit its words in the Inspector or Captions panel.")
            .size(th.typography.body_small)
            .color(th.on_surface_variant),
    );
    rows.push(v_spacer(10.0));

    let mut cards: Vec<View> = Vec::new();
    for (name, sample, style) in text_style_presets() {
        let store_card = store.clone();
        let preview_size = style.font_size.min(22.0).max(10.0);
        cards.push(
            Box(Modifier::new()
                .width(Dp(150.0))
                .height(Dp(84.0))
                .background(th.surface_container_highest.with_alpha(160))
                .border(Dp(1.0), th.outline_variant, Dp(6.0))
                .clip_rounded(Dp(6.0))
                .clickable()
                .on_pointer_down(move |_| {
                    store_card.add_text_clip_with_style(style.clone(), sample);
                }))
            .child(
                Column(
                    Modifier::new()
                        .fill_max_size()
                        .padding(Dp(8.0))
                        .align_items(repose_core::AlignItems::CENTER)
                        .justify_content(repose_core::AlignContent::CENTER)
                        .gap(Dp(4.0)),
                )
                .child((
                    Text(sample)
                        .size(Sp(preview_size))
                        .color(th.on_surface)
                        .single_line()
                        .overflow_ellipsize(),
                    Text(name)
                        .size(th.typography.label_small)
                        .color(th.on_surface_variant),
                )),
            ),
        );
    }
    rows.push(
        FlowRow(
            Modifier::new().fill_max_width(),
            repose_ui::FlowRowConfig::default(),
        )
        .child(cards),
    );

    PanelSurface(ScrollArea(
        Modifier::new().fill_max_size(),
        remember_scroll_state("text_styles_scroll"),
        Column(Modifier::new().fill_max_width().padding(Dp(12.0))).child(rows),
    ))
}

const SPEED_LOG_MIN: f32 = -4.0;
const SPEED_LOG_MAX: f32 = 4.0;

fn speed_value_at_y(frac_y: f32) -> f32 {
    let log = SPEED_LOG_MIN + frac_y.clamp(0.0, 1.0) * (SPEED_LOG_MAX - SPEED_LOG_MIN);
    2f32.powf(log).clamp(0.0625, 16.0)
}

fn frac_y_for_speed(speed: f32) -> f32 {
    let log = speed.max(0.0625).log2().clamp(SPEED_LOG_MIN, SPEED_LOG_MAX);
    (log - SPEED_LOG_MIN) / (SPEED_LOG_MAX - SPEED_LOG_MIN)
}

fn speed_plot_rect(w: f32, h: f32) -> (f32, f32, f32, f32) {
    (w * 0.10, h * 0.08, w * 0.98, h * 0.88)
}

fn speed_key_index(clip: &Clip, offset_us: i64) -> Option<usize> {
    clip.keyframes
        .keyframes
        .iter()
        .position(|k| k.param == "speed" && k.offset.as_micros() == offset_us)
}

fn speed_panel_content(store: Rc<Store>) -> View {
    let th = theme();
    let clip_id = store.state.selected_clip_id.get();
    let timeline = store.state.timeline.get();
    let clip = clip_id
        .zip(timeline.as_ref())
        .and_then(|(id, tl)| tl.tracks.iter().find_map(|t| t.clip_by_id(id)).cloned());
    let Some(clip) = clip else {
        return placeholder_panel(
            "No clip selected",
            "Select a video or audio clip to edit its speed curve.",
            Icons::speed,
        );
    };
    if !matches!(clip.kind, ClipKind::Video(_) | ClipKind::Audio(_)) {
        return placeholder_panel(
            "Speed needs video or audio",
            "The selected clip has no speed curve to edit.",
            Icons::speed,
        );
    }
    let clip_id = clip.id;
    let duration_us = clip.timeline_duration.as_micros().max(1);
    let start_us = clip.timeline_start.0;
    let playhead = store.state.playhead.get().0;
    let base_speed = clip.speed as f32;
    let speed_keys: Vec<(usize, i64, f32)> = clip
        .keyframes
        .keyframes
        .iter()
        .enumerate()
        .filter(|(_, k)| k.param == "speed")
        .map(|(i, k)| (i, k.offset.as_micros(), k.value))
        .collect();
    let selected_offset = store.state.speed_selected_offset.get();

    let mut rows: Vec<View> = Vec::new();
    rows.push(
        Row(Modifier::new()
            .fill_max_width()
            .align_items(repose_core::AlignItems::CENTER))
        .child(vec![
            Text(super::timeline::geometry::clip_label(&clip))
                .size(th.typography.title_small)
                .color(th.on_surface),
            Box(Modifier::new().flex_grow(1.0)),
            Text(super::timeline::geometry::format_ruler_time(duration_us))
                .size(th.typography.body_small)
                .color(th.on_surface_variant),
        ]),
    );
    rows.push(v_spacer(8.0));

    let draw_clip = clip.clone();
    let draw_clip_canvas = clip.clone();
    let graph_down_store = store.clone();
    let graph_move_store = store.clone();
    let graph_up_store = store.clone();
    let graph_draw_store = store.clone();
    let graph = Box(Modifier::new()
        .fill_max_width()
        .height(Dp(180.0))
        .background(th.surface_container_highest.with_alpha(120))
        .border(Dp(1.0), th.outline_variant, Dp(6.0))
        .clip_rounded(Dp(6.0))
        .on_pointer_down(move |event| {
            let pos = event.position;
            let (w, h) = *graph_down_store.state.speed_graph_px.borrow();
            if w <= 0.0 || h <= 0.0 {
                return;
            }
            let (x0, y0, x1, y1) = speed_plot_rect(w, h);
            let frac_x = ((pos.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
            let frac_y = ((y1 - pos.y) / (y1 - y0)).clamp(0.0, 1.0);
            let offset_us = (frac_x * duration_us as f32).round() as i64;
            match speed_keys_nearest(&draw_clip, pos, w, h, duration_us) {
                Some((_, key_offset)) => {
                    graph_down_store
                        .state
                        .speed_drag
                        .borrow_mut()
                        .replace((clip_id, key_offset));
                    graph_down_store
                        .state
                        .speed_selected_offset
                        .set(Some(key_offset));
                }
                None => {
                    let value = speed_value_at_y(frac_y);
                    graph_down_store.dispatch_edit(EditCommand::AddKeyframe {
                        clip_id,
                        keyframe: miniter_domain::Keyframe {
                            param: "speed".to_string(),
                            offset: MediaDuration::from_micros(offset_us),
                            value,
                            easing: Default::default(),
                        },
                    });
                    graph_down_store
                        .state
                        .speed_drag
                        .borrow_mut()
                        .replace((clip_id, offset_us));
                    graph_down_store
                        .state
                        .speed_selected_offset
                        .set(Some(offset_us));
                }
            }
        })
        .on_pointer_move(move |event| {
            let drag = graph_move_store.state.speed_drag.borrow().clone();
            let Some((drag_clip, drag_offset)) = drag else {
                return;
            };
            if drag_clip != clip_id {
                return;
            }
            let (w, h) = *graph_move_store.state.speed_graph_px.borrow();
            if w <= 0.0 || h <= 0.0 {
                return;
            }
            let (x0, y0, x1, y1) = speed_plot_rect(w, h);
            let pos = event.position;
            let frac_x = ((pos.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
            let frac_y = ((y1 - pos.y) / (y1 - y0)).clamp(0.0, 1.0);
            let new_offset = (frac_x * duration_us as f32).round() as i64;
            let new_value = speed_value_at_y(frac_y);
            let Some(timeline_now) = graph_move_store.state.timeline.get() else {
                return;
            };
            let Some(clip_now) = timeline_now
                .tracks
                .iter()
                .find_map(|t| t.clip_by_id(clip_id))
            else {
                return;
            };
            let Some(index) = speed_key_index(clip_now, drag_offset) else {
                return;
            };
            let old_easing = clip_now.keyframes.keyframes[index].easing;
            graph_move_store.dispatch_edit_labeled(
                "Speed key",
                EditCommand::UpdateKeyframe {
                    clip_id,
                    index,
                    keyframe: miniter_domain::Keyframe {
                        param: "speed".to_string(),
                        offset: MediaDuration::from_micros(new_offset),
                        value: new_value,
                        easing: old_easing,
                    },
                },
            );
            *graph_move_store.state.speed_drag.borrow_mut() = Some((clip_id, new_offset));
            graph_move_store
                .state
                .speed_selected_offset
                .set(Some(new_offset));
        })
        .on_pointer_up(move |_| {
            *graph_up_store.state.speed_drag.borrow_mut() = None;
        }))
    .child(repose_canvas::Canvas(
        Modifier::new().fill_max_size(),
        move |scope: &mut repose_canvas::DrawScope| {
            *graph_draw_store.state.speed_graph_px.borrow_mut() =
                (scope.size.width, scope.size.height);
            draw_speed_graph(
                scope,
                &draw_clip_canvas,
                duration_us,
                start_us,
                playhead,
                selected_offset,
            );
        },
    ));
    rows.push(graph);
    rows.push(v_spacer(4.0));
    rows.push(
        Text("Drag points to retime. Click empty graph to add a key.")
            .size(th.typography.body_small)
            .color(th.on_surface_variant),
    );
    rows.push(v_spacer(10.0));

    let mut preset_row: Vec<View> = Vec::new();
    for (label, value) in [
        ("0.25x slow-mo", 0.25f64),
        ("0.5x", 0.5),
        ("1x normal", 1.0),
        ("2x", 2.0),
        ("4x", 4.0),
    ] {
        let store_btn = store.clone();
        let key_indices: Vec<usize> = speed_keys.iter().map(|(i, _, _)| *i).collect();
        preset_row.push(material3::TextButton(
            Modifier::new(),
            move || {
                let mut cmds: Vec<EditCommand> = Vec::new();
                let mut desc = key_indices.clone();
                desc.sort_unstable_by(|a, b| b.cmp(a));
                for idx in desc {
                    cmds.push(EditCommand::RemoveKeyframe {
                        clip_id,
                        index: idx,
                    });
                }
                cmds.push(EditCommand::SetClipSpeed {
                    clip_id,
                    speed: value,
                });
                crate::views::timeline::geometry::dispatch_batch(&store_btn, "Speed preset", cmds);
            },
            Default::default(),
            move || Text(label.to_string()).size(th.typography.label_small),
        ));
    }
    rows.push(
        FlowRow(
            Modifier::new().fill_max_width(),
            repose_ui::FlowRowConfig::default(),
        )
        .child(preset_row),
    );

    let remove_enabled = selected_offset
        .map(|off| speed_key_index(&clip, off).is_some())
        .unwrap_or(false);
    rows.push(
        FlowRow(
            Modifier::new().fill_max_width(),
            repose_ui::FlowRowConfig::default(),
        )
        .child(vec![
            material3::TextButton(
                Modifier::new(),
                {
                    let store = store.clone();
                    move || {
                        let Some(off) = store.state.speed_selected_offset.get() else {
                            return;
                        };
                        let Some(tl) = store.state.timeline.get() else {
                            return;
                        };
                        let Some(c) = tl.tracks.iter().find_map(|t| t.clip_by_id(clip_id)) else {
                            return;
                        };
                        if let Some(index) = speed_key_index(c, off) {
                            store.dispatch_edit(EditCommand::RemoveKeyframe { clip_id, index });
                            store.state.speed_selected_offset.set(None);
                        }
                    }
                },
                material3::ButtonConfig {
                    enabled: remove_enabled,
                    ..Default::default()
                },
                || {
                    Row(Modifier::new().align_items(repose_core::AlignItems::CENTER)).child((
                        Icon(Icons::close).size(Sp(14.0)),
                        h_spacer(4.0),
                        Text("Remove key").size(th.typography.label_small),
                    ))
                },
            ),
            material3::TextButton(
                Modifier::new(),
                {
                    let store = store.clone();
                    let clip_for_key = clip.clone();
                    move || {
                        let local = (store.state.playhead.get().0 - start_us).clamp(0, duration_us);
                        let evaluated = clip_for_key
                            .keyframes
                            .evaluate("speed", MediaDuration::from_micros(local))
                            .unwrap_or(clip_for_key.speed as f32);
                        store.dispatch_edit(EditCommand::AddKeyframe {
                            clip_id,
                            keyframe: miniter_domain::Keyframe {
                                param: "speed".to_string(),
                                offset: MediaDuration::from_micros(local),
                                value: evaluated.clamp(0.0625, 16.0),
                                easing: Default::default(),
                            },
                        });
                        store.state.speed_selected_offset.set(Some(local));
                    }
                },
                Default::default(),
                || {
                    Row(Modifier::new().align_items(repose_core::AlignItems::CENTER)).child((
                        Icon(Icons::diamond).size(Sp(14.0)),
                        h_spacer(4.0),
                        Text("Key at playhead").size(th.typography.label_small),
                    ))
                },
            ),
        ]),
    );

    if speed_keys.is_empty() {
        rows.push(v_spacer(6.0));
        rows.push(
            Row(Modifier::new()
                .fill_max_width()
                .align_items(repose_core::AlignItems::CENTER))
            .child(vec![
                Text("Base speed")
                    .size(th.typography.body_small)
                    .color(th.on_surface_variant),
                h_spacer(8.0),
                material3::Slider(
                    base_speed,
                    (0.1, 4.0),
                    Some(0.05),
                    {
                        let store = store.clone();
                        move |v| {
                            store.dispatch_edit_labeled(
                                "Speed",
                                EditCommand::SetClipSpeed {
                                    clip_id,
                                    speed: v as f64,
                                },
                            );
                        }
                    },
                    material3::SliderConfig {
                        modifier: Modifier::new().flex_grow(1.0),
                        ..Default::default()
                    },
                ),
                h_spacer(8.0),
                Text(format!("{base_speed:.2}x"))
                    .size(th.typography.body_small)
                    .color(th.on_surface),
            ]),
        );
    }

    if !speed_keys.is_empty() {
        rows.push(v_spacer(10.0));
        rows.push(
            Text("Speed keys")
                .size(th.typography.label_large)
                .color(th.on_surface),
        );
        rows.push(v_spacer(4.0));
        for (_, offset_us, value) in &speed_keys {
            let at_us = start_us + *offset_us;
            let selected = selected_offset == Some(*offset_us);
            let store_row = store.clone();
            rows.push(
                Row(Modifier::new()
                    .fill_max_width()
                    .height(Dp(26.0))
                    .padding_values(repose_core::PaddingValues {
                        left: Dp(6.0),
                        right: Dp(6.0),
                        top: Dp(2.0),
                        bottom: Dp(2.0),
                    })
                    .background(if selected {
                        th.primary_container
                    } else {
                        th.surface_container_highest.with_alpha(80)
                    })
                    .clip_rounded(Dp(4.0))
                    .align_items(repose_core::AlignItems::CENTER)
                    .clickable()
                    .on_pointer_down(move |_| {
                        store_row.state.playhead.set(Timestamp(at_us));
                        store_row.dispatch_playback(PlaybackCommand::Seek {
                            timestamp: Timestamp(at_us),
                        });
                    }))
                .child(vec![
                    Icon(Icons::diamond).size(Sp(12.0)).color(th.primary),
                    h_spacer(6.0),
                    Text(super::timeline::geometry::format_ruler_time(at_us))
                        .size(th.typography.body_small)
                        .color(th.primary),
                    h_spacer(8.0),
                    Text(format!("{value:.2}x"))
                        .size(th.typography.body_small)
                        .color(th.on_surface),
                ]),
            );
            rows.push(v_spacer(3.0));
        }
    }

    PanelSurface(ScrollArea(
        Modifier::new().fill_max_size(),
        remember_scroll_state("speed_scroll"),
        Column(Modifier::new().fill_max_width().padding(Dp(12.0))).child(rows),
    ))
}

fn speed_keys_nearest(
    clip: &Clip,
    pos: repose_core::Vec2,
    w: f32,
    h: f32,
    duration_us: i64,
) -> Option<(usize, i64)> {
    let (x0, y0, x1, y1) = speed_plot_rect(w, h);
    let mut best: Option<(f32, usize, i64)> = None;
    for (index, key) in clip
        .keyframes
        .keyframes
        .iter()
        .enumerate()
        .filter(|(_, k)| k.param == "speed")
    {
        let kx = x0 + (key.offset.as_micros() as f32 / duration_us as f32) * (x1 - x0);
        let ky = y1 - frac_y_for_speed(key.value) * (y1 - y0);
        let dist = ((pos.x - kx).powi(2) + (pos.y - ky).powi(2)).sqrt();
        if dist <= 22.0 && best.as_ref().map(|(d, _, _)| dist < *d).unwrap_or(true) {
            best = Some((dist, index, key.offset.as_micros()));
        }
    }
    best.map(|(_, i, o)| (i, o))
}

fn easing_bezier(e: miniter_domain::Easing) -> (f32, f32, f32, f32) {
    match e {
        miniter_domain::Easing::Bezier { x1, y1, x2, y2 } => (x1, y1, x2, y2),
        miniter_domain::Easing::Linear => (0.0, 0.0, 1.0, 1.0),
        miniter_domain::Easing::EaseIn => (0.42, 0.0, 1.0, 1.0),
        miniter_domain::Easing::EaseOut => (0.0, 0.0, 0.58, 1.0),
        _ => (0.42, 0.0, 0.58, 1.0),
    }
}

fn draw_curve_graph(
    scope: &mut repose_canvas::DrawScope,
    clip: &Clip,
    param: &str,
    duration_us: i64,
    lo: f32,
    hi: f32,
    playhead_local: i64,
    selected_offset: Option<i64>,
) {
    let w = scope.size.width;
    let h = scope.size.height;
    let (x0, y0, x1, y1) = speed_plot_rect(w, h);
    let th = theme();
    for f in [0.0f32, 0.5, 1.0] {
        let y = y1 - f * (y1 - y0);
        scope.draw_line(
            repose_core::Vec2 { x: x0, y },
            repose_core::Vec2 { x: x1, y },
            th.outline_variant,
            repose_core::Px(1.0),
            repose_core::StrokeCap::Round,
        );
        let v = lo + f * (hi - lo);
        let label = if v.abs() >= 100.0 {
            format!("{v:.0}")
        } else if v.abs() >= 10.0 {
            format!("{v:.1}")
        } else {
            format!("{v:.2}")
        };
        scope.draw_text(
            label,
            repose_core::Vec2 { x: 2.0, y: y - 8.0 },
            th.on_surface_variant,
            repose_core::Px(20.0),
        );
    }
    let to_px = |offset_us: i64, value: f32| -> repose_core::Vec2 {
        let frac_v = if hi > lo {
            ((value - lo) / (hi - lo)).clamp(0.0, 1.0)
        } else {
            0.5
        };
        repose_core::Vec2 {
            x: x0 + (offset_us as f32 / duration_us.max(1) as f32) * (x1 - x0),
            y: y1 - frac_v * (y1 - y0),
        }
    };
    let value_at = |t_us: i64| -> f32 {
        clip.keyframes
            .evaluate(param, MediaDuration::from_micros(t_us))
            .unwrap_or(lo)
            .clamp(lo, hi)
    };
    let steps = 48;
    let mut prev = to_px(0, value_at(0));
    for i in 1..=steps {
        let t = (duration_us as f32 * i as f32 / steps as f32).round() as i64;
        let p = to_px(t, value_at(t));
        scope.draw_line(
            prev,
            p,
            th.primary,
            repose_core::Px(3.0),
            repose_core::StrokeCap::Round,
        );
        prev = p;
    }
    for key in clip.keyframes.keyframes.iter().filter(|k| k.param == param) {
        let center = to_px(key.offset.as_micros(), key.value);
        scope.draw_circle(center, 7.0, th.primary);
        scope.draw_circle_stroke(center, 7.0, th.on_primary, repose_core::Px(2.5));
    }
    if let Some(sel) = selected_offset {
        let keys: Vec<&miniter_domain::Keyframe> = clip
            .keyframes
            .keyframes
            .iter()
            .filter(|k| k.param == param)
            .collect();
        if let Some(pos) = keys.iter().position(|k| k.offset.as_micros() == sel) {
            let handle =
                |a: &miniter_domain::Keyframe, b: &miniter_domain::Keyframe, cx: f32, cy: f32| {
                    let pa = to_px(a.offset.as_micros(), a.value);
                    let pb = to_px(b.offset.as_micros(), b.value);
                    repose_core::Vec2 {
                        x: pa.x + (pb.x - pa.x) * cx,
                        y: pa.y + (pb.y - pa.y) * cy,
                    }
                };
            if pos + 1 < keys.len() {
                let (cx1, cy1, _, _) = easing_bezier(keys[pos].easing);
                let h = handle(keys[pos], keys[pos + 1], cx1, cy1);
                let a = to_px(keys[pos].offset.as_micros(), keys[pos].value);
                scope.draw_line(
                    a,
                    h,
                    th.on_surface_variant,
                    repose_core::Px(2.0),
                    repose_core::StrokeCap::Round,
                );
                scope.draw_circle(h, 5.0, th.primary);
                scope.draw_circle_stroke(h, 5.0, th.on_primary, repose_core::Px(2.0));
            }
            if pos > 0 {
                let (a, b) = (keys[pos - 1], keys[pos]);
                let (_, _, cx2, cy2) = easing_bezier(a.easing);
                let h = handle(a, b, cx2, cy2);
                let bp = to_px(b.offset.as_micros(), b.value);
                scope.draw_line(
                    bp,
                    h,
                    th.on_surface_variant,
                    repose_core::Px(2.0),
                    repose_core::StrokeCap::Round,
                );
                scope.draw_circle(h, 5.0, th.primary);
                scope.draw_circle_stroke(h, 5.0, th.on_primary, repose_core::Px(2.0));
            }
        }
    }
    if playhead_local >= 0 && playhead_local <= duration_us {
        let x = x0 + (playhead_local as f32 / duration_us.max(1) as f32) * (x1 - x0);
        scope.draw_line(
            repose_core::Vec2 { x, y: y0 },
            repose_core::Vec2 { x, y: y1 },
            colors::PLAYHEAD,
            repose_core::Px(2.0),
            repose_core::StrokeCap::Round,
        );
    }
}

fn draw_speed_graph(
    scope: &mut repose_canvas::DrawScope,
    clip: &Clip,
    duration_us: i64,
    start_us: i64,
    playhead_us: i64,
    selected_offset: Option<i64>,
) {
    let w = scope.size.width;
    let h = scope.size.height;
    let (x0, y0, x1, y1) = speed_plot_rect(w, h);
    let th = theme();
    let grid = th.outline_variant;
    let label_color = th.on_surface_variant;

    let mut last_label_y = f32::NEG_INFINITY;
    for speed in [0.25f32, 0.5, 1.0, 2.0, 4.0, 8.0] {
        let y = y1 - frac_y_for_speed(speed) * (y1 - y0);
        scope.draw_line(
            repose_core::Vec2 { x: x0, y },
            repose_core::Vec2 { x: x1, y },
            grid,
            repose_core::Px(1.0),
            repose_core::StrokeCap::Round,
        );
        if (y - last_label_y).abs() >= 24.0 {
            scope.draw_text(
                format!("{speed}"),
                repose_core::Vec2 { x: 2.0, y: y - 8.0 },
                label_color,
                repose_core::Px(20.0),
            );
            last_label_y = y;
        }
    }

    let to_px = |offset_us: i64, value: f32| -> repose_core::Vec2 {
        repose_core::Vec2 {
            x: x0 + (offset_us as f32 / duration_us.max(1) as f32) * (x1 - x0),
            y: y1 - frac_y_for_speed(value) * (y1 - y0),
        }
    };
    let speed_at = |t_us: i64| -> f32 {
        clip.keyframes
            .evaluate("speed", MediaDuration::from_micros(t_us))
            .unwrap_or(clip.speed as f32)
            .clamp(0.0625, 16.0)
    };

    let steps = 72;
    let mut prev = to_px(0, speed_at(0));
    for i in 1..=steps {
        let t = (duration_us as f32 * i as f32 / steps as f32).round() as i64;
        let p = to_px(t, speed_at(t));
        scope.draw_line(
            prev,
            p,
            th.primary,
            repose_core::Px(3.0),
            repose_core::StrokeCap::Round,
        );
        prev = p;
    }

    for key in clip
        .keyframes
        .keyframes
        .iter()
        .filter(|k| k.param == "speed")
    {
        let center = to_px(key.offset.as_micros(), key.value);
        let selected = selected_offset == Some(key.offset.as_micros());
        let radius = if selected { 9.0 } else { 7.0 };
        scope.draw_circle(center, radius, th.primary);
        scope.draw_circle_stroke(center, radius, th.on_primary, repose_core::Px(2.5));
    }

    let local = playhead_us - start_us;
    if local >= 0 && local <= duration_us {
        let x = x0 + (local as f32 / duration_us.max(1) as f32) * (x1 - x0);
        scope.draw_line(
            repose_core::Vec2 { x, y: y0 },
            repose_core::Vec2 { x, y: y1 },
            colors::PLAYHEAD,
            repose_core::Px(2.0),
            repose_core::StrokeCap::Round,
        );
    }
}

fn sounds_panel_content(store: Rc<Store>) -> View {
    let th = theme();
    let assets: Vec<snapshort_usecases::Asset> = store
        .state
        .assets
        .get()
        .into_iter()
        .filter(|a| matches!(a.asset_type, snapshort_usecases::AssetType::Audio))
        .collect();

    if !store.state.sounds_requested.get() {
        store.state.sounds_requested.set(true);
        store.run_engine_command("sounds.list", serde_json::json!({}));
    }
    let downloaded = store.state.sounds_downloaded.get();

    let mut rows: Vec<View> = Vec::new();
    if assets.is_empty() {
        rows.push(
            Text("No sounds yet - import audio and it lands on this shelf, or download from the catalogue below.")
                .size(th.typography.body_small)
                .color(th.on_surface_variant),
        );
        rows.push(v_spacer(8.0));
    } else {
        rows.push(
            Text("Mine \u{2014} your imported audio. + adds at the playhead.")
                .size(th.typography.body_small)
                .color(th.on_surface_variant),
        );
        rows.push(v_spacer(8.0));
    }

    for asset in &assets {
        let duration_text = asset
            .media_info
            .as_ref()
            .map(|m| super::timeline::geometry::format_ruler_time((m.duration_ms * 1000) as i64))
            .unwrap_or_else(|| "unknown".to_string());
        let waveform = asset.media_info.as_ref().and_then(|m| m.waveform.clone());
        let asset_id = asset.id;
        let store_row = store.clone();
        let store_add = store.clone();
        let asset_add = asset.clone();
        let store_del = store.clone();
        rows.push(
            Row(Modifier::new()
                .fill_max_width()
                .height(Dp(44.0))
                .padding_values(repose_core::PaddingValues {
                    left: Dp(8.0),
                    right: Dp(4.0),
                    top: Dp(4.0),
                    bottom: Dp(4.0),
                })
                .background(th.surface_container_highest.with_alpha(120))
                .clip_rounded(Dp(6.0))
                .align_items(repose_core::AlignItems::CENTER)
                .clickable()
                .on_pointer_down(move |_| {
                    store_row.state.selected_asset_id.set(Some(asset_id));
                }))
            .child(vec![
                Icon(Icons::music_note)
                    .size(Sp(18.0))
                    .color(colors::AUDIO_TRACK),
                h_spacer(8.0),
                Column(Modifier::new().width(Dp(90.0))).child((
                    Text(asset.name.clone())
                        .size(th.typography.body_small)
                        .color(th.on_surface)
                        .single_line()
                        .overflow_ellipsize(),
                    Text(duration_text)
                        .size(th.typography.label_small)
                        .color(th.on_surface_variant),
                )),
                h_spacer(8.0),
                Box(Modifier::new().flex_grow(1.0).height(Dp(28.0))).child(
                    snapshort_ui_core::audio_waveform(
                        120.0,
                        28.0,
                        waveform.as_deref(),
                        colors::AUDIO_TRACK,
                    ),
                ),
                material3::IconButton(
                    Icon(Icons::add).size(Sp(18.0)).color(th.primary),
                    move || {
                        let playhead = store_add.state.playhead.get().0;
                        match clip_from_asset(&asset_add, playhead) {
                            Some(clip) => store_add.add_clip_to_preferred_track(clip),
                            None => store_add
                                .state
                                .status_msg
                                .set("Asset has no duration to add yet".into()),
                        }
                    },
                    Default::default(),
                ),
                material3::IconButton(
                    Icon(Icons::close)
                        .size(Sp(16.0))
                        .color(th.on_surface_variant),
                    move || {
                        store_del
                            .dispatch_asset(snapshort_usecases::AssetCommand::Delete { asset_id });
                    },
                    Default::default(),
                ),
            ]),
        );
        rows.push(v_spacer(4.0));
    }

    rows.push(v_spacer(14.0));
    rows.push(
        Text("Catalogue \u{2014} royalty-free sounds from Wikimedia Commons")
            .size(th.typography.label_large)
            .color(th.on_surface),
    );
    rows.push(v_spacer(4.0));
    rows.push(
        Text("Downloaded once, then re-usable from your shelf. Licence and creator on each row.")
            .size(th.typography.body_small)
            .color(th.on_surface_variant),
    );
    rows.push(v_spacer(8.0));

    for entry in snapshort_usecases::SOUNDS {
        let is_downloaded = downloaded.iter().any(|d| d == entry.id);
        let store_add = store.clone();
        let entry_id = entry.id.to_string();
        let license_line = if entry.credit.is_empty() {
            entry.license.to_string()
        } else {
            format!("{} \u{00b7} {}", entry.license, entry.credit)
        };
        rows.push(
            Row(Modifier::new()
                .fill_max_width()
                .padding_values(repose_core::PaddingValues {
                    left: Dp(8.0),
                    right: Dp(4.0),
                    top: Dp(4.0),
                    bottom: Dp(4.0),
                })
                .background(th.surface_container_highest.with_alpha(120))
                .clip_rounded(Dp(6.0))
                .align_items(repose_core::AlignItems::CENTER))
            .child(vec![
                Icon(Icons::music_note)
                    .size(Sp(18.0))
                    .color(colors::AUDIO_TRACK),
                h_spacer(8.0),
                Column(Modifier::new().flex_grow(1.0)).child((
                    Text(entry.name)
                        .size(th.typography.body_small)
                        .color(th.on_surface)
                        .single_line()
                        .overflow_ellipsize(),
                    Text(format!(
                        "{} \u{00b7} {} KB \u{00b7} {}",
                        entry.category,
                        entry.size_bytes / 1024,
                        license_line
                    ))
                    .size(th.typography.label_small)
                    .color(th.on_surface_variant)
                    .single_line()
                    .overflow_ellipsize(),
                )),
                h_spacer(8.0),
                material3::TextButton(
                    Modifier::new(),
                    move || {
                        let playhead_us = store_add.state.playhead.get().0;
                        store_add.run_engine_command(
                            "sounds.add",
                            serde_json::json!({
                                "id": entry_id,
                                "start": { "us": playhead_us },
                            }),
                        );
                    },
                    Default::default(),
                    move || {
                        Text(if is_downloaded {
                            "Add at playhead"
                        } else {
                            "Download + add"
                        })
                        .size(th.typography.label_small)
                    },
                ),
            ]),
        );
        rows.push(v_spacer(4.0));
    }

    PanelSurface(ScrollArea(
        Modifier::new().fill_max_size(),
        remember_scroll_state("sounds_scroll"),
        Column(Modifier::new().fill_max_width().padding(Dp(12.0))).child(rows),
    ))
}

fn shape_presets() -> Vec<(&'static str, ShapeStyle)> {
    let styled = |kind: ShapeKind, fill: &str| ShapeStyle {
        kind,
        fill_color: fill.to_string(),
        width: 0.35,
        ..ShapeStyle::default()
    };
    vec![
        ("Square", styled(ShapeKind::Square, "FF3B82F6")),
        ("Circle", styled(ShapeKind::Circle, "FFFF5A76")),
        ("Triangle", styled(ShapeKind::Triangle, "FF00C853")),
        (
            "Parallelogram",
            styled(ShapeKind::Parallelogram, "FFFF8800"),
        ),
        ("Trapezoid", styled(ShapeKind::Trapezoid, "FF8B5CF6")),
        (
            "Line",
            ShapeStyle {
                kind: ShapeKind::Line,
                fill_color: "FFFFFFFF".to_string(),
                stroke_color: Some("FFFFFFFF".to_string()),
                stroke_width: 0.02,
                width: 0.5,
                ..ShapeStyle::default()
            },
        ),
        ("Arrow", styled(ShapeKind::Arrow, "FF00E5FF")),
        (
            "Polygon",
            ShapeStyle {
                kind: ShapeKind::Polygon,
                sides: 6,
                gradient_end: Some("FFFF8800".to_string()),
                gradient_angle: 45.0,
                ..styled(ShapeKind::Polygon, "FFFFD75E")
            },
        ),
        ("Star", styled(ShapeKind::Star, "FFFFD75E")),
        ("Heart", styled(ShapeKind::Heart, "FFFF5A76")),
    ]
}

fn draw_shape_mini(scope: &mut repose_canvas::DrawScope, kind: ShapeKind, fill_hex: &str) {
    let s = fill_hex.trim().trim_start_matches('#');
    let color = if s.len() == 8 {
        u32::from_str_radix(s, 16)
            .ok()
            .map(|v| {
                repose_core::Color(
                    ((v >> 16) & 0xFF) as u8,
                    ((v >> 8) & 0xFF) as u8,
                    (v & 0xFF) as u8,
                    ((v >> 24) & 0xFF) as u8,
                )
            })
            .unwrap_or(repose_core::Color(255, 255, 255, 255))
    } else {
        repose_core::Color(255, 255, 255, 255)
    };
    let w = scope.size.width;
    let h = scope.size.height;
    let cx = w / 2.0;
    let cy = h / 2.0;
    let r = (w.min(h) / 2.0 - 3.0).max(4.0);
    let v = |x: f32, y: f32| repose_core::Vec2 {
        x: cx + x,
        y: cy + y,
    };
    match kind {
        ShapeKind::Square => scope.draw_rect(
            repose_core::Rect {
                x: cx - r,
                y: cy - r,
                w: r * 2.0,
                h: r * 2.0,
            },
            color,
            repose_core::Px(2.0),
        ),
        ShapeKind::Circle => scope.draw_circle(repose_core::Vec2 { x: cx, y: cy }, r, color),
        ShapeKind::Line => scope.draw_line(
            v(-r, 0.0),
            v(r, 0.0),
            color,
            repose_core::Px(4.0),
            repose_core::StrokeCap::Round,
        ),
        ShapeKind::Triangle => {
            let pts = vec![v(0.0, -r), v(-r, r), v(r, r), v(0.0, -r)];
            scope.draw_line_path(
                pts,
                repose_core::Brush::Solid(color),
                repose_core::Px(3.0),
                repose_core::StrokeCap::Round,
                repose_core::StrokeJoin::Round,
            );
        }
        ShapeKind::Parallelogram => {
            let lean = r * 0.5;
            let pts = vec![
                v(-r + lean, -r),
                v(r, -r),
                v(r - lean, r),
                v(-r, r),
                v(-r + lean, -r),
            ];
            scope.draw_line_path(
                pts,
                repose_core::Brush::Solid(color),
                repose_core::Px(3.0),
                repose_core::StrokeCap::Round,
                repose_core::StrokeJoin::Round,
            );
        }
        ShapeKind::Trapezoid => {
            let tw = r * 0.55;
            let pts = vec![v(-tw, -r), v(tw, -r), v(r, r), v(-r, r), v(-tw, -r)];
            scope.draw_line_path(
                pts,
                repose_core::Brush::Solid(color),
                repose_core::Px(3.0),
                repose_core::StrokeCap::Round,
                repose_core::StrokeJoin::Round,
            );
        }
        ShapeKind::Arrow => {
            let pts = vec![
                v(-r, -r * 0.25),
                v(r * 0.3, -r * 0.25),
                v(r * 0.3, -r * 0.7),
                v(r, 0.0),
                v(r * 0.3, r * 0.7),
                v(r * 0.3, r * 0.25),
                v(-r, r * 0.25),
                v(-r, -r * 0.25),
            ];
            scope.draw_line_path(
                pts,
                repose_core::Brush::Solid(color),
                repose_core::Px(3.0),
                repose_core::StrokeCap::Round,
                repose_core::StrokeJoin::Round,
            );
        }
        ShapeKind::Polygon => {
            let mut pts: Vec<repose_core::Vec2> = (0..=6)
                .map(|i| {
                    let a =
                        -std::f32::consts::FRAC_PI_2 + std::f32::consts::TAU * (i % 6) as f32 / 6.0;
                    v(a.cos() * r, a.sin() * r)
                })
                .collect();
            pts.push(pts[0]);
            scope.draw_line_path(
                pts,
                repose_core::Brush::Solid(color),
                repose_core::Px(3.0),
                repose_core::StrokeCap::Round,
                repose_core::StrokeJoin::Round,
            );
        }
        ShapeKind::Star => {
            let mut pts: Vec<repose_core::Vec2> = Vec::new();
            for i in 0..10 {
                let rad = if i % 2 == 0 { r } else { r * 0.5 };
                let a = -std::f32::consts::FRAC_PI_2
                    + std::f32::consts::TAU * (i / 2) as f32 / 5.0
                    + if i % 2 == 0 {
                        0.0
                    } else {
                        std::f32::consts::PI / 5.0
                    };
                pts.push(v(a.cos() * rad, a.sin() * rad));
            }
            pts.push(pts[0]);
            scope.draw_line_path(
                pts,
                repose_core::Brush::Solid(color),
                repose_core::Px(3.0),
                repose_core::StrokeCap::Round,
                repose_core::StrokeJoin::Round,
            );
        }
        ShapeKind::Heart => {
            let mut pts: Vec<repose_core::Vec2> = Vec::new();
            for i in 0..=32 {
                let t = std::f32::consts::TAU * i as f32 / 32.0;
                let x = 16.0 * t.sin().powi(3);
                let y = 13.0 * t.cos()
                    - 5.0 * (2.0 * t).cos()
                    - 2.0 * (3.0 * t).cos()
                    - (4.0 * t).cos();
                pts.push(v(x / 32.0 * r * 2.0, -y / 29.0 * r * 2.0));
            }
            scope.draw_line_path(
                pts,
                repose_core::Brush::Solid(color),
                repose_core::Px(3.0),
                repose_core::StrokeCap::Round,
                repose_core::StrokeJoin::Round,
            );
        }
        _ => {}
    }
}

fn sticker_presets() -> Vec<(&'static str, &'static str, DomainTextStyle)> {
    let base = DomainTextStyle::default();
    let styled = |color: &str, size: f32, bg: Option<&str>| DomainTextStyle {
        font_size: size,
        bold: true,
        color: color.to_string(),
        background_color: bg.map(str::to_string),
        alignment: TextAlignment::Center,
        position_x: 0.5,
        position_y: 0.5,
        shadow: true,
        ..base.clone()
    };
    vec![
        ("Star", "\u{2605}", styled("FFFFD75E", 56.0, None)),
        ("Heart", "\u{2665}", styled("FFFF5A76", 52.0, None)),
        (
            "Bolt",
            "\u{26A1}",
            styled("FFFFFF00", 52.0, Some("99000000")),
        ),
        ("Sun", "\u{2600}", styled("FFFFB020", 52.0, None)),
        (
            "Check",
            "\u{2713}",
            styled("FF7BD88F", 52.0, Some("99000000")),
        ),
        (
            "Cross",
            "\u{2717}",
            styled("FFFF6B6B", 52.0, Some("99000000")),
        ),
        ("Circle", "\u{25CF}", styled("FF4C9AFF", 48.0, None)),
        ("Diamond", "\u{25C6}", styled("FFB28DFF", 48.0, None)),
        ("Square", "\u{25A0}", styled("FF6FE3B4", 48.0, None)),
        ("Triangle", "\u{25B2}", styled("FFFFB020", 48.0, None)),
        (
            "Plus",
            "\u{271A}",
            styled("FFFFFFFF", 52.0, Some("99000000")),
        ),
        ("Half Moon", "\u{25D0}", styled("FF9AD1FF", 48.0, None)),
        ("Fire", "\u{1F525}", styled("FFFFFFFF", 52.0, None)),
        ("Rocket", "\u{1F680}", styled("FFFFFFFF", 52.0, None)),
    ]
}

fn stickers_panel_content(store: Rc<Store>) -> View {
    let th = theme();
    let mut rows: Vec<View> = Vec::new();
    rows.push(
        Text("Click a sticker to add it at the playhead. restyle it in the Inspector or Captions panel.")
            .size(th.typography.body_small)
            .color(th.on_surface_variant),
    );
    rows.push(v_spacer(10.0));

    let mut cards: Vec<View> = Vec::new();
    for (name, glyph, style) in sticker_presets() {
        let store_card = store.clone();
        cards.push(
            Box(Modifier::new()
                .width(Dp(104.0))
                .height(Dp(84.0))
                .background(th.surface_container_highest.with_alpha(160))
                .border(Dp(1.0), th.outline_variant, Dp(6.0))
                .clip_rounded(Dp(6.0))
                .clickable()
                .on_pointer_down(move |_| {
                    store_card.add_text_clip_with_style(style.clone(), glyph);
                }))
            .child(
                Column(
                    Modifier::new()
                        .fill_max_size()
                        .align_items(repose_core::AlignItems::CENTER)
                        .justify_content(repose_core::AlignContent::CENTER)
                        .gap(Dp(4.0)),
                )
                .child((
                    Text(glyph).size(Sp(28.0)).color(th.on_surface),
                    Text(name)
                        .size(th.typography.label_small)
                        .color(th.on_surface_variant),
                )),
            ),
        );
    }
    rows.push(
        FlowRow(
            Modifier::new().fill_max_width(),
            repose_ui::FlowRowConfig::default(),
        )
        .child(cards),
    );

    rows.push(v_spacer(16.0));
    rows.push(
        Text("Shapes")
            .size(th.typography.title_small)
            .color(th.primary),
    );
    rows.push(v_spacer(6.0));
    let mut shape_cards: Vec<View> = Vec::new();
    for (name, style) in shape_presets() {
        let store_card = store.clone();
        let kind = style.kind;
        let fill_hex = style.fill_color.clone();
        shape_cards.push(
            Box(Modifier::new()
                .width(Dp(104.0))
                .height(Dp(84.0))
                .background(th.surface_container_highest.with_alpha(160))
                .border(Dp(1.0), th.outline_variant, Dp(6.0))
                .clip_rounded(Dp(6.0))
                .clickable()
                .on_pointer_down(move |_| {
                    store_card.add_shape_clip_with_style(style.clone());
                }))
            .child(
                Column(
                    Modifier::new()
                        .fill_max_size()
                        .align_items(repose_core::AlignItems::CENTER)
                        .justify_content(repose_core::AlignContent::CENTER)
                        .gap(Dp(4.0)),
                )
                .child((
                    repose_canvas::Canvas(
                        Modifier::new().width(Dp(56.0)).height(Dp(40.0)),
                        move |scope: &mut repose_canvas::DrawScope| {
                            draw_shape_mini(scope, kind, &fill_hex);
                        },
                    ),
                    Text(name)
                        .size(th.typography.label_small)
                        .color(th.on_surface_variant),
                )),
            ),
        );
    }
    rows.push(
        FlowRow(
            Modifier::new().fill_max_width(),
            repose_ui::FlowRowConfig::default(),
        )
        .child(shape_cards),
    );

    PanelSurface(ScrollArea(
        Modifier::new().fill_max_size(),
        remember_scroll_state("stickers_scroll"),
        Column(Modifier::new().fill_max_width().padding(Dp(12.0))).child(rows),
    ))
}

fn templates_panel_content(store: Rc<Store>) -> View {
    let th = theme();
    if !store.state.templates_requested.get() {
        store.state.templates_requested.set(true);
        store.run_engine_command("template.list", serde_json::json!({}));
    }
    let names = store.state.templates.get();
    let dirty = store.state.project_dirty.get();

    let mut rows: Vec<View> = Vec::new();
    rows.push(
        Text("Save the current project setup as a template, then instantiate it anytime as a new project.")
            .size(th.typography.body_small)
            .color(th.on_surface_variant),
    );
    rows.push(v_spacer(10.0));

    const NAME_FIELD_KEY: u64 = 0x54454D50;
    let name_state = get_textfield_state(NAME_FIELD_KEY).unwrap_or_else(|| {
        let st = Rc::new(RefCell::new(TextFieldState::new()));
        set_textfield_state(NAME_FIELD_KEY, st.clone());
        st
    });
    let store_save = store.clone();
    let name_for_save = name_state.clone();
    rows.push(BasicTextField(
        name_state,
        Modifier::new()
            .fill_max_width()
            .height(Dp(32.0))
            .background(th.surface_variant.with_alpha(80))
            .border(Dp(1.0), th.outline, Dp(6.0))
            .padding(Dp(6.0)),
        "Template name…",
        TextFieldConfig::default(),
    ));
    rows.push(v_spacer(6.0));
    rows.push(
        Row(Modifier::new()
            .fill_max_width()
            .align_items(repose_core::AlignItems::CENTER))
        .child(vec![
            Box(Modifier::new().flex_grow(1.0)),
            material3::TextButton(
                Modifier::new(),
                {
                    let store = store.clone();
                    move || {
                        let name = name_for_save.borrow().text.trim().to_string();
                        if name.is_empty() {
                            store.state.status_msg.set("Name the template first".into());
                            return;
                        }
                        store.run_engine_command(
                            "template.save",
                            serde_json::json!({ "name": name }),
                        );
                    }
                },
                Default::default(),
                || {
                    Row(Modifier::new().align_items(repose_core::AlignItems::CENTER)).child((
                        Icon(Icons::bookmark_add).size(Sp(16.0)),
                        h_spacer(4.0),
                        Text("Save template").size(th.typography.label_small),
                    ))
                },
            ),
        ]),
    );
    rows.push(v_spacer(12.0));

    if names.is_empty() {
        rows.push(
            Text("No templates yet — save the current project above.")
                .size(th.typography.body_small)
                .color(th.on_surface_variant),
        );
    } else {
        for name in &names {
            let store_use = store.clone();
            let store_del = store.clone();
            let arm_key = format!("tpl_arm:{name}");
            let armed = super::inspector::flag_get(&store, &arm_key);
            let name_use = name.clone();
            let name_del = name.clone();
            rows.push(
                Row(Modifier::new()
                    .fill_max_width()
                    .height(Dp(36.0))
                    .padding_values(repose_core::PaddingValues {
                        left: Dp(8.0),
                        right: Dp(4.0),
                        top: Dp(4.0),
                        bottom: Dp(4.0),
                    })
                    .background(th.surface_container_highest.with_alpha(120))
                    .clip_rounded(Dp(6.0))
                    .align_items(repose_core::AlignItems::CENTER))
                .child(vec![
                    Icon(Icons::bookmark_add)
                        .size(Sp(16.0))
                        .color(th.primary),
                    h_spacer(8.0),
                    Text(name.clone())
                        .size(th.typography.body_small)
                        .color(th.on_surface)
                        .single_line()
                        .overflow_ellipsize()
                        .modifier(Modifier::new().flex_grow(1.0)),
                    material3::TextButton(
                        Modifier::new(),
                        move || {
                            if dirty && !super::inspector::flag_get(&store_use, &arm_key) {
                                super::inspector::flag_set(&store_use, &arm_key, true);
                                store_use.state.status_msg.set(format!(
                                    "Click Use again to replace the current project with `{name_use}`"
                                ));
                                return;
                            }
                            super::inspector::flag_set(&store_use, &arm_key, false);
                            store_use.run_engine_command(
                                "template.instantiate",
                                serde_json::json!({ "name": name_use }),
                            );
                        },
                        Default::default(),
                        move || {
                            Text(if armed { "Replace?" } else { "Use" })
                                .size(th.typography.label_small)
                        },
                    ),
                    material3::IconButton(
                        Icon(Icons::close).size(Sp(16.0)).color(th.on_surface_variant),
                        move || {
                            store_del.run_engine_command(
                                "template.delete",
                                serde_json::json!({ "name": name_del }),
                            );
                        },
                        Default::default(),
                    ),
                ]),
            );
            rows.push(v_spacer(4.0));
        }
    }

    rows.push(v_spacer(6.0));
    rows.push(material3::TextButton(
        Modifier::new(),
        {
            let store = store.clone();
            move || store.run_engine_command("template.list", serde_json::json!({}))
        },
        Default::default(),
        || {
            Row(Modifier::new().align_items(repose_core::AlignItems::CENTER)).child((
                Icon(Icons::sync).size(Sp(14.0)),
                h_spacer(4.0),
                Text("Refresh list").size(th.typography.label_small),
            ))
        },
    ));

    PanelSurface(ScrollArea(
        Modifier::new().fill_max_size(),
        remember_scroll_state("templates_scroll"),
        Column(Modifier::new().fill_max_width().padding(Dp(12.0))).child(rows),
    ))
}

fn voiceover_panel_content(store: Rc<Store>) -> View {
    let th = theme();
    let voice_id = store.state.tts_voice.get();
    let pace = store.state.tts_pace.get();

    let mut rows: Vec<View> = Vec::new();
    rows.push(
        Text("Type a script, pick a built-in voice, and place the narration on the timeline at the playhead. [pause 1s] marks a pause. The formant voices are robotic by design - no download needed.")
            .size(th.typography.body_small)
            .color(th.on_surface_variant),
    );
    rows.push(v_spacer(10.0));

    rows.push(
        Text("Voice Cleanup")
            .size(th.typography.label_large)
            .color(th.on_surface),
    );
    rows.push(v_spacer(4.0));
    {
        let store_clean = store.clone();
        rows.push(
            Row(Modifier::new()
                .fill_max_width()
                .height(Dp(44.0))
                .padding_values(repose_core::PaddingValues {
                    left: Dp(10.0),
                    right: Dp(10.0),
                    top: Dp(4.0),
                    bottom: Dp(4.0),
                })
                .align_items(repose_core::AlignItems::CENTER)
                .background(th.surface_container_highest.with_alpha(120))
                .border(Dp(1.0), th.outline_variant, Dp(6.0))
                .clip_rounded(Dp(6.0))
                .cursor(repose_core::CursorIcon::Pointer)
                .clickable()
                .on_pointer_down(move |_| {
                    let Some(clip_id) = store_clean.state.selected_clip_id.get() else {
                        store_clean
                            .state
                            .status_msg
                            .set("Select a clip to clean up its voice".into());
                        return;
                    };
                    let mk = |filter: AudioFilter| EditCommand::AddAudioFilter {
                        clip_id,
                        filter,
                        index: None,
                    };
                    super::timeline::geometry::dispatch_batch(
                        &store_clean,
                        "Voice cleanup",
                        vec![
                            mk(AudioFilter::Denoise { amount: 0.5 }),
                            mk(AudioFilter::Equalizer {
                                preset: EqPreset::Voice,
                            }),
                            mk(AudioFilter::Normalize),
                            mk(AudioFilter::Compressor {
                                threshold: 0.5,
                                ratio: 4.0,
                            }),
                            mk(AudioFilter::Limiter { ceiling: 0.95 }),
                        ],
                    );
                }))
            .child(vec![
                Icon(Icons::auto_fix).size(Sp(18.0)).color(th.primary),
                h_spacer(8.0),
                Column(Modifier::new().flex_grow(1.0)).child((
                    Text("Clean Voice")
                        .size(th.typography.body_medium)
                        .color(th.on_surface),
                    Text("Denoise + voice EQ + loudness + punch + ceiling on the selected clip")
                        .size(Sp(10.0))
                        .color(th.on_surface_variant)
                        .single_line()
                        .overflow_ellipsize(),
                )),
            ]),
        );
    }
    rows.push(v_spacer(10.0));

    rows.push(
        Text("Voice")
            .size(th.typography.label_large)
            .color(th.on_surface),
    );
    rows.push(v_spacer(4.0));
    let mut voice_chips: Vec<View> = Vec::new();
    for v in snapshort_tts::voices_in(None) {
        let store_chip = store.clone();
        let chip_id = v.id.to_string();
        let active = voice_id == v.id;
        let label = if v.engine == "neural" && !v.installed {
            format!("{} \u{00b7} download", v.name)
        } else {
            v.name.to_string()
        };
        voice_chips.push(material3::TextButton(
            Modifier::new(),
            move || {
                store_chip.state.tts_voice.set(chip_id.clone());
            },
            Default::default(),
            move || {
                Text(if active {
                    format!("{label} \u{00b7} active")
                } else {
                    label.clone()
                })
                .size(th.typography.label_small)
            },
        ));
    }
    rows.push(
        FlowRow(
            Modifier::new().fill_max_width(),
            repose_ui::FlowRowConfig::default(),
        )
        .child(voice_chips),
    );
    rows.push(v_spacer(8.0));

    rows.push(
        Text("Pace")
            .size(th.typography.label_large)
            .color(th.on_surface),
    );
    rows.push(v_spacer(4.0));
    let mut pace_chips: Vec<View> = Vec::new();
    for (value, label) in [
        (0.75f32, "0.75x"),
        (1.0, "1x"),
        (1.25, "1.25x"),
        (1.5, "1.5x"),
    ] {
        let store_chip = store.clone();
        let active = (pace - value).abs() < 0.01;
        pace_chips.push(material3::TextButton(
            Modifier::new(),
            move || {
                store_chip.state.tts_pace.set(value);
            },
            Default::default(),
            move || {
                Text(if active {
                    format!("{label} \u{00b7} active")
                } else {
                    label.to_string()
                })
                .size(th.typography.label_small)
            },
        ));
    }
    rows.push(
        FlowRow(
            Modifier::new().fill_max_width(),
            repose_ui::FlowRowConfig::default(),
        )
        .child(pace_chips),
    );
    rows.push(v_spacer(10.0));

    const SCRIPT_FIELD_KEY: u64 = 0x564F4943;
    let script_state = get_textfield_state(SCRIPT_FIELD_KEY).unwrap_or_else(|| {
        let st = Rc::new(RefCell::new(TextFieldState::new()));
        set_textfield_state(SCRIPT_FIELD_KEY, st.clone());
        st
    });
    rows.push(BasicTextField(
        script_state.clone(),
        Modifier::new()
            .fill_max_width()
            .height(Dp(32.0))
            .background(th.surface_variant.with_alpha(80))
            .border(Dp(1.0), th.outline, Dp(6.0))
            .padding(Dp(6.0)),
        "Narration script...",
        TextFieldConfig::default(),
    ));
    rows.push(v_spacer(8.0));

    let store_preview = store.clone();
    let script_preview = script_state.clone();
    let store_add = store.clone();
    let script_add = script_state.clone();
    rows.push(
        FlowRow(
            Modifier::new().fill_max_width(),
            repose_ui::FlowRowConfig::default(),
        )
        .child(vec![
            material3::TextButton(
                Modifier::new(),
                move || {
                    let text = script_preview.borrow().text.trim().to_string();
                    if text.is_empty() {
                        store_preview
                            .state
                            .status_msg
                            .set("Write a narration script first".into());
                        return;
                    }
                    store_preview.run_engine_command(
                        "tts.preview",
                        serde_json::json!({
                            "text": text,
                            "voice": store_preview.state.tts_voice.get(),
                            "pace": store_preview.state.tts_pace.get() as f64,
                        }),
                    );
                },
                Default::default(),
                || {
                    Row(Modifier::new().align_items(repose_core::AlignItems::CENTER)).child((
                        Icon(Icons::play_arrow).size(Sp(14.0)),
                        h_spacer(4.0),
                        Text("Speak preview").size(th.typography.label_small),
                    ))
                },
            ),
            material3::TextButton(
                Modifier::new(),
                move || {
                    let text = script_add.borrow().text.trim().to_string();
                    if text.is_empty() {
                        store_add
                            .state
                            .status_msg
                            .set("Write a narration script first".into());
                        return;
                    }
                    let playhead_us = store_add.state.playhead.get().0;
                    store_add.run_engine_command(
                        "tts.addToTimeline",
                        serde_json::json!({
                            "text": text,
                            "voice": store_add.state.tts_voice.get(),
                            "pace": store_add.state.tts_pace.get() as f64,
                            "start": { "us": playhead_us },
                        }),
                    );
                },
                Default::default(),
                || {
                    Row(Modifier::new().align_items(repose_core::AlignItems::CENTER)).child((
                        Icon(Icons::mic).size(Sp(14.0)),
                        h_spacer(4.0),
                        Text("Add voiceover at playhead").size(th.typography.label_small),
                    ))
                },
            ),
        ]),
    );

    PanelSurface(ScrollArea(
        Modifier::new().fill_max_size(),
        remember_scroll_state("voiceover_scroll"),
        Column(Modifier::new().fill_max_width().padding(Dp(12.0))).child(rows),
    ))
}

fn sequences_panel_content(store: Rc<Store>) -> View {
    let th = theme();
    if !store.state.sequences_requested.get() {
        store.state.sequences_requested.set(true);
        store.run_engine_command("sequence.list", serde_json::json!({}));
    }
    let names = store.state.sequences.get();
    let active = store.state.active_sequence.get();

    let mut rows: Vec<View> = Vec::new();
    rows.push(
        Text("Sequences share the project's assets and markers, each with its own timeline. Click a sequence to switch to it.")
            .size(th.typography.body_small)
            .color(th.on_surface_variant),
    );
    rows.push(v_spacer(10.0));

    if names.is_empty() {
        rows.push(
            Text("No sequences yet.")
                .size(th.typography.body_small)
                .color(th.on_surface_variant),
        );
    }
    for name in &names {
        let is_active = *name == active;
        let store_switch = store.clone();
        let name_switch = name.clone();
        let store_delete = store.clone();
        let name_delete = name.clone();
        let mut row_children: Vec<View> = vec![
            Icon(Icons::layers).size(Sp(16.0)).color(th.primary),
            h_spacer(8.0),
            Box(Modifier::new()
                .flex_grow(1.0)
                .clickable()
                .on_pointer_down(move |_| {
                    if !is_active {
                        store_switch.run_engine_command(
                            "sequence.switch",
                            serde_json::json!({ "name": name_switch }),
                        );
                    }
                }))
            .child(
                Text(name.clone())
                    .size(th.typography.body_small)
                    .color(th.on_surface)
                    .single_line()
                    .overflow_ellipsize(),
            ),
        ];
        if is_active {
            row_children.push(
                Text("active")
                    .size(th.typography.label_small)
                    .color(th.primary),
            );
        } else {
            row_children.push(material3::IconButton(
                Icon(Icons::close)
                    .size(Sp(16.0))
                    .color(th.on_surface_variant),
                move || {
                    store_delete.run_engine_command(
                        "sequence.delete",
                        serde_json::json!({ "name": name_delete }),
                    );
                },
                Default::default(),
            ));
        }
        rows.push(
            Row(Modifier::new()
                .fill_max_width()
                .height(Dp(36.0))
                .padding_values(repose_core::PaddingValues {
                    left: Dp(8.0),
                    right: Dp(4.0),
                    top: Dp(4.0),
                    bottom: Dp(4.0),
                })
                .background(if is_active {
                    th.primary_container
                } else {
                    th.surface_container_highest.with_alpha(120)
                })
                .clip_rounded(Dp(6.0))
                .align_items(repose_core::AlignItems::CENTER))
            .child(row_children),
        );
        rows.push(v_spacer(4.0));
    }

    rows.push(v_spacer(8.0));
    const SEQ_NAME_FIELD_KEY: u64 = 0x53455153;
    let name_state = get_textfield_state(SEQ_NAME_FIELD_KEY).unwrap_or_else(|| {
        let st = Rc::new(RefCell::new(TextFieldState::new()));
        set_textfield_state(SEQ_NAME_FIELD_KEY, st.clone());
        st
    });
    rows.push(BasicTextField(
        name_state.clone(),
        Modifier::new()
            .fill_max_width()
            .height(Dp(32.0))
            .background(th.surface_variant.with_alpha(80))
            .border(Dp(1.0), th.outline, Dp(6.0))
            .padding(Dp(6.0)),
        "New sequence name...",
        TextFieldConfig::default(),
    ));
    rows.push(v_spacer(6.0));

    let store_create = store.clone();
    let name_create = name_state.clone();
    let store_dup = store.clone();
    let name_dup = name_state.clone();
    rows.push(
        FlowRow(
            Modifier::new().fill_max_width(),
            repose_ui::FlowRowConfig::default(),
        )
        .child(vec![
            material3::TextButton(
                Modifier::new(),
                move || {
                    let name = name_create.borrow().text.trim().to_string();
                    if name.is_empty() {
                        store_create
                            .state
                            .status_msg
                            .set("Name the sequence first".into());
                        return;
                    }
                    store_create
                        .run_engine_command("sequence.create", serde_json::json!({ "name": name }));
                },
                Default::default(),
                || {
                    Row(Modifier::new().align_items(repose_core::AlignItems::CENTER)).child((
                        Icon(Icons::add).size(Sp(14.0)),
                        h_spacer(4.0),
                        Text("New blank sequence").size(th.typography.label_small),
                    ))
                },
            ),
            material3::TextButton(
                Modifier::new(),
                move || {
                    let name = name_dup.borrow().text.trim().to_string();
                    if name.is_empty() {
                        store_dup
                            .state
                            .status_msg
                            .set("Name the duplicate first".into());
                        return;
                    }
                    store_dup.run_engine_command(
                        "sequence.duplicate",
                        serde_json::json!({ "newName": name }),
                    );
                },
                Default::default(),
                || {
                    Row(Modifier::new().align_items(repose_core::AlignItems::CENTER)).child((
                        Icon(Icons::content_copy).size(Sp(14.0)),
                        h_spacer(4.0),
                        Text("Duplicate active").size(th.typography.label_small),
                    ))
                },
            ),
        ]),
    );

    PanelSurface(ScrollArea(
        Modifier::new().fill_max_size(),
        remember_scroll_state("sequences_scroll"),
        Column(Modifier::new().fill_max_width().padding(Dp(12.0))).child(rows),
    ))
}

fn inspector_panel_content(store: Rc<Store>) -> View {
    inspector::inspector_panel(store)
}

fn history_content(store: Rc<Store>) -> View {
    let th = theme();
    let can_undo = store.state.can_undo.get();
    let can_redo = store.state.can_redo.get();
    let undo_tip_text = store
        .state
        .undo_label
        .get()
        .map(|l| format!("Undo {l}"))
        .unwrap_or_else(|| "Nothing to undo".to_string());
    let redo_tip_text = store
        .state
        .redo_label
        .get()
        .map(|l| format!("Redo {l}"))
        .unwrap_or_else(|| "Nothing to redo".to_string());
    let undo_tip = remember_with_key("history_undo_tip", material3::TooltipState::new);
    let redo_tip = remember_with_key("history_redo_tip", material3::TooltipState::new);
    PanelSurface(
        Column(Modifier::new().fill_max_size().padding(Dp(12.0))).child(vec![
            Text("History")
                .size(th.typography.title_small)
                .color(th.on_surface),
            v_spacer(8.0),
            material3::TooltipBox(
                undo_tip_text,
                undo_tip,
                Modifier::new().fill_max_width(),
                material3::FilledTonalButton(
                    Modifier::new().fill_max_width(),
                    {
                        let s = store.clone();
                        move || s.dispatch_undo()
                    },
                    material3::ButtonConfig {
                        enabled: can_undo,
                        ..Default::default()
                    },
                    || Text("Undo"),
                ),
                material3::TooltipConfig::default(),
            ),
            v_spacer(6.0),
            material3::TooltipBox(
                redo_tip_text,
                redo_tip,
                Modifier::new().fill_max_width(),
                material3::OutlinedButton(
                    Modifier::new().fill_max_width(),
                    {
                        let s = store.clone();
                        move || s.dispatch_redo()
                    },
                    material3::ButtonConfig {
                        enabled: can_redo,
                        ..Default::default()
                    },
                    || Text("Redo"),
                ),
                material3::TooltipConfig::default(),
            ),
        ]),
    )
}

fn media_browser_content(store: Rc<Store>) -> View {
    let th = theme();
    let assets = store.state.assets.get();
    if assets.is_empty() {
        return placeholder_panel(
            "Media Browser",
            "No assets yet. Import media from the Project panel.",
            Icons::search,
        );
    }
    let selected_id = store.state.selected_asset_id.get();
    let mut rows: Vec<View> = Vec::with_capacity(assets.len());
    for asset in &assets {
        let duration_us = asset
            .media_info
            .as_ref()
            .map(|m| m.duration_ms as i64 * 1000)
            .unwrap_or(0);
        let mid = ((duration_us / 2) / 250_000) * 250_000;
        request_asset_thumb(&store, asset.id, mid);
        let handle = store
            .timeline_thumb_cache
            .lock()
            .ok()
            .and_then(|cache| cache.get(&(asset.id, mid)).copied())
            .unwrap_or(0);
        let is_selected = selected_id == Some(asset.id);
        let kind_label = match asset.asset_type {
            snapshort_usecases::AssetType::Video => "Video",
            snapshort_usecases::AssetType::Audio => "Audio",
            snapshort_usecases::AssetType::Image => "Image",
            snapshort_usecases::AssetType::Sequence => "Sequence",
        };
        let store_pick = store.clone();
        let pick_id = asset.id;
        let store_add = store.clone();
        let asset_for_add = asset.clone();
        rows.push(
            Row(Modifier::new()
                .fill_max_width()
                .height(Dp(52.0))
                .background(if is_selected {
                    th.primary_container.with_alpha(160)
                } else {
                    Color(0, 0, 0, 0)
                })
                .padding(Dp(6.0))
                .align_items(repose_core::AlignItems::CENTER)
                .clickable()
                .on_pointer_down(move |_| {
                    store_pick.state.selected_asset_id.set(Some(pick_id));
                    store_pick.state.source_position_us.set(0);
                    store_pick.state.source_requested_us.set(-1);
                }))
            .child((
                Box(Modifier::new()
                    .width(Dp(72.0))
                    .height(Dp(40.0))
                    .clip_rounded(Dp(6.0))
                    .background(th.surface_container_high))
                .child(
                    Image(Modifier::new().fill_max_width().fill_max_height(), handle)
                        .image_fit(repose_core::ImageFit::Cover),
                ),
                h_spacer(10.0),
                Column(Modifier::new().flex_grow(1.0)).child((
                    Text(asset.name.clone())
                        .size(th.typography.body_medium)
                        .color(th.on_surface)
                        .single_line(),
                    Text(format!("{} / {}", kind_label, format_us(duration_us)))
                        .size(th.typography.label_small)
                        .color(th.on_surface_variant),
                )),
                material3::IconButton(
                    Icon(Icons::add).size(Sp(18.0)),
                    move || {
                        let playhead = store_add.state.playhead.get().0;
                        match clip_from_asset(&asset_for_add, playhead) {
                            Some(clip) => store_add.add_clip_to_preferred_track(clip),
                            None => store_add
                                .state
                                .status_msg
                                .set("Asset has no duration to add".into()),
                        }
                    },
                    material3::IconButtonConfig {
                        container_size: Some(Dp(36.0)),
                        shape_radius: Some(Dp(10.0)),
                        ..Default::default()
                    },
                ),
            )),
        );
    }
    PanelSurface(ScrollArea(
        Modifier::new().fill_max_size(),
        remember_scroll_state("media-browser"),
        Column(Modifier::new().fill_max_width().padding(Dp(8.0))).child(rows),
    ))
}

struct EffectEntry {
    name: &'static str,
    icon: repose_material::Symbol,
    make: fn() -> EffectKind,
}

struct EffectCategory {
    name: &'static str,
    icon: repose_material::Symbol,
    effects: &'static [EffectEntry],
}

enum EffectKind {
    Video(VideoFilter),
    Audio(AudioFilter),
    AudioChain(Vec<AudioFilter>),
}

const fn e(
    name: &'static str,
    icon: repose_material::Symbol,
    make: fn() -> EffectKind,
) -> EffectEntry {
    EffectEntry { name, icon, make }
}

fn v(f: VideoFilter) -> EffectKind {
    EffectKind::Video(f)
}

fn a(f: AudioFilter) -> EffectKind {
    EffectKind::Audio(f)
}

static EFFECTS: &[EffectCategory] = &[
    EffectCategory {
        name: "Color",
        icon: Icons::tune,
        effects: &[
            e("Brightness", Icons::tune, || {
                v(VideoFilter::Brightness { value: 0.0 })
            }),
            e("Contrast", Icons::tune, || {
                v(VideoFilter::Contrast { value: 1.0 })
            }),
            e("Saturation", Icons::tune, || {
                v(VideoFilter::Saturation { value: 1.0 })
            }),
            e("Color Grade", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.0,
                    saturation: 1.0,
                    vibrance: 0.0,
                    temperature: 0.0,
                    tint: 0.0,
                    exposure: 0.0,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: 0.0,
                })
            }),
            e("Grayscale", Icons::palette, || v(VideoFilter::Grayscale)),
            e("Sepia", Icons::palette, || v(VideoFilter::Sepia)),
            e("Hue", Icons::palette, || {
                v(VideoFilter::Hue { degrees: 0.0 })
            }),
            e("Posterize", Icons::filter, || {
                v(VideoFilter::Posterize { levels: 8.0 })
            }),
            e("Duotone", Icons::palette, || {
                v(VideoFilter::Duotone {
                    dark: "FF1A1A3E".to_string(),
                    light: "FFF2C14E".to_string(),
                })
            }),
            e("Cyanotype Duotone", Icons::palette, || {
                v(VideoFilter::Duotone {
                    dark: "FF0B2C4A".to_string(),
                    light: "FFE8F4FF".to_string(),
                })
            }),
            e("Crimson Duotone", Icons::palette, || {
                v(VideoFilter::Duotone {
                    dark: "FF2B0A12".to_string(),
                    light: "FFFFC46B".to_string(),
                })
            }),
            e("Film Grain", Icons::filter, || {
                v(VideoFilter::Grain {
                    amount: 0.15,
                    size: 2.0,
                })
            }),
            e("Heavy Grain", Icons::filter, || {
                v(VideoFilter::Grain {
                    amount: 0.4,
                    size: 2.5,
                })
            }),
            e("Vignette", Icons::filter, || {
                v(VideoFilter::Vignette {
                    amount: 0.5,
                    radius: 0.6,
                    softness: 0.4,
                })
            }),
            e("Pixelate", Icons::filter, || {
                v(VideoFilter::Mosaic {
                    kind: Default::default(),
                    size: 16.0,
                })
            }),
            e("LUT", Icons::auto_fix, || {
                v(VideoFilter::Lut {
                    path: String::new(),
                    strength: 1.0,
                })
            }),
            e("Enhance", Icons::auto_fix, || {
                v(VideoFilter::Enhance {
                    brightness: 0.05,
                    contrast: 1.08,
                    saturation: 1.12,
                    sharpness: 0.35,
                })
            }),
            e("Cinematic Teal & Orange", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.15,
                    saturation: 1.1,
                    vibrance: 0.2,
                    temperature: -0.15,
                    tint: 0.0,
                    exposure: -0.05,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: -0.2,
                    shadows: 0.1,
                })
            }),
            e("Vintage Fade", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.08,
                    contrast: 0.85,
                    saturation: 0.8,
                    vibrance: 0.0,
                    temperature: 0.1,
                    tint: 0.0,
                    exposure: 0.0,
                    gamma: 1.1,
                    lift: 0.12,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: 0.0,
                })
            }),
            e("Warm Sunset", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.0,
                    saturation: 1.15,
                    vibrance: 0.25,
                    temperature: 0.35,
                    tint: 0.05,
                    exposure: 0.05,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: 0.0,
                })
            }),
            e("Cool Arctic", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.05,
                    saturation: 0.85,
                    vibrance: 0.0,
                    temperature: -0.35,
                    tint: -0.05,
                    exposure: 0.1,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: -0.1,
                    shadows: 0.05,
                })
            }),
            e("High Contrast Punch", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.3,
                    saturation: 1.2,
                    vibrance: 0.3,
                    temperature: 0.0,
                    tint: 0.0,
                    exposure: 0.0,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.15,
                    shadows: -0.15,
                })
            }),
            e("Muted Film", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 0.95,
                    saturation: 0.65,
                    vibrance: -0.1,
                    temperature: 0.05,
                    tint: 0.0,
                    exposure: 0.0,
                    gamma: 1.05,
                    lift: 0.06,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: 0.05,
                })
            }),
            e("Bleach Bypass", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.25,
                    saturation: 0.55,
                    vibrance: 0.0,
                    temperature: 0.0,
                    tint: 0.0,
                    exposure: 0.1,
                    gamma: 0.95,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: 0.0,
                })
            }),
            e("Cyberpunk", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.2,
                    saturation: 1.5,
                    vibrance: 0.5,
                    temperature: -0.25,
                    tint: 0.2,
                    exposure: 0.05,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.2,
                    shadows: 0.0,
                })
            }),
            e("Noir", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: -0.03,
                    contrast: 1.35,
                    saturation: 0.0,
                    vibrance: 0.0,
                    temperature: 0.0,
                    tint: 0.0,
                    exposure: 0.0,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.1,
                    shadows: -0.2,
                })
            }),
            e("Golden Hour", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.05,
                    saturation: 1.2,
                    vibrance: 0.3,
                    temperature: 0.45,
                    tint: 0.05,
                    exposure: 0.1,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: 0.0,
                })
            }),
            e("Underwater", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.0,
                    saturation: 0.9,
                    vibrance: 0.1,
                    temperature: -0.3,
                    tint: 0.15,
                    exposure: 0.05,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: 0.0,
                })
            }),
            e("Vaporwave", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.1,
                    saturation: 1.4,
                    vibrance: 0.3,
                    temperature: -0.1,
                    tint: 0.25,
                    exposure: 0.05,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: 0.0,
                })
            }),
            e("Neon Night", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.3,
                    saturation: 1.45,
                    vibrance: 0.4,
                    temperature: 0.0,
                    tint: 0.05,
                    exposure: 0.0,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.25,
                    shadows: 0.1,
                })
            }),
            e("Soft Dreamy", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.02,
                    contrast: 0.9,
                    saturation: 0.9,
                    vibrance: 0.1,
                    temperature: 0.05,
                    tint: 0.0,
                    exposure: 0.08,
                    gamma: 1.05,
                    lift: 0.08,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: 0.0,
                })
            }),
            e("Classic Chrome", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.15,
                    saturation: 0.7,
                    vibrance: 0.0,
                    temperature: -0.1,
                    tint: 0.0,
                    exposure: 0.0,
                    gamma: 1.05,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: 0.0,
                })
            }),
            e("Warm Walnut", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.05,
                    saturation: 0.85,
                    vibrance: 0.1,
                    temperature: 0.25,
                    tint: 0.02,
                    exposure: 0.0,
                    gamma: 1.05,
                    lift: 0.04,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: 0.0,
                })
            }),
            e("Aquamarine", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.05,
                    saturation: 1.25,
                    vibrance: 0.2,
                    temperature: -0.3,
                    tint: -0.18,
                    exposure: 0.05,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: 0.0,
                })
            }),
            e("Autumn Leaves", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.1,
                    saturation: 1.3,
                    vibrance: 0.25,
                    temperature: 0.3,
                    tint: -0.08,
                    exposure: 0.05,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: 0.0,
                })
            }),
            e("Mono", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.1,
                    saturation: 0.0,
                    vibrance: 0.0,
                    temperature: 0.0,
                    tint: 0.0,
                    exposure: 0.0,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: 0.0,
                })
            }),
            e("High Key", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.03,
                    contrast: 0.85,
                    saturation: 0.9,
                    vibrance: 0.05,
                    temperature: 0.05,
                    tint: 0.0,
                    exposure: 0.35,
                    gamma: 1.0,
                    lift: 0.1,
                    gain: 1.0,
                    highlights: 0.1,
                    shadows: 0.05,
                })
            }),
            e("Low Key", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: -0.02,
                    contrast: 1.25,
                    saturation: 1.0,
                    vibrance: 0.0,
                    temperature: 0.0,
                    tint: 0.0,
                    exposure: -0.25,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: -0.2,
                })
            }),
            e("Desert Sand", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.05,
                    saturation: 0.95,
                    vibrance: 0.1,
                    temperature: 0.3,
                    tint: 0.05,
                    exposure: 0.12,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: 0.0,
                })
            }),
            e("After Hours", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.25,
                    saturation: 0.7,
                    vibrance: 0.1,
                    temperature: -0.2,
                    tint: 0.05,
                    exposure: -0.15,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: -0.1,
                })
            }),
            e("Blush", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.02,
                    contrast: 1.0,
                    saturation: 1.15,
                    vibrance: 0.2,
                    temperature: 0.1,
                    tint: 0.15,
                    exposure: 0.05,
                    gamma: 1.0,
                    lift: 0.05,
                    gain: 1.0,
                    highlights: 0.05,
                    shadows: 0.0,
                })
            }),
            e("City Lights", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.3,
                    saturation: 1.35,
                    vibrance: 0.3,
                    temperature: -0.05,
                    tint: 0.05,
                    exposure: -0.05,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.3,
                    shadows: -0.1,
                })
            }),
            e("Cloudless Sky", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.05,
                    saturation: 1.3,
                    vibrance: 0.3,
                    temperature: -0.15,
                    tint: 0.0,
                    exposure: 0.1,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: 0.0,
                })
            }),
            e("Corona Glow", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.0,
                    saturation: 1.2,
                    vibrance: 0.2,
                    temperature: 0.2,
                    tint: 0.0,
                    exposure: 0.15,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.15,
                    shadows: 0.0,
                })
            }),
            e("Deep Blue", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.15,
                    saturation: 1.1,
                    vibrance: 0.15,
                    temperature: -0.35,
                    tint: -0.05,
                    exposure: 0.0,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: -0.05,
                })
            }),
            e("Dreamy", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.02,
                    contrast: 0.85,
                    saturation: 0.8,
                    vibrance: 0.1,
                    temperature: 0.08,
                    tint: 0.05,
                    exposure: 0.12,
                    gamma: 1.08,
                    lift: 0.1,
                    gain: 1.0,
                    highlights: 0.05,
                    shadows: 0.0,
                })
            }),
            e("Fresh", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.05,
                    saturation: 1.25,
                    vibrance: 0.35,
                    temperature: -0.1,
                    tint: -0.05,
                    exposure: 0.12,
                    gamma: 1.0,
                    lift: 0.02,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: 0.0,
                })
            }),
            e("Indie Film", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.02,
                    contrast: 0.95,
                    saturation: 0.75,
                    vibrance: 0.0,
                    temperature: 0.15,
                    tint: 0.0,
                    exposure: 0.03,
                    gamma: 1.1,
                    lift: 0.05,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: 0.0,
                })
            }),
            e("Moody", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: -0.02,
                    contrast: 1.2,
                    saturation: 0.8,
                    vibrance: 0.0,
                    temperature: -0.05,
                    tint: 0.0,
                    exposure: -0.15,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: -0.15,
                })
            }),
            e("Night Drive", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.3,
                    saturation: 1.1,
                    vibrance: 0.2,
                    temperature: -0.2,
                    tint: 0.1,
                    exposure: -0.2,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.1,
                    shadows: -0.1,
                })
            }),
            e("Rosy", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.02,
                    contrast: 1.0,
                    saturation: 1.2,
                    vibrance: 0.2,
                    temperature: 0.1,
                    tint: 0.2,
                    exposure: 0.08,
                    gamma: 1.0,
                    lift: 0.04,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: 0.0,
                })
            }),
            e("Super 8", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.03,
                    contrast: 0.9,
                    saturation: 0.85,
                    vibrance: 0.0,
                    temperature: 0.2,
                    tint: 0.02,
                    exposure: 0.05,
                    gamma: 1.12,
                    lift: 0.08,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: 0.0,
                })
            }),
            e("Tropical", Icons::palette, || {
                v(VideoFilter::ColorGrade {
                    brightness: 0.0,
                    contrast: 1.1,
                    saturation: 1.4,
                    vibrance: 0.4,
                    temperature: 0.1,
                    tint: -0.05,
                    exposure: 0.08,
                    gamma: 1.0,
                    lift: 0.0,
                    gain: 1.0,
                    highlights: 0.0,
                    shadows: 0.0,
                })
            }),
            e("Invert Colors", Icons::palette, || v(VideoFilter::Invert)),
            e("Solarize", Icons::palette, || v(VideoFilter::Solarize)),
            e("Mirror Horizontal", Icons::transform, || {
                v(VideoFilter::MirrorHorizontal)
            }),
            e("Mirror Vertical", Icons::transform, || {
                v(VideoFilter::MirrorVertical)
            }),
            e("Chromatic Aberration", Icons::palette, || {
                v(VideoFilter::ChromaticAberration { offset: 6.0 })
            }),
            e("Swirl", Icons::filter, || {
                v(VideoFilter::Swirl { amount: 2.0 })
            }),
            e("Edge Detect", Icons::filter, || v(VideoFilter::EdgeDetect)),
        ],
    },
    EffectCategory {
        name: "Blur & Sharpen",
        icon: Icons::blur_on,
        effects: &[
            e("Gaussian Blur", Icons::blur_on, || {
                v(VideoFilter::Blur {
                    radius: 6.0,
                    kind: BlurKind::Gaussian,
                    angle: 0.0,
                })
            }),
            e("Box Blur", Icons::blur_on, || {
                v(VideoFilter::Blur {
                    radius: 6.0,
                    kind: BlurKind::Box,
                    angle: 0.0,
                })
            }),
            e("Motion Blur", Icons::blur_on, || {
                v(VideoFilter::Blur {
                    radius: 6.0,
                    kind: BlurKind::Motion,
                    angle: 0.0,
                })
            }),
            e("Radial Blur", Icons::blur_on, || {
                v(VideoFilter::Blur {
                    radius: 6.0,
                    kind: BlurKind::Radial,
                    angle: 0.0,
                })
            }),
            e("Zoom Blur", Icons::blur_on, || {
                v(VideoFilter::Blur {
                    radius: 6.0,
                    kind: BlurKind::Zoom,
                    angle: 0.0,
                })
            }),
            e("Sharpen", Icons::blur_on, || {
                v(VideoFilter::Sharpen { amount: 0.5 })
            }),
            e("Unsharp Mask", Icons::blur_on, || {
                v(VideoFilter::Sharpen { amount: 1.0 })
            }),
        ],
    },
    EffectCategory {
        name: "Transform",
        icon: Icons::transform,
        effects: &[
            e("Position & Scale", Icons::transform, || {
                v(VideoFilter::Transform {
                    scale: 1.0,
                    scale_y: None,
                    translate_x: 0.0,
                    translate_y: 0.0,
                    rotate: 0.0,
                })
            }),
            e("Rotate", Icons::straighten, || {
                v(VideoFilter::Rotate { degrees: 0.0 })
            }),
            e("Crop", Icons::crop, || {
                v(VideoFilter::Crop {
                    left: 0.0,
                    top: 0.0,
                    right: 1.0,
                    bottom: 1.0,
                })
            }),
            e("Flip (Horizontal)", Icons::transform, || {
                v(VideoFilter::Flip {
                    horizontal: true,
                    vertical: false,
                })
            }),
            e("Flip (Vertical)", Icons::transform, || {
                v(VideoFilter::Flip {
                    horizontal: false,
                    vertical: true,
                })
            }),
            e("Reverse Video", Icons::transform, || {
                v(VideoFilter::Reverse)
            }),
            e("Canvas Background", Icons::image, || {
                v(VideoFilter::CanvasBackground {
                    mode: Default::default(),
                    color: "FF000000".to_string(),
                    blur_radius: 24.0,
                })
            }),
        ],
    },
    EffectCategory {
        name: "Keying & Cutout",
        icon: Icons::layers,
        effects: &[
            e("Chroma Key", Icons::layers, || {
                v(VideoFilter::ChromaKey {
                    key_color: "FF00FF00".to_string(),
                    tolerance: 0.25,
                    softness: 0.1,
                    spill: 0.0,
                    spill_suppression: 0.0,
                    choke: 0.0,
                })
            }),
            e("Background Blur", Icons::layers, || {
                v(VideoFilter::BackgroundBlur {
                    key_color: "FF00FF00".to_string(),
                    tolerance: 0.25,
                    softness: 0.1,
                    radius: 12.0,
                })
            }),
            e("Subject Blur (ML)", Icons::layers, || {
                v(VideoFilter::SubjectBlur {
                    radius: 18.0,
                    feather: 0.35,
                })
            }),
            e("Subject Cutout (ML)", Icons::layers, || {
                v(VideoFilter::SubjectCutout { feather: 0.35 })
            }),
            e("Stabilize", Icons::layers, || {
                v(VideoFilter::Stabilize {
                    smoothness: 0.5,
                    offsets: Vec::new(),
                })
            }),
        ],
    },
    EffectCategory {
        name: "Audio",
        icon: Icons::equalizer,
        effects: &[
            e("Voice Cleanup", Icons::auto_fix, || {
                EffectKind::AudioChain(vec![
                    AudioFilter::Denoise { amount: 0.5 },
                    AudioFilter::Equalizer {
                        preset: EqPreset::Voice,
                    },
                    AudioFilter::Normalize,
                    AudioFilter::Compressor {
                        threshold: 0.5,
                        ratio: 4.0,
                    },
                    AudioFilter::Limiter { ceiling: 0.95 },
                ])
            }),
            e("Telephone Voice", Icons::volume_up, || {
                EffectKind::AudioChain(vec![
                    AudioFilter::Equalizer {
                        preset: EqPreset::AmRadio,
                    },
                    AudioFilter::BitCrush { bits: 6.0 },
                ])
            }),
            e("Vinyl", Icons::volume_up, || {
                EffectKind::AudioChain(vec![
                    AudioFilter::BitCrush { bits: 12.0 },
                    AudioFilter::Chorus {
                        rate_hz: 0.2,
                        depth_ms: 4.0,
                        mix: 0.3,
                    },
                ])
            }),
            e("Podcast Voice", Icons::volume_up, || {
                EffectKind::AudioChain(vec![
                    AudioFilter::Equalizer {
                        preset: EqPreset::Voice,
                    },
                    AudioFilter::Compressor {
                        threshold: 0.5,
                        ratio: 4.0,
                    },
                    AudioFilter::Limiter { ceiling: 0.95 },
                ])
            }),
            e("Megaphone", Icons::volume_up, || {
                EffectKind::AudioChain(vec![
                    AudioFilter::Distortion { drive: 3.0 },
                    AudioFilter::Equalizer {
                        preset: EqPreset::AmRadio,
                    },
                ])
            }),
            e("Normalize", Icons::volume_up, || a(AudioFilter::Normalize)),
            e("Denoise", Icons::volume_up, || {
                a(AudioFilter::Denoise { amount: 0.5 })
            }),
            e("Ducking", Icons::volume_up, || {
                a(AudioFilter::Ducking {
                    amount: 0.5,
                    release_ms: 300,
                })
            }),
            e("Fade In", Icons::volume_up, || {
                a(AudioFilter::FadeIn {
                    duration_us: 1_000_000,
                })
            }),
            e("Fade Out", Icons::volume_up, || {
                a(AudioFilter::FadeOut {
                    duration_us: 1_000_000,
                })
            }),
            e("Pan", Icons::volume_up, || {
                a(AudioFilter::Pan { value: 0.0 })
            }),
            e("Reverse Audio", Icons::volume_up, || {
                a(AudioFilter::Reverse)
            }),
            e("Volume", Icons::volume_up, || {
                a(AudioFilter::Volume { value: 1.0 })
            }),
            e("Chipmunk (+12 st)", Icons::volume_up, || {
                a(AudioFilter::PitchShift { semitones: 12.0 })
            }),
            e("Deep Voice (-12 st)", Icons::volume_up, || {
                a(AudioFilter::PitchShift { semitones: -12.0 })
            }),
            e("Robot Voice (Ring Mod)", Icons::volume_up, || {
                a(AudioFilter::RingMod { frequency_hz: 30.0 })
            }),
            e("Delay / Echo", Icons::volume_up, || {
                a(AudioFilter::Delay {
                    time_us: 250_000,
                    feedback: 0.35,
                    mix: 0.3,
                })
            }),
            e("Tremolo", Icons::volume_up, || {
                a(AudioFilter::Tremolo {
                    rate_hz: 5.0,
                    depth: 0.5,
                })
            }),
            e("Bit Crush", Icons::volume_up, || {
                a(AudioFilter::BitCrush { bits: 8.0 })
            }),
            e("Flanger", Icons::volume_up, || {
                a(AudioFilter::Flanger {
                    rate_hz: 0.25,
                    depth_ms: 3.0,
                })
            }),
            e("Chorus", Icons::volume_up, || {
                a(AudioFilter::Chorus {
                    rate_hz: 0.3,
                    depth_ms: 8.0,
                    mix: 0.5,
                })
            }),
            e("Distortion", Icons::volume_up, || {
                a(AudioFilter::Distortion { drive: 4.0 })
            }),
            e("Noise Gate", Icons::volume_up, || {
                a(AudioFilter::Gate {
                    threshold: 0.05,
                    release_ms: 100,
                })
            }),
            e("Compressor", Icons::volume_up, || {
                a(AudioFilter::Compressor {
                    threshold: 0.5,
                    ratio: 4.0,
                })
            }),
            e("Limiter", Icons::volume_up, || {
                a(AudioFilter::Limiter { ceiling: 0.95 })
            }),
            e("Voice Isolation (ML)", Icons::record_voice_over, || {
                a(AudioFilter::VoiceIsolate)
            }),
            e("Left Channel Only", Icons::volume_up, || {
                a(AudioFilter::Channel { index: 0 })
            }),
            e("Right Channel Only", Icons::volume_up, || {
                a(AudioFilter::Channel { index: 1 })
            }),
            e("EQ Natural", Icons::equalizer, || {
                a(AudioFilter::Equalizer {
                    preset: EqPreset::Natural,
                })
            }),
            e("EQ Voice", Icons::equalizer, || {
                a(AudioFilter::Equalizer {
                    preset: EqPreset::Voice,
                })
            }),
            e("EQ Bass Booster", Icons::equalizer, || {
                a(AudioFilter::Equalizer {
                    preset: EqPreset::BassBooster,
                })
            }),
            e("EQ Treble Booster", Icons::equalizer, || {
                a(AudioFilter::Equalizer {
                    preset: EqPreset::TrebleBooster,
                })
            }),
            e("EQ Rock", Icons::equalizer, || {
                a(AudioFilter::Equalizer {
                    preset: EqPreset::Rock,
                })
            }),
            e("EQ Pop", Icons::equalizer, || {
                a(AudioFilter::Equalizer {
                    preset: EqPreset::Pop,
                })
            }),
            e("EQ Jazz", Icons::equalizer, || {
                a(AudioFilter::Equalizer {
                    preset: EqPreset::Jazz,
                })
            }),
            e("EQ Hip-Hop", Icons::equalizer, || {
                a(AudioFilter::Equalizer {
                    preset: EqPreset::HipHop,
                })
            }),
            e("EQ RnB", Icons::equalizer, || {
                a(AudioFilter::Equalizer {
                    preset: EqPreset::RnB,
                })
            }),
            e("EQ Am Radio", Icons::equalizer, || {
                a(AudioFilter::Equalizer {
                    preset: EqPreset::AmRadio,
                })
            }),
            e("EQ BGM", Icons::equalizer, || {
                a(AudioFilter::Equalizer {
                    preset: EqPreset::BgmMode,
                })
            }),
            e("Reverb Studio", Icons::music_video, || {
                a(AudioFilter::Reverb {
                    preset: ReverbPreset::Studio,
                })
            }),
            e("Reverb Bathroom", Icons::music_video, || {
                a(AudioFilter::Reverb {
                    preset: ReverbPreset::Bathroom,
                })
            }),
            e("Reverb Cathedral", Icons::music_video, || {
                a(AudioFilter::Reverb {
                    preset: ReverbPreset::Cathedral,
                })
            }),
            e("Reverb Cave", Icons::music_video, || {
                a(AudioFilter::Reverb {
                    preset: ReverbPreset::Cave,
                })
            }),
            e("Reverb Arena", Icons::music_video, || {
                a(AudioFilter::Reverb {
                    preset: ReverbPreset::Arena,
                })
            }),
            e("Reverb Church", Icons::music_video, || {
                a(AudioFilter::Reverb {
                    preset: ReverbPreset::Church,
                })
            }),
            e("Reverb Concert Hall", Icons::music_video, || {
                a(AudioFilter::Reverb {
                    preset: ReverbPreset::ConcertHall,
                })
            }),
            e("Reverb Echo Room", Icons::music_video, || {
                a(AudioFilter::Reverb {
                    preset: ReverbPreset::EchoRoom,
                })
            }),
            e("Reverb Hall Delay", Icons::music_video, || {
                a(AudioFilter::Reverb {
                    preset: ReverbPreset::HallDelay,
                })
            }),
            e("Reverb Spring", Icons::music_video, || {
                a(AudioFilter::Reverb {
                    preset: ReverbPreset::SpringReverb,
                })
            }),
        ],
    },
];

fn effect_row(store: &Rc<Store>, effect: &EffectEntry, th: &repose_core::Theme) -> View {
    let store_c = store.clone();
    let make = effect.make;
    let modifier = Modifier::new()
        .fill_max_width()
        .height(Dp(28.0))
        .padding_values(repose_core::PaddingValues {
            left: Dp(12.0),
            right: Dp(8.0),
            top: Dp(2.0),
            bottom: Dp(2.0),
        })
        .align_items(repose_core::AlignItems::CENTER)
        .cursor(repose_core::CursorIcon::Pointer)
        .clickable()
        .on_pointer_down(move |_| {
            let Some(clip_id) = store_c.state.selected_clip_id.get() else {
                store_c
                    .state
                    .status_msg
                    .set("Select a clip to add effects".into());
                return;
            };
            match make() {
                EffectKind::Video(f) => {
                    store_c.dispatch_edit_labeled(
                        "Add effect",
                        EditCommand::AddVideoFilter {
                            clip_id,
                            filter: VideoEffect::new(f),
                            index: None,
                        },
                    );
                }
                EffectKind::Audio(f) => {
                    store_c.dispatch_edit_labeled(
                        "Add effect",
                        EditCommand::AddAudioFilter {
                            clip_id,
                            filter: f,
                            index: None,
                        },
                    );
                }
                EffectKind::AudioChain(filters) => {
                    super::timeline::geometry::dispatch_batch(
                        &store_c,
                        "Voice cleanup",
                        filters
                            .into_iter()
                            .map(|filter| EditCommand::AddAudioFilter {
                                clip_id,
                                filter,
                                index: None,
                            })
                            .collect(),
                    );
                }
            }
        });
    Row(modifier).child(vec![
        Icon(effect.icon)
            .size(Sp(16.0))
            .color(th.on_surface_variant),
        h_spacer(8.0),
        Text(effect.name)
            .size(th.typography.body_medium)
            .color(th.on_surface),
    ])
}

fn category_section(store: &Rc<Store>, category: &EffectCategory, th: &repose_core::Theme) -> View {
    let mut children: Vec<View> = Vec::new();
    children.push(
        Row(Modifier::new()
            .fill_max_width()
            .height(Dp(30.0))
            .padding_values(repose_core::PaddingValues {
                left: Dp(8.0),
                right: Dp(8.0),
                top: Dp(4.0),
                bottom: Dp(2.0),
            })
            .align_items(repose_core::AlignItems::CENTER))
        .child(vec![
            Icon(category.icon).size(Sp(18.0)).color(th.primary),
            h_spacer(6.0),
            Text(category.name)
                .size(th.typography.title_small)
                .color(th.primary),
        ]),
    );
    for effect in category.effects {
        children.push(effect_row(store, effect, th));
    }
    children.push(v_spacer(4.0));
    Column(Modifier::new().fill_max_width()).child(children)
}

fn effects_content(store: Rc<Store>) -> View {
    let th = theme();
    let mut children: Vec<View> = Vec::new();
    let catalog_tip = remember_with_key("effects_catalog_preview", material3::TooltipState::new);
    children.push(
        Row(Modifier::new().align_items(repose_core::AlignItems::CENTER)).child(vec![
            Text("Effects")
                .size(th.typography.title_small)
                .color(th.on_surface),
            h_spacer(6.0),
            material3::TooltipBox(
                "Click an effect to add it to the selected clip.",
                catalog_tip,
                Modifier::new(),
                Icon(Icons::info)
                    .size(Sp(14.0))
                    .color(th.on_surface_variant),
                material3::TooltipConfig::default(),
            ),
        ]),
    );
    children.push(v_spacer(6.0));
    for cat in EFFECTS {
        children.push(category_section(&store, cat, &th));
    }
    ScrollArea(
        Modifier::new().fill_max_size(),
        remember_scroll_state("effects"),
        Column(Modifier::new().fill_max_width().padding(Dp(10.0))).child(children),
    )
}

fn audio_mixer_content(store: Rc<Store>) -> View {
    let th = theme();
    let timeline = store.state.timeline.get();
    let audio_tracks: Vec<_> = timeline
        .as_ref()
        .map(|tl| {
            tl.tracks
                .iter()
                .filter(|t| t.kind == miniter_domain::TrackKind::Audio)
                .collect()
        })
        .unwrap_or_default();

    let mut rows: Vec<View> = Vec::new();

    for (i, track) in audio_tracks.iter().enumerate() {
        let label = format!("A{}", i + 1);
        let track_id = track.id;
        let is_muted = track.muted;

        let volumes = store.state.track_volumes.get();
        let vol = volumes.get(&track_id).copied().unwrap_or(1.0);
        let solos = store.state.track_solos.get();
        let is_solo = solos.contains(&track_id);

        let vol_pct = format!("{}%", (vol * 100.0).round() as i32);
        let mute_fg = if is_muted {
            th.primary
        } else {
            th.on_surface_variant
        };
        let solo_fg = if is_solo {
            th.tertiary
        } else {
            th.on_surface_variant
        };

        rows.push(
            Row(Modifier::new()
                .fill_max_width()
                .padding_values(repose_core::PaddingValues {
                    left: Dp(6.0),
                    right: Dp(6.0),
                    top: Dp(4.0),
                    bottom: Dp(4.0),
                })
                .align_items(repose_core::AlignItems::CENTER))
            .child((
                Box(Modifier::new().width(Dp(28.0))).child(
                    Text(&label)
                        .size(th.typography.body_medium)
                        .color(th.on_surface)
                        .single_line(),
                ),
                material3::Slider(
                    vol,
                    (0.0, 2.0),
                    None,
                    {
                        let store = store.clone();
                        move |value| {
                            let mut vols = store.state.track_volumes.get();
                            vols.insert(track_id, value);
                            store.state.track_volumes.set(vols);
                        }
                    },
                    {
                        // The mix is project state: persist it once the drag
                        // ends, so a reopen and an export hear the same gain.
                        let store = store.clone();
                        material3::SliderConfig {
                            modifier: Modifier::new().flex_grow(1.0).height(Dp(18.0)),
                            on_value_change_finished: Some(Rc::new(move || {
                                let gain = store
                                    .state
                                    .track_volumes
                                    .get()
                                    .get(&track_id)
                                    .copied()
                                    .unwrap_or(1.0);
                                store.run_engine_command(
                                    "mixer.setTrackGain",
                                    serde_json::json!({
                                        "track": track_id.0.to_string(),
                                        "gain": gain,
                                    }),
                                );
                            })),
                            ..Default::default()
                        }
                    },
                ),
                h_spacer(4.0),
                Box(Modifier::new().width(Dp(36.0))).child(
                    Text(&vol_pct)
                        .size(th.typography.label_small)
                        .color(th.on_surface_variant),
                ),
                h_spacer(2.0),
                Box(Modifier::new()
                    .size(Dp(22.0), Dp(22.0))
                    .clip_rounded(Dp(4.0))
                    .background(if is_muted {
                        th.primary_container
                    } else {
                        th.surface_container
                    })
                    .align_items(repose_core::AlignItems::CENTER)
                    .justify_content(repose_core::AlignContent::CENTER)
                    .clickable()
                    .on_pointer_down({
                        let store = store.clone();
                        move |_| {
                            use miniter_usecases::EditCommand;
                            store.dispatch_edit(EditCommand::SetTrackMuted {
                                track_id,
                                muted: !store
                                    .state
                                    .timeline
                                    .get()
                                    .and_then(|tl| {
                                        tl.tracks.iter().find(|t| t.id == track_id).cloned()
                                    })
                                    .map(|t| t.muted)
                                    .unwrap_or(false),
                            });
                        }
                    }))
                .child(Text("M").size(th.typography.label_small).color(mute_fg)),
                h_spacer(2.0),
                Box(Modifier::new()
                    .size(Dp(22.0), Dp(22.0))
                    .clip_rounded(Dp(4.0))
                    .background(if is_solo {
                        th.tertiary_container
                    } else {
                        th.surface_container
                    })
                    .align_items(repose_core::AlignItems::CENTER)
                    .justify_content(repose_core::AlignContent::CENTER)
                    .clickable()
                    .on_pointer_down({
                        let store = store.clone();
                        move |_| {
                            let mut solos = store.state.track_solos.get();
                            let solo = if solos.contains(&track_id) {
                                solos.remove(&track_id);
                                false
                            } else {
                                solos.insert(track_id);
                                true
                            };
                            store.state.track_solos.set(solos);
                            store.dispatch_edit_labeled(
                                "Solo",
                                EditCommand::SetTrackSolo { track_id, solo },
                            );
                        }
                    }))
                .child(Text("S").size(th.typography.label_small).color(solo_fg)),
            )),
        );
    }

    let master_vol = store.state.master_volume.get();
    rows.push(
        Row(Modifier::new()
            .fill_max_width()
            .padding_values(repose_core::PaddingValues {
                left: Dp(6.0),
                right: Dp(6.0),
                top: Dp(4.0),
                bottom: Dp(4.0),
            })
            .align_items(repose_core::AlignItems::CENTER))
        .child((
            Box(Modifier::new().width(Dp(48.0))).child(
                Text("Master")
                    .size(th.typography.body_medium)
                    .color(th.on_surface)
                    .single_line(),
            ),
            material3::Slider(
                master_vol,
                (0.0, 2.0),
                None,
                {
                    let store = store.clone();
                    move |value| store.state.master_volume.set(value)
                },
                {
                    // Persist the master gain once the drag ends.
                    let store = store.clone();
                    material3::SliderConfig {
                        modifier: Modifier::new().flex_grow(1.0).height(Dp(18.0)),
                        on_value_change_finished: Some(Rc::new(move || {
                            let gain = store.state.master_volume.get();
                            store.run_engine_command(
                                "mixer.setMasterGain",
                                serde_json::json!({"gain": gain}),
                            );
                        })),
                        ..Default::default()
                    }
                },
            ),
            h_spacer(4.0),
            Box(Modifier::new().width(Dp(36.0))).child(
                Text(format!("{}%", (master_vol * 100.0).round() as i32))
                    .size(th.typography.label_small)
                    .color(th.on_surface_variant),
            ),
        )),
    );

    ScrollArea(
        Modifier::new().fill_max_size(),
        remember_scroll_state("audio_mixer"),
        Column(Modifier::new().fill_max_width().padding(Dp(10.0))).child((
            Text("Audio Mixer")
                .size(th.typography.title_small)
                .color(th.on_surface_variant),
            v_spacer(4.0),
            Column(Modifier::new().fill_max_width()).child(rows),
        )),
    )
}

/// The format picker. The list is `OutputFormat::ALL`, so the panel can only
/// offer containers the exporter writes; switching a format also fixes the
/// pending output path's extension, since the container follows the format.
fn format_chips(store: Rc<Store>) -> View {
    let th = theme();
    let selected = store.state.export_format.get();
    let mut row = Vec::new();
    for format in OutputFormat::ALL {
        let is_selected = format == selected;
        let store = store.clone();
        let label = format.label();
        row.push(
            Box(Modifier::new().padding_values(repose_core::PaddingValues {
                left: Dp(0.0),
                right: Dp(6.0),
                top: Dp(0.0),
                bottom: Dp(6.0),
            }))
            .child(if is_selected {
                material3::FilledTonalButton(
                    Modifier::new().height(Dp(26.0)),
                    move || select_format(&store, format),
                    Default::default(),
                    move || Text(label).size(Sp(10.0)),
                )
            } else {
                material3::TextButton(
                    Modifier::new().height(Dp(26.0)),
                    move || select_format(&store, format),
                    Default::default(),
                    move || Text(label).size(Sp(10.0)).color(th.on_surface_variant),
                )
            }),
        );
    }
    FlowRow(
        Modifier::new().fill_max_width(),
        repose_ui::FlowRowConfig::default(),
    )
    .child(row)
}

fn select_format(store: &Rc<Store>, format: OutputFormat) {
    if store.state.export_format.get() == format {
        return;
    }
    store.state.export_format.set(format);
    if let Some(path) = store.state.export_output_path.get() {
        store
            .state
            .export_output_path
            .set(Some(snapshort_usecases::normalize_output_path(
                &path, format,
            )));
    }
}

fn export_panel_content(store: Rc<Store>) -> View {
    let th = theme();

    let export_path = store.state.export_output_path.get();
    let quality = store.state.export_quality.get();
    let last_result = store.state.last_render_result.get();
    let timeline = store.state.timeline.get();
    let clip_count: usize = timeline
        .as_ref()
        .map(|t| t.tracks.iter().map(|tr| tr.clips.len()).sum())
        .unwrap_or(0);

    let quality_idx = quality as i32;
    let quality_labels = ["Draft", "Preview", "Standard", "High", "Master"];
    let can_export = export_path.is_some() && clip_count > 0;

    let export_button = material3::Button(
        Modifier::new().width(Dp(160.0)),
        {
            let store = store.clone();
            move || {
                // Web has no video encoder.
                #[cfg(target_arch = "wasm32")]
                {
                    store
                        .state
                        .status_msg
                        .set("Video export is not available on web yet.".into());
                }
                #[cfg(not(target_arch = "wasm32"))]
                {
                    let Some(output_path) = store.state.export_output_path.get() else {
                        store.state.status_msg.set("Select an output path".into());
                        return;
                    };

                    store.dispatch_render(RenderCommand::Export {
                        output_path,
                        format: store.state.export_format.get(),
                        quality: store.state.export_quality.get(),
                        use_hardware_accel: false,
                        track_volumes: store.state.track_volumes.get(),
                        master_volume: store.state.master_volume.get(),
                        overrides: Default::default(),
                    });
                }
            }
        },
        material3::ButtonConfig {
            enabled: can_export,
            ..Default::default()
        },
        || Text("Export"),
    );

    ScrollArea(
        Modifier::new().fill_max_size(),
        remember_scroll_state("export"),
        Column(Modifier::new().fill_max_width().background(th.background)).child(vec![
            Box(Modifier::new().padding(Dp(12.0))).child(
                Column(Modifier::new().fill_max_width()).child((
                    Text("Export")
                        .size(th.typography.title_medium)
                        .color(th.on_surface),
                    v_spacer(4.0),
                    Text(format!("Timeline clips: {}", clip_count))
                        .size(th.typography.body_medium)
                        .color(th.on_surface_variant),
                )),
            ),
            Box(Modifier::new()
                .height(Dp(1.0))
                .background(th.outline.with_alpha(128))),
            v_spacer(12.0),
            Row(Modifier::new()
                .fill_max_width()
                .padding_values(repose_core::PaddingValues {
                    left: Dp(12.0),
                    right: Dp(12.0),
                    top: Dp(0.0),
                    bottom: Dp(0.0),
                })
                .align_items(repose_core::AlignItems::CENTER))
            .child(vec![
                Text("Output")
                    .size(th.typography.title_small)
                    .color(th.on_surface_variant),
                Box(Modifier::new().width(Dp(10.0))),
                Text(
                    export_path
                        .as_ref()
                        .map(|p| p.display().to_string())
                        .unwrap_or_else(|| "Not set".into()),
                )
                .size(Sp(12.0))
                .color(th.on_surface)
                .single_line(),
                Box(Modifier::new().flex_grow(1.0)),
                material3::TextButton(
                    Modifier::new(),
                    {
                        let store = store.clone();
                        move || {
                            crate::pickers::start_picker(
                                &store,
                                crate::pickers::ActivePicker::ExportPath(
                                    crate::pickers::pick_export_path(),
                                ),
                            );
                        }
                    },
                    Default::default(),
                    || Text("Choose…"),
                ),
            ]),
            v_spacer(12.0),
            Box(Modifier::new().padding_values(repose_core::PaddingValues {
                left: Dp(12.0),
                right: Dp(12.0),
                top: Dp(0.0),
                bottom: Dp(0.0),
            }))
            .child(
                Column(Modifier::new().fill_max_width()).child((
                    Text("Format")
                        .size(th.typography.title_small)
                        .color(th.on_surface_variant),
                    v_spacer(6.0),
                    format_chips(store.clone()),
                )),
            ),
            v_spacer(12.0),
            Box(Modifier::new().padding_values(repose_core::PaddingValues {
                left: Dp(12.0),
                right: Dp(12.0),
                top: Dp(0.0),
                bottom: Dp(0.0),
            }))
            .child(
                Column(Modifier::new().fill_max_width()).child((
                    Row(Modifier::new()
                        .fill_max_width()
                        .align_items(repose_core::AlignItems::CENTER))
                    .child((
                        Text("Quality")
                            .size(th.typography.body_medium)
                            .color(th.on_surface_variant),
                        Box(Modifier::new().flex_grow(1.0)),
                        Text(quality_labels[quality_idx as usize])
                            .size(th.typography.body_medium)
                            .color(th.on_surface),
                    )),
                    v_spacer(4.0),
                    material3::Slider(
                        quality_idx as f32,
                        (0.0, 4.0),
                        Some(1.0),
                        {
                            let store = store.clone();
                            move |v| {
                                let preset = match v.round() as i32 {
                                    0 => QualityPreset::Draft,
                                    1 => QualityPreset::Preview,
                                    2 => QualityPreset::Standard,
                                    3 => QualityPreset::High,
                                    _ => QualityPreset::Master,
                                };
                                store.state.export_quality.set(preset);
                            }
                        },
                        material3::SliderConfig {
                            modifier: Modifier::new().height(Dp(28.0)).fill_max_width(),
                            ..Default::default()
                        },
                    ),
                )),
            ),
            v_spacer(12.0),
            Box(Modifier::new().padding_values(repose_core::PaddingValues {
                left: Dp(12.0),
                right: Dp(12.0),
                top: Dp(0.0),
                bottom: Dp(0.0),
            }))
            .child(
                Row(Modifier::new()
                    .fill_max_width()
                    .align_items(repose_core::AlignItems::CENTER))
                .child((export_button, Box(Modifier::new().flex_grow(1.0)))),
            ),
            v_spacer(12.0),
            Box(Modifier::new().padding_values(repose_core::PaddingValues {
                left: Dp(12.0),
                right: Dp(12.0),
                top: Dp(0.0),
                bottom: Dp(0.0),
            }))
            .child(kv("Status", last_result.unwrap_or_else(|| "Idle".into()))),
        ]),
    )
}

fn h_spacer(w: f32) -> View {
    Box(Modifier::new().width(Dp(w)))
}

fn v_spacer(h: f32) -> View {
    Box(Modifier::new().height(Dp(h)))
}

fn kv(label: impl Into<String>, value: impl Into<String>) -> View {
    let th = theme();
    Row(Modifier::new()
        .fill_max_width()
        .height(Dp(22.0))
        .align_items(repose_core::AlignItems::CENTER))
    .child(vec![
        Text(label.into())
            .size(th.typography.body_medium)
            .color(th.on_surface_variant),
        Box(Modifier::new().flex_grow(1.0)),
        Text(value.into())
            .size(th.typography.body_medium)
            .color(th.on_surface),
    ])
}

fn playback_button(
    store: Rc<Store>,
    icon: repose_material::Symbol,
    cmd: snapshort_usecases::PlaybackCommand,
) -> View {
    material3::FilledTonalButton(
        Modifier::new().height(Dp(32.0)),
        move || store.dispatch_playback(cmd.clone()),
        Default::default(),
        move || Icon(icon).size(Sp(18.0)),
    )
}

fn playback_seek_rel(store: Rc<Store>, icon: repose_material::Symbol, delta_us: i64) -> View {
    use miniter_domain::Timestamp;
    material3::FilledTonalButton(
        Modifier::new().height(Dp(32.0)),
        move || {
            let cur = store.state.playhead.get().0;
            store.dispatch_playback(PlaybackCommand::Seek {
                timestamp: Timestamp((cur + delta_us).max(0)),
            });
        },
        Default::default(),
        move || Icon(icon).size(Sp(18.0)),
    )
}

fn format_us(us: i64) -> String {
    let abs = us.unsigned_abs();
    let millis = abs / 1000;
    let secs = millis / 1000;
    let mins = secs / 60;
    let hours = mins / 60;
    if hours > 0 {
        format!(
            "{:02}:{:02}:{:02}.{:03}",
            hours,
            mins % 60,
            secs % 60,
            millis % 1000
        )
    } else if mins > 0 {
        format!("{:02}:{:02}.{:03}", mins, secs % 60, millis % 1000)
    } else {
        format!("{}.{:03}s", secs, millis % 1000)
    }
}
