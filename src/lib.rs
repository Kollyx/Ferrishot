pub mod browser;
pub mod cache;
pub mod error;
pub mod favicon;
pub mod image_proc;
pub mod params;
pub mod routes;

use axum::{routing::get, Router};
use tower_http::{cors::CorsLayer, trace::TraceLayer};

use crate::routes::{
    capture_v1, favicon_path, favicon_query, health, home, index, list_browsers, placeholder,
    screenshot_query, AppState,
};

pub fn build_router(state: AppState) -> Router {
    Router::new()
        .route("/", get(home))
        .route("/info", get(index))
        .route("/health", get(health))
        .route("/browsers", get(list_browsers))
        .route("/placeholder.png", get(placeholder))
        .route("/snap/{*url}", get(capture_v1))
        .route("/v1/{*url}", get(capture_v1))
        .route("/screenshot", get(screenshot_query))
        .route("/favicon/{*url}", get(favicon_path))
        .route("/favicon", get(favicon_query))
        .with_state(state)
        .layer(CorsLayer::permissive())
        .layer(TraceLayer::new_for_http())
}
