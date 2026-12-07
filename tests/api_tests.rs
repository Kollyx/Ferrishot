use std::{collections::HashMap, io::Cursor, path::PathBuf, time::Duration};

use axum::{
    body::Body,
    http::{Request, StatusCode},
};
use http_body_util::BodyExt;
use image::{DynamicImage, GenericImageView, ImageFormat, Rgba, RgbaImage};
use ferrishot::{
    browser::BrowserRegistry,
    build_router,
    cache::{ScreenshotCache, MIN_PREVIEW_TTL_SECS},
    favicon::{extract_favicon_candidates, FaviconQuery, ResolvedFaviconOptions},
    image_proc::{apply_dimensions, process_image},
    params::{BrowserKind, ColorScheme, FitMode, OutputFormat, ResolvedOptions, ScreenshotQuery},
    routes::AppState,
};
use tower::ServiceExt;

fn test_state() -> AppState {
    let mut paths = HashMap::new();
    paths.insert(BrowserKind::Chrome, PathBuf::from("chrome"));
    paths.insert(BrowserKind::Firefox, PathBuf::from("firefox"));
    AppState::new(BrowserRegistry::with_paths(paths), Duration::from_secs(60))
}

fn sample_png(w: u32, h: u32) -> Vec<u8> {
    let img = RgbaImage::from_pixel(w, h, Rgba([30, 144, 255, 255]));
    let mut buf = Cursor::new(Vec::new());
    DynamicImage::ImageRgba8(img)
        .write_to(&mut buf, ImageFormat::Png)
        .unwrap();
    buf.into_inner()
}

#[tokio::test]
async fn health_and_index_and_browsers_work() {
    let app = build_router(test_state());

    let res = app
        .clone()
        .oneshot(Request::builder().uri("/").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert!(res.headers()["content-type"]
        .to_str()
        .unwrap()
        .contains("text/html"));

    let res = app
        .clone()
        .oneshot(Request::builder().uri("/info").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(Request::builder().uri("/health").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);

    let res = app
        .clone()
        .oneshot(Request::builder().uri("/browsers").body(Body::empty()).unwrap())
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    let body = res.into_body().collect().await.unwrap().to_bytes();
    let json: serde_json::Value = serde_json::from_slice(&body).unwrap();
    assert!(json["browsers"].is_array());

    let res = app
        .clone()
        .oneshot(
            Request::builder()
                .uri("/placeholder.png")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::OK);
    assert_eq!(res.headers()["content-type"], "image/png");

    let res = app
        .oneshot(
            Request::builder()
                .uri("/mshots/v1/https%3A%2F%2Fexample.com")
                .body(Body::empty())
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(res.status(), StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn invalid_params_return_400() {
    let app = build_router(test_state());

    let cases = [
        "/v1/https%3A%2F%2Fexample.com?w=0",
        "/v1/https%3A%2F%2Fexample.com?h=99999",
        "/v1/https%3A%2F%2Fexample.com?scale=10",
        "/v1/https%3A%2F%2Fexample.com?browser=safari",
        "/v1/https%3A%2F%2Fexample.com?theme=neon",
        "/v1/https%3A%2F%2Fexample.com?lang=pt%20BR!",
        "/v1/https%3A%2F%2Fexample.com?format=bmp",
        "/v1/ftp%3A%2F%2Fexample.com",
        "/screenshot",
        "/favicon",
        "/favicon/example.com?size=0",
    ];

    for uri in cases {
        let res = app
            .clone()
            .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
            .await
            .unwrap();
        assert_eq!(res.status(), StatusCode::BAD_REQUEST, "expected 400 for {uri}");
    }
}

#[test]
fn resolved_options_parses_mshots_params_and_browser() {
    let query = ScreenshotQuery {
        w: Some(800),
        h: Some(600),
        vpw: Some(1440),
        vph: Some(900),
        scale: Some(2.0),
        browser: Some("edge".into()),
        theme: Some("dark".into()),
        lang: Some("pt_BR".into()),
        format: Some("jpeg".into()),
        quality: Some(90),
        fit: Some("contain".into()),
        requeue: Some(true),
        wait: Some(false),
        ..Default::default()
    };

    let opts = ResolvedOptions::from_request(Some("https%3A%2F%2Fwordpress.org"), query).unwrap();
    assert_eq!(opts.url, "https://wordpress.org/");
    assert_eq!(opts.w, Some(800));
    assert_eq!(opts.h, Some(600));
    assert_eq!(opts.vpw, 1440);
    assert_eq!(opts.vph, 900);
    assert_eq!(opts.scale, 2.0);
    assert_eq!(opts.browser, BrowserKind::Edge);
    assert_eq!(opts.theme, ColorScheme::Dark);
    assert_eq!(opts.lang.as_deref(), Some("pt-BR"));
    assert_eq!(opts.format, OutputFormat::Jpeg);
    assert_eq!(opts.quality, 90);
    assert_eq!(opts.fit, FitMode::Contain);
    assert!(opts.requeue);
    assert!(!opts.wait);

    // Passing w/h without vpw/vph keeps default viewport (1280x960) and only resizes output
    let resize_only = ResolvedOptions::from_request(
        Some("https://example.com"),
        ScreenshotQuery {
            w: Some(400),
            h: Some(300),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(resize_only.w, Some(400));
    assert_eq!(resize_only.h, Some(300));
    assert_eq!(resize_only.vpw, 1280);
    assert_eq!(resize_only.vph, 960);

    // Friendly path URLs: /snap/firefox/800x600/example.com/blog
    let friendly = ResolvedOptions::from_request(
        Some("firefox/800x600/example.com/blog"),
        ScreenshotQuery::default(),
    )
    .unwrap();
    assert_eq!(friendly.browser, BrowserKind::Firefox);
    assert_eq!(friendly.w, Some(800));
    assert_eq!(friendly.h, Some(600));
    assert_eq!(friendly.url, "https://example.com/blog");

    // Friendly path URL with width only: /snap/640/example.com
    let friendly_w =
        ResolvedOptions::from_request(Some("640/example.com"), ScreenshotQuery::default()).unwrap();
    assert_eq!(friendly_w.browser, BrowserKind::Auto);
    assert_eq!(friendly_w.w, Some(640));
    assert_eq!(friendly_w.h, None);
    assert_eq!(friendly_w.url, "https://example.com/");
}

#[test]
fn image_resizing_handles_all_width_and_height_modes() {
    let raw = sample_png(1200, 800);
    let img = image::load_from_memory(&raw).unwrap();

    // Width only preserves aspect ratio: 1200x800 -> 600x400
    let w_only = apply_dimensions(img.clone(), Some(600), None, FitMode::Cover);
    assert_eq!(w_only.dimensions(), (600, 400));

    // Height only preserves aspect ratio: 1200x800 -> 300x200
    let h_only = apply_dimensions(img.clone(), None, Some(200), FitMode::Cover);
    assert_eq!(h_only.dimensions(), (300, 200));

    // Both w & h with cover produces exact target dimensions
    let cover = apply_dimensions(img.clone(), Some(500), Some(500), FitMode::Cover);
    assert_eq!(cover.dimensions(), (500, 500));

    // Both w & h with contain fits inside target box preserving 3:2 ratio -> 500x333
    let contain = apply_dimensions(img.clone(), Some(500), Some(500), FitMode::Contain);
    assert_eq!(contain.dimensions(), (500, 333));

    // Both w & h with fill stretches to exact dimensions
    let fill = apply_dimensions(img, Some(500), Some(500), FitMode::Fill);
    assert_eq!(fill.dimensions(), (500, 500));

    // Format encoding check (JPEG)
    let opts = ResolvedOptions::from_request(
        Some("https://example.com"),
        ScreenshotQuery {
            w: Some(400),
            h: Some(300),
            format: Some("jpeg".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let (encoded, ct) = process_image(&raw, &opts).unwrap();
    assert_eq!(ct, "image/jpeg");
    let decoded = image::load_from_memory(&encoded).unwrap();
    assert_eq!(decoded.dimensions(), (400, 300));
}

#[tokio::test]
async fn hashed_preview_keys_and_cache_roundtrip() {
    assert_eq!(MIN_PREVIEW_TTL_SECS, 86_400);

    let a = ResolvedOptions::from_request(
        Some("https://example.com"),
        ScreenshotQuery {
            w: Some(800),
            format: Some("png".into()),
            ..Default::default()
        },
    )
    .unwrap();
    let b = ResolvedOptions::from_request(
        Some("https://example.com"),
        ScreenshotQuery {
            w: Some(640),
            format: Some("jpeg".into()),
            ..Default::default()
        },
    )
    .unwrap();

    let key_a = a.cache_key(BrowserKind::Chrome);
    let key_b = b.cache_key(BrowserKind::Chrome);

    assert!(key_a.ends_with(".png"));
    assert!(key_b.ends_with(".jpg"));
    assert_ne!(key_a, key_b);
    // Same site URL shares the same 16-char SHA-256 site prefix
    assert_eq!(&key_a[..16], &key_b[..16]);

    let cache = ScreenshotCache::new(Duration::from_secs(MIN_PREVIEW_TTL_SECS));
    cache
        .put(key_a.clone(), vec![1, 2, 3, 4], "image/png", "chrome")
        .await;
    let hit = cache.get(&key_a).await.expect("expected cache hit");
    assert_eq!(hit.bytes, vec![1, 2, 3, 4]);
    assert_eq!(hit.content_type, "image/png");
    assert_eq!(hit.browser, "chrome");
}

#[test]
fn favicon_html_extraction_and_options_work() {
    let html = r#"
        <html><head>
            <link rel="apple-touch-icon" href="/apple-icon.png">
            <link rel="icon" type="image/png" href="/assets/icon-32.png">
            <link rel="icon" href="data:image/png;base64,AAAA">
        </head></html>
    "#;
    let base = url::Url::parse("https://example.com/blog/post").unwrap();
    let candidates = extract_favicon_candidates(html, &base);
    assert_eq!(
        candidates,
        vec![
            url::Url::parse("https://example.com/assets/icon-32.png").unwrap(),
            url::Url::parse("https://example.com/apple-icon.png").unwrap(),
        ]
    );

    let opts = ResolvedFaviconOptions::from_request(
        Some("example.com"),
        FaviconQuery {
            size: Some(64),
            format: Some("png".into()),
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(opts.url, "https://example.com/");
    assert_eq!(opts.w, Some(64));
    assert_eq!(opts.h, Some(64));
    assert_eq!(opts.format, Some(OutputFormat::Png));
    assert!(opts.cache_key().starts_with("fav_"));
    assert!(opts.cache_key().ends_with(".png"));
}
