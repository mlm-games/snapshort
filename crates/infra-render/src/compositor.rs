use miniter_domain::Timestamp;

use crate::RenderError;

#[cfg(not(target_arch = "wasm32"))]
#[path = "compositor_native.rs"]
mod native;

#[cfg(not(target_arch = "wasm32"))]
pub use native::*;

#[cfg(target_arch = "wasm32")]
const DESKTOP_ONLY: &str = "media rendering needs the desktop backend";

#[cfg(target_arch = "wasm32")]
pub fn render_frame_rgba(
    _timeline: &miniter_domain::Timeline,
    _timestamp: Timestamp,
    _width: u32,
    _height: u32,
) -> Result<Vec<u8>, RenderError> {
    Err(RenderError::EncodingError(DESKTOP_ONLY.to_string()))
}

#[cfg(target_arch = "wasm32")]
pub fn render_preview_frame(
    _timeline: &miniter_domain::Timeline,
    _timestamp: Timestamp,
    _width: u32,
    _height: u32,
) -> Result<Vec<u8>, RenderError> {
    Err(RenderError::EncodingError(DESKTOP_ONLY.to_string()))
}

#[cfg(target_arch = "wasm32")]
pub fn render_preview_frame_substituted(
    _timeline: &miniter_domain::Timeline,
    _timestamp: Timestamp,
    _width: u32,
    _height: u32,
    _substituted: bool,
) -> Result<Vec<u8>, RenderError> {
    Err(RenderError::EncodingError(DESKTOP_ONLY.to_string()))
}

#[cfg(target_arch = "wasm32")]
pub fn render_thumbnail(
    _source_path: &str,
    _time_us: i64,
) -> Result<Vec<u8>, RenderError> {
    Err(RenderError::EncodingError(DESKTOP_ONLY.to_string()))
}
