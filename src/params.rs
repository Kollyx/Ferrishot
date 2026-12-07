use std::str::FromStr;

use percent_encoding::percent_decode_str;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use url::Url;

use crate::error::AppError;

pub const DEFAULT_VPW: u32 = 1280;
pub const DEFAULT_VPH: u32 = 960;
pub const MIN_DIM: u32 = 1;
pub const MAX_DIM: u32 = 4096;
pub const MIN_SCALE: f64 = 0.5;
pub const MAX_SCALE: f64 = 3.0;
pub const DEFAULT_QUALITY: u8 = 85;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum BrowserKind {
    #[default]
    Auto,
    Chrome,
    Edge,
    Firefox,
    Brave,
    Chromium,
}

impl BrowserKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            BrowserKind::Auto => "auto",
            BrowserKind::Chrome => "chrome",
            BrowserKind::Edge => "edge",
            BrowserKind::Firefox => "firefox",
            BrowserKind::Brave => "brave",
            BrowserKind::Chromium => "chromium",
        }
    }

    pub fn is_chromium_family(&self) -> bool {
        matches!(
            self,
            BrowserKind::Chrome | BrowserKind::Edge | BrowserKind::Brave | BrowserKind::Chromium
        )
    }
}

impl FromStr for BrowserKind {
    type Err = AppError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => Ok(BrowserKind::Auto),
            "chrome" | "google-chrome" => Ok(BrowserKind::Chrome),
            "edge" | "msedge" | "microsoft-edge" => Ok(BrowserKind::Edge),
            "firefox" | "ff" | "mozilla" => Ok(BrowserKind::Firefox),
            "brave" | "brave-browser" => Ok(BrowserKind::Brave),
            "chromium" => Ok(BrowserKind::Chromium),
            other => Err(AppError::BadRequest(format!(
                "unsupported browser '{other}'; valid options: auto, chrome, edge, firefox, brave, chromium"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum OutputFormat {
    #[default]
    Png,
    Jpeg,
    Webp,
}

impl OutputFormat {
    pub fn content_type(&self) -> &'static str {
        match self {
            OutputFormat::Png => "image/png",
            OutputFormat::Jpeg => "image/jpeg",
            OutputFormat::Webp => "image/webp",
        }
    }

    pub fn extension(&self) -> &'static str {
        match self {
            OutputFormat::Png => "png",
            OutputFormat::Jpeg => "jpg",
            OutputFormat::Webp => "webp",
        }
    }
}

impl FromStr for OutputFormat {
    type Err = AppError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "" | "png" => Ok(OutputFormat::Png),
            "jpg" | "jpeg" => Ok(OutputFormat::Jpeg),
            "webp" => Ok(OutputFormat::Webp),
            other => Err(AppError::BadRequest(format!(
                "unsupported format '{other}'; valid options: png, jpeg, webp"
            ))),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum FitMode {
    #[default]
    Cover,
    Contain,
    Fill,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum ColorScheme {
    #[default]
    Auto,
    Dark,
    Light,
}

impl ColorScheme {
    pub fn as_str(&self) -> &'static str {
        match self {
            ColorScheme::Auto => "auto",
            ColorScheme::Dark => "dark",
            ColorScheme::Light => "light",
        }
    }
}

impl FromStr for ColorScheme {
    type Err = AppError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "" | "auto" => Ok(ColorScheme::Auto),
            "dark" => Ok(ColorScheme::Dark),
            "light" => Ok(ColorScheme::Light),
            other => Err(AppError::BadRequest(format!(
                "unsupported theme '{other}'; valid options: auto, dark, light"
            ))),
        }
    }
}

impl FromStr for FitMode {
    type Err = AppError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s.trim().to_ascii_lowercase().as_str() {
            "" | "cover" => Ok(FitMode::Cover),
            "contain" => Ok(FitMode::Contain),
            "fill" => Ok(FitMode::Fill),
            other => Err(AppError::BadRequest(format!(
                "unsupported fit mode '{other}'; valid options: cover, contain, fill"
            ))),
        }
    }
}

#[derive(Debug, Clone, Deserialize, Default)]
pub struct ScreenshotQuery {
    pub url: Option<String>,
    /// Output image width in pixels.
    pub w: Option<u32>,
    /// Output image height in pixels.
    pub h: Option<u32>,
    /// Viewport width in pixels.
    pub vpw: Option<u32>,
    /// Viewport height in pixels.
    pub vph: Option<u32>,
    /// Device scale factor (DPR), e.g. 1.0 or 2.0.
    pub scale: Option<f64>,
    /// Optional explicit screen height override (mShots compatibility).
    pub screen_height: Option<u32>,
    /// Capture full scrollable page height.
    pub full_page: Option<bool>,
    /// Browser engine to use (auto, chrome, edge, firefox, brave, chromium).
    pub browser: Option<String>,
    /// Preferred color scheme (auto, dark, light).
    pub theme: Option<String>,
    /// Alias for `theme` (auto, dark, light).
    pub color_scheme: Option<String>,
    /// Browser language / locale (e.g. "en-US", "pt-BR").
    pub lang: Option<String>,
    /// Output image format (png, jpeg, webp).
    pub format: Option<String>,
    /// JPEG quality (1..=100).
    pub quality: Option<u8>,
    /// Resize fit mode when both w and h are provided (cover, contain, fill).
    pub fit: Option<String>,
    /// Force re-capture bypassing cache (mShots compatibility).
    pub requeue: Option<bool>,
    /// If false, return 307 redirect to placeholder while queuing in background (mShots behavior).
    pub wait: Option<bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedOptions {
    pub url: String,
    pub w: Option<u32>,
    pub h: Option<u32>,
    pub vpw: u32,
    pub vph: u32,
    pub scale: f64,
    pub full_page: bool,
    pub browser: BrowserKind,
    pub theme: ColorScheme,
    pub lang: Option<String>,
    pub format: OutputFormat,
    pub quality: u8,
    pub fit: FitMode,
    pub requeue: bool,
    pub wait: bool,
}

impl ResolvedOptions {
    pub fn from_request(raw_path: Option<&str>, mut query: ScreenshotQuery) -> Result<Self, AppError> {
        let extracted_url = match (raw_path, query.url.as_deref()) {
            (Some(p), _) if !p.trim().is_empty() => {
                let (path_browser, path_w, path_h, target) = parse_friendly_path(p);
                if query.browser.is_none() {
                    query.browser = path_browser;
                }
                if query.w.is_none() {
                    query.w = path_w;
                }
                if query.h.is_none() {
                    query.h = path_h;
                }
                target
            }
            (_, Some(q)) if !q.trim().is_empty() => q.to_string(),
            _ => {
                return Err(AppError::BadRequest(
                    "missing target url; provide it in /snap/{url}, /v1/{url}, or ?url=...".into(),
                ))
            }
        };

        let target_url = normalize_and_validate_url(&extracted_url)?;

        validate_opt_dim("w", query.w)?;
        validate_opt_dim("h", query.h)?;
        validate_opt_dim("vpw", query.vpw)?;
        validate_opt_dim("vph", query.vph)?;
        validate_opt_dim("screen_height", query.screen_height)?;

        let scale = query.scale.unwrap_or(1.0);
        if !scale.is_finite() || !(MIN_SCALE..=MAX_SCALE).contains(&scale) {
            return Err(AppError::BadRequest(format!(
                "scale must be between {MIN_SCALE} and {MAX_SCALE}"
            )));
        }

        // Viewport dimensions stay at desktop defaults unless explicitly overridden
        // via `vpw`, `vph`, or `screen_height`; `w` and `h` only resize the final screenshot.
        let vpw = query.vpw.unwrap_or(DEFAULT_VPW);
        let vph = query.vph.or(query.screen_height).unwrap_or(DEFAULT_VPH);

        let browser = match query.browser.as_deref() {
            Some(b) => BrowserKind::from_str(b)?,
            None => BrowserKind::Auto,
        };

        let theme = match query.theme.as_deref().or(query.color_scheme.as_deref()) {
            Some(t) => ColorScheme::from_str(t)?,
            None => ColorScheme::Auto,
        };

        let lang = match query.lang.as_deref() {
            Some(l) if !l.trim().is_empty() => Some(validate_lang(l)?),
            _ => None,
        };

        let format = match query.format.as_deref() {
            Some(f) => OutputFormat::from_str(f)?,
            None => OutputFormat::Png,
        };

        let fit = match query.fit.as_deref() {
            Some(f) => FitMode::from_str(f)?,
            None => FitMode::Cover,
        };

        let quality = query.quality.unwrap_or(DEFAULT_QUALITY);
        if !(1..=100).contains(&quality) {
            return Err(AppError::BadRequest(
                "quality must be between 1 and 100".into(),
            ));
        }

        Ok(Self {
            url: target_url,
            w: query.w,
            h: query.h,
            vpw,
            vph,
            scale,
            full_page: query.full_page.unwrap_or(false),
            browser,
            theme,
            lang,
            format,
            quality,
            fit,
            requeue: query.requeue.unwrap_or(false),
            wait: query.wait.unwrap_or(true),
        })
    }

    pub fn cache_key(&self, resolved_browser: BrowserKind) -> String {
        let raw = format!(
            "{}|w={:?}|h={:?}|vpw={}|vph={}|scale={:.2}|fp={}|b={}|theme={}|lang={:?}|fmt={:?}|q={}|fit={:?}",
            self.url,
            self.w,
            self.h,
            self.vpw,
            self.vph,
            self.scale,
            self.full_page,
            resolved_browser.as_str(),
            self.theme.as_str(),
            self.lang,
            self.format,
            self.quality,
            self.fit,
        );
        let site_hash = sha256_hex(self.url.as_bytes());
        let variant_hash = sha256_hex(raw.as_bytes());
        format!("{}_{}.{}", &site_hash[..16], &variant_hash[..24], self.format.extension())
    }
}

pub fn sha256_hex(input: &[u8]) -> String {
    let digest = Sha256::digest(input);
    let mut out = String::with_capacity(digest.len() * 2);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn validate_lang(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim();
    if trimmed.len() > 35
        || !trimmed
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(AppError::BadRequest(format!(
            "invalid lang '{trimmed}'; expected a BCP-47 tag like 'en-US' or 'pt-BR'"
        )));
    }
    Ok(trimmed.replace('_', "-"))
}

/// Parses friendly path prefixes such as:
/// - `example.com`
/// - `800x600/example.com`
/// - `800/example.com`
/// - `firefox/example.com`
/// - `firefox/800x600/example.com`
fn parse_friendly_path(raw: &str) -> (Option<String>, Option<u32>, Option<u32>, String) {
    let trimmed = raw.trim().trim_start_matches('/');
    // If it already starts with a scheme (or percent-encoded scheme), treat the whole string as URL.
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://")
        || lower.starts_with("https://")
        || lower.starts_with("http:/")
        || lower.starts_with("https:/")
        || lower.starts_with("http%3a")
        || lower.starts_with("https%3a")
    {
        return (None, None, None, trimmed.to_string());
    }

    let mut rest = trimmed;
    let mut browser = None;
    let mut w = None;
    let mut h = None;

    if let Some((first, after_first)) = rest.split_once('/') {
        if !after_first.trim().is_empty() && is_browser_segment(first) {
            browser = Some(first.to_ascii_lowercase());
            rest = after_first.trim_start_matches('/');
        }
    }

    if let Some((first, after_first)) = rest.split_once('/') {
        if !after_first.trim().is_empty() {
            if let Some((pw, ph)) = parse_size_segment(first) {
                w = Some(pw);
                h = ph;
                rest = after_first.trim_start_matches('/');
            }
        }
    }

    (browser, w, h, rest.to_string())
}

fn is_browser_segment(seg: &str) -> bool {
    matches!(
        seg.trim().to_ascii_lowercase().as_str(),
        "auto" | "chrome" | "edge" | "msedge" | "firefox" | "ff" | "brave" | "chromium"
    )
}

fn parse_size_segment(seg: &str) -> Option<(u32, Option<u32>)> {
    let s = seg.trim().to_ascii_lowercase();
    if let Some((left, right)) = s.split_once('x') {
        if !left.is_empty()
            && !right.is_empty()
            && left.chars().all(|c| c.is_ascii_digit())
            && right.chars().all(|c| c.is_ascii_digit())
        {
            if let (Ok(pw), Ok(ph)) = (left.parse::<u32>(), right.parse::<u32>()) {
                return Some((pw, Some(ph)));
            }
        }
        return None;
    }

    if !s.is_empty() && s.chars().all(|c| c.is_ascii_digit()) {
        if let Ok(pw) = s.parse::<u32>() {
            return Some((pw, None));
        }
    }

    None
}

fn validate_opt_dim(name: &str, val: Option<u32>) -> Result<(), AppError> {
    if let Some(v) = val {
        if !(MIN_DIM..=MAX_DIM).contains(&v) {
            return Err(AppError::BadRequest(format!(
                "{name} must be between {MIN_DIM} and {MAX_DIM} pixels"
            )));
        }
    }
    Ok(())
}

/// Decodes percent-encoded URLs (including Axum path captures) and validates http/https scheme.
pub fn normalize_and_validate_url(raw: &str) -> Result<String, AppError> {
    let trimmed = raw.trim().trim_start_matches('/');
    let decoded = percent_decode_str(trimmed)
        .decode_utf8()
        .map_err(|e| AppError::BadRequest(format!("invalid UTF-8 in URL: {e}")))?
        .into_owned();

    // Handle cases where a reverse proxy collapsed `https://` into `https:/`
    let normalized = if decoded.starts_with("https:/") && !decoded.starts_with("https://") {
        decoded.replacen("https:/", "https://", 1)
    } else if decoded.starts_with("http:/") && !decoded.starts_with("http://") {
        decoded.replacen("http:/", "http://", 1)
    } else if !decoded.contains("://") {
        format!("https://{decoded}")
    } else {
        decoded
    };

    let parsed = Url::parse(&normalized)
        .map_err(|e| AppError::BadRequest(format!("invalid target URL '{normalized}': {e}")))?;

    match parsed.scheme() {
        "http" | "https" => {}
        other => {
            return Err(AppError::BadRequest(format!(
                "unsupported URL scheme '{other}'; only http and https are allowed"
            )))
        }
    }

    if parsed.host_str().is_none() {
        return Err(AppError::BadRequest("target URL must include a host".into()));
    }

    Ok(parsed.to_string())
}
