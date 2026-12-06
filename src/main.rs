use std::{net::SocketAddr, time::Duration};

use ferrishot::{browser::BrowserRegistry, build_router, routes::AppState};
use tracing_subscriber::{layer::SubscriberExt, util::SubscriberInitExt, EnvFilter};

#[tokio::main]
async fn main() {
    tracing_subscriber::registry()
        .with(
            EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "ferrishot=info,tower_http=info".into()),
        )
        .with(tracing_subscriber::fmt::layer())
        .init();

    let host = std::env::var("FERRISHOT_HOST").unwrap_or_else(|_| "0.0.0.0".to_string());
    let port: u16 = std::env::var("FERRISHOT_PORT")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3000);
    let cache_ttl_secs: u64 = std::env::var("FERRISHOT_CACHE_TTL")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(3600);

    let registry = BrowserRegistry::detect();
    tracing::info!(browsers = ?registry.list(), "detected browsers");

    let state = AppState::new(registry, Duration::from_secs(cache_ttl_secs));
    let app = build_router(state);

    let addr: SocketAddr = format!("{host}:{port}")
        .parse()
        .expect("invalid FERRISHOT_HOST/FERRISHOT_PORT");

    tracing::info!("Ferrishot API listening on http://{addr}");
    let listener = tokio::net::TcpListener::bind(addr)
        .await
        .expect("failed to bind TCP listener");

    axum::serve(listener, app)
        .await
        .expect("server exited with error");
}
