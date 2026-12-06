use std::{
    collections::HashMap,
    ffi::OsStr,
    path::{Path, PathBuf},
    time::Duration,
};

use headless_chrome::{
    protocol::cdp::{
        Emulation::{MediaFeature, SetDeviceMetricsOverride, SetEmulatedMedia},
        Network::SetExtraHTTPHeaders,
        Page::CaptureScreenshotFormatOption,
    },
    Browser, LaunchOptions,
};
use serde::Serialize;
use tokio::process::Command;

use crate::{
    error::AppError,
    params::{BrowserKind, ColorScheme, ResolvedOptions},
};

const CAPTURE_TIMEOUT_SECS: u64 = 30;

#[derive(Debug, Clone, Serialize)]
pub struct BrowserInfo {
    pub id: &'static str,
    pub available: bool,
    pub path: Option<String>,
}

#[derive(Debug, Clone)]
pub struct BrowserRegistry {
    paths: HashMap<BrowserKind, PathBuf>,
}

impl BrowserRegistry {
    /// Detects installed browsers on the current system.
    pub fn detect() -> Self {
        let mut paths = HashMap::new();

        for kind in [
            BrowserKind::Chrome,
            BrowserKind::Edge,
            BrowserKind::Brave,
            BrowserKind::Chromium,
            BrowserKind::Firefox,
        ] {
            if let Some(p) = find_browser_binary(kind) {
                paths.insert(kind, p);
            }
        }

        Self { paths }
    }

    /// Creates a registry with explicit paths (useful for testing).
    pub fn with_paths(paths: HashMap<BrowserKind, PathBuf>) -> Self {
        Self { paths }
    }

    pub fn list(&self) -> Vec<BrowserInfo> {
        [
            BrowserKind::Chrome,
            BrowserKind::Edge,
            BrowserKind::Firefox,
            BrowserKind::Brave,
            BrowserKind::Chromium,
        ]
        .into_iter()
        .map(|kind| {
            let path = self.paths.get(&kind);
            BrowserInfo {
                id: kind.as_str(),
                available: path.is_some(),
                path: path.map(|p| p.display().to_string()),
            }
        })
        .collect()
    }

    pub fn resolve(&self, requested: BrowserKind) -> Result<(BrowserKind, PathBuf), AppError> {
        match requested {
            BrowserKind::Auto => {
                let priority = [
                    BrowserKind::Chrome,
                    BrowserKind::Edge,
                    BrowserKind::Brave,
                    BrowserKind::Chromium,
                    BrowserKind::Firefox,
                ];
                for kind in priority {
                    if let Some(p) = self.paths.get(&kind) {
                        return Ok((kind, p.clone()));
                    }
                }
                Err(AppError::BrowserUnavailable(
                    "no supported browser (chrome, edge, brave, chromium, firefox) was found on this system".into(),
                ))
            }
            specific => self
                .paths
                .get(&specific)
                .map(|p| (specific, p.clone()))
                .ok_or_else(|| {
                    AppError::BrowserUnavailable(format!(
                        "browser '{}' is not installed or could not be located",
                        specific.as_str()
                    ))
                }),
        }
    }
}

pub async fn capture_screenshot(
    opts: &ResolvedOptions,
    registry: &BrowserRegistry,
) -> Result<(Vec<u8>, BrowserKind), AppError> {
    let (kind, binary_path) = registry.resolve(opts.browser)?;

    let png_bytes = if kind.is_chromium_family() {
        let opts_clone = opts.clone();
        let path_clone = binary_path.clone();
        tokio::time::timeout(
            Duration::from_secs(CAPTURE_TIMEOUT_SECS),
            tokio::task::spawn_blocking(move || capture_chromium(&opts_clone, &path_clone)),
        )
        .await
        .map_err(|_| AppError::Timeout(CAPTURE_TIMEOUT_SECS))?
        .map_err(|e| AppError::CaptureFailed(format!("browser task panicked: {e}")))??
    } else {
        capture_firefox(opts, &binary_path).await?
    };

    Ok((png_bytes, kind))
}

fn capture_chromium(opts: &ResolvedOptions, binary_path: &Path) -> Result<Vec<u8>, AppError> {
    let lang_arg = opts.lang.as_ref().map(|l| format!("--lang={l}"));
    let mut args: Vec<&OsStr> = vec![
        OsStr::new("--hide-scrollbars"),
        OsStr::new("--disable-gpu"),
        OsStr::new("--no-sandbox"),
        OsStr::new("--disable-dev-shm-usage"),
    ];
    if let Some(ref arg) = lang_arg {
        args.push(OsStr::new(arg.as_str()));
    }

    let launch_opts = LaunchOptions::default_builder()
        .path(Some(binary_path.to_path_buf()))
        .headless(true)
        .window_size(Some((opts.vpw, opts.vph)))
        .args(args)
        .idle_browser_timeout(Duration::from_secs(CAPTURE_TIMEOUT_SECS))
        .build()
        .map_err(|e| AppError::CaptureFailed(format!("failed to build launch options: {e}")))?;

    let browser = Browser::new(launch_opts)
        .map_err(|e| AppError::CaptureFailed(format!("failed to launch browser: {e}")))?;

    let tab = browser
        .new_tab()
        .map_err(|e| AppError::CaptureFailed(format!("failed to open tab: {e}")))?;

    tab.call_method(SetDeviceMetricsOverride {
        width: opts.vpw,
        height: opts.vph,
        device_scale_factor: opts.scale,
        mobile: false,
        scale: None,
        screen_width: Some(opts.vpw),
        screen_height: Some(opts.vph),
        position_x: None,
        position_y: None,
        dont_set_visible_size: None,
        screen_orientation: None,
        viewport: None,
        display_feature: None,
        device_posture: None,
    })
    .map_err(|e| AppError::CaptureFailed(format!("failed to set viewport metrics: {e}")))?;

    if opts.theme != ColorScheme::Auto {
        tab.call_method(SetEmulatedMedia {
            media: None,
            features: Some(vec![MediaFeature {
                name: "prefers-color-scheme".to_string(),
                value: opts.theme.as_str().to_string(),
            }]),
        })
        .map_err(|e| AppError::CaptureFailed(format!("failed to set color scheme: {e}")))?;
    }

    if let Some(ref lang) = opts.lang {
        let headers = serde_json::json!({ "Accept-Language": lang });
        let _ = tab.call_method(SetExtraHTTPHeaders {
            headers: headless_chrome::protocol::cdp::Network::Headers(Some(headers)),
        });
    }

    tab.navigate_to(&opts.url)
        .map_err(|e| AppError::CaptureFailed(format!("failed to navigate to {}: {e}", opts.url)))?;

    tab.wait_until_navigated()
        .map_err(|e| AppError::CaptureFailed(format!("navigation wait failed: {e}")))?;

    let png = tab
        .capture_screenshot(
            CaptureScreenshotFormatOption::Png,
            None,
            None,
            true,
        )
        .or_else(|_| {
            // Fallback without from_surface if driver rejects it
            tab.capture_screenshot(CaptureScreenshotFormatOption::Png, None, None, false)
        })
        .map_err(|e| AppError::CaptureFailed(format!("failed to capture screenshot: {e}")))?;

    Ok(png)
}

async fn capture_firefox(opts: &ResolvedOptions, binary_path: &Path) -> Result<Vec<u8>, AppError> {
    let temp_dir = tempfile::tempdir()
        .map_err(|e| AppError::CaptureFailed(format!("failed to create temp dir: {e}")))?;

    let profile_dir = temp_dir.path().join("profile");
    std::fs::create_dir_all(&profile_dir)
        .map_err(|e| AppError::CaptureFailed(format!("failed to create firefox profile: {e}")))?;

    let mut prefs = String::new();
    if (opts.scale - 1.0).abs() > f64::EPSILON {
        prefs.push_str(&format!(
            "user_pref(\"layout.css.devPixelsPerPx\", \"{:.2}\");\n",
            opts.scale
        ));
    }
    match opts.theme {
        ColorScheme::Dark => {
            prefs.push_str("user_pref(\"ui.systemUsesDarkTheme\", 1);\n");
            prefs.push_str("user_pref(\"layout.css.prefers-color-scheme.content-override\", 0);\n");
        }
        ColorScheme::Light => {
            prefs.push_str("user_pref(\"ui.systemUsesDarkTheme\", 0);\n");
            prefs.push_str("user_pref(\"layout.css.prefers-color-scheme.content-override\", 1);\n");
        }
        ColorScheme::Auto => {}
    }
    if let Some(ref lang) = opts.lang {
        prefs.push_str(&format!(
            "user_pref(\"intl.accept_languages\", \"{lang}\");\n"
        ));
        prefs.push_str(&format!(
            "user_pref(\"intl.locale.requested\", \"{lang}\");\n"
        ));
    }
    if !prefs.is_empty() {
        std::fs::write(profile_dir.join("prefs.js"), prefs)
            .map_err(|e| AppError::CaptureFailed(format!("failed to write firefox prefs: {e}")))?;
    }

    let out_file = temp_dir.path().join("screenshot.png");
    let window_size = format!("{},{}", opts.vpw, opts.vph);

    let mut cmd = Command::new(binary_path);
    cmd.arg("--headless")
        .arg("--no-remote")
        .arg("-profile")
        .arg(&profile_dir)
        .arg(format!("--window-size={window_size}"))
        .arg("--screenshot")
        .arg(&out_file)
        .arg(&opts.url);

    let output = tokio::time::timeout(Duration::from_secs(CAPTURE_TIMEOUT_SECS), cmd.output())
        .await
        .map_err(|_| AppError::Timeout(CAPTURE_TIMEOUT_SECS))?
        .map_err(|e| AppError::CaptureFailed(format!("failed to run firefox: {e}")))?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(AppError::CaptureFailed(format!(
            "firefox exited with {}: {}",
            output.status,
            stderr.trim()
        )));
    }

    tokio::fs::read(&out_file).await.map_err(|e| {
        AppError::CaptureFailed(format!("firefox did not produce screenshot file: {e}"))
    })
}

fn find_browser_binary(kind: BrowserKind) -> Option<PathBuf> {
    let env_var = match kind {
        BrowserKind::Chrome => "SNAPTOR_CHROME_PATH",
        BrowserKind::Edge => "SNAPTOR_EDGE_PATH",
        BrowserKind::Firefox => "SNAPTOR_FIREFOX_PATH",
        BrowserKind::Brave => "SNAPTOR_BRAVE_PATH",
        BrowserKind::Chromium => "SNAPTOR_CHROMIUM_PATH",
        BrowserKind::Auto => return None,
    };

    if let Ok(custom) = std::env::var(env_var) {
        let p = PathBuf::from(custom);
        if p.is_file() {
            return Some(p);
        }
    }

    for candidate in candidate_paths(kind) {
        if candidate.is_file() {
            return Some(candidate);
        }
    }

    for name in binary_names(kind) {
        if let Some(found) = find_in_path(name) {
            return Some(found);
        }
    }

    None
}

fn binary_names(kind: BrowserKind) -> &'static [&'static str] {
    #[cfg(target_os = "windows")]
    {
        match kind {
            BrowserKind::Chrome => &["chrome.exe"],
            BrowserKind::Edge => &["msedge.exe"],
            BrowserKind::Firefox => &["firefox.exe"],
            BrowserKind::Brave => &["brave.exe"],
            BrowserKind::Chromium => &["chromium.exe"],
            BrowserKind::Auto => &[],
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        match kind {
            BrowserKind::Chrome => &["google-chrome", "google-chrome-stable"],
            BrowserKind::Edge => &["microsoft-edge", "microsoft-edge-stable"],
            BrowserKind::Firefox => &["firefox"],
            BrowserKind::Brave => &["brave-browser", "brave"],
            BrowserKind::Chromium => &["chromium", "chromium-browser"],
            BrowserKind::Auto => &[],
        }
    }
}

fn candidate_paths(kind: BrowserKind) -> Vec<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        let mut list = match kind {
            BrowserKind::Chrome => vec![
                r"C:\Program Files\Google\Chrome\Application\chrome.exe",
                r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
            ],
            BrowserKind::Edge => vec![
                r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
                r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
            ],
            BrowserKind::Firefox => vec![
                r"C:\Program Files\Mozilla Firefox\firefox.exe",
                r"C:\Program Files (x86)\Mozilla Firefox\firefox.exe",
            ],
            BrowserKind::Brave => vec![
                r"C:\Program Files\BraveSoftware\Brave-Browser\Application\brave.exe",
                r"C:\Program Files (x86)\BraveSoftware\Brave-Browser\Application\brave.exe",
            ],
            BrowserKind::Chromium => vec![
                r"C:\Program Files\Chromium\Application\chrome.exe",
            ],
            BrowserKind::Auto => vec![],
        }
        .into_iter()
        .map(PathBuf::from)
        .collect::<Vec<_>>();

        if let Ok(local_app_data) = std::env::var("LOCALAPPDATA") {
            let base = PathBuf::from(local_app_data);
            match kind {
                BrowserKind::Chrome => list.push(base.join(r"Google\Chrome\Application\chrome.exe")),
                BrowserKind::Edge => list.push(base.join(r"Microsoft\Edge\Application\msedge.exe")),
                BrowserKind::Brave => {
                    list.push(base.join(r"BraveSoftware\Brave-Browser\Application\brave.exe"))
                }
                BrowserKind::Chromium => list.push(base.join(r"Chromium\Application\chrome.exe")),
                _ => {}
            }
        }
        list
    }
    #[cfg(target_os = "macos")]
    {
        match kind {
            BrowserKind::Chrome => vec!["/Applications/Google Chrome.app/Contents/MacOS/Google Chrome"],
            BrowserKind::Edge => vec!["/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge"],
            BrowserKind::Firefox => vec!["/Applications/Firefox.app/Contents/MacOS/firefox"],
            BrowserKind::Brave => vec!["/Applications/Brave Browser.app/Contents/MacOS/Brave Browser"],
            BrowserKind::Chromium => vec!["/Applications/Chromium.app/Contents/MacOS/Chromium"],
            BrowserKind::Auto => vec![],
        }
        .into_iter()
        .map(PathBuf::from)
        .collect()
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        let _ = kind;
        Vec::new()
    }
}

fn find_in_path(binary_name: &str) -> Option<PathBuf> {
    let path_var = std::env::var_os("PATH")?;
    std::env::split_paths(&path_var)
        .map(|dir| dir.join(binary_name))
        .find(|candidate| candidate.is_file())
}
