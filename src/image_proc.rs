use std::io::Cursor;

use image::{
    imageops::FilterType, DynamicImage, GenericImageView, ImageFormat, Rgba, RgbaImage,
};

use crate::{
    error::AppError,
    params::{FitMode, OutputFormat, ResolvedOptions},
};

/// Applies requested width/height/fit transformations and encodes the image in the target format.
pub fn process_image(
    raw_png: &[u8],
    opts: &ResolvedOptions,
) -> Result<(Vec<u8>, &'static str), AppError> {
    let img = image::load_from_memory(raw_png)
        .map_err(|e| AppError::ImageError(format!("failed to decode screenshot: {e}")))?;

    let transformed = apply_dimensions(img, opts.w, opts.h, opts.fit);
    encode_image(&transformed, opts.format, opts.quality)
}

/// Resizes/crops an image according to optional `w`, `h`, and `fit` mode.
pub fn apply_dimensions(
    img: DynamicImage,
    w: Option<u32>,
    h: Option<u32>,
    fit: FitMode,
) -> DynamicImage {
    let (orig_w, orig_h) = img.dimensions();
    if orig_w == 0 || orig_h == 0 {
        return img;
    }

    match (w, h) {
        (None, None) => img,
        (Some(target_w), None) => {
            if target_w == orig_w {
                return img;
            }
            let target_h = ((orig_h as f64) * (target_w as f64) / (orig_w as f64))
                .round()
                .max(1.0) as u32;
            img.resize_exact(target_w, target_h, FilterType::Lanczos3)
        }
        (None, Some(target_h)) => {
            if target_h == orig_h {
                return img;
            }
            let target_w = ((orig_w as f64) * (target_h as f64) / (orig_h as f64))
                .round()
                .max(1.0) as u32;
            img.resize_exact(target_w, target_h, FilterType::Lanczos3)
        }
        (Some(target_w), Some(target_h)) => {
            if target_w == orig_w && target_h == orig_h {
                return img;
            }
            match fit {
                FitMode::Fill => img.resize_exact(target_w, target_h, FilterType::Lanczos3),
                FitMode::Contain => img.resize(target_w, target_h, FilterType::Lanczos3),
                FitMode::Cover => {
                    // Scale to fill target_w x target_h, then crop horizontally centered and top-aligned
                    // (top-aligned keeps above-the-fold webpage headers intact).
                    let scale_w = target_w as f64 / orig_w as f64;
                    let scale_h = target_h as f64 / orig_h as f64;
                    let scale = scale_w.max(scale_h);

                    let scaled_w = ((orig_w as f64) * scale).ceil().max(target_w as f64) as u32;
                    let scaled_h = ((orig_h as f64) * scale).ceil().max(target_h as f64) as u32;

                    let resized = img.resize_exact(scaled_w, scaled_h, FilterType::Lanczos3);
                    let crop_x = (scaled_w.saturating_sub(target_w)) / 2;
                    let crop_y = 0;
                    resized.crop_imm(crop_x, crop_y, target_w, target_h)
                }
            }
        }
    }
}

pub fn encode_image(
    img: &DynamicImage,
    format: OutputFormat,
    quality: u8,
) -> Result<(Vec<u8>, &'static str), AppError> {
    let mut buf = Cursor::new(Vec::new());
    match format {
        OutputFormat::Png => {
            img.write_to(&mut buf, ImageFormat::Png)
                .map_err(|e| AppError::ImageError(format!("failed to encode PNG: {e}")))?;
        }
        OutputFormat::Jpeg => {
            let rgb = img.to_rgb8();
            let mut encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buf, quality);
            encoder
                .encode_image(&rgb)
                .map_err(|e| AppError::ImageError(format!("failed to encode JPEG: {e}")))?;
        }
        OutputFormat::Webp => {
            img.write_to(&mut buf, ImageFormat::WebP)
                .map_err(|e| AppError::ImageError(format!("failed to encode WebP: {e}")))?;
        }
    }
    Ok((buf.into_inner(), format.content_type()))
}

/// Generates a lightweight placeholder PNG for mShots-style 307 async responses.
pub fn generate_placeholder_png() -> Vec<u8> {
    let width = 600u32;
    let height = 450u32;
    let mut img = RgbaImage::from_pixel(width, height, Rgba([241, 245, 249, 255]));

    // Subtle border and center indicator bar
    let border = Rgba([203, 213, 225, 255]);
    for x in 0..width {
        img.put_pixel(x, 0, border);
        img.put_pixel(x, height - 1, border);
    }
    for y in 0..height {
        img.put_pixel(0, y, border);
        img.put_pixel(width - 1, y, border);
    }

    let accent = Rgba([148, 163, 184, 255]);
    for y in (height / 2 - 4)..(height / 2 + 4) {
        for x in (width / 2 - 40)..(width / 2 + 40) {
            img.put_pixel(x, y, accent);
        }
    }

    let mut buf = Cursor::new(Vec::new());
    let _ = DynamicImage::ImageRgba8(img).write_to(&mut buf, ImageFormat::Png);
    buf.into_inner()
}
