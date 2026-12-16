use super::dnd::{AssetDragPayload, as_drag_payload};
use crate::state::Store;
use miniter_domain::{Clip, ClipId, ClipKind, MediaDuration};
use miniter_usecases::EditCommand;
use repose_core::prelude::theme;
use repose_core::runtime::remember_state_with_key;
use repose_core::{Color, Modifier, view::View};
use repose_core::{Dp, Sp};
use repose_material::Icon;
use repose_material::material3;
use repose_ui::scroll::{ScrollArea, remember_scroll_state};
use repose_ui::textfield::{get_textfield_state, set_textfield_state};
use repose_ui::{
    BasicTextField, Box, Column, Row, Spacer, Text, TextFieldConfig, TextFieldState, TextStyle,
    ViewExt,
};
use snapshort_ui_core::Icons;
use snapshort_usecases::{Asset, AssetCommand, AssetStatus, AssetType};
use std::rc::Rc;

pub fn assets_panel(store: Rc<Store>) -> View {
    let th = theme();
    let assets = store.state.assets.get();
    let query = store.state.asset_search_query.get();

    const SEARCH_KEY: u64 = 0x4153534554u64;
    let search_state = get_textfield_state(SEARCH_KEY).unwrap_or_else(|| {
        let s = Rc::new(std::cell::RefCell::new(TextFieldState::new()));
        s.borrow_mut().text = query.clone();
        set_textfield_state(SEARCH_KEY, s.clone());
        s
    });

    let search = Row(Modifier::new()
        .fill_max_width()
        .background(th.surface)
        .padding_values(repose_core::PaddingValues {
            left: Dp(12.0),
            right: Dp(12.0),
            top: Dp(6.0),
            bottom: Dp(4.0),
        })
        .align_items(repose_core::AlignItems::CENTER))
    .child(BasicTextField(
        search_state.clone(),
        Modifier::new()
            .flex_grow(1.0)
            .height(Dp(32.0))
            .background(th.surface_variant.with_alpha(80))
            .border(Dp(1.0), th.outline, Dp(8.0))
            .padding_values(repose_core::PaddingValues {
                left: Dp(10.0),
                right: Dp(10.0),
                top: Dp(0.0),
                bottom: Dp(0.0),
            }),
        "Search…",
        TextFieldConfig {
            on_change: Some(Rc::new({
                let store = store.clone();
                move |v| {
                    store.state.asset_search_query.set(v);
                }
            })),
            ..Default::default()
        },
    ));

    let header = Column(
        Modifier::new()
            .fill_max_width()
            .background(th.surface)
            .padding_values(repose_core::PaddingValues {
                left: Dp(12.0),
                right: Dp(12.0),
                top: Dp(8.0),
                bottom: Dp(6.0),
            })
            .gap(Dp(2.0)),
    )
    .child((
        Row(Modifier::new()
            .align_items(repose_core::AlignItems::CENTER)
            .gap(Dp(8.0)))
        .child((
            Icon(Icons::movie).size(Sp(18.0)).color(th.primary),
            Text("Assets").size(Sp(13.0)).color(th.on_surface),
            Text(format!("· {} items", assets.len()))
                .size(Sp(11.0))
                .color(th.on_surface_variant)
                .single_line(),
        )),
        Row(Modifier::new()).child(material3::TextButton(
            Modifier::new(),
            {
                let store = store.clone();
                move || {
                    let next = !store.state.auto_proxy.get();
                    store.state.auto_proxy.set(next);
                    store.dispatch_asset(AssetCommand::SetProxyPolicy {
                        auto_generate: next,
                        min_width: 1920,
                    });
                }
            },
            material3::ButtonConfig {
                height: Dp(28.0),
                ..Default::default()
            },
            {
                let label = if store.state.auto_proxy.get() {
                    "Auto-proxy on"
                } else {
                    "Auto-proxy off"
                };
                move || Text(label).size(Sp(11.0))
            },
        )),
    ));

    let filtered: Vec<&Asset> = if query.is_empty() {
        assets.iter().collect()
    } else {
        let q = query.to_lowercase();
        assets
            .iter()
            .filter(|a| a.name.to_lowercase().contains(&q))
            .collect()
    };

    let list = if assets.is_empty() {
        Column(
            Modifier::new()
                .fill_max_size()
                .align_items(repose_core::AlignItems::CENTER)
                .justify_content(repose_core::AlignContent::CENTER)
                .padding(Dp(16.0)),
        )
        .child((
            Text("No assets yet")
                .size(Sp(13.0))
                .color(th.on_surface_variant),
            Box(Modifier::new().height(Dp(6.0))),
            Text("Import media to get started.")
                .size(Sp(11.0))
                .color(th.on_surface_variant.with_alpha(160)),
        ))
    } else if filtered.is_empty() {
        Column(
            Modifier::new()
                .fill_max_size()
                .align_items(repose_core::AlignItems::CENTER)
                .justify_content(repose_core::AlignContent::CENTER)
                .padding(Dp(16.0)),
        )
        .child((
            Text("No matches")
                .size(Sp(13.0))
                .color(th.on_surface_variant),
            Box(Modifier::new().height(Dp(6.0))),
            Text("Try a different search term.")
                .size(Sp(11.0))
                .color(th.on_surface_variant.with_alpha(160)),
        ))
    } else {
        let rows: Vec<View> = filtered
            .iter()
            .enumerate()
            .map(|(idx, asset)| asset_item(asset, idx, store.clone()))
            .collect();

        ScrollArea(
            Modifier::new().fill_max_size(),
            remember_scroll_state("assets_list"),
            Column(Modifier::new().fill_max_width()).child(rows),
        )
    };

    let footer = Column(
        Modifier::new()
            .fill_max_width()
            .background(th.surface)
            .border(Dp(1.0), th.outline, Dp(0.0))
            .padding_values(repose_core::PaddingValues {
                left: Dp(12.0),
                right: Dp(12.0),
                top: Dp(8.0),
                bottom: Dp(6.0),
            })
            .gap(Dp(4.0)),
    )
    .child((
        material3::Button(
            Modifier::new().fill_max_width(),
            {
                let store = store.clone();
                move || {
                    crate::pickers::start_picker(
                        &store,
                        crate::pickers::ActivePicker::ImportMedia(
                            crate::pickers::pick_media_files(),
                        ),
                    );
                }
            },
            Default::default(),
            move || Text("Import Media"),
        ),
        Text("Drag files to timeline")
            .size(Sp(11.0))
            .color(th.on_surface_variant)
            .single_line()
            .overflow_ellipsize(),
    ));

    Column(Modifier::new().fill_max_size().background(th.background)).child((
        search,
        header,
        offline_banner(&assets, store.clone()),
        Box(Modifier::new()
            .height(Dp(1.0))
            .background(th.outline.with_alpha(128))),
        Row(Modifier::new().flex_grow(1.0).flex_shrink(1.0)).child(list),
        Box(Modifier::new()
            .height(Dp(1.0))
            .background(th.outline.with_alpha(128))),
        footer,
    ))
}

/// Warning strip while files are missing: per-file Relink buttons live on
/// the rows; this offers the folder-wide search. Native only (web has no
/// filesystem to search).
#[cfg(not(target_arch = "wasm32"))]
fn offline_banner(assets: &[Asset], store: Rc<Store>) -> View {
    let th = theme();
    let offline = assets
        .iter()
        .filter(|a| matches!(a.status, AssetStatus::Offline))
        .count();
    if offline == 0 {
        return Box(Modifier::new().height(Dp(0.0)));
    }
    Row(Modifier::new()
        .fill_max_width()
        .background(th.error_container.with_alpha(90))
        .padding_values(repose_core::PaddingValues {
            left: Dp(12.0),
            right: Dp(12.0),
            top: Dp(6.0),
            bottom: Dp(6.0),
        })
        .align_items(repose_core::AlignItems::CENTER)
        .gap(Dp(8.0)))
    .child(vec![
        Icon(Icons::warning)
            .size(Sp(16.0))
            .color(th.on_error_container),
        Text(format!(
            "{offline} media file(s) offline — moved or renamed?"
        ))
        .size(Sp(11.0))
        .color(th.on_error_container),
        Spacer().modifier(Modifier::new().flex_grow(1.0)),
        material3::TextButton(
            Modifier::new(),
            {
                let store = store.clone();
                move || {
                    crate::pickers::start_picker(
                        &store,
                        crate::pickers::ActivePicker::RelinkSearch(
                            crate::pickers::pick_relink_file("Pick any file in the missing folder"),
                        ),
                    );
                }
            },
            Default::default(),
            move || Text("Search folder…").size(Sp(11.0)),
        ),
    ])
}

#[cfg(target_arch = "wasm32")]
fn offline_banner(_assets: &[Asset], _store: Rc<Store>) -> View {
    Box(Modifier::new().height(Dp(0.0)))
}

fn asset_item(asset: &Asset, idx: usize, store: Rc<Store>) -> View {
    let th = theme();
    let narrow = repose_core::get_window_container_width() < 1100.0;

    let (type_icon, type_label, type_tint) = match asset.asset_type {
        AssetType::Video => (Icons::movie, "Video", th.primary),
        AssetType::Audio => (Icons::music_note, "Audio", th.tertiary),
        AssetType::Image => (Icons::image, "Image", th.secondary),
        AssetType::Sequence => (Icons::burst_mode, "Sequence", th.secondary),
    };

    let (status_label, status_progress) = match &asset.status {
        snapshort_usecases::AssetStatus::Pending => ("Pending".to_string(), None),
        snapshort_usecases::AssetStatus::Analyzing { progress } => (
            format!("Analyzing {progress}%"),
            Some(*progress as f32 / 100.0),
        ),
        snapshort_usecases::AssetStatus::Ready => ("Ready".to_string(), None),
        snapshort_usecases::AssetStatus::ProxyGenerating { progress } => {
            (format!("Proxy {progress}%"), Some(*progress as f32 / 100.0))
        }
        snapshort_usecases::AssetStatus::ProxyReady => ("Proxy Ready".to_string(), None),
        snapshort_usecases::AssetStatus::Offline => ("Offline".to_string(), None),
        snapshort_usecases::AssetStatus::Error(e) => (format!("Error: {e}"), None),
    };

    let duration = asset
        .media_info
        .as_ref()
        .map(|m| format!("{:.1}s", (m.duration_ms as f64) / 1000.0))
        .unwrap_or_else(|| "-".to_string());

    let selected = store.state.selected_asset_id.get() == Some(asset.id);

    let bg = if selected {
        th.primary_container.with_alpha(100)
    } else if idx % 2 == 0 {
        th.surface
    } else {
        th.surface_container_low
    };

    let border = if selected {
        th.primary
    } else {
        th.outline.with_alpha(160)
    };

    let row = Row(Modifier::new()
        .key(idx as u64)
        .fill_max_width()
        .height(Dp(64.0))
        .padding_values(repose_core::PaddingValues {
            left: Dp(8.0),
            right: Dp(8.0),
            top: Dp(8.0),
            bottom: Dp(8.0),
        })
        .align_items(repose_core::AlignItems::CENTER)
        .background(bg)
        .border(Dp(1.0), border, Dp(10.0))
        .clip_rounded(Dp(10.0))
        .on_drag_start({
            let asset_id = asset.id;
            move |_| Some(as_drag_payload(AssetDragPayload { asset_id }))
        })
        .clickable()
        .on_click({
            let store = store.clone();
            let asset_id = asset.id;
            move || {
                store.state.selected_asset_id.set(Some(asset_id));
                store.state.selected_clip_id.set(None);
            }
        }))
    .child(vec![
        Box(Modifier::new()
            .size(Dp(36.0), Dp(36.0))
            .background(th.surface_variant)
            .clip_rounded(Dp(10.0))
            .align_items(repose_core::AlignItems::CENTER)
            .justify_content(repose_core::AlignContent::CENTER))
        .child(Icon(type_icon).size(Sp(20.0)).color(type_tint)),
        Box(Modifier::new().width(Dp(8.0))),
        Column(Modifier::new().flex_grow(1.0)).child((
            Row(Modifier::new()
                .fill_max_width()
                .align_items(repose_core::AlignItems::CENTER)
                .gap(Dp(6.0)))
            .child((
                Text(asset.name.clone())
                    .size(Sp(12.0))
                    .color(th.on_surface)
                    .single_line()
                    .overflow_ellipsize()
                    .modifier(Modifier::new().flex_grow(1.0)),
                if narrow {
                    Box(Modifier::new()
                        .width(Dp(0.0))
                        .height(Dp(0.0))
                        .hit_passthrough())
                } else {
                    Text(duration.clone())
                        .size(Sp(10.0))
                        .color(th.on_surface_variant)
                        .single_line()
                },
                if narrow {
                    Box(Modifier::new()
                        .width(Dp(0.0))
                        .height(Dp(0.0))
                        .hit_passthrough())
                } else {
                    status_widget(&asset.status, &status_label, status_progress, th)
                },
            )),
            Box(Modifier::new().height(Dp(3.0))),
            Row(Modifier::new()
                .fill_max_width()
                .align_items(repose_core::AlignItems::CENTER)
                .gap(Dp(6.0)))
            .child(vec![
                chip(type_label, type_tint, type_tint.with_alpha(24)),
                Box(Modifier::new().flex_grow(1.0)),
                Row(Modifier::new()
                    .align_items(repose_core::AlignItems::CENTER)
                    .gap(Dp(2.0)))
                .child(vec![
                    {
                        let is_ready = asset.media_info.is_some();
                        let add_btn = if is_ready {
                            material3::IconButton(
                                Icon(Icons::add).size(Sp(16.0)),
                                {
                                    let store = store.clone();
                                    let asset_id = asset.id;
                                    move || {
                                        let assets = store.state.assets.get();
                                        let Some(asset) = assets.iter().find(|a| a.id == asset_id)
                                        else {
                                            return;
                                        };
                                        let Some(ref info) = asset.media_info else {
                                            store
                                                .state
                                                .status_msg
                                                .set("Asset is still being analyzed".into());
                                            return;
                                        };
                                        let duration_us = (info.duration_ms as i64 * 1000).max(1);
                                        let is_video = matches!(
                                            asset.asset_type,
                                            AssetType::Video
                                                | AssetType::Image
                                                | AssetType::Sequence
                                        );
                                        let (width, height, fps) = info
                                            .primary_video()
                                            .map(|v| (v.width, v.height, v.fps))
                                            .unwrap_or((1920, 1080, 30.0));
                                        let (sample_rate, channels) = info
                                            .primary_audio()
                                            .map(|a| (a.sample_rate, a.channels))
                                            .unwrap_or((48000, 2));
                                        let clip_kind = if is_video {
                                            ClipKind::Video(miniter_domain::VideoClip {
                                                // Original, not proxy: the export must
                                                // never encode a proxy.
                                                source_path: asset
                                                    .path
                                                    .to_string_lossy()
                                                    .to_string(),
                                                width,
                                                height,
                                                fps,
                                                filters: vec![],
                                                audio_filters: vec![],
                                                masks: vec![],
                                            })
                                        } else {
                                            ClipKind::Audio(miniter_domain::AudioClip {
                                                source_path: asset
                                                    .path
                                                    .to_string_lossy()
                                                    .to_string(),
                                                sample_rate,
                                                channels,
                                                filters: vec![],
                                            })
                                        };
                                        let clip = Clip {
                                            id: ClipId::new(),
                                            timeline_start: store.state.playhead.get(),
                                            timeline_duration: MediaDuration::from_micros(
                                                duration_us,
                                            ),
                                            source_start: MediaDuration::ZERO,
                                            source_end: MediaDuration::from_micros(duration_us),
                                            source_total_duration: MediaDuration::from_micros(
                                                duration_us,
                                            ),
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
                                    }
                                },
                                material3::IconButtonConfig {
                                    container_size: Some(Dp(if narrow { 24.0 } else { 30.0 })),
                                    shape_radius: Some(Dp(9.0)),
                                    ..Default::default()
                                },
                            )
                        } else {
                            material3::IconButton(
                                Icon(Icons::info).size(Sp(16.0)),
                                {
                                    let store = store.clone();
                                    move || {
                                        store
                                            .state
                                            .status_msg
                                            .set("Asset is still being analyzed".into());
                                    }
                                },
                                material3::IconButtonConfig {
                                    container_size: Some(Dp(if narrow { 24.0 } else { 30.0 })),
                                    shape_radius: Some(Dp(9.0)),
                                    ..Default::default()
                                },
                            )
                        };
                        add_btn
                    },
                    if narrow {
                        Box(Modifier::new()
                            .width(Dp(0.0))
                            .height(Dp(0.0))
                            .hit_passthrough())
                    } else {
                        material3::IconButton(
                            Icon(Icons::bolt).size(Sp(16.0)),
                            {
                                let store = store.clone();
                                let asset_id = asset.id;
                                move || {
                                    store.dispatch_asset(AssetCommand::GenerateProxy { asset_id });
                                }
                            },
                            material3::IconButtonConfig {
                                container_size: Some(Dp(if narrow { 24.0 } else { 30.0 })),
                                shape_radius: Some(Dp(9.0)),
                                ..Default::default()
                            },
                        )
                    },
                    material3::IconButton(
                        Icon(Icons::delete).size(Sp(16.0)),
                        {
                            let store = store.clone();
                            let asset_id = asset.id;
                            move || {
                                store.dispatch_asset(AssetCommand::Delete { asset_id });
                            }
                        },
                        material3::IconButtonConfig {
                            container_size: Some(Dp(if narrow { 24.0 } else { 30.0 })),
                            shape_radius: Some(Dp(9.0)),
                            ..Default::default()
                        },
                    ),
                    relink_button(asset, store.clone()),
                ]),
            ]),
        )),
    ]);

    row
}

fn chip(label: &str, fg: Color, bg: Color) -> View {
    Box(Modifier::new()
        .padding_values(repose_core::PaddingValues {
            left: Dp(8.0),
            right: Dp(8.0),
            top: Dp(3.0),
            bottom: Dp(3.0),
        })
        .background(bg)
        .clip_rounded(Dp(999.0)))
    .child(Text(label).size(Sp(10.0)).color(fg))
}

fn status_widget(
    status: &snapshort_usecases::AssetStatus,
    label: &str,
    progress: Option<f32>,
    th: repose_core::Theme,
) -> View {
    match (status, progress) {
        (_, Some(progress)) => Column(Modifier::new().width(Dp(80.0)).gap(Dp(2.0))).child((
            Text(label).size(Sp(9.0)).color(th.on_surface_variant),
            material3::LinearProgressIndicator(
                Some(progress),
                material3::LinearProgressIndicatorConfig {
                    modifier: Modifier::new().height(Dp(4.0)).fill_max_width(),
                    ..Default::default()
                },
            ),
        )),
        (snapshort_usecases::AssetStatus::Offline, None) => {
            chip(label, th.on_error_container, th.error_container)
        }
        _ => chip(label, th.on_surface_variant, th.surface_variant),
    }
}

/// Per-row Relink action for offline assets (native only). The picked file
/// becomes the new source; siblings auto-relink from its folder.
#[cfg(not(target_arch = "wasm32"))]
fn relink_button(asset: &Asset, store: Rc<Store>) -> View {
    let narrow = repose_core::get_window_container_width() < 1100.0;
    if !matches!(asset.status, AssetStatus::Offline) {
        return Box(Modifier::new().width(Dp(0.0)));
    }
    material3::IconButton(
        Icon(Icons::folder_open).size(Sp(16.0)),
        {
            let store = store.clone();
            let asset_id = asset.id;
            move || {
                crate::pickers::start_picker(
                    &store,
                    crate::pickers::ActivePicker::RelinkAsset {
                        picker: crate::pickers::pick_relink_file("Locate the missing file"),
                        asset_id,
                    },
                );
            }
        },
        material3::IconButtonConfig {
            container_size: Some(Dp(if narrow { 24.0 } else { 30.0 })),
            shape_radius: Some(Dp(9.0)),
            ..Default::default()
        },
    )
}

#[cfg(target_arch = "wasm32")]
fn relink_button(_asset: &Asset, _store: Rc<Store>) -> View {
    Box(Modifier::new().width(Dp(0.0)))
}
