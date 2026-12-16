use crate::state::Store;
use miniter_domain::{
    AudioClip, BlendMode, BlurKind, Clip, ClipId, ClipKind, Easing, Keyframe, KeyframeCurve,
    MaskComposition, MaskEffect, MaskMode, MaskOperation, MaskShape, MaskSource, MaskTransform,
    MediaDuration, ShapeClip, ShapeKind, ShapeStyle, SubtitleClip, TextAlignment, TextOverlay,
    TextStyle, Timestamp, Track, Transition, TransitionKind, VideoClip,
    filter::VideoEffect,
    filter::VideoFilter,
    filter::{AudioFilter, EqPreset, ReverbPreset},
};
use miniter_usecases::EditCommand;
use repose_core::{AlignItems, Color, Modifier, PaddingValues, View, prelude::theme};
use repose_core::{Dp, Sp};
use repose_material::{Icon, material3};
use repose_ui::{
    BasicTextField, Box, Column, Row, Text, TextFieldConfig, TextFieldState,
    TextStyle as ReposeTextStyle, ViewExt,
    scroll::{ScrollArea, remember_scroll_state},
    textfield::{get_textfield_state, set_textfield_state},
};
use snapshort_ui_core::Icons;
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub(crate) fn flag_get(store: &Store, key: &str) -> bool {
    store
        .state
        .inspector_flags
        .borrow()
        .get(key)
        .copied()
        .unwrap_or(false)
}

pub(crate) fn flag_set(store: &Store, key: &str, val: bool) {
    store
        .state
        .inspector_flags
        .borrow_mut()
        .insert(key.to_owned(), val);
    repose_core::request_frame();
}

fn flag_toggle(store: &Store, key: &str) {
    let v = !flag_get(store, key);
    flag_set(store, key, v);
}

fn str_val_get(store: &Store, key: &str) -> Option<String> {
    store.state.inspector_strings.borrow().get(key).cloned()
}

fn str_val_set(store: &Store, key: &str, val: String) {
    store
        .state
        .inspector_strings
        .borrow_mut()
        .insert(key.to_owned(), val);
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
        .align_items(AlignItems::CENTER))
    .child(vec![
        Text(label.into())
            .size(Sp(11.0))
            .color(th.on_surface_variant),
        Box(Modifier::new().flex_grow(1.0)),
        Text(value.into()).size(Sp(11.0)).color(th.on_surface),
    ])
}

fn section_header(label: &str) -> View {
    let th = theme();
    Column(Modifier::new().fill_max_width()).child((
        v_spacer(8.0),
        Box(Modifier::new()
            .fill_max_width()
            .height(Dp(1.0))
            .background(th.outline.with_alpha(80))),
        v_spacer(6.0),
        Text(label).size(Sp(11.0)).color(th.primary),
        v_spacer(4.0),
    ))
}

fn slider_row(
    label: &str,
    value: f32,
    min: f32,
    max: f32,
    step: Option<f32>,
    display: impl Fn(f32) -> String + 'static,
    on_change: impl Fn(f32) + 'static,
) -> View {
    let th = theme();
    let display_val = display(value);
    Column(
        Modifier::new()
            .fill_max_width()
            .padding_values(PaddingValues {
                left: Dp(0.0),
                right: Dp(0.0),
                top: Dp(2.0),
                bottom: Dp(2.0),
            }),
    )
    .child((
        Row(Modifier::new()
            .fill_max_width()
            .align_items(AlignItems::CENTER))
        .child((
            Text(label).size(Sp(11.0)).color(th.on_surface_variant),
            Box(Modifier::new().flex_grow(1.0)),
            Text(display_val).size(Sp(10.0)).color(th.on_surface),
        )),
        material3::Slider(
            value,
            (min, max),
            step,
            on_change,
            material3::SliderConfig {
                modifier: Modifier::new().fill_max_width().height(Dp(28.0)),
                active_track_color: th.primary,
                inactive_track_color: th.surface_container_highest,
                thumb_color: th.primary,
                ..Default::default()
            },
        ),
    ))
}

fn slider_row_with_kf(
    label: &str,
    value: f32,
    min: f32,
    max: f32,
    step: Option<f32>,
    display: impl Fn(f32) -> String + 'static,
    on_change: impl Fn(f32) + 'static,
    has_kf: bool,
    on_kf_toggle: impl Fn() + 'static,
) -> View {
    let th = theme();
    let display_val = display(value);
    Column(
        Modifier::new()
            .fill_max_width()
            .padding_values(PaddingValues {
                left: Dp(0.0),
                right: Dp(0.0),
                top: Dp(2.0),
                bottom: Dp(2.0),
            }),
    )
    .child((
        Row(Modifier::new()
            .fill_max_width()
            .align_items(AlignItems::CENTER))
        .child((
            Text(label).size(Sp(11.0)).color(th.on_surface_variant),
            Box(Modifier::new().flex_grow(1.0)),
            material3::IconButton(
                Icon(Icons::diamond).size(Sp(12.0)).color(if has_kf {
                    th.primary
                } else {
                    th.on_surface_variant
                }),
                on_kf_toggle,
                material3::IconButtonConfig {
                    container_size: Some(Dp(28.0)),
                    shape_radius: Some(Dp(8.0)),
                    ..Default::default()
                },
            ),
            h_spacer(4.0),
            Text(display_val).size(Sp(10.0)).color(th.on_surface),
        )),
        material3::Slider(
            value,
            (min, max),
            step,
            on_change,
            material3::SliderConfig {
                modifier: Modifier::new().fill_max_width().height(Dp(28.0)),
                active_track_color: th.primary,
                inactive_track_color: th.surface_container_highest,
                thumb_color: th.primary,
                ..Default::default()
            },
        ),
    ))
}

fn fmt_us(us: i64) -> String {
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

fn fmt_pct(v: f32) -> String {
    format!("{}%", (v * 100.0).round() as i32)
}

fn clip_name(clip: &Clip) -> String {
    match &clip.kind {
        ClipKind::Video(v) => v
            .source_path
            .split('/')
            .last()
            .or_else(|| v.source_path.split('\\').last())
            .unwrap_or("Video")
            .to_string(),
        ClipKind::Audio(a) => a
            .source_path
            .split('/')
            .last()
            .or_else(|| a.source_path.split('\\').last())
            .unwrap_or("Audio")
            .to_string(),
        ClipKind::Text(t) => {
            // Char-boundary safe: a byte slice panicked on any clip whose
            // text crosses 30 bytes with a multi-byte character.
            if t.text.chars().count() > 30 {
                let mut short: String = t.text.chars().take(30).collect();
                short.push('…');
                short
            } else {
                t.text.clone()
            }
        }
        ClipKind::Subtitle(s) => s
            .source_path
            .split('/')
            .last()
            .or_else(|| s.source_path.split('\\').last())
            .unwrap_or("Subtitle")
            .to_string(),
        _ => "Clip".to_string(),
    }
}

fn filter_label(filter: &VideoFilter) -> &'static str {
    match filter {
        VideoFilter::Brightness { .. } => "Brightness",
        VideoFilter::Contrast { .. } => "Contrast",
        VideoFilter::Saturation { .. } => "Saturation",
        VideoFilter::Grayscale => "Grayscale",
        VideoFilter::Blur { .. } => "Blur",
        VideoFilter::Sharpen { .. } => "Sharpen",
        VideoFilter::Enhance { .. } => "Enhance",
        VideoFilter::Stabilize { .. } => "Stabilize",
        VideoFilter::BackgroundBlur { .. } => "Background Blur",
        VideoFilter::SubjectBlur { .. } => "Subject Blur",
        VideoFilter::SubjectCutout { .. } => "Subject Cutout",
        VideoFilter::Sepia => "Sepia",
        VideoFilter::Hue { .. } => "Hue",
        VideoFilter::Crop { .. } => "Crop",
        VideoFilter::Rotate { .. } => "Rotate",
        VideoFilter::Flip { .. } => "Flip",
        VideoFilter::Transform { .. } => "Transform",
        VideoFilter::Speed { .. } => "Speed",
        VideoFilter::Opacity { .. } => "Opacity",
        VideoFilter::BlendMode { .. } => "Blend",
        VideoFilter::Reverse => "Reverse",
        VideoFilter::ColorGrade { .. } => "Color Grade",
        VideoFilter::Lut { .. } => "LUT",
        VideoFilter::ChromaKey { .. } => "Chroma Key",
        VideoFilter::CanvasBackground { .. } => "Canvas Background",
        VideoFilter::Mosaic { .. } => "Mosaic",
        VideoFilter::Posterize { .. } => "Posterize",
        VideoFilter::Duotone { .. } => "Duotone",
        VideoFilter::Grain { .. } => "Grain",
        VideoFilter::Vignette { .. } => "Vignette",
        VideoFilter::Invert => "Invert",
        VideoFilter::Solarize => "Solarize",
        VideoFilter::MirrorHorizontal => "Mirror H",
        VideoFilter::MirrorVertical => "Mirror V",
        VideoFilter::ChromaticAberration { .. } => "Chromatic Aberration",
        VideoFilter::Swirl { .. } => "Swirl",
        VideoFilter::EdgeDetect => "Edge Detect",
        _ => "Unknown",
    }
}

struct ParamSliderDef {
    label: &'static str,
    value: f32,
    min: f32,
    max: f32,
    step: Option<f32>,
}

fn filter_param_sliders(filter: &VideoFilter) -> Vec<ParamSliderDef> {
    match filter {
        VideoFilter::Brightness { value } => vec![ParamSliderDef {
            label: "Value",
            value: *value,
            min: -1.0,
            max: 1.0,
            step: Some(0.01),
        }],
        VideoFilter::Contrast { value } => vec![ParamSliderDef {
            label: "Value",
            value: *value,
            min: 0.0,
            max: 2.0,
            step: Some(0.01),
        }],
        VideoFilter::Saturation { value } => vec![ParamSliderDef {
            label: "Value",
            value: *value,
            min: 0.0,
            max: 2.0,
            step: Some(0.01),
        }],
        VideoFilter::Grayscale => vec![],
        VideoFilter::Blur {
            radius,
            kind,
            angle,
        } => {
            let mut defs = vec![ParamSliderDef {
                label: "Radius",
                value: *radius,
                min: 0.0,
                max: 50.0,
                step: Some(0.5),
            }];
            if matches!(kind, BlurKind::Motion) {
                defs.push(ParamSliderDef {
                    label: "Angle",
                    value: *angle,
                    min: 0.0,
                    max: 360.0,
                    step: Some(1.0),
                });
            }
            defs
        }
        VideoFilter::Sharpen { amount } => vec![ParamSliderDef {
            label: "Amount",
            value: *amount,
            min: 0.0,
            max: 5.0,
            step: Some(0.1),
        }],
        VideoFilter::Enhance {
            brightness,
            contrast,
            saturation,
            sharpness,
        } => vec![
            ParamSliderDef {
                label: "Brightness",
                value: *brightness,
                min: -1.0,
                max: 1.0,
                step: Some(0.01),
            },
            ParamSliderDef {
                label: "Contrast",
                value: *contrast,
                min: 0.0,
                max: 2.0,
                step: Some(0.01),
            },
            ParamSliderDef {
                label: "Saturation",
                value: *saturation,
                min: 0.0,
                max: 2.0,
                step: Some(0.01),
            },
            ParamSliderDef {
                label: "Sharpness",
                value: *sharpness,
                min: 0.0,
                max: 5.0,
                step: Some(0.1),
            },
        ],
        VideoFilter::Stabilize { smoothness, .. } => vec![ParamSliderDef {
            label: "Smoothness",
            value: *smoothness,
            min: 0.0,
            max: 1.0,
            step: Some(0.01),
        }],
        VideoFilter::BackgroundBlur {
            radius,
            tolerance,
            softness,
            ..
        } => vec![
            ParamSliderDef {
                label: "Radius",
                value: *radius,
                min: 0.0,
                max: 50.0,
                step: Some(0.5),
            },
            ParamSliderDef {
                label: "Tolerance",
                value: *tolerance,
                min: 0.0,
                max: 1.0,
                step: Some(0.01),
            },
            ParamSliderDef {
                label: "Softness",
                value: *softness,
                min: 0.0,
                max: 1.0,
                step: Some(0.01),
            },
        ],
        VideoFilter::SubjectBlur { radius, feather } => vec![
            ParamSliderDef {
                label: "Radius",
                value: *radius,
                min: 0.0,
                max: 50.0,
                step: Some(0.5),
            },
            ParamSliderDef {
                label: "Feather",
                value: *feather,
                min: 0.0,
                max: 1.0,
                step: Some(0.01),
            },
        ],
        VideoFilter::SubjectCutout { feather } => vec![ParamSliderDef {
            label: "Feather",
            value: *feather,
            min: 0.0,
            max: 1.0,
            step: Some(0.01),
        }],
        VideoFilter::Sepia => vec![],
        VideoFilter::Hue { degrees } => vec![ParamSliderDef {
            label: "Degrees",
            value: *degrees,
            min: 0.0,
            max: 360.0,
            step: Some(1.0),
        }],
        VideoFilter::Crop {
            left,
            top,
            right,
            bottom,
        } => {
            vec![
                ParamSliderDef {
                    label: "Left",
                    value: *left,
                    min: 0.0,
                    max: 1.0,
                    step: Some(0.01),
                },
                ParamSliderDef {
                    label: "Top",
                    value: *top,
                    min: 0.0,
                    max: 1.0,
                    step: Some(0.01),
                },
                ParamSliderDef {
                    label: "Right",
                    value: *right,
                    min: 0.0,
                    max: 1.0,
                    step: Some(0.01),
                },
                ParamSliderDef {
                    label: "Bottom",
                    value: *bottom,
                    min: 0.0,
                    max: 1.0,
                    step: Some(0.01),
                },
            ]
        }
        VideoFilter::Rotate { degrees } => vec![ParamSliderDef {
            label: "Degrees",
            value: *degrees,
            min: -180.0,
            max: 180.0,
            step: Some(1.0),
        }],
        VideoFilter::Flip { .. } => vec![],
        VideoFilter::Transform {
            scale,
            translate_x,
            translate_y,
            rotate,
            ..
        } => {
            vec![
                ParamSliderDef {
                    label: "Scale",
                    value: *scale,
                    min: 0.0,
                    max: 4.0,
                    step: Some(0.01),
                },
                ParamSliderDef {
                    label: "Pan X",
                    value: *translate_x,
                    min: -2000.0,
                    max: 2000.0,
                    step: Some(1.0),
                },
                ParamSliderDef {
                    label: "Pan Y",
                    value: *translate_y,
                    min: -2000.0,
                    max: 2000.0,
                    step: Some(1.0),
                },
                ParamSliderDef {
                    label: "Rotate",
                    value: *rotate,
                    min: -180.0,
                    max: 180.0,
                    step: Some(0.5),
                },
            ]
        }
        VideoFilter::Speed { factor } => vec![ParamSliderDef {
            label: "Factor",
            value: *factor as f32,
            min: 0.1,
            max: 10.0,
            step: Some(0.1),
        }],
        VideoFilter::Opacity { value } => vec![ParamSliderDef {
            label: "Value",
            value: *value,
            min: 0.0,
            max: 1.0,
            step: Some(0.01),
        }],
        VideoFilter::BlendMode { .. } => vec![],
        VideoFilter::Reverse => vec![],
        VideoFilter::ColorGrade {
            brightness,
            contrast,
            saturation,
            vibrance,
            temperature,
            tint,
            exposure,
            gamma,
            lift,
            gain,
            highlights,
            shadows,
        } => vec![
            ParamSliderDef {
                label: "Brightness",
                value: *brightness,
                min: -1.0,
                max: 1.0,
                step: Some(0.01),
            },
            ParamSliderDef {
                label: "Contrast",
                value: *contrast,
                min: 0.0,
                max: 2.0,
                step: Some(0.01),
            },
            ParamSliderDef {
                label: "Saturation",
                value: *saturation,
                min: 0.0,
                max: 2.0,
                step: Some(0.01),
            },
            ParamSliderDef {
                label: "Vibrance",
                value: *vibrance,
                min: -1.0,
                max: 1.0,
                step: Some(0.01),
            },
            ParamSliderDef {
                label: "Temperature",
                value: *temperature,
                min: -1.0,
                max: 1.0,
                step: Some(0.01),
            },
            ParamSliderDef {
                label: "Tint",
                value: *tint,
                min: -1.0,
                max: 1.0,
                step: Some(0.01),
            },
            ParamSliderDef {
                label: "Exposure",
                value: *exposure,
                min: -2.0,
                max: 2.0,
                step: Some(0.01),
            },
            ParamSliderDef {
                label: "Gamma",
                value: *gamma,
                min: 0.0,
                max: 2.0,
                step: Some(0.01),
            },
            ParamSliderDef {
                label: "Lift",
                value: *lift,
                min: -1.0,
                max: 1.0,
                step: Some(0.01),
            },
            ParamSliderDef {
                label: "Gain",
                value: *gain,
                min: 0.0,
                max: 2.0,
                step: Some(0.01),
            },
            ParamSliderDef {
                label: "Highlights",
                value: *highlights,
                min: -1.0,
                max: 1.0,
                step: Some(0.01),
            },
            ParamSliderDef {
                label: "Shadows",
                value: *shadows,
                min: -1.0,
                max: 1.0,
                step: Some(0.01),
            },
        ],
        VideoFilter::Lut { strength, .. } => vec![ParamSliderDef {
            label: "Strength",
            value: *strength,
            min: 0.0,
            max: 1.0,
            step: Some(0.01),
        }],
        VideoFilter::ChromaKey {
            tolerance,
            softness,
            spill,
            ..
        } => vec![
            ParamSliderDef {
                label: "Tolerance",
                value: *tolerance,
                min: 0.0,
                max: 1.0,
                step: Some(0.01),
            },
            ParamSliderDef {
                label: "Softness",
                value: *softness,
                min: 0.0,
                max: 1.0,
                step: Some(0.01),
            },
            ParamSliderDef {
                label: "Spill",
                value: *spill,
                min: 0.0,
                max: 1.0,
                step: Some(0.01),
            },
        ],
        VideoFilter::Mosaic { size, .. } => vec![ParamSliderDef {
            label: "Size",
            value: *size,
            min: 1.0,
            max: 100.0,
            step: Some(1.0),
        }],
        VideoFilter::Posterize { levels } => vec![ParamSliderDef {
            label: "Levels",
            value: *levels,
            min: 2.0,
            max: 32.0,
            step: Some(1.0),
        }],
        VideoFilter::Grain { amount, size } => vec![
            ParamSliderDef {
                label: "Amount",
                value: *amount,
                min: 0.0,
                max: 1.0,
                step: Some(0.01),
            },
            ParamSliderDef {
                label: "Size",
                value: *size,
                min: 0.5,
                max: 8.0,
                step: Some(0.5),
            },
        ],
        VideoFilter::Vignette {
            amount,
            radius,
            softness,
        } => vec![
            ParamSliderDef {
                label: "Amount",
                value: *amount,
                min: 0.0,
                max: 1.0,
                step: Some(0.01),
            },
            ParamSliderDef {
                label: "Radius",
                value: *radius,
                min: 0.0,
                max: 1.0,
                step: Some(0.01),
            },
            ParamSliderDef {
                label: "Softness",
                value: *softness,
                min: 0.0,
                max: 1.0,
                step: Some(0.01),
            },
        ],
        VideoFilter::CanvasBackground { blur_radius, .. } => vec![ParamSliderDef {
            label: "Blur Radius",
            value: *blur_radius,
            min: 0.0,
            max: 100.0,
            step: Some(1.0),
        }],
        VideoFilter::Duotone { .. } => vec![],
        VideoFilter::Invert => vec![],
        VideoFilter::Solarize => vec![],
        VideoFilter::MirrorHorizontal => vec![],
        VideoFilter::MirrorVertical => vec![],
        VideoFilter::EdgeDetect => vec![],
        VideoFilter::ChromaticAberration { offset } => vec![ParamSliderDef {
            label: "Offset",
            value: *offset,
            min: 0.0,
            max: 20.0,
            step: Some(0.5),
        }],
        VideoFilter::Swirl { amount } => vec![ParamSliderDef {
            label: "Amount",
            value: *amount,
            min: -6.0,
            max: 6.0,
            step: Some(0.1),
        }],
        _ => vec![],
    }
}

fn filter_apply_value(filter: &VideoFilter, idx: usize, new_val: f32) -> VideoFilter {
    match filter {
        VideoFilter::Brightness { .. } => VideoFilter::Brightness { value: new_val },
        VideoFilter::Contrast { .. } => VideoFilter::Contrast { value: new_val },
        VideoFilter::Saturation { .. } => VideoFilter::Saturation { value: new_val },
        VideoFilter::Grayscale => VideoFilter::Grayscale,
        VideoFilter::Blur { kind, angle, .. } => VideoFilter::Blur {
            radius: new_val,
            kind: *kind,
            angle: *angle,
        },
        VideoFilter::Sharpen { .. } => VideoFilter::Sharpen { amount: new_val },
        VideoFilter::BackgroundBlur {
            key_color,
            tolerance,
            softness,
            radius,
        } => {
            let mut v = [*radius, *tolerance, *softness];
            v[idx] = new_val;
            VideoFilter::BackgroundBlur {
                key_color: key_color.clone(),
                tolerance: v[1],
                softness: v[2],
                radius: v[0],
            }
        }
        VideoFilter::SubjectBlur { radius, feather } => {
            let mut v = [*radius, *feather];
            v[idx] = new_val;
            VideoFilter::SubjectBlur {
                radius: v[0],
                feather: v[1],
            }
        }
        VideoFilter::SubjectCutout { .. } => VideoFilter::SubjectCutout { feather: new_val },
        VideoFilter::Stabilize { offsets, .. } => VideoFilter::Stabilize {
            smoothness: new_val,
            offsets: offsets.clone(),
        },
        VideoFilter::Enhance {
            brightness,
            contrast,
            saturation,
            sharpness,
        } => {
            let mut v = [*brightness, *contrast, *saturation, *sharpness];
            v[idx] = new_val;
            VideoFilter::Enhance {
                brightness: v[0],
                contrast: v[1],
                saturation: v[2],
                sharpness: v[3],
            }
        }
        VideoFilter::Sepia => VideoFilter::Sepia,
        VideoFilter::Hue { .. } => VideoFilter::Hue { degrees: new_val },
        VideoFilter::Crop {
            left,
            top,
            right,
            bottom,
        } => match idx {
            0 => VideoFilter::Crop {
                left: new_val,
                top: *top,
                right: *right,
                bottom: *bottom,
            },
            1 => VideoFilter::Crop {
                left: *left,
                top: new_val,
                right: *right,
                bottom: *bottom,
            },
            2 => VideoFilter::Crop {
                left: *left,
                top: *top,
                right: new_val,
                bottom: *bottom,
            },
            _ => VideoFilter::Crop {
                left: *left,
                top: *top,
                right: *right,
                bottom: new_val,
            },
        },
        VideoFilter::Rotate { .. } => VideoFilter::Rotate { degrees: new_val },
        VideoFilter::Flip {
            horizontal,
            vertical,
        } => VideoFilter::Flip {
            horizontal: *horizontal,
            vertical: *vertical,
        },
        VideoFilter::Transform {
            scale,
            scale_y,
            translate_x,
            translate_y,
            rotate,
        } => match idx {
            0 => VideoFilter::Transform {
                scale: new_val,
                scale_y: *scale_y,
                translate_x: *translate_x,
                translate_y: *translate_y,
                rotate: *rotate,
            },
            1 => VideoFilter::Transform {
                scale: *scale,
                scale_y: *scale_y,
                translate_x: new_val,
                translate_y: *translate_y,
                rotate: *rotate,
            },
            2 => VideoFilter::Transform {
                scale: *scale,
                scale_y: *scale_y,
                translate_x: *translate_x,
                translate_y: new_val,
                rotate: *rotate,
            },
            _ => VideoFilter::Transform {
                scale: *scale,
                scale_y: *scale_y,
                translate_x: *translate_x,
                translate_y: *translate_y,
                rotate: new_val,
            },
        },
        VideoFilter::Speed { .. } => VideoFilter::Speed {
            factor: new_val as f64,
        },
        VideoFilter::Opacity { .. } => VideoFilter::Opacity { value: new_val },
        VideoFilter::BlendMode { .. } => VideoFilter::BlendMode {
            mode: BlendMode::Normal,
        },
        VideoFilter::Reverse => VideoFilter::Reverse,
        VideoFilter::ColorGrade { .. } => {
            let VideoFilter::ColorGrade {
                brightness,
                contrast,
                saturation,
                vibrance,
                temperature,
                tint,
                exposure,
                gamma,
                lift,
                gain,
                highlights,
                shadows,
            } = filter
            else {
                unreachable!()
            };
            let mut v = [
                *brightness,
                *contrast,
                *saturation,
                *vibrance,
                *temperature,
                *tint,
                *exposure,
                *gamma,
                *lift,
                *gain,
                *highlights,
                *shadows,
            ];
            v[idx] = new_val;
            VideoFilter::ColorGrade {
                brightness: v[0],
                contrast: v[1],
                saturation: v[2],
                vibrance: v[3],
                temperature: v[4],
                tint: v[5],
                exposure: v[6],
                gamma: v[7],
                lift: v[8],
                gain: v[9],
                highlights: v[10],
                shadows: v[11],
            }
        }
        VideoFilter::Lut { path, .. } => VideoFilter::Lut {
            path: path.clone(),
            strength: new_val,
        },
        VideoFilter::ChromaKey {
            key_color,
            tolerance,
            softness,
            spill,
            spill_suppression,
            choke,
        } => VideoFilter::ChromaKey {
            key_color: key_color.clone(),
            tolerance: if idx == 0 { new_val } else { *tolerance },
            softness: if idx == 1 { new_val } else { *softness },
            spill: if idx == 2 { new_val } else { *spill },
            spill_suppression: *spill_suppression,
            choke: *choke,
        },
        VideoFilter::Mosaic { kind, .. } => VideoFilter::Mosaic {
            kind: *kind,
            size: new_val,
        },
        VideoFilter::Posterize { .. } => VideoFilter::Posterize { levels: new_val },
        VideoFilter::Grain { amount, size } => VideoFilter::Grain {
            amount: if idx == 0 { new_val } else { *amount },
            size: if idx == 1 { new_val } else { *size },
        },
        VideoFilter::Vignette {
            amount,
            radius,
            softness,
        } => VideoFilter::Vignette {
            amount: if idx == 0 { new_val } else { *amount },
            radius: if idx == 1 { new_val } else { *radius },
            softness: if idx == 2 { new_val } else { *softness },
        },
        VideoFilter::CanvasBackground { mode, color, .. } => VideoFilter::CanvasBackground {
            mode: *mode,
            color: color.clone(),
            blur_radius: new_val,
        },
        VideoFilter::Duotone { dark, light } => VideoFilter::Duotone {
            dark: dark.clone(),
            light: light.clone(),
        },
        VideoFilter::Invert => VideoFilter::Invert,
        VideoFilter::Solarize => VideoFilter::Solarize,
        VideoFilter::MirrorHorizontal => VideoFilter::MirrorHorizontal,
        VideoFilter::MirrorVertical => VideoFilter::MirrorVertical,
        VideoFilter::EdgeDetect => VideoFilter::EdgeDetect,
        VideoFilter::ChromaticAberration { .. } => {
            VideoFilter::ChromaticAberration { offset: new_val }
        }
        VideoFilter::Swirl { .. } => VideoFilter::Swirl { amount: new_val },
        _ => filter.clone(),
    }
}

fn audio_filter_label(filter: &AudioFilter) -> &'static str {
    match filter {
        AudioFilter::Volume { .. } => "Volume",
        AudioFilter::FadeIn { .. } => "Fade In",
        AudioFilter::FadeOut { .. } => "Fade Out",
        AudioFilter::Normalize => "Normalize",
        AudioFilter::Reverse => "Reverse",
        AudioFilter::Pan { .. } => "Pan",
        AudioFilter::Channel { .. } => "Channel",
        AudioFilter::Equalizer { .. } => "Equalizer",
        AudioFilter::Reverb { .. } => "Reverb",
        AudioFilter::Ducking { .. } => "Ducking",
        AudioFilter::Denoise { .. } => "Denoise",
        AudioFilter::PitchShift { .. } => "Pitch Shift",
        AudioFilter::RingMod { .. } => "Ring Mod",
        AudioFilter::Delay { .. } => "Delay",
        AudioFilter::Tremolo { .. } => "Tremolo",
        AudioFilter::BitCrush { .. } => "Bit Crush",
        AudioFilter::Flanger { .. } => "Flanger",
        AudioFilter::Chorus { .. } => "Chorus",
        AudioFilter::Distortion { .. } => "Distortion",
        AudioFilter::Gate { .. } => "Noise Gate",
        AudioFilter::Compressor { .. } => "Compressor",
        AudioFilter::Limiter { .. } => "Limiter",
        AudioFilter::VoiceIsolate => "Voice Isolation",
        _ => "Unknown",
    }
}

const EQ_PRESETS: &[(EqPreset, &str)] = &[
    (EqPreset::Natural, "Natural"),
    (EqPreset::Voice, "Voice"),
    (EqPreset::BassBooster, "Bass Booster"),
    (EqPreset::BassReducer, "Bass Reducer"),
    (EqPreset::TrebleBooster, "Treble Booster"),
    (EqPreset::TrebleReducer, "Treble Reducer"),
    (EqPreset::Rock, "Rock"),
    (EqPreset::Pop, "Pop"),
    (EqPreset::Jazz, "Jazz"),
    (EqPreset::HipHop, "Hip-Hop"),
    (EqPreset::RnB, "RnB"),
    (EqPreset::AmRadio, "Am Radio"),
    (EqPreset::BgmMode, "BGM"),
];

const REVERB_PRESETS: &[(ReverbPreset, &str)] = &[
    (ReverbPreset::Studio, "Studio"),
    (ReverbPreset::Bathroom, "Bathroom"),
    (ReverbPreset::Cathedral, "Cathedral"),
    (ReverbPreset::Cave, "Cave"),
    (ReverbPreset::Arena, "Arena"),
    (ReverbPreset::Church, "Church"),
    (ReverbPreset::ConcertHall, "Concert Hall"),
    (ReverbPreset::EchoRoom, "Echo Room"),
    (ReverbPreset::HallDelay, "Hall Delay"),
    (ReverbPreset::SpringReverb, "Spring"),
];

fn preset_name<T: PartialEq>(list: &[(T, &'static str)], cur: T) -> &'static str {
    list.iter()
        .find(|(p, _)| *p == cur)
        .map(|(_, n)| *n)
        .unwrap_or("Natural")
}

fn preset_cycle<T: Copy + PartialEq>(list: &[(T, &str)], cur: T, dir: i32) -> T {
    let idx = list.iter().position(|(p, _)| *p == cur).unwrap_or(0) as i32;
    let next = (idx + dir).rem_euclid(list.len() as i32) as usize;
    list[next].0
}

fn audio_filter_duration_us(filter: &AudioFilter) -> Option<i64> {
    match filter {
        AudioFilter::FadeIn { duration_us } => Some(*duration_us),
        AudioFilter::FadeOut { duration_us } => Some(*duration_us),
        _ => None,
    }
}

pub(crate) fn toggle_param_keyframe(store: &Store, clip_id: ClipId, param: &str) {
    let Some(timeline) = store.state.timeline.get() else {
        return;
    };
    let Some(clip) = timeline.tracks.iter().find_map(|t| t.clip_by_id(clip_id)) else {
        return;
    };
    let start_us = clip.timeline_start.0;
    let end_us = clip.timeline_end().0;
    let playhead_us = store.state.playhead.get().0;
    if playhead_us < start_us || playhead_us >= end_us {
        store
            .state
            .status_msg
            .set("Move the playhead inside the clip to keyframe".into());
        return;
    }
    let offset_us = playhead_us - start_us;
    if let Some(idx) = clip
        .keyframes
        .keyframes
        .iter()
        .position(|k| k.param == param && k.offset.as_micros() == offset_us)
    {
        store.dispatch_edit(EditCommand::RemoveKeyframe {
            clip_id,
            index: idx,
        });
        return;
    }
    let value = match param {
        "opacity" => clip.opacity,
        "volume" => clip.volume,
        "speed" => clip.speed as f32,
        "text.position_x" => {
            if let ClipKind::Text(t) = &clip.kind {
                t.style.position_x
            } else {
                0.5
            }
        }
        "text.position_y" => {
            if let ClipKind::Text(t) = &clip.kind {
                t.style.position_y
            } else {
                0.9
            }
        }
        "text.font_size" => {
            if let ClipKind::Text(t) = &clip.kind {
                t.style.font_size
            } else {
                24.0
            }
        }
        _ => clip
            .keyframes
            .evaluate(param, MediaDuration::from_micros(offset_us))
            .unwrap_or(0.0),
    };
    store.dispatch_edit(EditCommand::AddKeyframe {
        clip_id,
        keyframe: Keyframe {
            param: param.to_string(),
            offset: MediaDuration::from_micros(offset_us),
            value,
            easing: Easing::Linear,
        },
    });
}

fn clip_has_keyframes_for(clip: &Clip, param: &str) -> bool {
    clip.keyframes.keyframes.iter().any(|k| k.param == param)
}

pub fn inspector_panel(store: Rc<Store>) -> View {
    let selected_clip_id = store.state.selected_clip_id.get();
    let selected_asset_id = store.state.selected_asset_id.get();
    let timeline = store.state.timeline.get();
    let assets = store.state.assets.get();

    if let (Some(clip_id), Some(tl)) = (selected_clip_id, timeline) {
        let clip_track = tl
            .tracks
            .iter()
            .find_map(|t| t.clip_by_id(clip_id).map(|c| (c.clone(), t.clone())));
        if let Some((clip, track)) = clip_track {
            return clip_inspector(store, &clip, &track);
        }
    }

    if let Some(asset_id) = selected_asset_id {
        if let Some(a) = assets.iter().find(|a| a.id == asset_id) {
            return asset_inspector(a);
        }
    }

    empty_inspector()
}

fn empty_inspector() -> View {
    let th = theme();
    ScrollArea(
        Modifier::new().fill_max_size(),
        remember_scroll_state("inspector_empty"),
        Column(Modifier::new().fill_max_width().padding(Dp(10.0))).child((
            Text("Inspector")
                .size(Sp(12.0))
                .color(th.on_surface_variant),
            v_spacer(6.0),
            Text("Select a clip or asset to edit its properties.")
                .size(Sp(11.0))
                .color(th.on_surface_variant.with_alpha(160)),
        )),
    )
}

fn asset_inspector(asset: &snapshort_usecases::Asset) -> View {
    let th = theme();
    let path = asset.path.to_string_lossy().to_string();
    let status = format!("{:?}", asset.status);
    let dur_us = asset
        .media_info
        .as_ref()
        .map(|m| m.duration_ms as i64 * 1000)
        .unwrap_or(0);

    ScrollArea(
        Modifier::new().fill_max_size(),
        remember_scroll_state("inspector_asset"),
        Column(Modifier::new().fill_max_width().padding(Dp(10.0))).child((
            Text("Asset").size(Sp(12.0)).color(th.on_surface),
            v_spacer(8.0),
            kv("Name", asset.name.clone()),
            kv("Type", format!("{:?}", asset.asset_type)),
            kv("Status", status),
            kv("Duration", fmt_us(dur_us)),
            kv("Path", path),
        )),
    )
}

fn clip_inspector(store: Rc<Store>, clip: &Clip, track: &Track) -> View {
    let th = theme();
    let track_label = match track.kind {
        miniter_domain::TrackKind::Video => "Video",
        miniter_domain::TrackKind::Audio => "Audio",
        miniter_domain::TrackKind::Text => "Text",
        miniter_domain::TrackKind::Subtitle => "Subtitle",
        _ => "Unknown",
    };

    let name = clip_name(clip);
    let start_fmt = fmt_us(clip.timeline_start.0);
    let end_fmt = fmt_us(clip.timeline_end().0);
    let dur_fmt = fmt_us(clip.timeline_duration.0);

    let mut children: Vec<View> = Vec::new();

    children.push(Text(&name).size(Sp(12.0)).color(th.on_surface));
    children.push(v_spacer(8.0));
    children.push(kv("Clip ID", &clip.id.0.to_string()[..8]));
    children.push(kv("Track", track_label));
    children.push(kv("Start", &start_fmt));
    children.push(kv("End", &end_fmt));
    children.push(kv("Duration", &dur_fmt));

    match &clip.kind {
        ClipKind::Video(v) => video_clip_properties(store, clip, v, &mut children),
        ClipKind::Audio(a) => audio_clip_properties(store, clip, a, &mut children),
        ClipKind::Text(t) => text_clip_properties(store, clip, t, &mut children),
        ClipKind::Shape(s) => shape_clip_properties(store, clip, s, &mut children),
        ClipKind::Subtitle(s) => subtitle_clip_properties(store, clip, s, &mut children),
        _ => {}
    }

    children.push(v_spacer(16.0));

    ScrollArea(
        Modifier::new().fill_max_size(),
        remember_scroll_state("inspector_clip"),
        Column(Modifier::new().fill_max_width().padding(Dp(10.0))).child(children),
    )
}

fn video_clip_properties(store: Rc<Store>, clip: &Clip, v: &VideoClip, children: &mut Vec<View>) {
    let clip_id = clip.id;

    children.push(section_header("Video"));
    children.push(kv("Source", &v.source_path));
    children.push(kv("Resolution", format!("{}x{}", v.width, v.height)));
    children.push(kv("FPS", format!("{:.1}", v.fps)));

    children.push(section_header("Properties"));

    let has_kf_speed = clip_has_keyframes_for(clip, "speed");
    let speed_store = store.clone();
    let speed_cid = clip_id;
    children.push(slider_row_with_kf(
        "Speed",
        clip.speed as f32,
        0.1,
        4.0,
        Some(0.1),
        |v| format!("{:.1}x", v),
        {
            let store = store.clone();
            let cid = clip_id;
            move |v| {
                store.dispatch_edit_labeled(
                    "Speed",
                    EditCommand::SetClipSpeed {
                        clip_id: cid,
                        speed: v as f64,
                    },
                )
            }
        },
        has_kf_speed,
        {
            let store = speed_store;
            let cid = speed_cid;
            move || toggle_param_keyframe(&store, cid, "speed")
        },
    ));

    let has_kf_vol = clip_has_keyframes_for(clip, "volume");
    let vol_store = store.clone();
    let vol_cid = clip_id;
    children.push(slider_row_with_kf(
        "Volume",
        clip.volume,
        0.0,
        2.0,
        None,
        |v| fmt_pct(v / 2.0),
        {
            let store = store.clone();
            let cid = clip_id;
            move |v| {
                store.dispatch_edit_labeled(
                    "Volume",
                    EditCommand::SetClipVolume {
                        clip_id: cid,
                        volume: v,
                    },
                )
            }
        },
        has_kf_vol,
        {
            let store = vol_store;
            let cid = vol_cid;
            move || toggle_param_keyframe(&store, cid, "volume")
        },
    ));

    let has_kf_op = clip_has_keyframes_for(clip, "opacity");
    let op_store = store.clone();
    let op_cid = clip_id;
    children.push(slider_row_with_kf(
        "Opacity",
        clip.opacity,
        0.0,
        1.0,
        None,
        fmt_pct,
        {
            let store = store.clone();
            let cid = clip_id;
            move |v| {
                store.dispatch_edit_labeled(
                    "Opacity",
                    EditCommand::SetClipOpacity {
                        clip_id: cid,
                        opacity: v,
                    },
                )
            }
        },
        has_kf_op,
        {
            let store = op_store;
            let cid = op_cid;
            move || toggle_param_keyframe(&store, cid, "opacity")
        },
    ));

    children.push(blend_selector(store.clone(), clip_id, clip.blend_mode));

    children.push(section_header("Transitions"));
    children.push(transition_selector(
        store.clone(),
        clip_id,
        clip.transition_in.as_ref(),
        true,
    ));
    children.push(transition_selector(
        store.clone(),
        clip_id,
        clip.transition_out.as_ref(),
        false,
    ));

    children.push(section_header("Video Filters"));
    if v.filters.is_empty() {
        let th = theme();
        children.push(
            Text("No filters")
                .size(Sp(10.0))
                .color(th.on_surface_variant.with_alpha(160)),
        );
    }
    for (idx, effect) in v.filters.iter().enumerate() {
        filter_row(store.clone(), clip_id, idx, effect, children);
    }
    add_filter_dropdown(store.clone(), clip_id, children);

    if !v.masks.is_empty() {
        mask_section(store.clone(), clip_id, &v.masks, children);
    }

    children.push(section_header("Audio Filters"));
    for (idx, af) in v.audio_filters.iter().enumerate() {
        audio_filter_row(store.clone(), clip_id, idx, af, true, children);
    }
    add_audio_filter_dropdown(store.clone(), clip_id, true, children);

    keyframe_section(store.clone(), clip, children);
}

fn audio_clip_properties(store: Rc<Store>, clip: &Clip, a: &AudioClip, children: &mut Vec<View>) {
    let clip_id = clip.id;

    children.push(section_header("Audio"));
    children.push(kv("Source", &a.source_path));

    children.push(section_header("Properties"));

    let has_kf = clip_has_keyframes_for(clip, "volume");
    let kf_store = store.clone();
    let kf_cid = clip_id;
    children.push(slider_row_with_kf(
        "Volume",
        clip.volume,
        0.0,
        2.0,
        None,
        |v| fmt_pct(v / 2.0),
        {
            let store = store.clone();
            let cid = clip_id;
            move |v| {
                store.dispatch_edit_labeled(
                    "Volume",
                    EditCommand::SetClipVolume {
                        clip_id: cid,
                        volume: v,
                    },
                )
            }
        },
        has_kf,
        {
            let store = kf_store;
            let cid = kf_cid;
            move || toggle_param_keyframe(&store, cid, "volume")
        },
    ));

    children.push(section_header("Audio Filters"));
    if a.filters.is_empty() {
        let th = theme();
        children.push(
            Text("No filters")
                .size(Sp(10.0))
                .color(th.on_surface_variant.with_alpha(160)),
        );
    }
    for (idx, filter) in a.filters.iter().enumerate() {
        audio_filter_row(store.clone(), clip_id, idx, filter, false, children);
    }
    add_audio_filter_dropdown(store.clone(), clip_id, false, children);

    keyframe_section(store.clone(), clip, children);
}

const SHAPE_KINDS: &[(ShapeKind, &str)] = &[
    (ShapeKind::Square, "Square"),
    (ShapeKind::Circle, "Circle"),
    (ShapeKind::Triangle, "Triangle"),
    (ShapeKind::Parallelogram, "Parallelogram"),
    (ShapeKind::Trapezoid, "Trapezoid"),
    (ShapeKind::Line, "Line"),
    (ShapeKind::Arrow, "Arrow"),
    (ShapeKind::Polygon, "Polygon"),
    (ShapeKind::Star, "Star"),
    (ShapeKind::Heart, "Heart"),
];

fn shape_kind_label(kind: ShapeKind) -> &'static str {
    SHAPE_KINDS
        .iter()
        .find(|(k, _)| *k == kind)
        .map(|(_, label)| *label)
        .unwrap_or("Custom")
}

fn shape_kind_selector(
    store: Rc<Store>,
    clip_id: ClipId,
    current: ShapeKind,
    base: &ShapeStyle,
) -> View {
    let th = theme();
    let drop_key = format!("shapekind:{}", clip_id.0);
    let dropdown_open = flag_get(&store, &drop_key);
    let status = shape_kind_label(current).to_string();

    let mut options: Vec<View> = Vec::new();
    if dropdown_open {
        for &(kind, label) in SHAPE_KINDS {
            let selected = current == kind;
            let store_c = store.clone();
            let dk_c = drop_key.clone();
            let base_c = base.clone();
            options.push(
                Row(Modifier::new()
                    .fill_max_width()
                    .height(Dp(24.0))
                    .padding_values(PaddingValues {
                        left: Dp(8.0),
                        right: Dp(8.0),
                        top: Dp(0.0),
                        bottom: Dp(0.0),
                    })
                    .background(if selected {
                        th.primary.with_alpha(30)
                    } else {
                        Color(0, 0, 0, 0)
                    })
                    .clickable()
                    .on_pointer_down(move |_| {
                        flag_set(&store_c, &dk_c, false);
                        let mut ns = base_c.clone();
                        ns.kind = kind;
                        store_c.dispatch_edit(EditCommand::UpdateShapeStyle { clip_id, style: ns });
                    }))
                .child(Text(label).size(Sp(10.0)).color(th.on_surface)),
            );
        }
    }

    Column(Modifier::new().fill_max_width()).child((
        Row(Modifier::new()
            .fill_max_width()
            .height(Dp(28.0))
            .align_items(AlignItems::CENTER))
        .child(vec![
            Text("Kind").size(Sp(10.0)).color(th.on_surface_variant),
            Box(Modifier::new().flex_grow(1.0)),
            material3::TextButton(
                Modifier::new().height(Dp(22.0)),
                {
                    let store = store.clone();
                    let dk = drop_key.clone();
                    move || flag_toggle(&store, &dk)
                },
                Default::default(),
                move || {
                    Row(Modifier::new().align_items(AlignItems::CENTER)).child((
                        Text(&status).size(Sp(10.0)).color(th.on_surface),
                        h_spacer(2.0),
                        Icon(if dropdown_open {
                            Icons::arrow_upward
                        } else {
                            Icons::arrow_downward
                        })
                        .size(Sp(10.0)),
                    ))
                },
            ),
        ]),
        Column(Modifier::new().fill_max_width()).child(options),
    ))
}

fn shape_slider_row(
    store: &Rc<Store>,
    clip_id: ClipId,
    base: &ShapeStyle,
    label: &str,
    get: fn(&ShapeStyle) -> f32,
    set: fn(&mut ShapeStyle, f32),
    min: f32,
    max: f32,
    step: Option<f32>,
    display: impl Fn(f32) -> String + 'static,
) -> View {
    let store_c = store.clone();
    let base_c = base.clone();
    slider_row(label, get(base), min, max, step, display, move |v| {
        let mut ns = base_c.clone();
        set(&mut ns, v);
        store_c.dispatch_edit(EditCommand::UpdateShapeStyle { clip_id, style: ns });
    })
}

const SHAPE_COLORS: &[(&str, Color)] = &[
    ("FFFFFFFF", Color(255, 255, 255, 255)),
    ("FF000000", Color(0, 0, 0, 255)),
    ("FFFF0000", Color(255, 0, 0, 255)),
    ("FFFF8800", Color(255, 136, 0, 255)),
    ("FFFFFF00", Color(255, 255, 0, 255)),
    ("FF00FF00", Color(0, 255, 0, 255)),
    ("FF00E5FF", Color(0, 229, 255, 255)),
    ("FF3B82F6", Color(59, 130, 246, 255)),
    ("FF8B5CF6", Color(139, 92, 246, 255)),
    ("FFFF00FF", Color(255, 0, 255, 255)),
    ("FFFF5A76", Color(255, 90, 118, 255)),
    ("FFFFD75E", Color(255, 215, 94, 255)),
];

fn shape_color_swatches(
    store: &Rc<Store>,
    clip_id: ClipId,
    base: &ShapeStyle,
    label: &str,
    current: Option<&str>,
    set: fn(&mut ShapeStyle, Option<String>),
    children: &mut Vec<View>,
) {
    let th = theme();
    children.push(v_spacer(4.0));
    children.push(Text(label).size(Sp(11.0)).color(th.on_surface_variant));
    let mut swatches: Vec<View> = Vec::new();
    for (hex, c) in SHAPE_COLORS {
        let selected = current.is_some_and(|cur| cur.eq_ignore_ascii_case(hex));
        let store_c = store.clone();
        let base_c = base.clone();
        let hex_str = hex.to_string();
        swatches.push(Box(Modifier::new()
            .size(Dp(20.0), Dp(20.0))
            .background(*c)
            .border(
                Dp(if selected { 2.0 } else { 1.0 }),
                if selected { th.primary } else { th.outline },
                Dp(10.0),
            )
            .clickable()
            .on_pointer_down({
                let store_c = store_c.clone();
                move |_| {
                    let mut ns = base_c.clone();
                    set(&mut ns, Some(hex_str.clone()));
                    store_c.dispatch_edit(EditCommand::UpdateShapeStyle { clip_id, style: ns });
                }
            })));
        swatches.push(h_spacer(6.0));
    }
    children.push(Row(Modifier::new().fill_max_width()).child(swatches));
}

fn shape_clip_properties(store: Rc<Store>, clip: &Clip, s: &ShapeClip, children: &mut Vec<View>) {
    let clip_id = clip.id;
    let style = s.style.clone();
    children.push(section_header("Shape"));
    children.push(shape_kind_selector(
        store.clone(),
        clip_id,
        style.kind,
        &style,
    ));
    children.push(shape_slider_row(
        &store,
        clip_id,
        &style,
        "Width",
        |s| s.width,
        |s, v| s.width = v,
        0.02,
        1.5,
        Some(0.01),
        |v| format!("{:.0}%", v * 100.0),
    ));
    children.push(shape_slider_row(
        &store,
        clip_id,
        &style,
        "Height (0 = auto)",
        |s| s.height,
        |s, v| s.height = v,
        0.0,
        1.5,
        Some(0.01),
        |v| format!("{:.0}%", v * 100.0),
    ));
    children.push(shape_slider_row(
        &store,
        clip_id,
        &style,
        "Stroke Width",
        |s| s.stroke_width,
        |s, v| s.stroke_width = v,
        0.0,
        0.1,
        Some(0.002),
        |v| format!("{:.1}%", v * 100.0),
    ));
    children.push(shape_slider_row(
        &store,
        clip_id,
        &style,
        "Corner Radius",
        |s| s.corner_radius,
        |s, v| s.corner_radius = v,
        0.0,
        1.0,
        Some(0.01),
        |v| format!("{:.0}%", v * 100.0),
    ));
    children.push(shape_slider_row(
        &store,
        clip_id,
        &style,
        "Rotation",
        |s| s.rotation,
        |s, v| s.rotation = v,
        -180.0,
        180.0,
        Some(1.0),
        |v| format!("{v:.0}°"),
    ));
    children.push(shape_slider_row(
        &store,
        clip_id,
        &style,
        "Star Points",
        |s| s.points as f32,
        |s, v| s.points = v.round().clamp(3.0, 24.0) as u32,
        3.0,
        24.0,
        Some(1.0),
        |v| format!("{v:.0}"),
    ));
    children.push(shape_slider_row(
        &store,
        clip_id,
        &style,
        "Polygon Sides",
        |s| s.sides as f32,
        |s, v| s.sides = v.round().clamp(3.0, 12.0) as u32,
        3.0,
        12.0,
        Some(1.0),
        |v| format!("{v:.0}"),
    ));
    children.push(shape_slider_row(
        &store,
        clip_id,
        &style,
        "Star Inner",
        |s| s.inner_radius,
        |s, v| s.inner_radius = v,
        0.05,
        1.0,
        Some(0.01),
        |v| format!("{:.0}%", v * 100.0),
    ));
    let has_kf_x = clip_has_keyframes_for(clip, "text.position_x");
    let has_kf_y = clip_has_keyframes_for(clip, "text.position_y");
    {
        let store_c = store.clone();
        let style_c = style.clone();
        children.push(slider_row_with_kf(
            "Position X",
            style.position_x,
            0.0,
            1.0,
            None,
            fmt_pct,
            move |v| {
                let mut ns = style_c.clone();
                ns.position_x = v;
                store_c.dispatch_edit(EditCommand::UpdateShapeStyle { clip_id, style: ns });
            },
            has_kf_x,
            {
                let store_t = store.clone();
                move || toggle_param_keyframe(&store_t, clip_id, "text.position_x")
            },
        ));
    }
    {
        let store_c = store.clone();
        let style_c = style.clone();
        children.push(slider_row_with_kf(
            "Position Y",
            style.position_y,
            0.0,
            1.0,
            None,
            fmt_pct,
            move |v| {
                let mut ns = style_c.clone();
                ns.position_y = v;
                store_c.dispatch_edit(EditCommand::UpdateShapeStyle { clip_id, style: ns });
            },
            has_kf_y,
            {
                let store_t = store.clone();
                move || toggle_param_keyframe(&store_t, clip_id, "text.position_y")
            },
        ));
    }
    shape_color_swatches(
        &store,
        clip_id,
        &style,
        "Fill Color",
        Some(&style.fill_color),
        |s, v| {
            if let Some(hex) = v {
                s.fill_color = hex;
            }
        },
        children,
    );
    shape_color_swatches(
        &store,
        clip_id,
        &style,
        "Gradient End",
        style.gradient_end.as_deref(),
        |s, v| s.gradient_end = v,
        children,
    );
    children.push(shape_slider_row(
        &store,
        clip_id,
        &style,
        "Gradient Angle",
        |s| s.gradient_angle,
        |s, v| s.gradient_angle = v,
        0.0,
        360.0,
        Some(1.0),
        |v| format!("{v:.0}°"),
    ));
    {
        let store_c = store.clone();
        let style_c = style.clone();
        let radial = style.gradient_radial;
        children.push(
            Row(Modifier::new()
                .fill_max_width()
                .height(Dp(28.0))
                .align_items(AlignItems::CENTER))
            .child(vec![
                Text("Radial Gradient")
                    .size(Sp(10.0))
                    .color(theme().on_surface_variant),
                Box(Modifier::new().flex_grow(1.0)),
                material3::TextButton(
                    Modifier::new().height(Dp(22.0)),
                    move || {
                        let mut ns = style_c.clone();
                        ns.gradient_radial = !radial;
                        store_c.dispatch_edit(EditCommand::UpdateShapeStyle { clip_id, style: ns });
                    },
                    Default::default(),
                    move || Text(if radial { "On" } else { "Off" }).size(Sp(10.0)),
                ),
            ]),
        );
    }
    {
        let store_c = store.clone();
        let style_c = style.clone();
        children.push(
            Row(Modifier::new()
                .fill_max_width()
                .height(Dp(28.0))
                .align_items(AlignItems::CENTER))
            .child(vec![
                Text("No Gradient")
                    .size(Sp(10.0))
                    .color(theme().on_surface_variant),
                Box(Modifier::new().flex_grow(1.0)),
                material3::TextButton(
                    Modifier::new().height(Dp(22.0)),
                    move || {
                        let mut ns = style_c.clone();
                        ns.gradient_end = None;
                        store_c.dispatch_edit(EditCommand::UpdateShapeStyle { clip_id, style: ns });
                    },
                    Default::default(),
                    move || Text("Clear").size(Sp(10.0)),
                ),
            ]),
        );
    }
    shape_color_swatches(
        &store,
        clip_id,
        &style,
        "Stroke Color",
        style.stroke_color.as_deref(),
        |s, v| s.stroke_color = v,
        children,
    );
    {
        let store_c = store.clone();
        let style_c = style.clone();
        children.push(
            Row(Modifier::new()
                .fill_max_width()
                .height(Dp(28.0))
                .align_items(AlignItems::CENTER))
            .child(vec![
                Text("No Stroke")
                    .size(Sp(10.0))
                    .color(theme().on_surface_variant),
                Box(Modifier::new().flex_grow(1.0)),
                material3::TextButton(
                    Modifier::new().height(Dp(22.0)),
                    move || {
                        let mut ns = style_c.clone();
                        ns.stroke_color = None;
                        ns.stroke_width = 0.0;
                        store_c.dispatch_edit(EditCommand::UpdateShapeStyle { clip_id, style: ns });
                    },
                    Default::default(),
                    move || Text("Clear").size(Sp(10.0)),
                ),
            ]),
        );
    }
}

fn text_clip_properties(store: Rc<Store>, clip: &Clip, t: &TextOverlay, children: &mut Vec<View>) {
    let th = theme();
    let clip_id = clip.id;

    children.push(section_header("Text"));

    const TEXT_KEY: u64 = 0x54455854u64;
    let text_state = get_textfield_state(TEXT_KEY).unwrap_or_else(|| {
        let s = Rc::new(RefCell::new(TextFieldState::new()));
        s.borrow_mut().text = t.text.clone();
        set_textfield_state(TEXT_KEY, s.clone());
        s
    });

    children.push(
        Column(Modifier::new().fill_max_width()).child((
            Text("Content").size(Sp(11.0)).color(th.on_surface_variant),
            v_spacer(4.0),
            BasicTextField(
                text_state.clone(),
                Modifier::new()
                    .fill_max_width()
                    .height(Dp(60.0))
                    .background(th.surface_variant.with_alpha(80))
                    .border(Dp(1.0), th.outline, Dp(6.0))
                    .padding(Dp(6.0)),
                "Enter text…",
                TextFieldConfig {
                    line_limits: repose_core::TextFieldLineLimits::MultiLine {
                        min_height_in_lines: 2,
                        max_height_in_lines: 10,
                    },
                    on_change: Some(Rc::new({
                        let store = store.clone();
                        let cid = clip_id;
                        move |v| {
                            store.dispatch_edit_labeled(
                                "Text",
                                EditCommand::UpdateTextContent {
                                    clip_id: cid,
                                    text: v,
                                },
                            );
                        }
                    })),
                    ..Default::default()
                },
            ),
        )),
    );
    children.push(v_spacer(8.0));

    children.push(kv("Font", &t.style.font_family));
    children.push(kv("Size", format!("{:.0}px", t.style.font_size)));

    text_position_grid(store.clone(), clip_id, &t.style, children);

    let has_kf_x = clip_has_keyframes_for(clip, "text.position_x");
    let has_kf_y = clip_has_keyframes_for(clip, "text.position_y");
    text_position_sliders(store.clone(), clip, &t.style, has_kf_x, has_kf_y, children);

    let has_kf_size = clip_has_keyframes_for(clip, "text.font_size");
    text_size_slider(store.clone(), clip_id, &t.style, has_kf_size, children);

    text_style_row(store.clone(), clip_id, &t.style, children);
    text_color_picker(store.clone(), clip_id, &t.style, children);

    font_row(store.clone(), clip_id, &t.style, children);

    children.push(section_header("Transitions"));
    children.push(transition_selector(
        store.clone(),
        clip_id,
        clip.transition_in.as_ref(),
        true,
    ));
    children.push(transition_selector(
        store.clone(),
        clip_id,
        clip.transition_out.as_ref(),
        false,
    ));

    keyframe_section(store.clone(), clip, children);
}

fn subtitle_clip_properties(
    store: Rc<Store>,
    clip: &Clip,
    s: &SubtitleClip,
    children: &mut Vec<View>,
) {
    let clip_id = clip.id;

    children.push(section_header("Subtitle"));
    children.push(kv("Source", &s.source_path));
    if let Some(fp) = &s.font_path {
        children.push(kv("Font", fp));
    }

    children.push(section_header("Properties"));
    let has_kf = clip_has_keyframes_for(clip, "opacity");
    let kf_store = store.clone();
    let kf_cid = clip_id;
    children.push(slider_row_with_kf(
        "Opacity",
        clip.opacity,
        0.0,
        1.0,
        None,
        fmt_pct,
        {
            let store = store.clone();
            let cid = clip_id;
            move |v| {
                store.dispatch_edit_labeled(
                    "Opacity",
                    EditCommand::SetClipOpacity {
                        clip_id: cid,
                        opacity: v,
                    },
                )
            }
        },
        has_kf,
        {
            let store = kf_store;
            let cid = kf_cid;
            move || toggle_param_keyframe(&store, cid, "opacity")
        },
    ));

    children.push(section_header("Transitions"));
    children.push(transition_selector(
        store.clone(),
        clip_id,
        clip.transition_in.as_ref(),
        true,
    ));
    children.push(transition_selector(
        store.clone(),
        clip_id,
        clip.transition_out.as_ref(),
        false,
    ));

    keyframe_section(store.clone(), clip, children);
}

fn transition_selector(
    store: Rc<Store>,
    clip_id: ClipId,
    transition: Option<&Transition>,
    is_in: bool,
) -> View {
    let th = theme();
    let dir = if is_in { "in" } else { "out" };
    let label = if is_in {
        "Transition In"
    } else {
        "Transition Out"
    };
    let drop_key = format!("td:{}:{dir}", clip_id.0);

    let status = match transition {
        Some(t) => format!(
            "{} ({}ms)",
            transition_kind_label(&t.kind),
            t.duration.as_micros() / 1000
        ),
        None => "None".to_string(),
    };

    let dropdown_open = flag_get(&store, &drop_key);

    Column(Modifier::new().fill_max_width()).child((
        Row(Modifier::new()
            .fill_max_width()
            .height(Dp(28.0))
            .align_items(AlignItems::CENTER))
        .child(vec![
            Text(label).size(Sp(10.0)).color(th.on_surface_variant),
            Box(Modifier::new().flex_grow(1.0)),
            material3::TextButton(
                Modifier::new().height(Dp(22.0)),
                {
                    let store = store.clone();
                    let dk = drop_key.clone();
                    move || flag_toggle(&store, &dk)
                },
                Default::default(),
                move || {
                    Row(Modifier::new().align_items(AlignItems::CENTER)).child((
                        Text(&status).size(Sp(10.0)).color(th.on_surface),
                        h_spacer(2.0),
                        Icon(if dropdown_open {
                            Icons::arrow_upward
                        } else {
                            Icons::arrow_downward
                        })
                        .size(Sp(10.0)),
                    ))
                },
            ),
        ]),
        if dropdown_open {
            transition_dropdown_options(store.clone(), clip_id, is_in, transition, &drop_key)
        } else {
            Box(Modifier::new().height(Dp(0.0)))
        },
    ))
}

fn blend_mode_label(mode: BlendMode) -> &'static str {
    match mode {
        BlendMode::Normal => "Normal",
        BlendMode::Multiply => "Multiply",
        BlendMode::Screen => "Screen",
        BlendMode::Overlay => "Overlay",
        BlendMode::Darken => "Darken",
        BlendMode::Lighten => "Lighten",
        BlendMode::ColorDodge => "Color Dodge",
        BlendMode::ColorBurn => "Color Burn",
        BlendMode::HardLight => "Hard Light",
        BlendMode::SoftLight => "Soft Light",
        BlendMode::Difference => "Difference",
        BlendMode::Exclusion => "Exclusion",
        BlendMode::LinearDodge => "Linear Dodge (Add)",
        BlendMode::LinearBurn => "Linear Burn",
        BlendMode::LinearLight => "Linear Light",
        BlendMode::VividLight => "Vivid Light",
        BlendMode::PinLight => "Pin Light",
        BlendMode::HardMix => "Hard Mix",
        BlendMode::Subtract => "Subtract",
        BlendMode::Average => "Average",
        BlendMode::Negation => "Negation",
        BlendMode::Phoenix => "Phoenix",
        BlendMode::Reflect => "Reflect",
        BlendMode::Glow => "Glow",
        _ => "Custom",
    }
}

const BLEND_OPTIONS: &[BlendMode] = &[
    BlendMode::Normal,
    BlendMode::Multiply,
    BlendMode::Screen,
    BlendMode::Overlay,
    BlendMode::Darken,
    BlendMode::Lighten,
    BlendMode::ColorDodge,
    BlendMode::ColorBurn,
    BlendMode::HardLight,
    BlendMode::SoftLight,
    BlendMode::Difference,
    BlendMode::Exclusion,
    BlendMode::LinearDodge,
    BlendMode::LinearBurn,
    BlendMode::LinearLight,
    BlendMode::VividLight,
    BlendMode::PinLight,
    BlendMode::HardMix,
    BlendMode::Subtract,
    BlendMode::Average,
    BlendMode::Negation,
    BlendMode::Phoenix,
    BlendMode::Reflect,
    BlendMode::Glow,
];

fn blend_selector(store: Rc<Store>, clip_id: ClipId, current: BlendMode) -> View {
    let th = theme();
    let drop_key = format!("blend:{}", clip_id.0);
    let dropdown_open = flag_get(&store, &drop_key);
    let status = blend_mode_label(current).to_string();

    let mut options: Vec<View> = Vec::new();
    if dropdown_open {
        for &mode in BLEND_OPTIONS {
            let label = blend_mode_label(mode);
            let selected = current == mode;
            let store_c = store.clone();
            let dk_c = drop_key.clone();
            options.push(
                Row(Modifier::new()
                    .fill_max_width()
                    .height(Dp(24.0))
                    .padding_values(PaddingValues {
                        left: Dp(8.0),
                        right: Dp(8.0),
                        top: Dp(0.0),
                        bottom: Dp(0.0),
                    })
                    .background(if selected {
                        th.primary.with_alpha(30)
                    } else {
                        Color(0, 0, 0, 0)
                    })
                    .clickable()
                    .on_pointer_down(move |_| {
                        flag_set(&store_c, &dk_c, false);
                        store_c.dispatch_edit(EditCommand::SetClipBlendMode {
                            clip_id,
                            blend_mode: mode,
                        });
                    }))
                .child(Text(label).size(Sp(10.0)).color(th.on_surface)),
            );
        }
    }

    Column(Modifier::new().fill_max_width()).child((
        Row(Modifier::new()
            .fill_max_width()
            .height(Dp(28.0))
            .align_items(AlignItems::CENTER))
        .child(vec![
            Text("Blend Mode")
                .size(Sp(10.0))
                .color(th.on_surface_variant),
            Box(Modifier::new().flex_grow(1.0)),
            material3::TextButton(
                Modifier::new().height(Dp(22.0)),
                {
                    let store = store.clone();
                    let dk = drop_key.clone();
                    move || flag_toggle(&store, &dk)
                },
                Default::default(),
                move || {
                    Row(Modifier::new().align_items(AlignItems::CENTER)).child((
                        Text(&status).size(Sp(10.0)).color(th.on_surface),
                        h_spacer(2.0),
                        Icon(if dropdown_open {
                            Icons::arrow_upward
                        } else {
                            Icons::arrow_downward
                        })
                        .size(Sp(10.0)),
                    ))
                },
            ),
        ]),
        Column(Modifier::new().fill_max_width()).child(options),
    ))
}

fn transition_kind_label(kind: &TransitionKind) -> &'static str {
    match kind {
        TransitionKind::CrossFade => "Cross Fade",
        TransitionKind::SlideLeft => "Slide Left",
        TransitionKind::SlideRight => "Slide Right",
        TransitionKind::Dissolve => "Dissolve",
        TransitionKind::SlideUp => "Slide Up",
        TransitionKind::SlideDown => "Slide Down",
        TransitionKind::ZoomIn => "Zoom In",
        TransitionKind::ZoomOut => "Zoom Out",
        TransitionKind::FadeThroughBlack => "Fade Through Black",
        TransitionKind::WipeFromLeft => "Wipe From Left",
        TransitionKind::WipeFromRight => "Wipe From Right",
        TransitionKind::WipeFromTop => "Wipe From Top",
        TransitionKind::WipeFromBottom => "Wipe From Bottom",
        TransitionKind::IrisOpen => "Iris Open",
        _ => "Custom",
    }
}

struct TransitionOption {
    kind: Option<TransitionKind>,
    label: &'static str,
    default_duration_ms: i64,
}

const TRANSITION_OPTIONS: &[TransitionOption] = &[
    TransitionOption {
        kind: None,
        label: "None",
        default_duration_ms: 0,
    },
    TransitionOption {
        kind: Some(TransitionKind::CrossFade),
        label: "Cross Fade",
        default_duration_ms: 500,
    },
    TransitionOption {
        kind: Some(TransitionKind::Dissolve),
        label: "Dissolve",
        default_duration_ms: 500,
    },
    TransitionOption {
        kind: Some(TransitionKind::SlideLeft),
        label: "Slide Left",
        default_duration_ms: 500,
    },
    TransitionOption {
        kind: Some(TransitionKind::SlideRight),
        label: "Slide Right",
        default_duration_ms: 500,
    },
    TransitionOption {
        kind: Some(TransitionKind::SlideUp),
        label: "Slide Up",
        default_duration_ms: 500,
    },
    TransitionOption {
        kind: Some(TransitionKind::SlideDown),
        label: "Slide Down",
        default_duration_ms: 500,
    },
    TransitionOption {
        kind: Some(TransitionKind::ZoomIn),
        label: "Zoom In",
        default_duration_ms: 500,
    },
    TransitionOption {
        kind: Some(TransitionKind::ZoomOut),
        label: "Zoom Out",
        default_duration_ms: 500,
    },
    TransitionOption {
        kind: Some(TransitionKind::FadeThroughBlack),
        label: "Fade Through Black",
        default_duration_ms: 500,
    },
    TransitionOption {
        kind: Some(TransitionKind::WipeFromLeft),
        label: "Wipe From Left",
        default_duration_ms: 500,
    },
    TransitionOption {
        kind: Some(TransitionKind::WipeFromRight),
        label: "Wipe From Right",
        default_duration_ms: 500,
    },
    TransitionOption {
        kind: Some(TransitionKind::WipeFromTop),
        label: "Wipe From Top",
        default_duration_ms: 500,
    },
    TransitionOption {
        kind: Some(TransitionKind::WipeFromBottom),
        label: "Wipe From Bottom",
        default_duration_ms: 500,
    },
    TransitionOption {
        kind: Some(TransitionKind::IrisOpen),
        label: "Iris Open",
        default_duration_ms: 500,
    },
];

fn transition_dropdown_options(
    store: Rc<Store>,
    clip_id: ClipId,
    is_in: bool,
    current: Option<&Transition>,
    drop_key: &str,
) -> View {
    let th = theme();
    let dk = drop_key.to_owned();
    let current_kind = current.map(|t| t.kind);
    let current_dur =
        current.map(|t| t.duration.as_micros()).unwrap_or(500_000) as f32 / 1_000_000.0;

    let mut items: Vec<View> = Vec::new();

    let store_c = store.clone();
    let dk_c = dk.clone();
    for opt in TRANSITION_OPTIONS {
        let opt_store = store_c.clone();
        let opt_dk = dk_c.clone();
        let cid = clip_id;
        let kind = opt.kind;
        let selected = current_kind == opt.kind;
        items.push(
            Row(Modifier::new()
                .fill_max_width()
                .height(Dp(24.0))
                .padding_values(PaddingValues {
                    left: Dp(8.0),
                    right: Dp(8.0),
                    top: Dp(0.0),
                    bottom: Dp(0.0),
                })
                .background(if selected {
                    th.primary.with_alpha(30)
                } else {
                    Color(0, 0, 0, 0)
                })
                .clickable()
                .on_pointer_down(move |_| {
                    flag_set(&opt_store, &opt_dk, false);
                    let new_transition = kind.map(|k| {
                        Transition::new(
                            k,
                            MediaDuration::from_micros(
                                if k == TransitionKind::CrossFade || k == TransitionKind::Dissolve {
                                    500_000
                                } else {
                                    500_000
                                },
                            ),
                        )
                    });
                    opt_store.dispatch_edit(if is_in {
                        EditCommand::SetTransitionIn {
                            clip_id: cid,
                            transition: new_transition,
                        }
                    } else {
                        EditCommand::SetTransitionOut {
                            clip_id: cid,
                            transition: new_transition,
                        }
                    });
                }))
            .child(Text(opt.label).size(Sp(10.0)).color(th.on_surface)),
        );
    }

    if current.is_some() {
        items.push(v_spacer(4.0));
        let store_dur = store.clone();
        let cid = clip_id;
        items.push(slider_row(
            "Duration (s)",
            current_dur,
            0.1,
            3.0,
            Some(0.1),
            |v| format!("{:.1}s", v),
            move |v| {
                let us = (v * 1_000_000.0) as i64;
                let kind = store_dur
                    .state
                    .timeline
                    .get()
                    .and_then(|tl| {
                        tl.tracks.iter().find_map(|t| {
                            t.clip_by_id(cid).and_then(|c| {
                                let t = if is_in {
                                    &c.transition_in
                                } else {
                                    &c.transition_out
                                };
                                t.clone()
                            })
                        })
                    })
                    .map(|t| t.kind)
                    .unwrap_or(TransitionKind::CrossFade);
                store_dur.dispatch_edit(if is_in {
                    EditCommand::SetTransitionIn {
                        clip_id: cid,
                        transition: Some(Transition::new(kind, MediaDuration::from_micros(us))),
                    }
                } else {
                    EditCommand::SetTransitionOut {
                        clip_id: cid,
                        transition: Some(Transition::new(kind, MediaDuration::from_micros(us))),
                    }
                });
            },
        ));
    }

    Column(
        Modifier::new()
            .fill_max_width()
            .background(th.surface_variant.with_alpha(120))
            .border(Dp(1.0), th.outline.with_alpha(80), Dp(4.0))
            .padding(Dp(4.0)),
    )
    .child(items)
}

fn filter_row(
    store: Rc<Store>,
    clip_id: ClipId,
    idx: usize,
    effect: &VideoEffect,
    children: &mut Vec<View>,
) {
    let th = theme();
    let name = filter_label(&effect.filter);
    let enabled = effect.enabled;
    let fg = if enabled {
        th.on_surface
    } else {
        th.on_surface_variant.with_alpha(160)
    };

    let expand_key = format!("fp:{}:{idx}", clip_id.0);
    let expanded = flag_get(&store, &expand_key);
    let has_params = !filter_param_sliders(&effect.filter).is_empty();

    children.push(
        Row(Modifier::new()
            .fill_max_width()
            .height(Dp(26.0))
            .align_items(AlignItems::CENTER))
        .child(vec![
            if has_params {
                let store = store.clone();
                let ek = expand_key.clone();
                Box(Modifier::new()
                    .clickable()
                    .on_pointer_down(move |_| flag_toggle(&store, &ek)))
                .child(
                    Icon(if expanded {
                        Icons::arrow_downward
                    } else {
                        Icons::arrow_upward
                    })
                    .size(Sp(10.0))
                    .color(th.on_surface_variant),
                )
            } else {
                h_spacer(12.0)
            },
            h_spacer(4.0),
            Box(Modifier::new()
                .size(Dp(14.0), Dp(14.0))
                .background(if enabled {
                    th.primary
                } else {
                    th.surface_variant
                })
                .clip_rounded(Dp(2.0))
                .clickable()
                .on_pointer_down({
                    let store = store.clone();
                    move |_| {
                        store.dispatch_edit(EditCommand::SetVideoFilterEnabled {
                            clip_id,
                            index: idx,
                            enabled: !enabled,
                        });
                    }
                })),
            h_spacer(6.0),
            Text(name)
                .size(Sp(10.0))
                .color(fg)
                .single_line()
                .overflow_ellipsize()
                .modifier(Modifier::new().flex_grow(1.0)),
            material3::IconButton(
                Icon(Icons::arrow_upward).size(Sp(12.0)),
                {
                    let store = store.clone();
                    move || {
                        if idx > 0 {
                            store.dispatch_edit(EditCommand::MoveVideoFilter {
                                clip_id,
                                from: idx,
                                to: idx - 1,
                            });
                        }
                    }
                },
                Default::default(),
            ),
            material3::IconButton(
                Icon(Icons::arrow_downward).size(Sp(12.0)),
                {
                    let store = store.clone();
                    move || {
                        store.dispatch_edit(EditCommand::MoveVideoFilter {
                            clip_id,
                            from: idx,
                            to: idx + 1,
                        });
                    }
                },
                Default::default(),
            ),
            material3::IconButton(
                Icon(Icons::close).size(Sp(12.0)),
                {
                    let store = store.clone();
                    move || {
                        store.dispatch_edit(EditCommand::RemoveVideoFilter {
                            clip_id,
                            index: idx,
                        });
                    }
                },
                Default::default(),
            ),
        ]),
    );

    if matches!(effect.filter, VideoFilter::Stabilize { .. }) {
        let store_a = store.clone();
        children.push(material3::TextButton(
            Modifier::new().height(Dp(24.0)),
            move || {
                store_a.run_engine_command(
                    "clip.stabilize",
                    serde_json::json!({ "clipId": clip_id.0.to_string() }),
                );
            },
            Default::default(),
            || Text("Analyze motion").size(Sp(10.0)),
        ));
    }

    if expanded && has_params {
        filter_param_editors(store, clip_id, idx, effect, children);
    }
}

fn filter_param_editors(
    store: Rc<Store>,
    clip_id: ClipId,
    idx: usize,
    effect: &VideoEffect,
    children: &mut Vec<View>,
) {
    let params = filter_param_sliders(&effect.filter);
    let params_len = params.len();

    children.push(
        Box(Modifier::new()
            .fill_max_width()
            .padding_values(PaddingValues {
                left: Dp(12.0),
                right: Dp(4.0),
                top: Dp(0.0),
                bottom: Dp(0.0),
            }))
        .child(Column(Modifier::new().fill_max_width()).child({
            let mut slider_views: Vec<View> = Vec::new();
            for (pi, pdef) in params.iter().enumerate() {
                let store_clone = store.clone();
                let cid = clip_id;
                let effect_clone = effect.clone();
                let label = pdef.label;
                let val = pdef.value;
                let min = pdef.min;
                let max = pdef.max;
                let step = pdef.step;
                slider_views.push(slider_row(
                    label,
                    val,
                    min,
                    max,
                    step,
                    |v| format!("{:.2}", v),
                    move |new_val| {
                        let new_filter = filter_apply_value(&effect_clone.filter, pi, new_val);
                        store_clone.dispatch_edit(EditCommand::UpdateVideoFilter {
                            clip_id: cid,
                            index: idx,
                            filter: VideoEffect {
                                enabled: effect_clone.enabled,
                                filter: new_filter,
                            },
                        });
                    },
                ));
            }
            slider_views
        })),
    );
}

fn add_filter_dropdown(store: Rc<Store>, clip_id: ClipId, children: &mut Vec<View>) {
    let th = theme();
    let drop_key = format!("af:{}", clip_id.0);
    let open = flag_get(&store, &drop_key);

    let filters: &[(&str, fn() -> VideoFilter)] = &[
        ("Enhance", || VideoFilter::Enhance {
            brightness: 0.05,
            contrast: 1.08,
            saturation: 1.12,
            sharpness: 0.35,
        }),
        ("Stabilize", || VideoFilter::Stabilize {
            smoothness: 0.5,
            offsets: Vec::new(),
        }),
        ("Background Blur", || VideoFilter::BackgroundBlur {
            key_color: "FF00FF00".to_string(),
            tolerance: 0.25,
            softness: 0.1,
            radius: 12.0,
        }),
        ("Subject Blur (ML)", || VideoFilter::SubjectBlur {
            radius: 18.0,
            feather: 0.35,
        }),
        ("Subject Cutout (ML)", || VideoFilter::SubjectCutout {
            feather: 0.35,
        }),
        ("Brightness", || VideoFilter::Brightness { value: 0.0 }),
        ("Contrast", || VideoFilter::Contrast { value: 1.0 }),
        ("Saturation", || VideoFilter::Saturation { value: 1.0 }),
        ("Grayscale", || VideoFilter::Grayscale),
        ("Blur", || VideoFilter::Blur {
            radius: 0.0,
            kind: BlurKind::Stack,
            angle: 0.0,
        }),
        ("Sharpen", || VideoFilter::Sharpen { amount: 0.0 }),
        ("Sepia", || VideoFilter::Sepia),
        ("Hue", || VideoFilter::Hue { degrees: 0.0 }),
        ("Crop", || VideoFilter::Crop {
            left: 0.0,
            top: 0.0,
            right: 1.0,
            bottom: 1.0,
        }),
        ("Rotate", || VideoFilter::Rotate { degrees: 0.0 }),
        ("Flip", || VideoFilter::Flip {
            horizontal: false,
            vertical: false,
        }),
        ("Transform", || VideoFilter::Transform {
            scale: 1.0,
            scale_y: None,
            translate_x: 0.0,
            translate_y: 0.0,
            rotate: 0.0,
        }),
        ("Speed", || VideoFilter::Speed { factor: 1.0 }),
        ("Opacity", || VideoFilter::Opacity { value: 1.0 }),
        ("Blend Mode", || VideoFilter::BlendMode {
            mode: BlendMode::Normal,
        }),
        ("Reverse", || VideoFilter::Reverse),
        ("Color Grade", || VideoFilter::ColorGrade {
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
        }),
        ("LUT", || VideoFilter::Lut {
            path: String::new(),
            strength: 1.0,
        }),
        ("Chroma Key", || VideoFilter::ChromaKey {
            key_color: "FF00FF00".to_string(),
            tolerance: 0.25,
            softness: 0.1,
            spill: 0.0,
            spill_suppression: 0.0,
            choke: 0.0,
        }),
        ("Mosaic", || VideoFilter::Mosaic {
            kind: Default::default(),
            size: 16.0,
        }),
        ("Posterize", || VideoFilter::Posterize { levels: 8.0 }),
        ("Grain", || VideoFilter::Grain {
            amount: 0.15,
            size: 2.0,
        }),
        ("Vignette", || VideoFilter::Vignette {
            amount: 0.5,
            radius: 0.6,
            softness: 0.4,
        }),
        ("Duotone", || VideoFilter::Duotone {
            dark: "FF1A1A3E".to_string(),
            light: "FFF2C14E".to_string(),
        }),
        ("Canvas Background", || VideoFilter::CanvasBackground {
            mode: Default::default(),
            color: "FF000000".to_string(),
            blur_radius: 24.0,
        }),
        ("Invert", || VideoFilter::Invert),
        ("Solarize", || VideoFilter::Solarize),
        ("Mirror Horizontal", || VideoFilter::MirrorHorizontal),
        ("Mirror Vertical", || VideoFilter::MirrorVertical),
        ("Chromatic Aberration", || {
            VideoFilter::ChromaticAberration { offset: 6.0 }
        }),
        ("Swirl", || VideoFilter::Swirl { amount: 2.0 }),
        ("Edge Detect", || VideoFilter::EdgeDetect),
    ];

    children.push(material3::TextButton(
        Modifier::new().height(Dp(28.0)),
        {
            let store = store.clone();
            let dk = drop_key.clone();
            move || flag_toggle(&store, &dk)
        },
        Default::default(),
        move || {
            Row(Modifier::new().align_items(AlignItems::CENTER)).child((
                Icon(Icons::add).size(Sp(12.0)),
                h_spacer(4.0),
                Text("Add Filter").size(Sp(10.0)),
            ))
        },
    ));

    if open {
        children.push(
            Column(
                Modifier::new()
                    .fill_max_width()
                    .background(th.surface_variant.with_alpha(120))
                    .border(Dp(1.0), th.outline.with_alpha(80), Dp(4.0))
                    .padding(Dp(4.0)),
            )
            .child({
                let mut rows: Vec<View> = Vec::new();
                for (i, (name, ctor)) in filters.iter().enumerate() {
                    let store_c = store.clone();
                    let dk = drop_key.clone();
                    let cid = clip_id;
                    let f = ctor();
                    rows.push(
                        Row(Modifier::new()
                            .fill_max_width()
                            .height(Dp(22.0))
                            .padding_values(PaddingValues {
                                left: Dp(8.0),
                                right: Dp(8.0),
                                top: Dp(0.0),
                                bottom: Dp(0.0),
                            })
                            .background(if i % 2 == 0 {
                                th.surface.with_alpha(60)
                            } else {
                                Color(0, 0, 0, 0)
                            })
                            .clickable()
                            .on_pointer_down(move |_| {
                                flag_set(&store_c, &dk, false);
                                store_c.dispatch_edit(EditCommand::AddVideoFilter {
                                    clip_id: cid,
                                    filter: VideoEffect::new(f.clone()),
                                    index: None,
                                });
                            }))
                        .child(Text(*name).size(Sp(10.0)).color(th.on_surface)),
                    );
                }
                rows
            }),
        );
    }
}

fn mask_section(store: Rc<Store>, clip_id: ClipId, masks: &[MaskEffect], children: &mut Vec<View>) {
    children.push(section_header("Masks"));

    for (idx, mask) in masks.iter().enumerate() {
        let expand_key = format!("me:{}:{idx}", clip_id.0);
        let expanded = flag_get(&store, &expand_key);

        let enabled = mask.enabled;
        let th = theme();
        let shape_label = match &mask.source {
            MaskSource::Shape { shape, .. } => match shape {
                MaskShape::Rectangle { .. } => "Rectangle",
                MaskShape::Ellipse { .. } => "Ellipse",
                _ => "Shape",
            },
            _ => "Shape",
        };

        children.push(
            Row(Modifier::new()
                .fill_max_width()
                .height(Dp(26.0))
                .align_items(AlignItems::CENTER))
            .child(vec![
                Box(Modifier::new().clickable().on_pointer_down({
                    let store = store.clone();
                    let ek = expand_key.clone();
                    move |_| flag_toggle(&store, &ek)
                }))
                .child(
                    Icon(if expanded {
                        Icons::arrow_downward
                    } else {
                        Icons::arrow_upward
                    })
                    .size(Sp(10.0)),
                ),
                h_spacer(4.0),
                Box(Modifier::new()
                    .size(Dp(14.0), Dp(14.0))
                    .background(if enabled {
                        th.primary
                    } else {
                        th.surface_variant
                    })
                    .clip_rounded(Dp(2.0))
                    .clickable()
                    .on_pointer_down({
                        let store = store.clone();
                        move |_| {
                            store.dispatch_edit(EditCommand::SetMaskEnabled {
                                clip_id,
                                index: idx,
                                enabled: !enabled,
                            });
                        }
                    })),
                h_spacer(6.0),
                Text(shape_label)
                    .size(Sp(10.0))
                    .color(th.on_surface)
                    .modifier(Modifier::new().flex_grow(1.0)),
                material3::IconButton(
                    Icon(Icons::close).size(Sp(12.0)),
                    {
                        let store = store.clone();
                        move || {
                            store.dispatch_edit(EditCommand::RemoveMask {
                                clip_id,
                                index: idx,
                            });
                        }
                    },
                    Default::default(),
                ),
            ]),
        );

        if expanded {
            mask_editor(store.clone(), clip_id, idx, mask, children);
        }
    }
}

fn mask_editor(
    store: Rc<Store>,
    clip_id: ClipId,
    idx: usize,
    mask: &MaskEffect,
    children: &mut Vec<View>,
) {
    let th = theme();

    children.push(
        Box(Modifier::new()
            .fill_max_width()
            .padding_values(PaddingValues {
                left: Dp(12.0),
                right: Dp(4.0),
                top: Dp(0.0),
                bottom: Dp(0.0),
            }))
        .child(Column(Modifier::new().fill_max_width()).child({
            let mut rows: Vec<View> = Vec::new();

            rows.push(v_spacer(4.0));

            // Shape type selector (Rectangle / Ellipse)
            let is_rect = matches!(
                mask.source,
                MaskSource::Shape {
                    shape: MaskShape::Rectangle { .. },
                    ..
                }
            );
            rows.push(
                Row(Modifier::new()
                    .fill_max_width()
                    .height(Dp(24.0))
                    .align_items(AlignItems::CENTER))
                .child(vec![
                    Text("Shape").size(Sp(10.0)).color(th.on_surface_variant),
                    h_spacer(8.0),
                    chip_button("Rect", is_rect, {
                        let store = store.clone();
                        let cid = clip_id;
                        move || {
                            let new_mask = MaskEffect {
                                enabled: true,
                                source: MaskSource::Shape {
                                    shape: MaskShape::Rectangle {
                                        left: 0.0,
                                        top: 0.0,
                                        right: 1.0,
                                        bottom: 1.0,
                                    },
                                    feather: 0.0,
                                    invert: false,
                                },
                                operation: MaskOperation::Alpha,
                                composition: MaskComposition::Replace,
                                transform: MaskTransform::default(),
                                mode: None,
                                expansion: 0.0,
                                opacity: 1.0,
                            };
                            store.dispatch_edit(EditCommand::UpdateMask {
                                clip_id: cid,
                                index: idx,
                                mask: new_mask,
                            });
                        }
                    }),
                    h_spacer(4.0),
                    chip_button("Ellipse", !is_rect, {
                        let store = store.clone();
                        let cid = clip_id;
                        move || {
                            let new_mask = MaskEffect {
                                enabled: true,
                                source: MaskSource::Shape {
                                    shape: MaskShape::Ellipse {
                                        center_x: 0.5,
                                        center_y: 0.5,
                                        radius_x: 0.4,
                                        radius_y: 0.4,
                                    },
                                    feather: 0.0,
                                    invert: false,
                                },
                                operation: MaskOperation::Alpha,
                                composition: MaskComposition::Replace,
                                transform: MaskTransform::default(),
                                mode: None,
                                expansion: 0.0,
                                opacity: 1.0,
                            };
                            store.dispatch_edit(EditCommand::UpdateMask {
                                clip_id: cid,
                                index: idx,
                                mask: new_mask,
                            });
                        }
                    }),
                ]),
            );

            // Transform sliders
            rows.push(slider_row(
                "Scale",
                mask.transform.scale,
                0.0,
                4.0,
                Some(0.01),
                |v| format!("{:.2}", v),
                {
                    let store = store.clone();
                    let cid = clip_id;
                    let m = mask.clone();
                    move |v| {
                        let mut new_mask = m.clone();
                        new_mask.transform.scale = v;
                        store.dispatch_edit(EditCommand::UpdateMask {
                            clip_id: cid,
                            index: idx,
                            mask: new_mask,
                        });
                    }
                },
            ));
            rows.push(slider_row(
                "Pan X",
                mask.transform.translate_x,
                -2000.0,
                2000.0,
                Some(1.0),
                |v| format!("{:.0}", v),
                {
                    let store = store.clone();
                    let cid = clip_id;
                    let m = mask.clone();
                    move |v| {
                        let mut new_mask = m.clone();
                        new_mask.transform.translate_x = v;
                        store.dispatch_edit(EditCommand::UpdateMask {
                            clip_id: cid,
                            index: idx,
                            mask: new_mask,
                        });
                    }
                },
            ));
            rows.push(slider_row(
                "Pan Y",
                mask.transform.translate_y,
                -2000.0,
                2000.0,
                Some(1.0),
                |v| format!("{:.0}", v),
                {
                    let store = store.clone();
                    let cid = clip_id;
                    let m = mask.clone();
                    move |v| {
                        let mut new_mask = m.clone();
                        new_mask.transform.translate_y = v;
                        store.dispatch_edit(EditCommand::UpdateMask {
                            clip_id: cid,
                            index: idx,
                            mask: new_mask,
                        });
                    }
                },
            ));
            rows.push(slider_row(
                "Rotate",
                mask.transform.rotate,
                -180.0,
                180.0,
                Some(0.5),
                |v| format!("{:.1}°", v),
                {
                    let store = store.clone();
                    let cid = clip_id;
                    let m = mask.clone();
                    move |v| {
                        let mut new_mask = m.clone();
                        new_mask.transform.rotate = v;
                        store.dispatch_edit(EditCommand::UpdateMask {
                            clip_id: cid,
                            index: idx,
                            mask: new_mask,
                        });
                    }
                },
            ));

            // Operation selector
            rows.push(v_spacer(4.0));
            rows.push(
                Row(Modifier::new()
                    .fill_max_width()
                    .height(Dp(24.0))
                    .align_items(AlignItems::CENTER))
                .child(vec![
                    Text("Operation")
                        .size(Sp(10.0))
                        .color(th.on_surface_variant),
                    h_spacer(8.0),
                    chip_button("Alpha", mask.operation == MaskOperation::Alpha, {
                        let store = store.clone();
                        let cid = clip_id;
                        let m = mask.clone();
                        move || {
                            let mut new_mask = m.clone();
                            new_mask.operation = MaskOperation::Alpha;
                            store.dispatch_edit(EditCommand::UpdateMask {
                                clip_id: cid,
                                index: idx,
                                mask: new_mask,
                            });
                        }
                    }),
                    h_spacer(4.0),
                    chip_button("Luma", mask.operation == MaskOperation::Luma, {
                        let store = store.clone();
                        let cid = clip_id;
                        let m = mask.clone();
                        move || {
                            let mut new_mask = m.clone();
                            new_mask.operation = MaskOperation::Luma;
                            store.dispatch_edit(EditCommand::UpdateMask {
                                clip_id: cid,
                                index: idx,
                                mask: new_mask,
                            });
                        }
                    }),
                ]),
            );
            rows.push(
                Row(Modifier::new()
                    .fill_max_width()
                    .height(Dp(24.0))
                    .align_items(AlignItems::CENTER))
                .child(vec![
                    h_spacer(44.0),
                    chip_button("Invert α", mask.operation == MaskOperation::InvertAlpha, {
                        let store = store.clone();
                        let cid = clip_id;
                        let m = mask.clone();
                        move || {
                            let mut new_mask = m.clone();
                            new_mask.operation = MaskOperation::InvertAlpha;
                            store.dispatch_edit(EditCommand::UpdateMask {
                                clip_id: cid,
                                index: idx,
                                mask: new_mask,
                            });
                        }
                    }),
                    h_spacer(4.0),
                    chip_button(
                        "Invert Luma",
                        mask.operation == MaskOperation::InvertLuma,
                        {
                            let store = store.clone();
                            let cid = clip_id;
                            let m = mask.clone();
                            move || {
                                let mut new_mask = m.clone();
                                new_mask.operation = MaskOperation::InvertLuma;
                                store.dispatch_edit(EditCommand::UpdateMask {
                                    clip_id: cid,
                                    index: idx,
                                    mask: new_mask,
                                });
                            }
                        },
                    ),
                ]),
            );

            // Composition selector
            rows.push(v_spacer(4.0));
            rows.push(
                Row(Modifier::new()
                    .fill_max_width()
                    .height(Dp(24.0))
                    .align_items(AlignItems::CENTER))
                .child(vec![
                    Text("Composition")
                        .size(Sp(10.0))
                        .color(th.on_surface_variant),
                    h_spacer(8.0),
                    chip_button("Replace", mask.composition == MaskComposition::Replace, {
                        let store = store.clone();
                        let cid = clip_id;
                        let m = mask.clone();
                        move || {
                            let mut new_mask = m.clone();
                            new_mask.composition = MaskComposition::Replace;
                            store.dispatch_edit(EditCommand::UpdateMask {
                                clip_id: cid,
                                index: idx,
                                mask: new_mask,
                            });
                        }
                    }),
                    h_spacer(4.0),
                    chip_button("Union", mask.composition == MaskComposition::Union, {
                        let store = store.clone();
                        let cid = clip_id;
                        let m = mask.clone();
                        move || {
                            let mut new_mask = m.clone();
                            new_mask.composition = MaskComposition::Union;
                            store.dispatch_edit(EditCommand::UpdateMask {
                                clip_id: cid,
                                index: idx,
                                mask: new_mask,
                            });
                        }
                    }),
                ]),
            );
            rows.push(
                Row(Modifier::new()
                    .fill_max_width()
                    .height(Dp(24.0))
                    .align_items(AlignItems::CENTER))
                .child(vec![
                    h_spacer(44.0),
                    chip_button(
                        "Intersect",
                        mask.composition == MaskComposition::Intersect,
                        {
                            let store = store.clone();
                            let cid = clip_id;
                            let m = mask.clone();
                            move || {
                                let mut new_mask = m.clone();
                                new_mask.composition = MaskComposition::Intersect;
                                store.dispatch_edit(EditCommand::UpdateMask {
                                    clip_id: cid,
                                    index: idx,
                                    mask: new_mask,
                                });
                            }
                        },
                    ),
                    h_spacer(4.0),
                    chip_button("Subtract", mask.composition == MaskComposition::Subtract, {
                        let store = store.clone();
                        let cid = clip_id;
                        let m = mask.clone();
                        move || {
                            let mut new_mask = m.clone();
                            new_mask.composition = MaskComposition::Subtract;
                            store.dispatch_edit(EditCommand::UpdateMask {
                                clip_id: cid,
                                index: idx,
                                mask: new_mask,
                            });
                        }
                    }),
                ]),
            );

            // Feather slider
            if let MaskSource::Shape {
                feather, invert, ..
            } = &mask.source
            {
                rows.push(slider_row(
                    "Feather",
                    *feather,
                    0.0,
                    0.2,
                    Some(0.01),
                    |v| format!("{:.3}", v),
                    {
                        let store = store.clone();
                        let cid = clip_id;
                        let m = mask.clone();
                        move |v| {
                            let mut new_mask = m.clone();
                            if let MaskSource::Shape { feather, .. } = &mut new_mask.source {
                                *feather = v;
                            }
                            store.dispatch_edit(EditCommand::UpdateMask {
                                clip_id: cid,
                                index: idx,
                                mask: new_mask,
                            });
                        }
                    },
                ));

                // Invert toggle
                rows.push(
                    Row(Modifier::new()
                        .fill_max_width()
                        .height(Dp(24.0))
                        .align_items(AlignItems::CENTER))
                    .child(vec![
                        Text("Invert").size(Sp(10.0)).color(th.on_surface_variant),
                        h_spacer(8.0),
                        chip_button("On", *invert, {
                            let store = store.clone();
                            let cid = clip_id;
                            let m = mask.clone();
                            move || {
                                let mut new_mask = m.clone();
                                if let MaskSource::Shape { invert, .. } = &mut new_mask.source {
                                    *invert = true;
                                }
                                store.dispatch_edit(EditCommand::UpdateMask {
                                    clip_id: cid,
                                    index: idx,
                                    mask: new_mask,
                                });
                            }
                        }),
                        h_spacer(4.0),
                        chip_button("Off", !*invert, {
                            let store = store.clone();
                            let cid = clip_id;
                            let m = mask.clone();
                            move || {
                                let mut new_mask = m.clone();
                                if let MaskSource::Shape { invert, .. } = &mut new_mask.source {
                                    *invert = false;
                                }
                                store.dispatch_edit(EditCommand::UpdateMask {
                                    clip_id: cid,
                                    index: idx,
                                    mask: new_mask,
                                });
                            }
                        }),
                    ]),
                );
            }

            // Add mask button
            rows.push(v_spacer(4.0));
            let add_store = store.clone();
            let add_cid = clip_id;
            rows.push(material3::TextButton(
                Modifier::new().height(Dp(24.0)),
                move || {
                    add_store.dispatch_edit(EditCommand::AddMask {
                        clip_id: add_cid,
                        mask: MaskEffect::shape(MaskShape::Rectangle {
                            left: 0.0,
                            top: 0.0,
                            right: 1.0,
                            bottom: 1.0,
                        }),
                        index: None,
                    });
                },
                Default::default(),
                || {
                    Row(Modifier::new().align_items(AlignItems::CENTER)).child((
                        Icon(Icons::add).size(Sp(10.0)),
                        h_spacer(4.0),
                        Text("Add Mask").size(Sp(10.0)),
                    ))
                },
            ));

            rows
        })),
    );
}

fn chip_button(label: &str, selected: bool, on_click: impl Fn() + 'static) -> View {
    let th = theme();
    if selected {
        material3::FilledTonalButton(
            Modifier::new().height(Dp(20.0)),
            on_click,
            Default::default(),
            move || Text(label).size(Sp(9.0)),
        )
    } else {
        material3::TextButton(
            Modifier::new().height(Dp(20.0)),
            on_click,
            Default::default(),
            move || Text(label).size(Sp(9.0)).color(th.on_surface_variant),
        )
    }
}

fn keyframe_section(store: Rc<Store>, clip: &Clip, children: &mut Vec<View>) {
    let th = theme();
    let clip_id = clip.id;
    let kfs = &clip.keyframes.keyframes;

    if kfs.is_empty() {
        return;
    }

    let mut groups: HashMap<String, Vec<(usize, Keyframe)>> = HashMap::new();
    for (i, kf) in kfs.iter().enumerate() {
        groups
            .entry(kf.param.clone())
            .or_default()
            .push((i, kf.clone()));
    }

    children.push(section_header("Keyframes"));
    {
        let mut offsets: Vec<i64> = kfs
            .iter()
            .map(|k| clip.timeline_start.0 + k.offset.as_micros())
            .collect();
        offsets.sort_unstable();
        offsets.dedup();
        let playhead = store.state.playhead.get().0;
        let prev_us = offsets.iter().rev().find(|&&o| o < playhead).copied();
        let next_us = offsets.iter().find(|&&o| o > playhead).copied();
        let nearest_label = match (prev_us, next_us) {
            (Some(p), Some(n)) => {
                if playhead - p <= n - playhead {
                    format!("Prev {}", fmt_us(p))
                } else {
                    format!("Next {}", fmt_us(n))
                }
            }
            (Some(p), None) => format!("Prev {}", fmt_us(p)),
            (None, Some(n)) => format!("Next {}", fmt_us(n)),
            (None, None) => String::new(),
        };
        let store_prev = store.clone();
        let store_next = store.clone();
        children.push(
            Row(Modifier::new()
                .fill_max_width()
                .height(Dp(28.0))
                .align_items(AlignItems::CENTER))
            .child(vec![
                material3::IconButton(
                    Icon(Icons::skip_previous).size(Sp(14.0)),
                    move || {
                        if let Some(us) = prev_us {
                            super::seek_to(&store_prev, us);
                        }
                    },
                    material3::IconButtonConfig {
                        container_size: Some(Dp(28.0)),
                        shape_radius: Some(Dp(8.0)),
                        ..Default::default()
                    },
                ),
                Text(nearest_label)
                    .size(Sp(10.0))
                    .color(th.on_surface_variant)
                    .modifier(Modifier::new().flex_grow(1.0)),
                material3::IconButton(
                    Icon(Icons::skip_next).size(Sp(14.0)),
                    move || {
                        if let Some(us) = next_us {
                            super::seek_to(&store_next, us);
                        }
                    },
                    material3::IconButtonConfig {
                        container_size: Some(Dp(28.0)),
                        shape_radius: Some(Dp(8.0)),
                        ..Default::default()
                    },
                ),
            ]),
        );
    }

    let mut param_keys: Vec<&String> = groups.keys().collect();
    param_keys.sort();

    for param in &param_keys {
        let entries = &groups[param as &str];
        let group_key = format!("kg:{}:{param}", clip_id.0);
        let expanded = flag_get(&store, &group_key);

        children.push(keyframe_group_header(
            store.clone(),
            clip,
            param,
            entries.len(),
            &group_key,
            expanded,
        ));

        if expanded {
            keyframe_entries(store.clone(), clip_id, entries, children);
        }
    }
}

fn keyframe_group_header(
    store: Rc<Store>,
    clip: &Clip,
    param: &str,
    count: usize,
    group_key: &str,
    expanded: bool,
) -> View {
    let th = theme();
    let gk = group_key.to_owned();
    let param_owned = param.to_owned();
    let clip_id = clip.id;
    let store_for_toggle = store.clone();

    Row(Modifier::new()
        .fill_max_width()
        .height(Dp(26.0))
        .align_items(AlignItems::CENTER))
    .child(vec![
        Box(Modifier::new()
            .clickable()
            .on_pointer_down(move |_| flag_toggle(&store_for_toggle, &gk)))
        .child(
            Icon(if expanded {
                Icons::arrow_downward
            } else {
                Icons::arrow_upward
            })
            .size(Sp(10.0)),
        ),
        h_spacer(4.0),
        Text(param_label(param))
            .size(Sp(10.0))
            .color(th.on_surface)
            .modifier(Modifier::new().flex_grow(1.0)),
        Box(Modifier::new()
            .background(th.primary)
            .clip_rounded(Dp(8.0))
            .padding_values(PaddingValues {
                left: Dp(5.0),
                right: Dp(5.0),
                top: Dp(1.0),
                bottom: Dp(1.0),
            }))
        .child(
            Text(format!("{}", count))
                .size(Sp(8.0))
                .color(th.on_primary),
        ),
        material3::IconButton(
            Icon(Icons::diamond).size(Sp(12.0)),
            {
                let store = store.clone();
                let cid = clip_id;
                let p = param_owned.clone();
                let clip_opacity = clip.opacity;
                let clip_volume = clip.volume;
                let clip_speed = clip.speed as f32;
                let text_pos_x = if let ClipKind::Text(t) = &clip.kind {
                    t.style.position_x
                } else {
                    0.5
                };
                let text_pos_y = if let ClipKind::Text(t) = &clip.kind {
                    t.style.position_y
                } else {
                    0.9
                };
                let text_size = if let ClipKind::Text(t) = &clip.kind {
                    t.style.font_size
                } else {
                    24.0
                };
                move || toggle_param_keyframe(&store, cid, &p)
            },
            Default::default(),
        ),
    ])
}

pub(crate) fn param_label(param: &str) -> String {
    match param {
        "opacity" => "Opacity".into(),
        "volume" => "Volume".into(),
        "speed" => "Speed".into(),
        "transform.scale" => "Scale".into(),
        "transform.translate_x" => "Pan X".into(),
        "transform.translate_y" => "Pan Y".into(),
        "transform.rotate" => "Rotate".into(),
        "text.position_x" => "Position X".into(),
        "text.position_y" => "Position Y".into(),
        "text.font_size" => "Font Size".into(),
        "mask.feather" => "Feather".into(),
        "mask.scale" => "Mask Scale".into(),
        "mask.translate_x" => "Mask Pan X".into(),
        "mask.translate_y" => "Mask Pan Y".into(),
        "mask.rotate" => "Mask Rotate".into(),
        _ => param.to_string(),
    }
}

fn param_bounds(param: &str) -> (f32, f32) {
    match param {
        "opacity" => (0.0, 1.0),
        "volume" => (0.0, 2.0),
        "speed" => (0.1, 4.0),
        "transform.scale" | "mask.scale" => (0.0, 4.0),
        "transform.translate_x" | "mask.translate_x" => (-2000.0, 2000.0),
        "transform.translate_y" | "mask.translate_y" => (-2000.0, 2000.0),
        "transform.rotate" | "mask.rotate" => (-180.0, 180.0),
        "text.position_x" | "text.position_y" => (0.0, 1.0),
        "text.font_size" => (8.0, 200.0),
        "mask.feather" => (0.0, 0.2),
        _ => (0.0, 1.0),
    }
}

fn keyframe_entries(
    store: Rc<Store>,
    clip_id: ClipId,
    entries: &[(usize, Keyframe)],
    children: &mut Vec<View>,
) {
    let th = theme();

    for (abs_idx, kf) in entries {
        let edit_key = format!("ke:{}:{}:{}", clip_id.0, kf.param, abs_idx);
        let editing = flag_get(&store, &edit_key);

        let idx = *abs_idx;
        let kf_param = kf.param.clone();
        let kf_offset = kf.offset;
        let kf_value = kf.value;
        let kf_easing = kf.easing;
        let offset_sec = kf.offset.as_micros() as f32 / 1_000_000.0;
        let val_display = format!("{:.3}", kf.value);
        let easing_label = match kf.easing {
            Easing::Linear => "Lin",
            Easing::EaseIn => "In",
            Easing::EaseOut => "Out",
            Easing::EaseInOut => "InOut",
            _ => "?",
        };

        let time_str = fmt_us(kf.offset.0);

        children.push(
            Row(Modifier::new()
                .fill_max_width()
                .height(Dp(22.0))
                .padding_values(PaddingValues {
                    left: Dp(16.0),
                    right: Dp(4.0),
                    top: Dp(0.0),
                    bottom: Dp(0.0),
                })
                .align_items(AlignItems::CENTER))
            .child(vec![
                Icon(Icons::diamond)
                    .size(Sp(8.0))
                    .color(th.primary)
                    .modifier(Modifier::new().clickable().on_pointer_down({
                        let store = store.clone();
                        let ek = edit_key.clone();
                        move |_| flag_toggle(&store, &ek)
                    })),
                h_spacer(4.0),
                Text(&time_str).size(Sp(9.0)).color(th.on_surface_variant),
                h_spacer(4.0),
                Text(&val_display).size(Sp(9.0)).color(th.on_surface),
                Box(Modifier::new().flex_grow(1.0)),
                Text(easing_label)
                    .size(Sp(8.0))
                    .color(th.on_surface_variant),
                h_spacer(4.0),
                material3::IconButton(
                    Icon(Icons::close).size(Sp(10.0)),
                    {
                        let store = store.clone();
                        let cid = clip_id;
                        let abs_idx = idx;
                        move || {
                            store.dispatch_edit(EditCommand::RemoveKeyframe {
                                clip_id: cid,
                                index: abs_idx,
                            });
                        }
                    },
                    Default::default(),
                ),
            ]),
        );

        if editing {
            keyframe_edit_form(store.clone(), clip_id, *abs_idx, kf, &edit_key, children);
        }
    }
}

fn keyframe_edit_form(
    store: Rc<Store>,
    clip_id: ClipId,
    abs_idx: usize,
    kf: &Keyframe,
    edit_key: &str,
    children: &mut Vec<View>,
) {
    let th = theme();
    let ek = edit_key.to_owned();
    let (min_val, max_val) = param_bounds(&kf.param);
    let timeline = store.state.timeline.get();
    let duration_us = timeline
        .as_ref()
        .and_then(|tl| {
            for track in &tl.tracks {
                if let Some(c) = track.clip_by_id(clip_id) {
                    return Some(c.timeline_duration.0 as f32);
                }
            }
            None
        })
        .unwrap_or(3_000_000.0);
    let max_time_s = duration_us / 1_000_000.0;
    let current_time_s = kf.offset.0 as f32 / 1_000_000.0;
    let easing = kf.easing;

    children.push(
        Box(Modifier::new()
            .fill_max_width()
            .padding_values(PaddingValues {
                left: Dp(24.0),
                right: Dp(4.0),
                top: Dp(0.0),
                bottom: Dp(4.0),
            })
            .background(th.surface_variant.with_alpha(60))
            .border(Dp(1.0), th.outline.with_alpha(60), Dp(4.0)))
        .child(Column(Modifier::new().fill_max_width()).child(vec![
        slider_row(
            "Time",
            current_time_s,
            0.0, max_time_s, Some(0.01),
            |v| format!("{:.2}s", v),
            {
                let store = store.clone();
                let cid = clip_id;
                let p = kf.param.clone();
                let val = kf.value;
                let e = kf.easing;
                let ek = ek.clone();
                move |v| {
                    let us = (v * 1_000_000.0) as i64;
                    store.dispatch_edit(EditCommand::UpdateKeyframe {
                        clip_id: cid,
                        index: abs_idx,
                        keyframe: Keyframe {
                            param: p.clone(),
                            offset: MediaDuration(us),
                            value: val,
                            easing: e,
                        },
                    });
                }
            },
        ),
        slider_row(
            "Value",
            kf.value,
            min_val, max_val, None,
            |v| format!("{:.3}", v),
            {
                let store = store.clone();
                let cid = clip_id;
                let p = kf.param.clone();
                let off = kf.offset;
                let e = kf.easing;
                move |v| {
                    store.dispatch_edit(EditCommand::UpdateKeyframe {
                        clip_id: cid,
                        index: abs_idx,
                        keyframe: Keyframe {
                            param: p.clone(),
                            offset: off,
                            value: v,
                            easing: e,
                        },
                    });
                }
            },
        ),
        // Easing selector
        Row(Modifier::new().fill_max_width().height(Dp(24.0)).align_items(AlignItems::CENTER))
        .child(vec![
            Text("Easing").size(Sp(10.0)).color(th.on_surface_variant),
            h_spacer(8.0),
            chip_button("Linear", easing == Easing::Linear, {
                let store = store.clone();
                let cid = clip_id;
                let p = kf.param.clone();
                let off = kf.offset;
                let val = kf.value;
                move || {
                    store.dispatch_edit(EditCommand::UpdateKeyframe {
                        clip_id: cid,
                        index: abs_idx,
                        keyframe: Keyframe {
                            param: p.clone(),
                            offset: off,
                            value: val,
                            easing: Easing::Linear,
                        },
                    });
                }
            }),
            h_spacer(4.0),
            chip_button("Ease In", easing == Easing::EaseIn, {
                let store = store.clone();
                let cid = clip_id;
                let p = kf.param.clone();
                let off = kf.offset;
                let val = kf.value;
                move || {
                    store.dispatch_edit(EditCommand::UpdateKeyframe {
                        clip_id: cid,
                        index: abs_idx,
                        keyframe: Keyframe {
                            param: p.clone(),
                            offset: off,
                            value: val,
                            easing: Easing::EaseIn,
                        },
                    });
                }
            }),
            h_spacer(4.0),
            chip_button("Ease Out", easing == Easing::EaseOut, {
                let store = store.clone();
                let cid = clip_id;
                let p = kf.param.clone();
                let off = kf.offset;
                let val = kf.value;
                move || {
                    store.dispatch_edit(EditCommand::UpdateKeyframe {
                        clip_id: cid,
                        index: abs_idx,
                        keyframe: Keyframe {
                            param: p.clone(),
                            offset: off,
                            value: val,
                            easing: Easing::EaseOut,
                        },
                    });
                }
            }),
            h_spacer(4.0),
            chip_button("InOut", easing == Easing::EaseInOut, {
                let store = store.clone();
                let cid = clip_id;
                let p = kf.param.clone();
                let off = kf.offset;
                let val = kf.value;
                move || {
                    store.dispatch_edit(EditCommand::UpdateKeyframe {
                        clip_id: cid,
                        index: abs_idx,
                        keyframe: Keyframe {
                            param: p.clone(),
                            offset: off,
                            value: val,
                            easing: Easing::EaseInOut,
                        },
                    });
                }
            }),
         ]),
        ])),
    )
}

fn text_position_grid(
    store: Rc<Store>,
    clip_id: ClipId,
    style: &TextStyle,
    children: &mut Vec<View>,
) {
    let th = theme();
    let positions: [(f32, f32, repose_material::Symbol); 9] = [
        (0.05, 0.05, Icons::north_west),
        (0.5, 0.05, Icons::arrow_upward),
        (0.95, 0.05, Icons::north_east),
        (0.05, 0.5, Icons::arrow_back),
        (0.5, 0.5, Icons::adjust),
        (0.95, 0.5, Icons::arrow_forward),
        (0.05, 0.95, Icons::south_west),
        (0.5, 0.95, Icons::arrow_downward),
        (0.95, 0.95, Icons::south_east),
    ];

    children.push(v_spacer(4.0));
    children.push(
        Text("Position Preset")
            .size(Sp(11.0))
            .color(th.on_surface_variant),
    );

    for row in 0..3 {
        let mut row_children: Vec<View> = Vec::new();
        for col in 0..3 {
            let idx = row * 3 + col;
            let (px, py, sym) = positions[idx];
            let selected =
                (style.position_x - px).abs() < 0.04 && (style.position_y - py).abs() < 0.04;
            if selected {
                row_children.push(material3::FilledTonalButton(
                    Modifier::new().size(Dp(24.0), Dp(24.0)),
                    move || {},
                    Default::default(),
                    move || Icon(sym).size(Sp(11.0)).color(th.on_primary_container),
                ));
            } else {
                row_children.push(material3::TextButton(
                    Modifier::new().size(Dp(24.0), Dp(24.0)),
                    {
                        let store = store.clone();
                        let cid = clip_id;
                        let s = style.clone();
                        move || {
                            let mut new_s = s.clone();
                            new_s.position_x = px;
                            new_s.position_y = py;
                            store.dispatch_edit(EditCommand::UpdateTextStyle {
                                clip_id: cid,
                                style: new_s,
                            });
                        }
                    },
                    Default::default(),
                    move || Icon(sym).size(Sp(11.0)).color(th.on_surface_variant),
                ));
            }
            if col < 2 {
                row_children.push(h_spacer(4.0));
            }
        }
        children.push(Row(Modifier::new().fill_max_width()).child(row_children));
    }
}

fn text_position_sliders(
    store: Rc<Store>,
    clip: &Clip,
    style: &TextStyle,
    has_kf_x: bool,
    has_kf_y: bool,
    children: &mut Vec<View>,
) {
    let clip_id = clip.id;
    let pos_x = if let ClipKind::Text(t) = &clip.kind {
        t.style.position_x
    } else {
        0.5
    };
    let pos_y = if let ClipKind::Text(t) = &clip.kind {
        t.style.position_y
    } else {
        0.9
    };

    let kf_x_store = store.clone();
    let kf_x_cid = clip_id;
    children.push(slider_row_with_kf(
        "Position X",
        style.position_x,
        0.0,
        1.0,
        Some(0.01),
        |v| format!("{:.0}%", v * 100.0),
        {
            let store = store.clone();
            let cid = clip_id;
            let s = style.clone();
            move |v| {
                let mut new_s = s.clone();
                new_s.position_x = v;
                store.dispatch_edit(EditCommand::UpdateTextStyle {
                    clip_id: cid,
                    style: new_s,
                });
            }
        },
        has_kf_x,
        {
            let store = kf_x_store;
            let cid = kf_x_cid;
            let val = pos_x;
            move || toggle_param_keyframe(&store, cid, "text.position_x")
        },
    ));

    let kf_y_store = store.clone();
    let kf_y_cid = clip_id;
    children.push(slider_row_with_kf(
        "Position Y",
        style.position_y,
        0.0,
        1.0,
        Some(0.01),
        |v| format!("{:.0}%", v * 100.0),
        {
            let store = store.clone();
            let cid = clip_id;
            let s = style.clone();
            move |v| {
                let mut new_s = s.clone();
                new_s.position_y = v;
                store.dispatch_edit(EditCommand::UpdateTextStyle {
                    clip_id: cid,
                    style: new_s,
                });
            }
        },
        has_kf_y,
        {
            let store = kf_y_store;
            let cid = kf_y_cid;
            let val = pos_y;
            move || toggle_param_keyframe(&store, cid, "text.position_y")
        },
    ));
}

fn text_size_slider(
    store: Rc<Store>,
    clip_id: ClipId,
    style: &TextStyle,
    has_kf: bool,
    children: &mut Vec<View>,
) {
    let kf_store = store.clone();
    let kf_cid = clip_id;
    let kf_size = style.font_size;
    children.push(slider_row_with_kf(
        "Font Size",
        style.font_size,
        8.0,
        200.0,
        Some(1.0),
        |v| format!("{:.0}px", v),
        {
            let store = store.clone();
            let cid = clip_id;
            let s = style.clone();
            move |v| {
                let mut new_s = s.clone();
                new_s.font_size = v;
                store.dispatch_edit(EditCommand::UpdateTextStyle {
                    clip_id: cid,
                    style: new_s,
                });
            }
        },
        has_kf,
        {
            let store = kf_store;
            let cid = kf_cid;
            let size = kf_size;
            move || toggle_param_keyframe(&store, cid, "text.font_size")
        },
    ));
}

fn text_style_row(store: Rc<Store>, clip_id: ClipId, style: &TextStyle, children: &mut Vec<View>) {
    let th = theme();

    children.push(v_spacer(4.0));
    children.push(Text("Style").size(Sp(11.0)).color(th.on_surface_variant));

    children.push(
        Row(Modifier::new()
            .fill_max_width()
            .align_items(AlignItems::CENTER))
        .child(vec![
            chip_button("B", style.bold, {
                let store = store.clone();
                let cid = clip_id;
                let s = style.clone();
                move || {
                    let mut new_s = s.clone();
                    new_s.bold = !s.bold;
                    store.dispatch_edit(EditCommand::UpdateTextStyle {
                        clip_id: cid,
                        style: new_s,
                    });
                }
            }),
            h_spacer(4.0),
            chip_button("I", style.italic, {
                let store = store.clone();
                let cid = clip_id;
                let s = style.clone();
                move || {
                    let mut new_s = s.clone();
                    new_s.italic = !s.italic;
                    store.dispatch_edit(EditCommand::UpdateTextStyle {
                        clip_id: cid,
                        style: new_s,
                    });
                }
            }),
            h_spacer(4.0),
            chip_button("BG", style.background_color.is_some(), {
                let store = store.clone();
                let cid = clip_id;
                let s = style.clone();
                move || {
                    let mut new_s = s.clone();
                    new_s.background_color = if s.background_color.is_some() {
                        None
                    } else {
                        Some("00000080".into())
                    };
                    store.dispatch_edit(EditCommand::UpdateTextStyle {
                        clip_id: cid,
                        style: new_s,
                    });
                }
            }),
        ]),
    );
}

fn text_color_picker(
    store: Rc<Store>,
    clip_id: ClipId,
    style: &TextStyle,
    children: &mut Vec<View>,
) {
    let th = theme();

    children.push(v_spacer(4.0));
    children.push(Text("Color").size(Sp(11.0)).color(th.on_surface_variant));

    let color_hexes: [(&str, Color); 8] = [
        ("FFFFFFFF", Color(255, 255, 255, 255)),
        ("000000FF", Color(0, 0, 0, 255)),
        ("FF0000FF", Color(255, 0, 0, 255)),
        ("FFFF00FF", Color(255, 255, 0, 255)),
        ("00FF00FF", Color(0, 255, 0, 255)),
        ("00FFFFFF", Color(0, 255, 255, 255)),
        ("FF00FFFF", Color(255, 0, 255, 255)),
        ("FF8800FF", Color(255, 136, 0, 255)),
    ];

    let mut swatch_children: Vec<View> = Vec::new();
    for (hex, c) in &color_hexes {
        let selected = style.color.to_uppercase() == *hex;
        swatch_children.push(Box(Modifier::new()
            .size(Dp(20.0), Dp(20.0))
            .background(*c)
            .border(
                Dp(if selected { 2.0 } else { 1.0 }),
                if selected { th.primary } else { th.outline },
                Dp(10.0),
            )
            .clickable()
            .on_pointer_down({
                let store = store.clone();
                let cid = clip_id;
                let s = style.clone();
                let hex_str = hex.to_string();
                move |_| {
                    let mut new_s = s.clone();
                    new_s.color = hex_str.clone();
                    store.dispatch_edit(EditCommand::UpdateTextStyle {
                        clip_id: cid,
                        style: new_s,
                    });
                }
            })));
        swatch_children.push(h_spacer(6.0));
    }

    children.push(Row(Modifier::new().fill_max_width()).child(swatch_children));
}

fn font_row(store: Rc<Store>, clip_id: ClipId, style: &TextStyle, children: &mut Vec<View>) {
    let th = theme();

    children.push(v_spacer(4.0));
    children.push(Text("Font").size(Sp(11.0)).color(th.on_surface_variant));

    children.push(
        Row(Modifier::new()
            .fill_max_width()
            .height(Dp(26.0))
            .align_items(AlignItems::CENTER))
        .child(vec![
            Text(&style.font_family)
                .size(Sp(10.0))
                .color(th.on_surface)
                .modifier(Modifier::new().flex_grow(1.0)),
            material3::TextButton(
                Modifier::new().height(Dp(22.0)),
                {
                    let store = store.clone();
                    let cid = clip_id;
                    let s = style.clone();
                    move || {
                        let mut new_s = s.clone();
                        new_s.font_family = "sans-serif".into();
                        store.dispatch_edit(EditCommand::UpdateTextStyle {
                            clip_id: cid,
                            style: new_s,
                        });
                    }
                },
                Default::default(),
                || Text("Reset").size(Sp(9.0)),
            ),
        ]),
    );

    let font_path_key = format!("font_path:{}", clip_id.0);
    let font_field_key = clip_id.0.as_bytes().iter().fold(0x53554246u64, |acc, b| {
        acc.wrapping_mul(31).wrapping_add(*b as u64)
    });
    let font_state = get_textfield_state(font_field_key).unwrap_or_else(|| {
        let st = Rc::new(RefCell::new(TextFieldState::new()));
        if let Some(fp) = str_val_get(&store, &font_path_key) {
            st.borrow_mut().text = fp;
        }
        set_textfield_state(font_field_key, st.clone());
        st
    });
    children.push(
        Row(Modifier::new()
            .fill_max_width()
            .height(Dp(26.0))
            .align_items(AlignItems::CENTER))
        .child(vec![
            Text("Font File")
                .size(Sp(10.0))
                .color(th.on_surface_variant),
            h_spacer(4.0),
            BasicTextField(
                font_state,
                Modifier::new()
                    .flex_grow(1.0)
                    .height(Dp(22.0))
                    .background(th.surface_variant.with_alpha(80))
                    .border(Dp(1.0), th.outline, Dp(4.0))
                    .padding(Dp(4.0)),
                "Font file path…",
                TextFieldConfig {
                    on_change: Some(Rc::new({
                        let store = store.clone();
                        let fpk = font_path_key.clone();
                        move |v| str_val_set(&store, &fpk, v)
                    })),
                    ..Default::default()
                },
            ),
            material3::TextButton(
                Modifier::new().height(Dp(22.0)),
                {
                    let store = store.clone();
                    let cid = clip_id;
                    let fpk = font_path_key.clone();
                    move || {
                        let s = str_val_get(&store, &fpk).unwrap_or_default();
                        if !s.is_empty() {
                            store.dispatch_edit(EditCommand::SetSubtitleFont {
                                clip_id: cid,
                                font_path: Some(s),
                            });
                        }
                    }
                },
                Default::default(),
                || Text("Apply").size(Sp(9.0)),
            ),
        ]),
    );
}

fn add_audio_filter_dropdown(
    store: Rc<Store>,
    clip_id: ClipId,
    is_video_clip: bool,
    children: &mut Vec<View>,
) {
    let th = theme();
    let drop_key = format!("aaf:{}:{}", clip_id.0, is_video_clip);
    let open = flag_get(&store, &drop_key);
    let filters: &[(&str, fn() -> AudioFilter)] = &[
        ("Reverse", || AudioFilter::Reverse),
        ("Pan", || AudioFilter::Pan { value: 0.0 }),
        ("Fade In", || AudioFilter::FadeIn {
            duration_us: 1_000_000,
        }),
        ("Fade Out", || AudioFilter::FadeOut {
            duration_us: 1_000_000,
        }),
        ("Normalize", || AudioFilter::Normalize),
        ("Volume", || AudioFilter::Volume { value: 1.0 }),
        ("Equalizer", || AudioFilter::Equalizer {
            preset: Default::default(),
        }),
        ("Reverb", || AudioFilter::Reverb {
            preset: Default::default(),
        }),
        ("Ducking", || AudioFilter::Ducking {
            amount: 0.5,
            release_ms: 300,
        }),
        ("Denoise", || AudioFilter::Denoise { amount: 0.5 }),
        ("Channel", || AudioFilter::Channel { index: 0 }),
        ("Pitch Shift", || AudioFilter::PitchShift { semitones: 0.0 }),
        ("Ring Mod", || AudioFilter::RingMod { frequency_hz: 30.0 }),
        ("Delay", || AudioFilter::Delay {
            time_us: 250_000,
            feedback: 0.35,
            mix: 0.3,
        }),
        ("Tremolo", || AudioFilter::Tremolo {
            rate_hz: 5.0,
            depth: 0.5,
        }),
        ("Bit Crush", || AudioFilter::BitCrush { bits: 8.0 }),
        ("Flanger", || AudioFilter::Flanger {
            rate_hz: 0.25,
            depth_ms: 3.0,
        }),
        ("Chorus", || AudioFilter::Chorus {
            rate_hz: 0.3,
            depth_ms: 8.0,
            mix: 0.5,
        }),
        ("Distortion", || AudioFilter::Distortion { drive: 4.0 }),
        ("Noise Gate", || AudioFilter::Gate {
            threshold: 0.05,
            release_ms: 100,
        }),
        ("Compressor", || AudioFilter::Compressor {
            threshold: 0.5,
            ratio: 4.0,
        }),
        ("Limiter", || AudioFilter::Limiter { ceiling: 0.95 }),
        ("Voice Isolation", || AudioFilter::VoiceIsolate),
    ];
    children.push(material3::TextButton(
        Modifier::new().height(Dp(28.0)),
        {
            let store = store.clone();
            let dk = drop_key.clone();
            move || flag_toggle(&store, &dk)
        },
        Default::default(),
        move || {
            Row(Modifier::new().align_items(AlignItems::CENTER)).child((
                Icon(Icons::add).size(Sp(12.0)),
                h_spacer(4.0),
                Text("Add Audio Filter").size(Sp(10.0)),
            ))
        },
    ));
    if open {
        children.push(
            Column(
                Modifier::new()
                    .fill_max_width()
                    .background(th.surface_variant.with_alpha(120))
                    .border(Dp(1.0), th.outline.with_alpha(80), Dp(4.0))
                    .padding(Dp(4.0)),
            )
            .child({
                let mut rows: Vec<View> = Vec::new();
                for (i, (name, ctor)) in filters.iter().enumerate() {
                    let store_c = store.clone();
                    let dk = drop_key.clone();
                    let cid = clip_id;
                    let f = ctor();
                    rows.push(
                        Row(Modifier::new()
                            .fill_max_width()
                            .height(Dp(22.0))
                            .padding_values(PaddingValues {
                                left: Dp(8.0),
                                right: Dp(8.0),
                                top: Dp(0.0),
                                bottom: Dp(0.0),
                            })
                            .background(if i % 2 == 0 {
                                th.surface.with_alpha(60)
                            } else {
                                Color(0, 0, 0, 0)
                            })
                            .clickable()
                            .on_pointer_down(move |_| {
                                flag_set(&store_c, &dk, false);
                                store_c.dispatch_edit(EditCommand::AddAudioFilter {
                                    clip_id: cid,
                                    filter: f.clone(),
                                    index: None,
                                });
                            }))
                        .child(Text(*name).size(Sp(10.0)).color(th.on_surface)),
                    );
                }
                rows
            }),
        );
    }
}

fn audio_filter_row(
    store: Rc<Store>,
    clip_id: ClipId,
    idx: usize,
    filter: &AudioFilter,
    is_video_clip: bool,
    children: &mut Vec<View>,
) {
    let th = theme();
    let name = audio_filter_label(filter);

    let expand_key = format!("afp:{}:{idx}:{}", clip_id.0, is_video_clip);
    let expanded = flag_get(&store, &expand_key);
    let has_duration = matches!(
        filter,
        AudioFilter::FadeIn { .. } | AudioFilter::FadeOut { .. }
    );
    let pan_value = if let AudioFilter::Pan { value } = filter {
        Some(*value)
    } else {
        None
    };
    let has_params = has_duration
        || pan_value.is_some()
        || matches!(
            filter,
            AudioFilter::Volume { .. }
                | AudioFilter::Ducking { .. }
                | AudioFilter::Denoise { .. }
                | AudioFilter::Channel { .. }
                | AudioFilter::Equalizer { .. }
                | AudioFilter::Reverb { .. }
                | AudioFilter::PitchShift { .. }
                | AudioFilter::RingMod { .. }
                | AudioFilter::Delay { .. }
                | AudioFilter::Tremolo { .. }
                | AudioFilter::BitCrush { .. }
                | AudioFilter::Flanger { .. }
                | AudioFilter::Chorus { .. }
                | AudioFilter::Distortion { .. }
                | AudioFilter::Gate { .. }
                | AudioFilter::Compressor { .. }
                | AudioFilter::Limiter { .. }
        );

    children.push(
        Row(Modifier::new()
            .fill_max_width()
            .height(Dp(26.0))
            .align_items(AlignItems::CENTER))
        .child(vec![
            if has_params {
                let store = store.clone();
                let ek = expand_key.clone();
                Box(Modifier::new()
                    .clickable()
                    .on_pointer_down(move |_| flag_toggle(&store, &ek)))
                .child(
                    Icon(if expanded {
                        Icons::arrow_downward
                    } else {
                        Icons::arrow_upward
                    })
                    .size(Sp(10.0)),
                )
            } else {
                h_spacer(12.0)
            },
            h_spacer(4.0),
            Text(name)
                .size(Sp(10.0))
                .color(th.on_surface)
                .single_line()
                .overflow_ellipsize()
                .modifier(Modifier::new().flex_grow(1.0)),
            if let Some(dur_us) = audio_filter_duration_us(filter) {
                Text(fmt_us(dur_us))
                    .size(Sp(9.0))
                    .color(th.on_surface_variant)
            } else {
                Box(Modifier::new().width(Dp(0.0)))
            },
            material3::IconButton(
                Icon(Icons::close).size(Sp(12.0)),
                {
                    let store = store.clone();
                    move || {
                        store.dispatch_edit(EditCommand::RemoveAudioFilter {
                            clip_id,
                            index: idx,
                        });
                    }
                },
                Default::default(),
            ),
        ]),
    );

    if expanded && pan_value.is_some() {
        let store_pan = store.clone();
        let cid = clip_id;
        children.push(
            Box(Modifier::new()
                .fill_max_width()
                .padding_values(PaddingValues {
                    left: Dp(12.0),
                    right: Dp(4.0),
                    top: Dp(0.0),
                    bottom: Dp(0.0),
                }))
            .child(slider_row(
                "Pan",
                pan_value.unwrap(),
                -1.0,
                1.0,
                Some(0.05),
                |v| {
                    if v <= -0.99 {
                        "L".into()
                    } else if v >= 0.99 {
                        "R".into()
                    } else if v.abs() < 0.03 {
                        "C".into()
                    } else {
                        format!("{:+.2}", v)
                    }
                },
                move |v| {
                    store_pan.dispatch_edit_labeled(
                        "Pan",
                        EditCommand::UpdateAudioFilter {
                            clip_id: cid,
                            index: idx,
                            filter: AudioFilter::Pan { value: v },
                        },
                    );
                },
            )),
        );
    }

    if expanded {
        let params_box = |inner: View| {
            Box(Modifier::new()
                .fill_max_width()
                .padding_values(PaddingValues {
                    left: Dp(12.0),
                    right: Dp(4.0),
                    top: Dp(0.0),
                    bottom: Dp(0.0),
                }))
            .child(inner)
        };
        match filter {
            AudioFilter::Volume { value } => {
                let store_v = store.clone();
                let value = *value;
                children.push(params_box(slider_row(
                    "Volume",
                    value,
                    0.0,
                    2.0,
                    Some(0.01),
                    |v| format!("{:.0}%", v * 100.0),
                    move |v| {
                        store_v.dispatch_edit_labeled(
                            "Volume",
                            EditCommand::UpdateAudioFilter {
                                clip_id,
                                index: idx,
                                filter: AudioFilter::Volume { value: v },
                            },
                        );
                    },
                )));
            }
            AudioFilter::Ducking { amount, release_ms } => {
                let store_d = store.clone();
                let (amount, release_ms) = (*amount, *release_ms);
                children.push(params_box(slider_row(
                    "Duck amount",
                    amount,
                    0.0,
                    1.0,
                    Some(0.05),
                    |v| format!("{:.0}%", v * 100.0),
                    move |v| {
                        store_d.dispatch_edit_labeled(
                            "Ducking",
                            EditCommand::UpdateAudioFilter {
                                clip_id,
                                index: idx,
                                filter: AudioFilter::Ducking {
                                    amount: v,
                                    release_ms,
                                },
                            },
                        );
                    },
                )));
            }
            AudioFilter::Denoise { amount } => {
                let store_d = store.clone();
                let amount = *amount;
                children.push(params_box(slider_row(
                    "Denoise",
                    amount,
                    0.0,
                    1.0,
                    Some(0.05),
                    |v| format!("{:.0}%", v * 100.0),
                    move |v| {
                        store_d.dispatch_edit_labeled(
                            "Denoise",
                            EditCommand::UpdateAudioFilter {
                                clip_id,
                                index: idx,
                                filter: AudioFilter::Denoise { amount: v },
                            },
                        );
                    },
                )));
            }
            AudioFilter::PitchShift { semitones } => {
                let store_p = store.clone();
                let semitones = *semitones;
                children.push(params_box(slider_row(
                    "Pitch",
                    semitones,
                    -24.0,
                    24.0,
                    Some(1.0),
                    |v| format!("{v:+.0} st"),
                    move |v| {
                        store_p.dispatch_edit_labeled(
                            "Pitch shift",
                            EditCommand::UpdateAudioFilter {
                                clip_id,
                                index: idx,
                                filter: AudioFilter::PitchShift { semitones: v },
                            },
                        );
                    },
                )));
            }
            AudioFilter::RingMod { frequency_hz } => {
                let store_r = store.clone();
                let frequency_hz = *frequency_hz;
                children.push(params_box(slider_row(
                    "Carrier",
                    frequency_hz,
                    1.0,
                    200.0,
                    Some(1.0),
                    |v| format!("{v:.0} Hz"),
                    move |v| {
                        store_r.dispatch_edit_labeled(
                            "Ring mod",
                            EditCommand::UpdateAudioFilter {
                                clip_id,
                                index: idx,
                                filter: AudioFilter::RingMod { frequency_hz: v },
                            },
                        );
                    },
                )));
            }
            AudioFilter::Delay {
                time_us,
                feedback,
                mix,
            } => {
                let (time_us, feedback, mix) = (*time_us, *feedback, *mix);
                let st = store.clone();
                let st2 = store.clone();
                let st3 = store.clone();
                children.push(params_box(Column(Modifier::new().fill_max_width()).child(
                    (
                        slider_row(
                            "Time",
                            time_us as f32 / 1_000_000.0,
                            0.02,
                            2.0,
                            Some(0.01),
                            |v| format!("{v:.2}s"),
                            move |v| {
                                st.dispatch_edit_labeled(
                                    "Delay",
                                    EditCommand::UpdateAudioFilter {
                                        clip_id,
                                        index: idx,
                                        filter: AudioFilter::Delay {
                                            time_us: (v * 1_000_000.0) as i64,
                                            feedback,
                                            mix,
                                        },
                                    },
                                );
                            },
                        ),
                        slider_row(
                            "Feedback",
                            feedback,
                            0.0,
                            0.9,
                            Some(0.05),
                            |v| format!("{:.0}%", v * 100.0),
                            move |v| {
                                st2.dispatch_edit_labeled(
                                    "Delay",
                                    EditCommand::UpdateAudioFilter {
                                        clip_id,
                                        index: idx,
                                        filter: AudioFilter::Delay {
                                            time_us,
                                            feedback: v,
                                            mix,
                                        },
                                    },
                                );
                            },
                        ),
                        slider_row(
                            "Mix",
                            mix,
                            0.0,
                            1.0,
                            Some(0.05),
                            |v| format!("{:.0}%", v * 100.0),
                            move |v| {
                                st3.dispatch_edit_labeled(
                                    "Delay",
                                    EditCommand::UpdateAudioFilter {
                                        clip_id,
                                        index: idx,
                                        filter: AudioFilter::Delay {
                                            time_us,
                                            feedback,
                                            mix: v,
                                        },
                                    },
                                );
                            },
                        ),
                    ),
                )));
            }
            AudioFilter::Tremolo { rate_hz, depth } => {
                let (rate_hz, depth) = (*rate_hz, *depth);
                let st = store.clone();
                let st2 = store.clone();
                children.push(params_box(Column(Modifier::new().fill_max_width()).child(
                    (
                        slider_row(
                            "Rate",
                            rate_hz,
                            0.5,
                            20.0,
                            Some(0.5),
                            |v| format!("{v:.1} Hz"),
                            move |v| {
                                st.dispatch_edit_labeled(
                                    "Tremolo",
                                    EditCommand::UpdateAudioFilter {
                                        clip_id,
                                        index: idx,
                                        filter: AudioFilter::Tremolo { rate_hz: v, depth },
                                    },
                                );
                            },
                        ),
                        slider_row(
                            "Depth",
                            depth,
                            0.0,
                            1.0,
                            Some(0.05),
                            |v| format!("{:.0}%", v * 100.0),
                            move |v| {
                                st2.dispatch_edit_labeled(
                                    "Tremolo",
                                    EditCommand::UpdateAudioFilter {
                                        clip_id,
                                        index: idx,
                                        filter: AudioFilter::Tremolo { rate_hz, depth: v },
                                    },
                                );
                            },
                        ),
                    ),
                )));
            }
            AudioFilter::BitCrush { bits } => {
                let store_b = store.clone();
                children.push(params_box(slider_row(
                    "Bits",
                    *bits,
                    1.0,
                    16.0,
                    Some(1.0),
                    |v| format!("{v:.0} bit"),
                    move |v| {
                        store_b.dispatch_edit_labeled(
                            "Bit crush",
                            EditCommand::UpdateAudioFilter {
                                clip_id,
                                index: idx,
                                filter: AudioFilter::BitCrush { bits: v },
                            },
                        );
                    },
                )));
            }
            AudioFilter::Flanger { rate_hz, depth_ms } => {
                let (rate_hz, depth_ms) = (*rate_hz, *depth_ms);
                let st = store.clone();
                let st2 = store.clone();
                children.push(params_box(Column(Modifier::new().fill_max_width()).child(
                    (
                        slider_row(
                            "Rate",
                            rate_hz,
                            0.05,
                            5.0,
                            Some(0.05),
                            |v| format!("{v:.2} Hz"),
                            move |v| {
                                st.dispatch_edit_labeled(
                                    "Flanger",
                                    EditCommand::UpdateAudioFilter {
                                        clip_id,
                                        index: idx,
                                        filter: AudioFilter::Flanger {
                                            rate_hz: v,
                                            depth_ms,
                                        },
                                    },
                                );
                            },
                        ),
                        slider_row(
                            "Depth",
                            depth_ms,
                            0.0,
                            15.0,
                            Some(0.5),
                            |v| format!("{v:.1} ms"),
                            move |v| {
                                st2.dispatch_edit_labeled(
                                    "Flanger",
                                    EditCommand::UpdateAudioFilter {
                                        clip_id,
                                        index: idx,
                                        filter: AudioFilter::Flanger {
                                            rate_hz,
                                            depth_ms: v,
                                        },
                                    },
                                );
                            },
                        ),
                    ),
                )));
            }
            AudioFilter::Chorus {
                rate_hz,
                depth_ms,
                mix,
            } => {
                let (rate_hz, depth_ms, mix) = (*rate_hz, *depth_ms, *mix);
                let st = store.clone();
                let st2 = store.clone();
                let st3 = store.clone();
                children.push(params_box(Column(Modifier::new().fill_max_width()).child(
                    (
                        slider_row(
                            "Rate",
                            rate_hz,
                            0.05,
                            5.0,
                            Some(0.05),
                            |v| format!("{v:.2} Hz"),
                            move |v| {
                                st.dispatch_edit_labeled(
                                    "Chorus",
                                    EditCommand::UpdateAudioFilter {
                                        clip_id,
                                        index: idx,
                                        filter: AudioFilter::Chorus {
                                            rate_hz: v,
                                            depth_ms,
                                            mix,
                                        },
                                    },
                                );
                            },
                        ),
                        slider_row(
                            "Depth",
                            depth_ms,
                            0.0,
                            25.0,
                            Some(0.5),
                            |v| format!("{v:.1} ms"),
                            move |v| {
                                st2.dispatch_edit_labeled(
                                    "Chorus",
                                    EditCommand::UpdateAudioFilter {
                                        clip_id,
                                        index: idx,
                                        filter: AudioFilter::Chorus {
                                            rate_hz,
                                            depth_ms: v,
                                            mix,
                                        },
                                    },
                                );
                            },
                        ),
                        slider_row(
                            "Mix",
                            mix,
                            0.0,
                            1.0,
                            Some(0.05),
                            |v| format!("{:.0}%", v * 100.0),
                            move |v| {
                                st3.dispatch_edit_labeled(
                                    "Chorus",
                                    EditCommand::UpdateAudioFilter {
                                        clip_id,
                                        index: idx,
                                        filter: AudioFilter::Chorus {
                                            rate_hz,
                                            depth_ms,
                                            mix: v,
                                        },
                                    },
                                );
                            },
                        ),
                    ),
                )));
            }
            AudioFilter::Distortion { drive } => {
                let store_d = store.clone();
                children.push(params_box(slider_row(
                    "Drive",
                    *drive,
                    1.0,
                    20.0,
                    Some(0.5),
                    |v| format!("{v:.1}x"),
                    move |v| {
                        store_d.dispatch_edit_labeled(
                            "Distortion",
                            EditCommand::UpdateAudioFilter {
                                clip_id,
                                index: idx,
                                filter: AudioFilter::Distortion { drive: v },
                            },
                        );
                    },
                )));
            }
            AudioFilter::Gate {
                threshold,
                release_ms,
            } => {
                let (threshold, release_ms) = (*threshold, *release_ms);
                let st = store.clone();
                let st2 = store.clone();
                children.push(params_box(Column(Modifier::new().fill_max_width()).child(
                    (
                        slider_row(
                            "Threshold",
                            threshold,
                            0.0,
                            1.0,
                            Some(0.01),
                            |v| format!("{:.0}%", v * 100.0),
                            move |v| {
                                st.dispatch_edit_labeled(
                                    "Noise gate",
                                    EditCommand::UpdateAudioFilter {
                                        clip_id,
                                        index: idx,
                                        filter: AudioFilter::Gate {
                                            threshold: v,
                                            release_ms,
                                        },
                                    },
                                );
                            },
                        ),
                        slider_row(
                            "Release",
                            release_ms as f32 / 1000.0,
                            0.01,
                            1.0,
                            Some(0.01),
                            |v| format!("{:.0} ms", v * 1000.0),
                            move |v| {
                                st2.dispatch_edit_labeled(
                                    "Noise gate",
                                    EditCommand::UpdateAudioFilter {
                                        clip_id,
                                        index: idx,
                                        filter: AudioFilter::Gate {
                                            threshold,
                                            release_ms: (v * 1000.0) as i64,
                                        },
                                    },
                                );
                            },
                        ),
                    ),
                )));
            }
            AudioFilter::Compressor { threshold, ratio } => {
                let (threshold, ratio) = (*threshold, *ratio);
                let st = store.clone();
                let st2 = store.clone();
                children.push(params_box(Column(Modifier::new().fill_max_width()).child(
                    (
                        slider_row(
                            "Threshold",
                            threshold,
                            0.05,
                            1.0,
                            Some(0.01),
                            |v| format!("{:.0}%", v * 100.0),
                            move |v| {
                                st.dispatch_edit_labeled(
                                    "Compressor",
                                    EditCommand::UpdateAudioFilter {
                                        clip_id,
                                        index: idx,
                                        filter: AudioFilter::Compressor {
                                            threshold: v,
                                            ratio,
                                        },
                                    },
                                );
                            },
                        ),
                        slider_row(
                            "Ratio",
                            ratio,
                            1.0,
                            20.0,
                            Some(0.5),
                            |v| format!("{v:.1}:1"),
                            move |v| {
                                st2.dispatch_edit_labeled(
                                    "Compressor",
                                    EditCommand::UpdateAudioFilter {
                                        clip_id,
                                        index: idx,
                                        filter: AudioFilter::Compressor {
                                            threshold,
                                            ratio: v,
                                        },
                                    },
                                );
                            },
                        ),
                    ),
                )));
            }
            AudioFilter::Limiter { ceiling } => {
                let store_l = store.clone();
                children.push(params_box(slider_row(
                    "Ceiling",
                    *ceiling,
                    0.05,
                    1.0,
                    Some(0.01),
                    |v| format!("{:.0}%", v * 100.0),
                    move |v| {
                        store_l.dispatch_edit_labeled(
                            "Limiter",
                            EditCommand::UpdateAudioFilter {
                                clip_id,
                                index: idx,
                                filter: AudioFilter::Limiter { ceiling: v },
                            },
                        );
                    },
                )));
            }
            AudioFilter::Channel { index: channel } => {
                let channel = *channel;
                let store_prev = store.clone();
                let store_next = store.clone();
                children.push(params_box(
                    Row(Modifier::new()
                        .fill_max_width()
                        .height(Dp(28.0))
                        .align_items(AlignItems::CENTER))
                    .child((
                        Text("Channel").size(Sp(11.0)).color(th.on_surface_variant),
                        Box(Modifier::new().flex_grow(1.0)),
                        material3::TextButton(
                            Modifier::new(),
                            move || {
                                store_prev.dispatch_edit_labeled(
                                    "Channel",
                                    EditCommand::UpdateAudioFilter {
                                        clip_id,
                                        index: idx,
                                        filter: AudioFilter::Channel {
                                            index: channel.saturating_sub(1),
                                        },
                                    },
                                );
                            },
                            Default::default(),
                            || Text("-").size(Sp(13.0)),
                        ),
                        Text(format!("{channel}"))
                            .size(Sp(11.0))
                            .color(th.on_surface),
                        material3::TextButton(
                            Modifier::new(),
                            move || {
                                store_next.dispatch_edit_labeled(
                                    "Channel",
                                    EditCommand::UpdateAudioFilter {
                                        clip_id,
                                        index: idx,
                                        filter: AudioFilter::Channel {
                                            index: (channel + 1).min(7),
                                        },
                                    },
                                );
                            },
                            Default::default(),
                            || Text("+").size(Sp(13.0)),
                        ),
                    )),
                ));
            }
            AudioFilter::Equalizer { preset } => {
                let preset = *preset;
                let store_prev = store.clone();
                let store_next = store.clone();
                children.push(params_box(
                    Row(Modifier::new()
                        .fill_max_width()
                        .height(Dp(28.0))
                        .align_items(AlignItems::CENTER))
                    .child((
                        Text("Preset").size(Sp(11.0)).color(th.on_surface_variant),
                        Box(Modifier::new().flex_grow(1.0)),
                        material3::TextButton(
                            Modifier::new(),
                            move || {
                                store_prev.dispatch_edit_labeled(
                                    "Equalizer preset",
                                    EditCommand::UpdateAudioFilter {
                                        clip_id,
                                        index: idx,
                                        filter: AudioFilter::Equalizer {
                                            preset: preset_cycle(EQ_PRESETS, preset, -1),
                                        },
                                    },
                                );
                            },
                            Default::default(),
                            || Text("<").size(Sp(13.0)),
                        ),
                        Text(preset_name(EQ_PRESETS, preset))
                            .size(Sp(11.0))
                            .color(th.on_surface),
                        material3::TextButton(
                            Modifier::new(),
                            move || {
                                store_next.dispatch_edit_labeled(
                                    "Equalizer preset",
                                    EditCommand::UpdateAudioFilter {
                                        clip_id,
                                        index: idx,
                                        filter: AudioFilter::Equalizer {
                                            preset: preset_cycle(EQ_PRESETS, preset, 1),
                                        },
                                    },
                                );
                            },
                            Default::default(),
                            || Text(">").size(Sp(13.0)),
                        ),
                    )),
                ));
            }
            AudioFilter::Reverb { preset } => {
                let preset = *preset;
                let store_prev = store.clone();
                let store_next = store.clone();
                children.push(params_box(
                    Row(Modifier::new()
                        .fill_max_width()
                        .height(Dp(28.0))
                        .align_items(AlignItems::CENTER))
                    .child((
                        Text("Preset").size(Sp(11.0)).color(th.on_surface_variant),
                        Box(Modifier::new().flex_grow(1.0)),
                        material3::TextButton(
                            Modifier::new(),
                            move || {
                                store_prev.dispatch_edit_labeled(
                                    "Reverb preset",
                                    EditCommand::UpdateAudioFilter {
                                        clip_id,
                                        index: idx,
                                        filter: AudioFilter::Reverb {
                                            preset: preset_cycle(REVERB_PRESETS, preset, -1),
                                        },
                                    },
                                );
                            },
                            Default::default(),
                            || Text("<").size(Sp(13.0)),
                        ),
                        Text(preset_name(REVERB_PRESETS, preset))
                            .size(Sp(11.0))
                            .color(th.on_surface),
                        material3::TextButton(
                            Modifier::new(),
                            move || {
                                store_next.dispatch_edit_labeled(
                                    "Reverb preset",
                                    EditCommand::UpdateAudioFilter {
                                        clip_id,
                                        index: idx,
                                        filter: AudioFilter::Reverb {
                                            preset: preset_cycle(REVERB_PRESETS, preset, 1),
                                        },
                                    },
                                );
                            },
                            Default::default(),
                            || Text(">").size(Sp(13.0)),
                        ),
                    )),
                ));
            }
            _ => {}
        }
    }

    if expanded && has_duration {
        let dur_us = audio_filter_duration_us(filter).unwrap_or(1_000_000);
        let store_dur = store.clone();
        let cid = clip_id;

        children.push(
            Box(Modifier::new()
                .fill_max_width()
                .padding_values(PaddingValues {
                    left: Dp(12.0),
                    right: Dp(4.0),
                    top: Dp(0.0),
                    bottom: Dp(0.0),
                }))
            .child(slider_row(
                "Duration (s)",
                dur_us as f32 / 1_000_000.0,
                0.1,
                5.0,
                Some(0.1),
                |v| format!("{:.1}s", v),
                move |v| {
                    let new_us = (v * 1_000_000.0) as i64;
                    store_dur.dispatch_edit(EditCommand::UpdateAudioFilterDuration {
                        clip_id: cid,
                        index: idx,
                        duration_us: new_us,
                    });
                },
            )),
        );
    }
}
