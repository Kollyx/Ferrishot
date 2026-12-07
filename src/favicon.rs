use std::{str::FromStr, time::Duration};

use serde::Deserialize;
use url::Url;

use crate::{
    error::AppError,
    image_proc::{apply_dimensions, encode_image},
    params::{
        normalize_and_validate_url, sha256_hex, FitMode, OutputFormat, DEFAULT_QUALITY, MAX_DIM,
        MIN_DIM,
    },
};

const FAVICON_TIMEOUT_SECS: u64 = 10;

#[derive(Debug, Clone, Deserialize, Default)]
pub struct FaviconQuery {
    pub url: Option<String>,
    /// Shorthand for square output (sets both w and h).
    pub size: Option<u32>,
    pub w: Option<u32>,
    pub h: Option<u32>,
    pub format: Option<String>,
    pub quality: Option<u8>,
    pub fit: Option<String>,
    pub requeue: Option<bool>,
}

#[derive(Debug, Clone)]
pub struct ResolvedFaviconOptions {
    pub url: String,
    pub w: Option<u32>,
    pub h: Option<u32>,
    pub format: Option<OutputFormat>,
    pub quality: u8,
    pub fit: FitMode,
    pub requeue: bool,
}

impl ResolvedFaviconOptions {
    pub fn from_request(
        raw_path_url: Option<&str>,
        query: FaviconQuery,
    ) -> Result<Self, AppError> {
        let raw_url = match (raw_path_url, query.url.as_deref()) {
            (Some(p), _) if !p.trim().is_empty() => p.trim().trim_start_matches('/'),
            (_, Some(q)) if !q.trim().is_empty() => q.trim(),
            _ => {
                return Err(AppError::BadRequest(
                    "missing target url; provide it in /favicon/{url} or /favicon?url=...".into(),
                ))
            }
        };

        let target_url = normalize_and_validate_url(raw_url)?;
        let w = query.w.or(query.size);
        let h = query.h.or(query.size);

        for (name, val) in [("w", w), ("h", h)] {
            if let Some(v) = val {
                if !(MIN_DIM..=MAX_DIM).contains(&v) {
                    return Err(AppError::BadRequest(format!(
                        "{name} must be between {MIN_DIM} and {MAX_DIM} pixels"
                    )));
                }
            }
        }

        let format = match query.format.as_deref() {
            Some(f) if !f.trim().is_empty() => Some(OutputFormat::from_str(f)?),
            _ => None,
        };

        let fit = match query.fit.as_deref() {
            Some(f) => FitMode::from_str(f)?,
            None => FitMode::Contain,
        };

        let quality = query.quality.unwrap_or(DEFAULT_QUALITY);
        if !(1..=100).contains(&quality) {
            return Err(AppError::BadRequest(
                "quality must be between 1 and 100".into(),
            ));
        }

        Ok(Self {
            url: target_url,
            w,
            h,
            format,
            quality,
            fit,
            requeue: query.requeue.unwrap_or(false),
        })
    }

    pub fn cache_key(&self) -> String {
        let raw = format!(
            "favicon|{}|w={:?}|h={:?}|fmt={:?}|q={}|fit={:?}",
            self.url, self.w, self.h, self.format, self.quality, self.fit
        );
        let site_hash = sha256_hex(self.url.as_bytes());
        let variant_hash = sha256_hex(raw.as_bytes());
        let ext = self.format.map(|f| f.extension()).unwrap_or("ico");
        format!("fav_{}_{}.{}", &site_hash[..16], &variant_hash[..24], ext)
    }
}

pub async fn fetch_favicon(opts: &ResolvedFaviconOptions) -> Result<(Vec<u8>, String), AppError> {
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(FAVICON_TIMEOUT_SECS))
        .redirect(reqwest::redirect::Policy::limited(5))
        .user_agent("Ferrishot/0.1 (+https://api.ferrishot.app)")
        .build()
        .map_err(|e| AppError::CaptureFailed(format!("failed to build HTTP client: {e}")))?;

    let base_url = Url::parse(&opts.url)
        .map_err(|e| AppError::BadRequest(format!("invalid URL '{}': {e}", opts.url)))?;

    let mut candidates = Vec::new();
    let mut final_base = base_url.clone();

    if let Ok(resp) = client.get(base_url.as_str()).send().await {
        final_base = resp.url().clone();
        if resp.status().is_success() {
            if let Ok(html) = resp.text().await {
                candidates.extend(extract_favicon_candidates(&html, &final_base));
            }
        }
    }

    if let Ok(root_ico) = final_base.join("/favicon.ico") {
        if !candidates.contains(&root_ico) {
            candidates.push(root_ico);
        }
    }

    for candidate in candidates {
        if let Ok(resp) = client.get(candidate.as_str()).send().await {
            if !resp.status().is_success() {
                continue;
            }
            let header_ct = resp
                .headers()
                .get(reqwest::header::CONTENT_TYPE)
                .and_then(|v| v.to_str().ok())
                .map(|s| s.split(';').next().unwrap_or("").trim().to_ascii_lowercase());

            if header_ct
                .as_deref()
                .is_some_and(|ct| ct.contains("text/html") || ct.contains("application/json"))
            {
                continue;
            }

            if let Ok(bytes) = resp.bytes().await {
                if bytes.is_empty() {
                    continue;
                }
                let raw = bytes.to_vec();
                let content_type = detect_icon_content_type(header_ct.as_deref(), &raw);
                return process_favicon_bytes(raw, &content_type, opts);
            }
        }
    }

    Err(AppError::CaptureFailed(format!(
        "no favicon found for {}",
        opts.url
    )))
}

fn process_favicon_bytes(
    raw: Vec<u8>,
    content_type: &str,
    opts: &ResolvedFaviconOptions,
) -> Result<(Vec<u8>, String), AppError> {
    let needs_transform = opts.w.is_some() || opts.h.is_some() || opts.format.is_some();
    if !needs_transform {
        return Ok((raw, content_type.to_string()));
    }

    // SVGs cannot be rasterized by the `image` crate; return as-is if no raster format was forced.
    if content_type == "image/svg+xml" {
        if opts.format.is_none() {
            return Ok((raw, content_type.to_string()));
        }
        return Err(AppError::ImageError(
            "cannot transcode SVG favicon to raster format".into(),
        ));
    }

    let img = image::load_from_memory(&raw)
        .map_err(|e| AppError::ImageError(format!("failed to decode favicon: {e}")))?;
    let transformed = apply_dimensions(img, opts.w, opts.h, opts.fit);
    let target_format = opts.format.unwrap_or(OutputFormat::Png);
    let (encoded, ct) = encode_image(&transformed, target_format, opts.quality)?;
    Ok((encoded, ct.to_string()))
}

/// Extracts `<link>` icon URLs from HTML, ordered by relevance.
pub fn extract_favicon_candidates(html: &str, base_url: &Url) -> Vec<Url> {
    let mut primary = Vec::new();
    let mut secondary = Vec::new();
    let lower = html.to_ascii_lowercase();

    let mut search_from = 0;
    while let Some(rel_idx) = lower[search_from..].find("<link") {
        let start = search_from + rel_idx;
        let Some(end_rel) = lower[start..].find('>') else {
            break;
        };
        let end = start + end_rel + 1;
        let tag_orig = &html[start..end];
        let tag_lower = &lower[start..end];
        search_from = end;

        let Some(rel_val) = extract_attr(tag_orig, tag_lower, "rel") else {
            continue;
        };
        let rel_lower = rel_val.to_ascii_lowercase();
        let tokens: Vec<&str> = rel_lower.split_whitespace().collect();
        let is_icon = tokens.iter().any(|&t| {
            t == "icon" || t == "shortcut" || t == "apple-touch-icon" || t == "mask-icon"
        });
        if !is_icon || !rel_lower.contains("icon") {
            continue;
        }

        let Some(href) = extract_attr(tag_orig, tag_lower, "href") else {
            continue;
        };
        let href = href.trim();
        if href.is_empty() || href.starts_with("data:") {
            continue;
        }

        if let Ok(resolved) = base_url.join(href) {
            if matches!(resolved.scheme(), "http" | "https") {
                if tokens.contains(&"icon") {
                    if !primary.contains(&resolved) {
                        primary.push(resolved);
                    }
                } else if !secondary.contains(&resolved) {
                    secondary.push(resolved);
                }
            }
        }
    }

    primary.extend(secondary);
    primary
}

fn extract_attr(tag_orig: &str, tag_lower: &str, attr_name: &str) -> Option<String> {
    let mut pos = 0;
    while let Some(idx) = tag_lower[pos..].find(attr_name) {
        let abs = pos + idx;
        let before_ok = abs == 0
            || !tag_lower.as_bytes()[abs - 1].is_ascii_alphanumeric();
        let after_idx = abs + attr_name.len();
        if !before_ok || after_idx >= tag_lower.len() {
            pos = after_idx;
            continue;
        }
        let rest_orig = tag_orig[after_idx..].trim_start();
        let rest_lower = tag_lower[after_idx..].trim_start();
        if !rest_lower.starts_with('=') {
            pos = after_idx;
            continue;
        }
        let val_part = rest_orig[1..].trim_start();
        if let Some(quote) = val_part.chars().next().filter(|&c| c == '"' || c == '\'') {
            let inner = &val_part[1..];
            if let Some(end_q) = inner.find(quote) {
                return Some(inner[..end_q].to_string());
            }
        } else {
            let end_ws = val_part
                .find(|c: char| c.is_whitespace() || c == '>')
                .unwrap_or(val_part.len());
            return Some(val_part[..end_ws].to_string());
        }
        pos = after_idx;
    }
    None
}

fn detect_icon_content_type(header_ct: Option<&str>, bytes: &[u8]) -> String {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return "image/png".to_string();
    }
    if bytes.starts_with(b"\x00\x00\x01\x00") || bytes.starts_with(b"\x00\x00\x02\x00") {
        return "image/x-icon".to_string();
    }
    if bytes.starts_with(b"\xff\xd8\xff") {
        return "image/jpeg".to_string();
    }
    if bytes.starts_with(b"GIF8") {
        return "image/gif".to_string();
    }
    if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return "image/webp".to_string();
    }
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(256)]);
    if head.trim_start().starts_with("<svg") || head.contains("<svg") {
        return "image/svg+xml".to_string();
    }
    header_ct
        .filter(|s| !s.is_empty() && *s != "application/octet-stream")
        .unwrap_or("image/x-icon")
        .to_string()
}
