use image::ImageEncoder;
use miniter_domain::Timestamp;
use miniter_media_native::export::ExportDecodeCache;
use std::cell::RefCell;
use std::path::Path;

use crate::RenderError;

thread_local! {
    static DECODE_CACHE: RefCell<ExportDecodeCache> =
        RefCell::new(ExportDecodeCache::new(false));
    /// What the cached decode sessions were opened for. The cache is keyed by
    /// clip id, so sessions opened for proxy-substituted sources must never
    /// serve a render of the originals (or the other way around).
    static CACHE_SUBSTITUTED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn render_frame_rgba(
    timeline: &miniter_domain::Timeline,
    timestamp: Timestamp,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, RenderError> {
    miniter_media_native::export::render_single_frame(timeline, timestamp, width, height)
        .map_err(|e| RenderError::EncodingError(e.to_string()))
}

pub fn render_preview_frame(
    timeline: &miniter_domain::Timeline,
    timestamp: Timestamp,
    width: u32,
    height: u32,
) -> Result<Vec<u8>, RenderError> {
    render_preview_frame_substituted(timeline, timestamp, width, height, false)
}

/// As [`render_preview_frame`], declaring whether the clip sources are proxy
/// substitutions; the thread's cache is dropped when that differs from what
/// its sessions were opened for.
pub fn render_preview_frame_substituted(
    timeline: &miniter_domain::Timeline,
    timestamp: Timestamp,
    width: u32,
    height: u32,
    substituted: bool,
) -> Result<Vec<u8>, RenderError> {
    let rgba = DECODE_CACHE.with(|cache| {
        if CACHE_SUBSTITUTED.with(|mode| mode.get()) != substituted {
            let mut cache = cache.borrow_mut();
            *cache = ExportDecodeCache::new(false);
            CACHE_SUBSTITUTED.with(|mode| mode.set(substituted));
        }
        miniter_media_native::export::render_single_frame_cached(
            timeline,
            timestamp,
            width,
            height,
            &mut cache.borrow_mut(),
        )
        .map_err(|e| RenderError::EncodingError(e.to_string()))
    })?;
    let mut png_bytes = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut png_bytes);
    encoder
        .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
        .map_err(|e| RenderError::EncodingError(e.to_string()))?;
    Ok(png_bytes)
}

pub fn render_thumbnail(source_path: &str, time_us: i64) -> Result<Vec<u8>, RenderError> {
    let frame = miniter_media_native::thumbnailer::extract_thumbnail(
        Path::new(source_path),
        time_us,
        false,
    )
    .map_err(|e| RenderError::EncodingError(e.to_string()))?;

    let (thumb_w, thumb_h) = (160u32, 90u32);
    let source = image::RgbaImage::from_raw(frame.width, frame.height, frame.data)
        .ok_or_else(|| RenderError::EncodingError("invalid thumbnail dimensions".into()))?;
    let scaled = image::imageops::resize(
        &source,
        thumb_w,
        thumb_h,
        image::imageops::FilterType::Nearest,
    );

    let mut png_bytes = Vec::new();
    let encoder = image::codecs::png::PngEncoder::new(&mut png_bytes);
    encoder
        .write_image(&scaled, thumb_w, thumb_h, image::ExtendedColorType::Rgba8)
        .map_err(|e| RenderError::EncodingError(e.to_string()))?;
    Ok(png_bytes)
}
