//! Motion stabilization analysis: estimate per-sample camera motion with
//! phase correlation over decoded frames, smooth the trajectory, and store
//! the correction offsets on the clip's Stabilize filter.

use serde_json::{Value, json};

use crate::commands::cmd;
use crate::params;
use crate::{EngineError, Session};

use super::{RunFuture, has_project};

pub fn specs() -> Vec<crate::commands::CommandSpec> {
    vec![cmd!(
        "clip.stabilize",
        "Analyze Stabilization",
        [],
        None::<&'static str>,
        "{\"clipId\": string, \"smoothness\"?: number}",
        has_project,
        run_stabilize
    )]
}

fn run_stabilize<'a>(s: &'a Session, p: &'a Value) -> RunFuture<'a> {
    Box::pin(async move {
        let clip_id = params::require_clip(p, "clipId", "clip.stabilize")?;
        let timeline = s
            .services()
            .project
            .current_timeline()
            .await
            .ok_or(EngineError::NoProject)?;
        let clip = timeline
            .tracks
            .iter()
            .find_map(|t| t.clip_by_id(clip_id))
            .ok_or_else(|| EngineError::bad("clip.stabilize", "no such clip"))?;
        let (source_path, existing_smoothness, existing_idx) = match &clip.kind {
            miniter_domain::ClipKind::Video(v) => {
                let smoothness = v.filters.iter().find_map(|e| match &e.filter {
                    miniter_domain::VideoFilter::Stabilize { smoothness, .. } => {
                        Some(*smoothness)
                    }
                    _ => None,
                });
                let idx = v.filters.iter().position(|e| {
                    matches!(e.filter, miniter_domain::VideoFilter::Stabilize { .. })
                });
                (v.source_path.clone(), smoothness, idx)
            }
            _ => {
                return Err(EngineError::bad(
                    "clip.stabilize",
                    "stabilization needs a video clip",
                ));
            }
        };
        let smoothness = params::f64_p(p, "smoothness")
            .or_else(|| existing_smoothness.map(|v| v as f64))
            .unwrap_or(0.5)
            .clamp(0.0, 1.0) as f32;

        let src_start = clip.source_start.as_micros();
        let src_end = clip.source_end.as_micros();
        let range = (src_end - src_start).max(0);
        if range < 100_000 {
            return Err(EngineError::bad(
                "clip.stabilize",
                "clip is too short to analyze",
            ));
        }
        let step_us = (range / 160).max(100_000);
        let path = std::path::Path::new(&source_path);
        let mut times: Vec<i64> = Vec::new();
        let mut grays: Vec<Vec<f32>> = Vec::new();
        let mut dims: Option<(usize, usize)> = None;
        let mut t = src_start;
        loop {
            let frame = miniter_media_native::thumbnailer::extract_thumbnail_sized(
                path, t, false, 256, 144,
            )
            .map_err(|e| EngineError::bad("clip.stabilize", format!("decode at {t}us: {e}")))?;
            let (w, h) = (frame.width as usize, frame.height as usize);
            match dims {
                None => dims = Some((w, h)),
                Some(d) if d != (w, h) => {}
                Some(_) => {
                    times.push(t);
                    grays.push(to_gray(&frame.data, w, h));
                }
            }
            if t >= src_end {
                break;
            }
            t = (t + step_us).min(src_end);
        }
        let Some((frame_w, frame_h)) = dims else {
            return Err(EngineError::bad("clip.stabilize", "no frames decoded"));
        };
        if grays.len() < 2 {
            return Err(EngineError::bad(
                "clip.stabilize",
                "not enough frames to analyze",
            ));
        }

        // Cumulative content trajectory (px, analysis resolution).
        let n = grays.len();
        let mut traj = vec![(0.0f64, 0.0f64); n];
        for i in 1..n {
            let (dx, dy) = estimate_shift(&grays[i - 1], &grays[i], frame_w, frame_h);
            traj[i] = (traj[i - 1].0 + dx, traj[i - 1].1 + dy);
        }
        // Box-smooth the trajectory; window from smoothness (0..1 -> 0..2s).
        let step_sec = step_us as f64 / 1e6;
        let win = (((smoothness as f64 * 2.0) / step_sec).round() as usize)
            .clamp(1, n)
            .max(1);
        let radius = (win / 2) as i64;
        let mut offsets: Vec<miniter_domain::filter::StabilizeOffset> = Vec::with_capacity(n);
        let mut max_dx = 0f32;
        let mut max_dy = 0f32;
        for i in 0..n {
            let (mut sx, mut sy, mut count) = (0.0f64, 0.0f64, 0usize);
            for k in (i as i64 - radius)..=(i as i64 + radius) {
                let j = k.clamp(0, n as i64 - 1) as usize;
                sx += traj[j].0;
                sy += traj[j].1;
                count += 1;
            }
            let dx = ((sx / count as f64) - traj[i].0) / frame_w as f64;
            let dy = ((sy / count as f64) - traj[i].1) / frame_h as f64;
            max_dx = max_dx.max(dx.abs() as f32);
            max_dy = max_dy.max(dy.abs() as f32);
            offsets.push(miniter_domain::filter::StabilizeOffset {
                at_us: times[i],
                dx: dx as f32,
                dy: dy as f32,
            });
        }

        let filter = miniter_domain::VideoFilter::Stabilize {
            smoothness,
            offsets,
        };
        let command = match existing_idx {
            Some(index) => miniter_usecases::EditCommand::UpdateVideoFilter {
                clip_id,
                index,
                filter: miniter_domain::VideoEffect::new(filter),
            },
            None => miniter_usecases::EditCommand::AddVideoFilter {
                clip_id,
                filter: miniter_domain::VideoEffect::new(filter),
                index: None,
            },
        };
        super::apply_edit(s, command, "Stabilize clip").await?;
        Ok(json!({
            "clipId": clip_id.0.to_string(),
            "samples": n,
            "smoothness": smoothness,
            "maxDx": max_dx,
            "maxDy": max_dy,
        }))
    })
}

fn to_gray(rgba: &[u8], w: usize, h: usize) -> Vec<f32> {
    let mut out = Vec::with_capacity(w * h);
    for i in 0..w * h {
        let (r, g, b) = (
            rgba.get(i * 4).copied().unwrap_or(0) as f32,
            rgba.get(i * 4 + 1).copied().unwrap_or(0) as f32,
            rgba.get(i * 4 + 2).copied().unwrap_or(0) as f32,
        );
        out.push((0.2126 * r + 0.7152 * g + 0.0722 * b) / 255.0);
    }
    out
}

type C = (f64, f64);
const TAU: f64 = std::f64::consts::TAU;

fn fft(buf: &mut [C], invert: bool) {
    let n = buf.len();
    assert!(n.is_power_of_two());
    let mut j = 0usize;
    for i in 1..n {
        let mut bit = n >> 1;
        while j & bit != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            buf.swap(i, j);
        }
    }
    let mut len = 2;
    while len <= n {
        let ang = TAU / len as f64 * if invert { 1.0 } else { -1.0 };
        let (wr, wi) = (ang.cos(), ang.sin());
        for i in (0..n).step_by(len) {
            let (mut cwr, mut cwi) = (1.0f64, 0.0f64);
            for k in 0..len / 2 {
                let (ur, ui) = buf[i + k];
                let (vr, vi) = buf[i + k + len / 2];
                let (tr, ti) = (vr * cwr - vi * cwi, vr * cwi + vi * cwr);
                buf[i + k] = (ur + tr, ui + ti);
                buf[i + k + len / 2] = (ur - tr, ui - ti);
                let nwr = cwr * wr - cwi * wi;
                cwi = cwr * wi + cwi * wr;
                cwr = nwr;
            }
        }
        len *= 2;
    }
    if invert {
        for v in buf.iter_mut() {
            v.0 /= n as f64;
            v.1 /= n as f64;
        }
    }
}

fn fft2(grid: &mut [C], w: usize, h: usize, invert: bool) {
    let mut row = vec![(0.0, 0.0); w];
    for y in 0..h {
        row.copy_from_slice(&grid[y * w..(y + 1) * w]);
        fft(&mut row, invert);
        grid[y * w..(y + 1) * w].copy_from_slice(&row);
    }
    let mut col = vec![(0.0, 0.0); h];
    for x in 0..w {
        for y in 0..h {
            col[y] = grid[y * w + x];
        }
        fft(&mut col, invert);
        for y in 0..h {
            grid[y * w + x] = col[y];
        }
    }
}

/// Phase-correlation shift `(dx, dy)` in px such that `b[y][x] ~= a[y-dy][x-dx]`
/// (content displaced by (+dx, +dy) from a to b, image coords y-down).
fn estimate_shift(a: &[f32], b: &[f32], w: usize, h: usize) -> (f64, f64) {
    let fw = w.next_power_of_two();
    let fh = h.next_power_of_two();
    let prep = |src: &[f32]| -> Vec<C> {
        let mut g = vec![(0.0, 0.0); fw * fh];
        let mean = src.iter().sum::<f32>() / src.len().max(1) as f32;
        for y in 0..h {
            let wy = 0.5 - 0.5 * (TAU * y as f64 / h as f64).cos();
            for x in 0..w {
                let wx = 0.5 - 0.5 * (TAU * x as f64 / w as f64).cos();
                g[y * fw + x] = (((src[y * w + x] - mean) as f64) * wx * wy, 0.0);
            }
        }
        fft2(&mut g, fw, fh, false);
        g
    };
    let fa = prep(a);
    let fb = prep(b);
    let mut cross = vec![(0.0, 0.0); fw * fh];
    for i in 0..fw * fh {
        let (br, bi) = fb[i];
        let (ar, ai) = fa[i];
        let (re, im) = (br * ar + bi * ai, bi * ar - br * ai);
        let mag = (re * re + im * im).sqrt();
        cross[i] = if mag > 1e-12 { (re / mag, im / mag) } else { (0.0, 0.0) };
    }
    fft2(&mut cross, fw, fh, true);
    // Restrict the peak to plausible inter-frame motion (+-1/6 frame):
    // periodic test patterns otherwise alias to distant false peaks.
    let max_sx = (w / 6).max(2) as i64;
    let max_sy = (h / 6).max(2) as i64;
    let mut bx = 0usize;
    let mut by = 0usize;
    let mut bv = f64::NEG_INFINITY;
    for y in 0..fh {
        for x in 0..fw {
            let sx = x as i64 - if x > fw / 2 { fw as i64 } else { 0 };
            let sy = y as i64 - if y > fh / 2 { fh as i64 } else { 0 };
            if sx.abs() > max_sx || sy.abs() > max_sy {
                continue;
            }
            let (re, im) = cross[y * fw + x];
            let v = re * re + im * im;
            if v > bv {
                bv = v;
                bx = x;
                by = y;
            }
        }
    }
    let at = |x: usize, y: usize| cross[(y % fh) * fw + (x % fw)].0;
    let sub = |c: f64, l: f64, r: f64| -> f64 {
        let d = l - 2.0 * c + r;
        if d.abs() < 1e-12 {
            0.0
        } else {
            (0.5 * (l - r) / d).clamp(-1.0, 1.0)
        }
    };
    let sx = bx as i64 - if bx > fw / 2 { fw as i64 } else { 0 };
    let sy = by as i64 - if by > fh / 2 { fh as i64 } else { 0 };
    let c0 = at(bx, by);
    let dx = sx as f64 + sub(c0, at(bx.wrapping_sub(1), by), at(bx + 1, by));
    let dy = sy as f64 + sub(c0, at(bx, by.wrapping_sub(1)), at(bx, by + 1));
    (dx, dy)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn phase_correlation_recovers_integer_shifts() {
        let (w, h) = (128usize, 96usize);
        let mut seed = 0x12345678u32;
        let mut rnd = move || {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (seed >> 24) as f32 / 255.0
        };
        let a: Vec<f32> = (0..w * h).map(|_| rnd()).collect();
        for &(dx, dy) in &[(5i32, -3i32), (-7, 4), (0, 0), (12, 9)] {
            let mut b = vec![0f32; w * h];
            for y in 0..h as i32 {
                for x in 0..w as i32 {
                    let sx = (x - dx).rem_euclid(w as i32) as usize;
                    let sy = (y - dy).rem_euclid(h as i32) as usize;
                    b[y as usize * w + x as usize] = a[sy * w + sx];
                }
            }
            let (ex, ey) = estimate_shift(&a, &b, w, h);
            assert!((ex - dx as f64).abs() < 0.6, "dx {ex} vs {dx}");
            assert!((ey - dy as f64).abs() < 0.6, "dy {ey} vs {dy}");
        }
    }
}
