//! Timeline geometry: scale, duration, tick and coordinate calculations.
//!
//! # Units
//!
//! Everything the timeline lays out or computes is in **logical points**
//! (Dp): [`TimelineScale`], [`TRACK_HEADER_WIDTH`], scroll-adjusted content
//! offsets, `panel_origin` (repose reports it in physical px; the timeline
//! converts it to Dp once when storing), and the control channel's
//! `ui.click`/`ui.elements` coordinates.
//!
//! Two inputs arrive in **physical pixels** and are converted exactly once,
//! here: repose pointer/drag positions ([`window_px_to_us`]) and the
//! `ScrollStateXY` offset ([`px_to_points`], the scroll state is in taffy's
//! px space). Nothing else in the module may mix the two.

use miniter_domain::time::{scale_us_round, unscale_us_round};
use miniter_domain::{Clip, ClipId, ClipKind, MediaDuration, Timeline, Timestamp};
use miniter_usecases::EditCommand;
use repose_core::Vec2;

pub const TRACK_HEADER_WIDTH: f32 = 128.0;
pub const TRACK_HEIGHT: f32 = 56.0;
pub const RULER_HEIGHT: f32 = 30.0;
pub const ADD_TRACK_ROW_HEIGHT: f32 = 36.0;

pub const TRIM_HANDLE_WIDTH: f32 = 12.0;
pub const MIN_CLIP_WIDTH: f32 = 12.0;

pub const MIN_TIMELINE_DURATION_US: i64 = 30_000_000;
pub const TIMELINE_PADDING_US: i64 = 5_000_000;

pub const SNAP_THRESHOLD_DP: f32 = 8.0;

/// Physical pixels → logical points, for one axis. Use on pointer positions
/// and scroll offsets; the result is the space this module computes in.
pub fn px_to_points(px: f32) -> f32 {
    repose_core::px_to_dp(repose_core::Px(px)).0
}

/// Logical points → physical pixels, for one axis. Use when handing a
/// computed offset back to a `ScrollStateXY` setter.
pub fn points_to_px(points: f32) -> f32 {
    repose_core::dp_to_px(repose_core::Dp(points)).0
}

#[derive(Debug, Clone, Copy)]
pub struct TimelineScale {
    /// Logical points per microsecond.
    pub dp_per_us: f32,
}

impl TimelineScale {
    pub fn new(zoom: f32) -> Self {
        Self {
            // Miniter: dpPerMs = zoom * 0.1
            dp_per_us: (zoom * 0.1) / 1_000.0,
        }
    }

    pub fn us_to_x(self, timestamp_us: i64) -> f32 {
        timestamp_us.max(0) as f32 * self.dp_per_us
    }

    pub fn x_to_us(self, x: f32) -> i64 {
        (x.max(0.0) / self.dp_per_us.max(f32::EPSILON)).round() as i64
    }

    pub fn major_tick_us(self) -> i64 {
        let dp_per_ms = self.dp_per_us * 1_000.0;

        if dp_per_ms >= 0.50 {
            1_000_000
        } else if dp_per_ms >= 0.20 {
            2_000_000
        } else if dp_per_ms >= 0.10 {
            5_000_000
        } else if dp_per_ms >= 0.05 {
            10_000_000
        } else {
            30_000_000
        }
    }
}

pub fn timeline_duration_us(timeline: Option<&Timeline>) -> i64 {
    timeline
        .map(|t| t.duration_end().as_micros())
        .unwrap_or(MIN_TIMELINE_DURATION_US)
        .max(MIN_TIMELINE_DURATION_US)
        .saturating_add(TIMELINE_PADDING_US)
}

pub fn timeline_width(timeline: Option<&Timeline>, scale: TimelineScale) -> f32 {
    timeline_duration_us(timeline) as f32 * scale.dp_per_us
}

/// Timeline microseconds for a window-space pointer x. `window_px` comes from
/// repose (`position_in_window`, `DragOver`/`DropEvent`); `scroll_px` is the
/// raw `ScrollStateXY` offset. Both are physical pixels and converted here;
/// `panel_origin` and the result's space are logical points.
pub fn window_px_to_us(
    window_px: f32,
    panel_origin: Vec2,
    scroll_px: f32,
    scale: TimelineScale,
) -> i64 {
    window_points_to_us(
        px_to_points(window_px),
        panel_origin,
        px_to_points(scroll_px),
        scale,
    )
}

/// Timeline microseconds for a window-space x already in logical points
/// (the control channel's coordinates, `ui.elements` rects, and anything the
/// views compute in points).
pub fn window_points_to_us(
    window_points: f32,
    panel_origin: Vec2,
    scroll_points: f32,
    scale: TimelineScale,
) -> i64 {
    scale.x_to_us(window_points - panel_origin.x - TRACK_HEADER_WIDTH + scroll_points)
}

/// Miniter `formatRulerTime`, expressed in microseconds.
pub fn format_ruler_time(us: i64) -> String {
    let ms = us.max(0) / 1000;
    let total_sec = ms / 1000;
    let min = total_sec / 60;
    let sec = total_sec % 60;
    let tenths = (ms % 1000) / 100;
    if min > 0 {
        format!("{min}:{sec:02}.{tenths}")
    } else {
        format!("{sec}.{tenths}s")
    }
}

fn filename(path: &str) -> String {
    path.rsplit(['/', '\\']).next().unwrap_or(path).to_string()
}

pub fn clip_label(clip: &Clip) -> String {
    match &clip.kind {
        ClipKind::Video(v) => filename(&v.source_path),
        ClipKind::Audio(a) => filename(&a.source_path),
        ClipKind::Text(t) => format!("T: {}", t.text),
        ClipKind::Subtitle(s) => filename(&s.source_path),
        ClipKind::Shape(s) => format!("Shape: {:?}", s.style.kind),
        _ => "Clip".into(),
    }
}

#[derive(Debug, Clone, Copy)]
pub struct SnapResult {
    pub value_us: i64,
    pub guide_us: Option<i64>,
}

/// Snapshot candidates for snap: zero, playhead, markers, and every other
/// clip's start/end edges. `exclude_clip_id` is the clip being moved/trimmed.
pub fn snap_candidates(
    timeline: &Timeline,
    exclude_clip_id: ClipId,
    playhead_us: i64,
    marker_times: impl Iterator<Item = i64>,
) -> Vec<i64> {
    let mut candidates = vec![0, playhead_us];
    candidates.extend(marker_times);

    for track in &timeline.tracks {
        for clip in &track.clips {
            if clip.id == exclude_clip_id {
                continue;
            }

            candidates.push(clip.timeline_start.0);
            candidates.push(clip.timeline_end().as_micros());
        }
    }

    candidates
}

/// Snap a single moving edge to the nearest candidate within
/// `SNAP_THRESHOLD_DP` logical points.
/// Returns the snapped value (and the guide timestamp) or the raw value unchanged.
pub fn snap_edge(
    candidates: impl Iterator<Item = i64>,
    moving_us: i64,
    scale: TimelineScale,
) -> SnapResult {
    let mut best: Option<(i64, f32)> = None;

    for candidate in candidates {
        let distance_dp = ((candidate - moving_us).abs() as f32) * scale.dp_per_us;

        if distance_dp <= SNAP_THRESHOLD_DP && best.is_none_or(|(_, old)| distance_dp < old) {
            best = Some((candidate, distance_dp));
        }
    }

    match best {
        Some((value, _)) => SnapResult {
            value_us: value.max(0),
            guide_us: Some(value),
        },
        None => SnapResult {
            value_us: moving_us.max(0),
            guide_us: None,
        },
    }
}

pub fn snap_moving_clip(
    timeline: &Timeline,
    active_clip: ClipId,
    desired_start_us: i64,
    duration_us: i64,
    playhead_us: i64,
    marker_times: impl Iterator<Item = i64>,
    scale: TimelineScale,
) -> SnapResult {
    let candidates = snap_candidates(timeline, active_clip, playhead_us, marker_times);

    let moving_edges = [
        (desired_start_us, 0),
        (desired_start_us.saturating_add(duration_us), duration_us),
    ];

    let mut best: Option<(i64, i64, f32)> = None;

    for (moving_edge, edge_offset) in moving_edges {
        let edge = snap_edge(candidates.iter().copied(), moving_edge, scale);
        if let Some(guide_us) = edge.guide_us {
            let value_us = guide_us.saturating_sub(edge_offset);
            let distance_dp = ((guide_us - moving_edge).abs() as f32) * scale.dp_per_us;

            if best.is_none_or(|(_, _, old)| distance_dp < old) {
                best = Some((value_us, guide_us, distance_dp));
            }
        }
    }

    match best {
        Some((value_us, guide_us, _)) => SnapResult {
            value_us: value_us.max(0),
            guide_us: Some(guide_us),
        },
        None => SnapResult {
            value_us: desired_start_us.max(0),
            guide_us: None,
        },
    }
}

fn locate<'a>(timeline: &'a Timeline, clip_id: ClipId) -> Option<(usize, &'a Clip)> {
    for (idx, track) in timeline.tracks.iter().enumerate() {
        if let Some(clip) = track.clip_by_id(clip_id) {
            return Some((idx, clip));
        }
    }
    None
}

fn followers_from<'a>(timeline: &'a Timeline, track_idx: usize, from_us: i64) -> Vec<&'a Clip> {
    let mut out: Vec<&Clip> = timeline.tracks[track_idx]
        .clips
        .iter()
        .filter(|c| c.timeline_start.0 >= from_us)
        .collect();
    out.sort_by_key(|c| c.timeline_start.0);
    out
}

fn shift_commands(
    timeline: &Timeline,
    track_idx: usize,
    from_us: i64,
    delta_us: i64,
) -> Vec<EditCommand> {
    let track_id = timeline.tracks[track_idx].id;
    followers_from(timeline, track_idx, from_us)
        .into_iter()
        .map(|c| EditCommand::MoveClip {
            clip_id: c.id,
            new_track_id: track_id,
            new_start: Timestamp((c.timeline_start.0 + delta_us).max(0)),
        })
        .collect()
}

/// The linked twin of a clip: the other half of a split video+audio pair
/// (same source media, same timeline start), as created when a video asset
/// lands with its sound on the audio track.
pub fn linked_twin(timeline: &Timeline, clip_id: ClipId) -> Option<ClipId> {
    let (_, clip) = locate(timeline, clip_id)?;
    let (path, is_video) = match &clip.kind {
        ClipKind::Video(v) => (v.source_path.clone(), true),
        ClipKind::Audio(a) => (a.source_path.clone(), false),
        _ => return None,
    };
    for track in &timeline.tracks {
        for cand in &track.clips {
            if cand.id == clip_id || cand.timeline_start.0 != clip.timeline_start.0 {
                continue;
            }
            let matched = match (&cand.kind, is_video) {
                (ClipKind::Audio(a), true) => a.source_path == path,
                (ClipKind::Video(v), false) => v.source_path == path,
                _ => false,
            };
            if matched {
                return Some(cand.id);
            }
        }
    }
    None
}

fn suffix_move_commands(
    timeline: &Timeline,
    track_id: miniter_domain::TrackId,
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

/// Move commands for one clip drag/nudge: plain move, linked-twin move,
/// or magnetic suffix ripple when `magnetic` and the move stays on the
/// clip's own track.
pub fn move_commands(
    timeline: &Timeline,
    clip_id: ClipId,
    target_track_id: miniter_domain::TrackId,
    new_start_us: i64,
    magnetic: bool,
    linkage: bool,
) -> Vec<EditCommand> {
    let Some((_, clip)) = locate(timeline, clip_id) else {
        return Vec::new();
    };
    let clip_track_id = timeline
        .tracks
        .iter()
        .find(|t| t.clip_by_id(clip_id).is_some())
        .map(|t| t.id);
    let delta_us = new_start_us - clip.timeline_start.0;
    if delta_us == 0 {
        return Vec::new();
    }
    if magnetic && clip_track_id == Some(target_track_id) {
        let mut cmds = suffix_move_commands(
            timeline,
            target_track_id,
            clip_id,
            clip.timeline_start.0,
            clip.timeline_end().0,
            delta_us,
        )
        .unwrap_or_default();
        if linkage
            && let Some(twin_id) = linked_twin(timeline, clip_id)
            && let Some((twin_track_id, twin)) = timeline
                .tracks
                .iter()
                .find_map(|t| t.clip_by_id(twin_id).map(|c| (t.id, c)))
        {
            if let Some(twin_cmds) = suffix_move_commands(
                timeline,
                twin_track_id,
                twin_id,
                twin.timeline_start.0,
                twin.timeline_end().0,
                delta_us,
            ) {
                cmds.extend(twin_cmds);
            }
        }
        return cmds;
    }
    let mut cmds = vec![EditCommand::MoveClip {
        clip_id,
        new_track_id: target_track_id,
        new_start: Timestamp(new_start_us.max(0)),
    }];
    if linkage
        && let Some(twin_id) = linked_twin(timeline, clip_id)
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
    cmds
}

pub fn ripple_delete_commands(timeline: &Timeline, clip_id: ClipId) -> Option<Vec<EditCommand>> {
    let (track_idx, clip) = locate(timeline, clip_id)?;
    let duration_us = clip.timeline_duration.as_micros();
    let end_us = clip.timeline_end().as_micros();
    let mut cmds = vec![EditCommand::RemoveClip { clip_id }];
    cmds.extend(shift_commands(timeline, track_idx, end_us, -duration_us));
    Some(cmds)
}

pub fn delete_left_commands(
    timeline: &Timeline,
    clip_id: ClipId,
    at_us: i64,
    ripple: bool,
) -> Option<Vec<EditCommand>> {
    let (track_idx, clip) = locate(timeline, clip_id)?;
    let start_us = clip.timeline_start.0;
    let end_us = clip.timeline_end().as_micros();
    if at_us <= start_us {
        return Some(vec![]);
    }
    if at_us >= end_us {
        return if ripple {
            ripple_delete_commands(timeline, clip_id)
        } else {
            Some(vec![EditCommand::RemoveClip { clip_id }])
        };
    }
    let delta_us = at_us - start_us;
    let speed = clip.speed.max(0.01);
    let new_source_start = MediaDuration::from_micros(
        (clip.source_start.as_micros() + scale_us_round(delta_us, speed)).max(0),
    );
    let mut cmds = vec![EditCommand::TrimClipStart {
        clip_id,
        new_start: Timestamp(at_us),
        new_source_start,
    }];
    if ripple {
        cmds.push(EditCommand::MoveClip {
            clip_id,
            new_track_id: timeline.tracks[track_idx].id,
            new_start: Timestamp(start_us),
        });
        cmds.extend(shift_commands(timeline, track_idx, end_us, -delta_us));
    }
    Some(cmds)
}

pub fn delete_right_commands(
    timeline: &Timeline,
    clip_id: ClipId,
    at_us: i64,
    ripple: bool,
) -> Option<Vec<EditCommand>> {
    let (track_idx, clip) = locate(timeline, clip_id)?;
    let start_us = clip.timeline_start.0;
    let end_us = clip.timeline_end().as_micros();
    if at_us >= end_us {
        return Some(vec![]);
    }
    if at_us <= start_us {
        return if ripple {
            ripple_delete_commands(timeline, clip_id)
        } else {
            Some(vec![EditCommand::RemoveClip { clip_id }])
        };
    }
    let tail_us = end_us - at_us;
    let mut cmds = vec![EditCommand::TrimClipEnd {
        clip_id,
        new_duration: MediaDuration::from_micros((at_us - start_us).max(1)),
    }];
    if ripple {
        cmds.extend(shift_commands(timeline, track_idx, end_us, -tail_us));
    }
    Some(cmds)
}

pub fn roll_commands(
    timeline: &Timeline,
    left_id: ClipId,
    right_id: ClipId,
    delta_us: i64,
) -> Option<Vec<EditCommand>> {
    let (left_track, left) = locate(timeline, left_id)?;
    let (right_track, right) = locate(timeline, right_id)?;
    if left_track != right_track || left.timeline_end().0 != right.timeline_start.0 {
        return None;
    }
    Some(vec![EditCommand::RollClip {
        left_id,
        right_id,
        delta_us,
    }])
}

pub fn contiguous_neighbor(
    timeline: &Timeline,
    clip_id: ClipId,
    is_start: bool,
) -> Option<(ClipId, ClipId)> {
    let (track_idx, clip) = locate(timeline, clip_id)?;
    let track = &timeline.tracks[track_idx];
    if is_start {
        let end_us = clip.timeline_start.0;
        track
            .clips
            .iter()
            .find(|c| c.id != clip_id && c.timeline_end().0 == end_us)
            .map(|prev| (prev.id, clip_id))
    } else {
        let end_us = clip.timeline_end().0;
        track
            .clips
            .iter()
            .find(|c| c.id != clip_id && c.timeline_start.0 == end_us)
            .map(|next| (clip_id, next.id))
    }
}

pub fn max_trim_end_duration_us(clip: &Clip) -> i64 {
    match &clip.kind {
        ClipKind::Text(_) | ClipKind::Subtitle(_) | ClipKind::Adjustment(_) => i64::MAX,
        _ => {
            if clip.source_total_duration.as_micros() > clip.source_start.as_micros() {
                clip.local_offset_at_source_offset(
                    clip.source_total_duration.as_micros() - clip.source_start.as_micros(),
                )
            } else {
                i64::MAX
            }
        }
    }
}

pub fn ripple_trim_end_commands(
    timeline: &Timeline,
    clip_id: ClipId,
    new_duration_us: i64,
) -> Option<Vec<EditCommand>> {
    let (track_idx, clip) = locate(timeline, clip_id)?;
    let old_duration_us = clip.timeline_duration.as_micros();
    let clamped = new_duration_us
        .clamp(1, max_trim_end_duration_us(clip))
        .max(1);
    let delta_us = clamped - old_duration_us;
    let trim = EditCommand::TrimClipEnd {
        clip_id,
        new_duration: MediaDuration::from_micros(clamped),
    };
    if delta_us == 0 {
        return Some(vec![trim]);
    }
    let shifted = shift_commands(
        timeline,
        track_idx,
        clip.timeline_end().as_micros(),
        delta_us,
    );
    if delta_us > 0 {
        let mut cmds = shifted;
        cmds.push(trim);
        Some(cmds)
    } else {
        let mut cmds = vec![trim];
        cmds.extend(shifted);
        Some(cmds)
    }
}

pub fn ripple_trim_start_commands(
    timeline: &Timeline,
    clip_id: ClipId,
    new_start_us: i64,
    new_source_start_us: i64,
) -> Option<Vec<EditCommand>> {
    let (track_idx, clip) = locate(timeline, clip_id)?;
    let old_start_us = clip.timeline_start.0;
    let prev_end_us = timeline.tracks[track_idx]
        .clips
        .iter()
        .filter(|c| c.id != clip_id && c.timeline_end().0 <= old_start_us)
        .map(|c| c.timeline_end().0)
        .max()
        .unwrap_or(0);
    let new_start_us = new_start_us.max(prev_end_us).max(0);
    let head_delta_us = new_start_us - old_start_us;
    let mut cmds = vec![EditCommand::TrimClipStart {
        clip_id,
        new_start: Timestamp(new_start_us),
        new_source_start: MediaDuration::from_micros(new_source_start_us.max(0)),
    }];
    if head_delta_us != 0 {
        cmds.push(EditCommand::MoveClip {
            clip_id,
            new_track_id: timeline.tracks[track_idx].id,
            new_start: Timestamp(old_start_us),
        });
        cmds.extend(shift_commands(
            timeline,
            track_idx,
            clip.timeline_end().as_micros(),
            -head_delta_us,
        ));
    }
    Some(cmds)
}

fn freeze_chain(
    timeline: &Timeline,
    track_idx: usize,
    clip: &Clip,
    at_us: i64,
    hold_us: i64,
    frame_timeline_us: i64,
) -> Vec<EditCommand> {
    let track_id = timeline.tracks[track_idx].id;
    let mut cmds = Vec::new();
    let mut freeze_id = clip.id;
    let mut piece_start_us = clip.timeline_start.0;
    if at_us > piece_start_us {
        freeze_id = ClipId::new();
        cmds.push(EditCommand::SplitClip {
            clip_id: clip.id,
            at: Timestamp(at_us),
            new_clip_id: freeze_id,
        });
        piece_start_us = at_us;
    }
    let piece_end_us = clip.timeline_end().as_micros();
    let boundary_us = piece_start_us + frame_timeline_us;
    let mut right_piece: Option<ClipId> = None;
    if boundary_us < piece_end_us {
        let right_id = ClipId::new();
        cmds.push(EditCommand::SplitClip {
            clip_id: freeze_id,
            at: Timestamp(boundary_us),
            new_clip_id: right_id,
        });
        right_piece = Some(right_id);
    }
    let shift_us = hold_us - frame_timeline_us;
    if let Some(right_id) = right_piece {
        cmds.push(EditCommand::MoveClip {
            clip_id: right_id,
            new_track_id: track_id,
            new_start: Timestamp(boundary_us + shift_us),
        });
    }
    for follower in followers_from(timeline, track_idx, piece_end_us) {
        cmds.push(EditCommand::MoveClip {
            clip_id: follower.id,
            new_track_id: track_id,
            new_start: Timestamp(follower.timeline_start.0 + shift_us),
        });
    }
    let frame_source_us = scale_us_round(frame_timeline_us, clip.speed.max(0.01)).max(1);
    cmds.push(EditCommand::SetClipSpeed {
        clip_id: freeze_id,
        speed: frame_source_us as f64 / hold_us as f64,
    });
    cmds
}

pub fn freeze_commands(
    timeline: &Timeline,
    clip_id: ClipId,
    at_us: i64,
    hold_us: i64,
) -> Option<Vec<EditCommand>> {
    let (track_idx, clip) = locate(timeline, clip_id)?;
    let (fps, source_path) = match &clip.kind {
        ClipKind::Video(v) => (v.fps, v.source_path.clone()),
        _ => return None,
    };
    let speed = clip.speed;
    if !fps.is_finite() || fps <= 0.0 || !speed.is_finite() || speed <= 0.0 {
        return None;
    }
    if clip.keyframes.keyframes.iter().any(|k| k.param == "speed") {
        return None;
    }
    let start_us = clip.timeline_start.0;
    let end_us = clip.timeline_end().as_micros();
    if at_us < start_us || at_us >= end_us {
        return None;
    }
    let frame_source_us = (1_000_000.0 / fps).round().max(1.0) as i64;
    let frame_timeline_us = unscale_us_round(frame_source_us, speed).max(1);
    if hold_us <= frame_timeline_us {
        return None;
    }
    let mut cmds = freeze_chain(timeline, track_idx, clip, at_us, hold_us, frame_timeline_us);
    let twin = timeline.tracks.iter().enumerate().find_map(|(idx, track)| {
        track.clips.iter().find_map(|c| match &c.kind {
            ClipKind::Audio(a)
                if a.source_path == source_path
                    && c.timeline_start.0 == start_us
                    && at_us < c.timeline_end().0 =>
            {
                Some((idx, c))
            }
            _ => None,
        })
    });
    if let Some((twin_track, twin_clip)) = twin {
        let twin_clip = twin_clip.clone();
        cmds.extend(freeze_chain(
            timeline,
            twin_track,
            &twin_clip,
            at_us,
            hold_us,
            frame_timeline_us,
        ));
    }
    Some(cmds)
}

pub fn insert_commands(
    timeline: &Timeline,
    track_id: miniter_domain::TrackId,
    at_us: i64,
    len_us: i64,
) -> Option<Vec<EditCommand>> {
    let track_idx = timeline.tracks.iter().position(|t| t.id == track_id)?;
    if timeline.tracks[track_idx].locked || len_us <= 0 || at_us < 0 {
        return None;
    }
    let mut cmds = Vec::new();
    let mut right_piece: Option<ClipId> = None;
    if let Some(clip) = timeline.tracks[track_idx]
        .clips
        .iter()
        .find(|c| c.timeline_start.0 < at_us && c.timeline_end().0 > at_us)
    {
        let right_id = ClipId::new();
        cmds.push(EditCommand::SplitClip {
            clip_id: clip.id,
            at: Timestamp(at_us),
            new_clip_id: right_id,
        });
        right_piece = Some(right_id);
    }
    let mut shifted = shift_commands(timeline, track_idx, at_us, len_us);
    shifted.reverse();
    cmds.extend(shifted);
    if let Some(right_id) = right_piece {
        cmds.push(EditCommand::MoveClip {
            clip_id: right_id,
            new_track_id: track_id,
            new_start: Timestamp(at_us + len_us),
        });
    }
    Some(cmds)
}

pub fn overwrite_commands(
    timeline: &Timeline,
    track_id: miniter_domain::TrackId,
    at_us: i64,
    len_us: i64,
) -> Option<Vec<EditCommand>> {
    let track_idx = timeline.tracks.iter().position(|t| t.id == track_id)?;
    if timeline.tracks[track_idx].locked || len_us <= 0 || at_us < 0 {
        return None;
    }
    let end_us = at_us + len_us;
    let mut splits = Vec::new();
    let mut removes = Vec::new();
    for clip in &timeline.tracks[track_idx].clips {
        let start_us = clip.timeline_start.0;
        let clip_end_us = clip.timeline_end().0;
        if !(start_us < end_us && clip_end_us > at_us) {
            continue;
        }
        let mut piece_id = clip.id;
        if start_us < at_us {
            piece_id = ClipId::new();
            splits.push(EditCommand::SplitClip {
                clip_id: clip.id,
                at: Timestamp(at_us),
                new_clip_id: piece_id,
            });
        }
        if clip_end_us > end_us {
            splits.push(EditCommand::SplitClip {
                clip_id: piece_id,
                at: Timestamp(end_us),
                new_clip_id: ClipId::new(),
            });
        }
        removes.push(EditCommand::RemoveClip { clip_id: piece_id });
    }
    splits.extend(removes);
    Some(splits)
}

pub fn range_remove_commands(
    timeline: &Timeline,
    track_id: miniter_domain::TrackId,
    from_us: i64,
    to_us: i64,
    ripple: bool,
) -> Option<Vec<EditCommand>> {
    if to_us <= from_us || from_us < 0 {
        return None;
    }
    let mut cmds = overwrite_commands(timeline, track_id, from_us, to_us - from_us)?;
    if ripple {
        let track_idx = timeline.tracks.iter().position(|t| t.id == track_id)?;
        cmds.extend(shift_commands(
            timeline,
            track_idx,
            to_us,
            -(to_us - from_us),
        ));
    }
    Some(cmds)
}

pub fn close_gap_commands(
    timeline: &Timeline,
    track_id: miniter_domain::TrackId,
    at_us: i64,
) -> Option<Vec<EditCommand>> {
    let track_idx = timeline.tracks.iter().position(|t| t.id == track_id)?;
    if timeline.tracks[track_idx].locked {
        return None;
    }
    let mut clips: Vec<&Clip> = timeline.tracks[track_idx].clips.iter().collect();
    clips.sort_by_key(|c| c.timeline_start.0);
    let mut prev_end_us = 0i64;
    let mut next_start_us: Option<i64> = None;
    for clip in clips {
        let start_us = clip.timeline_start.0;
        let end_us = clip.timeline_end().0;
        if end_us <= at_us {
            prev_end_us = prev_end_us.max(end_us);
        } else if start_us > at_us {
            next_start_us = Some(start_us);
            break;
        } else {
            return None;
        }
    }
    let next_start_us = next_start_us?;
    let gap_len_us = next_start_us - prev_end_us;
    if gap_len_us <= 0 {
        return None;
    }
    Some(shift_commands(
        timeline,
        track_idx,
        next_start_us,
        -gap_len_us,
    ))
}

pub fn dispatch_batch_labeled(
    store: &crate::state::Store,
    label: &str,
    mut cmds: Vec<EditCommand>,
) {
    if cmds.is_empty() {
        return;
    }
    if cmds.len() == 1 {
        store.dispatch_edit_labeled(label, cmds.remove(0));
    } else {
        store.dispatch_edit_labeled(
            label,
            EditCommand::Batch {
                label: label.to_string(),
                commands: cmds,
            },
        );
    }
}

pub fn dispatch_batch(store: &crate::state::Store, label: &str, mut cmds: Vec<EditCommand>) {
    if cmds.is_empty() {
        return;
    }
    if cmds.len() == 1 {
        store.dispatch_edit(cmds.remove(0));
    } else {
        store.dispatch_edit(EditCommand::Batch {
            label: label.to_string(),
            commands: cmds,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use miniter_domain::{
        Clip, ClipId, ClipKind, MediaDuration, Timeline, Timestamp, Track, TrackId, TrackKind,
    };

    fn sample_track(id: TrackId) -> Track {
        Track {
            id,
            name: "V1".into(),
            kind: TrackKind::Video,
            muted: false,
            solo: false,
            locked: false,
            gain: 1.0,
            clips: vec![],
        }
    }

    fn sample_clip(id: ClipId, start_us: i64, dur_us: i64) -> Clip {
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

    #[test]
    fn scale_places_ten_seconds_correctly() {
        let scale = TimelineScale::new(2.0);
        assert!((scale.dp_per_us - 0.0002).abs() < f32::EPSILON * 100.0);
        assert!((scale.us_to_x(10_000_000) - 2000.0).abs() < 0.001);
        assert_eq!(scale.x_to_us(2000.0), 10_000_000);
    }

    /// Golden guard for the px/points boundary: at 2x density a pointer and a
    /// scroll offset are twice the physical pixels for the same logical
    /// position, and `window_px_to_us` must cancel that exactly once.
    #[test]
    fn hi_dpi_pointer_and_scroll_convert_once() {
        let scale = TimelineScale::new(2.0);
        let origin = Vec2 { x: 100.0, y: 40.0 };
        let scroll_dp = 50.0;
        let content_dp = 300.0;
        let window_dp = origin.x + TRACK_HEADER_WIDTH + content_dp - scroll_dp;
        let expected = scale.x_to_us(content_dp);

        repose_core::with_density(repose_core::Density { scale: 2.0 }, || {
            assert_eq!(
                window_px_to_us(window_dp * 2.0, origin, scroll_dp * 2.0, scale),
                expected
            );
            assert_eq!(
                window_points_to_us(window_dp, origin, scroll_dp, scale),
                expected
            );
            assert_eq!(px_to_points(200.0), 100.0);
            assert_eq!(points_to_px(100.0), 200.0);
        });
    }

    #[test]
    fn snap_adjusts_within_threshold_and_keeps_guide() {
        let mut tl = Timeline::new();
        let t1 = TrackId::new();
        let mut track = sample_track(t1);
        let a = ClipId::new();
        track.clips.push(sample_clip(a, 1_000_000, 500_000));
        tl.add_track(track);

        let scale = TimelineScale::new(2.0);
        // Neighbor clip starts at 1s; trying to land at 1.015s (~3px at zoom 2)
        // should snap to 1s exactly, returning a guide.
        let res = snap_moving_clip(
            &tl,
            ClipId::new(),
            1_015_000,
            500_000,
            0,
            std::iter::empty(),
            scale,
        );
        assert_eq!(res.value_us, 1_000_000);
        assert_eq!(res.guide_us, Some(1_000_000));
    }

    #[test]
    fn snap_noop_outside_threshold() {
        let mut tl = Timeline::new();
        let t1 = TrackId::new();
        let mut track = sample_track(t1);
        let a = ClipId::new();
        track.clips.push(sample_clip(a, 1_000_000, 500_000));
        tl.add_track(track);

        let scale = TimelineScale::new(2.0);
        // 200ms away = 40px > threshold; no snap.
        let res = snap_moving_clip(
            &tl,
            ClipId::new(),
            1_200_000,
            500_000,
            0,
            std::iter::empty(),
            scale,
        );
        assert_eq!(res.value_us, 1_200_000);
        assert_eq!(res.guide_us, None);
    }

    #[test]
    fn insert_splits_straddling_clip_and_shifts_followers() {
        let tl_id = TrackId::new();
        let mut tl = Timeline::new();
        let mut track = sample_track(tl_id);
        let a = ClipId::new();
        let b = ClipId::new();
        track.clips.push(sample_clip(a, 0, 10_000_000));
        track.clips.push(sample_clip(b, 10_000_000, 10_000_000));
        tl.add_track(track);

        let cmds = insert_commands(&tl, tl_id, 5_000_000, 2_000_000).unwrap();
        let (split_id, split_new) = match &cmds[0] {
            EditCommand::SplitClip {
                clip_id,
                new_clip_id,
                ..
            } => (*clip_id, *new_clip_id),
            other => panic!("expected split first, got {other:?}"),
        };
        assert_eq!(split_id, a);
        let moves: Vec<(ClipId, i64)> = cmds
            .iter()
            .filter_map(|c| match c {
                EditCommand::MoveClip {
                    clip_id, new_start, ..
                } => Some((*clip_id, new_start.0)),
                _ => None,
            })
            .collect();
        assert_eq!(moves, vec![(b, 12_000_000), (split_new, 7_000_000)]);
    }

    #[test]
    fn overwrite_removes_only_the_overlapped_pieces() {
        let tl_id = TrackId::new();
        let mut tl = Timeline::new();
        let mut track = sample_track(tl_id);
        let a = ClipId::new();
        let b = ClipId::new();
        let c = ClipId::new();
        track.clips.push(sample_clip(a, 0, 10_000_000));
        track.clips.push(sample_clip(b, 10_000_000, 10_000_000));
        track.clips.push(sample_clip(c, 20_000_000, 10_000_000));
        tl.add_track(track);

        let cmds = overwrite_commands(&tl, tl_id, 5_000_000, 12_000_000).unwrap();
        let splits: Vec<(ClipId, ClipId)> = cmds
            .iter()
            .filter_map(|cmd| match cmd {
                EditCommand::SplitClip {
                    clip_id,
                    new_clip_id,
                    ..
                } => Some((*clip_id, *new_clip_id)),
                _ => None,
            })
            .collect();
        assert_eq!(splits.len(), 2);
        let right_piece = splits[0].1;
        let tail_piece = splits[1].1;
        let removed: Vec<ClipId> = cmds
            .iter()
            .filter_map(|cmd| match cmd {
                EditCommand::RemoveClip { clip_id } => Some(*clip_id),
                _ => None,
            })
            .collect();
        assert_eq!(removed, vec![right_piece, b]);
        assert!(!removed.contains(&tail_piece));
        assert!(!removed.contains(&a));
        assert!(!removed.contains(&c));
    }

    #[test]
    fn range_remove_splits_removes_and_ripples_followers() {
        let tl_id = TrackId::new();
        let mut tl = Timeline::new();
        let mut track = sample_track(tl_id);
        let a = ClipId::new();
        let b = ClipId::new();
        let c = ClipId::new();
        track.clips.push(sample_clip(a, 0, 10_000_000));
        track.clips.push(sample_clip(b, 10_000_000, 10_000_000));
        track.clips.push(sample_clip(c, 20_000_000, 10_000_000));
        tl.add_track(track);

        let cmds = range_remove_commands(&tl, tl_id, 5_000_000, 15_000_000, true).unwrap();
        let removed: Vec<ClipId> = cmds
            .iter()
            .filter_map(|cmd| match cmd {
                EditCommand::RemoveClip { clip_id } => Some(*clip_id),
                _ => None,
            })
            .collect();
        assert_eq!(removed.len(), 2);
        assert!(!removed.contains(&a));
        assert!(removed.contains(&b));
        assert!(!removed.contains(&c));
        match cmds.last() {
            Some(EditCommand::MoveClip {
                clip_id,
                new_track_id,
                new_start,
            }) => {
                assert_eq!(*clip_id, c);
                assert_eq!(*new_track_id, tl_id);
                assert_eq!(new_start.0, 10_000_000);
            }
            other => panic!("expected follower move last, got {other:?}"),
        }

        let lifted = range_remove_commands(&tl, tl_id, 5_000_000, 15_000_000, false).unwrap();
        assert!(
            !lifted
                .iter()
                .any(|cmd| matches!(cmd, EditCommand::MoveClip { .. }))
        );
    }

    #[test]
    fn close_gap_shifts_followers_to_gap_start() {
        let tl_id = TrackId::new();
        let mut tl = Timeline::new();
        let mut track = sample_track(tl_id);
        let a = ClipId::new();
        let b = ClipId::new();
        track.clips.push(sample_clip(a, 0, 10_000_000));
        track.clips.push(sample_clip(b, 20_000_000, 10_000_000));
        tl.add_track(track);

        let cmds = close_gap_commands(&tl, tl_id, 15_000_000).unwrap();
        assert_eq!(cmds.len(), 1);
        match &cmds[0] {
            EditCommand::MoveClip {
                clip_id, new_start, ..
            } => {
                assert_eq!(*clip_id, b);
                assert_eq!(new_start.0, 10_000_000);
            }
            other => panic!("expected follower move, got {other:?}"),
        }
        assert!(close_gap_commands(&tl, tl_id, 5_000_000).is_none());
        assert!(close_gap_commands(&tl, tl_id, 35_000_000).is_none());
    }

    #[test]
    fn ruler_time_formatting() {
        assert_eq!(format_ruler_time(0), "0.0s");
        assert_eq!(format_ruler_time(2_500_000), "2.5s");
        assert_eq!(format_ruler_time(65_000_000), "1:05.0");
    }
}
