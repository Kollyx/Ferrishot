use std::sync::Arc;

use axum::{
    body::Body,
    extract::{Path, Query, State},
    http::{header, HeaderValue, StatusCode},
    response::{Html, Response},
    Json,
};
use serde::Serialize;

use crate::{
    browser::{capture_screenshot, BrowserInfo, BrowserRegistry},
    cache::ScreenshotCache,
    error::AppError,
    favicon::{fetch_favicon, FaviconQuery, ResolvedFaviconOptions},
    image_proc::{generate_placeholder_png, process_image},
    params::{ResolvedOptions, ScreenshotQuery},
};

#[derive(Clone)]
pub struct AppState {
    pub registry: BrowserRegistry,
    pub cache: ScreenshotCache,
    pub placeholder_png: Arc<Vec<u8>>,
}

impl AppState {
    pub fn new(registry: BrowserRegistry, cache_ttl: std::time::Duration) -> Self {
        Self::with_cache(registry, ScreenshotCache::new(cache_ttl))
    }

    pub fn with_cache(registry: BrowserRegistry, cache: ScreenshotCache) -> Self {
        Self {
            registry,
            cache,
            placeholder_png: Arc::new(generate_placeholder_png()),
        }
    }
}

#[derive(Serialize)]
pub struct ServiceInfo {
    name: &'static str,
    version: &'static str,
    endpoints: &'static [&'static str],
    supported_params: &'static [&'static str],
}

#[derive(Serialize)]
pub struct HealthResponse {
    status: &'static str,
}

#[derive(Serialize)]
pub struct BrowsersResponse {
    browsers: Vec<BrowserInfo>,
}

const HOME_HTML: &str = include_str!("../index.html");

pub async fn home() -> Html<&'static str> {
    Html(HOME_HTML)
}

pub async fn index() -> Json<ServiceInfo> {
    Json(ServiceInfo {
        name: "Ferrishot",
        version: env!("CARGO_PKG_VERSION"),
        endpoints: &[
            "GET /snap/{url}",
            "GET /snap/{browser}/{w}x{h}/{url}",
            "GET /snap/{w}x{h}/{url}",
            "GET /v1/{url}",
            "GET /screenshot?url={url}",
            "GET /favicon/{url}",
            "GET /favicon?url={url}",
            "GET /browsers",
            "GET /placeholder.png",
            "GET /health",
        ],
        supported_params: &[
            "w",
            "h",
            "vpw",
            "vph",
            "scale",
            "screen_height",
            "full_page",
            "browser",
            "theme",
            "lang",
            "format",
            "quality",
            "fit",
            "requeue",
            "wait",
        ],
    })
}

pub async fn health() -> Json<HealthResponse> {
    Json(HealthResponse { status: "ok" })
}

pub async fn list_browsers(State(state): State<AppState>) -> Json<BrowsersResponse> {
    Json(BrowsersResponse {
        browsers: state.registry.list(),
    })
}

pub async fn placeholder(State(state): State<AppState>) -> Response {
    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "image/png")
        .header(header::CACHE_CONTROL, "no-store")
        .body(Body::from((*state.placeholder_png).clone()))
        .unwrap()
}

pub async fn capture_v1(
    State(state): State<AppState>,
    Path(raw_url): Path<String>,
    Query(query): Query<ScreenshotQuery>,
) -> Result<Response, AppError> {
    handle_screenshot(state, Some(&raw_url), query).await
}

pub async fn screenshot_query(
    State(state): State<AppState>,
    Query(query): Query<ScreenshotQuery>,
) -> Result<Response, AppError> {
    handle_screenshot(state, None, query).await
}

pub async fn favicon_path(
    State(state): State<AppState>,
    Path(raw_url): Path<String>,
    Query(query): Query<FaviconQuery>,
) -> Result<Response, AppError> {
    handle_favicon(state, Some(&raw_url), query).await
}

pub async fn favicon_query(
    State(state): State<AppState>,
    Query(query): Query<FaviconQuery>,
) -> Result<Response, AppError> {
    handle_favicon(state, None, query).await
}

async fn handle_favicon(
    state: AppState,
    path_url: Option<&str>,
    query: FaviconQuery,
) -> Result<Response, AppError> {
    let opts = ResolvedFaviconOptions::from_request(path_url, query)?;
    let cache_key = opts.cache_key();

    if !opts.requeue {
        if let Some(cached) = state.cache.get(&cache_key).await {
            return Ok(build_image_response(
                cached.bytes,
                &cached.content_type,
                &cached.browser,
                &cache_key,
                "HIT",
            ));
        }
    }

    let (bytes, content_type) = fetch_favicon(&opts).await?;
    state
        .cache
        .put(cache_key.clone(), bytes.clone(), &content_type, "favicon")
        .await;

    Ok(build_image_response(
        bytes,
        &content_type,
        "favicon",
        &cache_key,
        "MISS",
    ))
}

async fn handle_screenshot(
    state: AppState,
    path_url: Option<&str>,
    query: ScreenshotQuery,
) -> Result<Response, AppError> {
    let opts = ResolvedOptions::from_request(path_url, query)?;
    let (resolved_browser, _) = state.registry.resolve(opts.browser)?;
    let cache_key = opts.cache_key(resolved_browser);

    if !opts.requeue {
        if let Some(cached) = state.cache.get(&cache_key).await {
            return Ok(build_image_response(
                cached.bytes,
                &cached.content_type,
                &cached.browser,
                &cache_key,
                "HIT",
            ));
        }
    }

    // mShots async mode: ?wait=false returns 307 redirect to placeholder while capturing in background
    if !opts.wait {
        if state.cache.try_mark_in_flight(&cache_key).await {
            let state_bg = state.clone();
            let opts_bg = opts.clone();
            let key_bg = cache_key.clone();
            tokio::spawn(async move {
                if let Ok((raw_png, kind)) = capture_screenshot(&opts_bg, &state_bg.registry).await {
                    if let Ok((processed, content_type)) = process_image(&raw_png, &opts_bg) {
                        state_bg
                            .cache
                            .put(key_bg.clone(), processed, content_type, kind.as_str())
                            .await;
                    }
                }
                state_bg.cache.clear_in_flight(&key_bg).await;
            });
        }

        return Ok(Response::builder()
            .status(StatusCode::TEMPORARY_REDIRECT)
            .header(header::LOCATION, "/placeholder.png")
            .header(header::CACHE_CONTROL, "no-store")
            .header("X-Ferrishot-Status", "QUEUED")
            .body(Body::empty())
            .unwrap());
    }

    let (raw_png, kind) = capture_screenshot(&opts, &state.registry).await?;
    let (processed, content_type) = process_image(&raw_png, &opts)?;

    state
        .cache
        .put(cache_key.clone(), processed.clone(), content_type, kind.as_str())
        .await;

    Ok(build_image_response(
        processed,
        content_type,
        kind.as_str(),
        &cache_key,
        "MISS",
    ))
}

fn build_image_response(
    bytes: Vec<u8>,
    content_type: &str,
    browser: &str,
    preview_key: &str,
    cache_status: &str,
) -> Response {
    let mut res = Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, content_type)
        .header(header::CACHE_CONTROL, "public, max-age=86400")
        .body(Body::from(bytes))
        .unwrap();

    if let Ok(v) = HeaderValue::from_str(browser) {
        res.headers_mut().insert("X-Ferrishot-Browser", v);
    }
    if let Ok(v) = HeaderValue::from_str(cache_status) {
        res.headers_mut().insert("X-Ferrishot-Cache", v);
    }
    if let Ok(v) = HeaderValue::from_str(preview_key) {
        res.headers_mut().insert("X-Ferrishot-Key", v);
    }
    res
}
