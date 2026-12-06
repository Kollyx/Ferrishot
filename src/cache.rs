use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};

use tokio::sync::RwLock;

#[derive(Debug, Clone)]
pub struct CachedScreenshot {
    pub bytes: Vec<u8>,
    pub content_type: &'static str,
    pub browser: &'static str,
    pub created_at: Instant,
}

#[derive(Debug, Clone)]
pub struct ScreenshotCache {
    ttl: Duration,
    entries: Arc<RwLock<HashMap<String, CachedScreenshot>>>,
    in_flight: Arc<RwLock<HashSet<String>>>,
}

impl ScreenshotCache {
    pub fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            entries: Arc::new(RwLock::new(HashMap::new())),
            in_flight: Arc::new(RwLock::new(HashSet::new())),
        }
    }

    pub async fn get(&self, key: &str) -> Option<CachedScreenshot> {
        let guard = self.entries.read().await;
        if let Some(entry) = guard.get(key) {
            if entry.created_at.elapsed() < self.ttl {
                return Some(entry.clone());
            }
        }
        None
    }

    pub async fn put(
        &self,
        key: String,
        bytes: Vec<u8>,
        content_type: &'static str,
        browser: &'static str,
    ) {
        let mut guard = self.entries.write().await;
        // Opportunistic eviction of expired entries if cache grows
        if guard.len() > 256 {
            guard.retain(|_, v| v.created_at.elapsed() < self.ttl);
        }
        guard.insert(
            key,
            CachedScreenshot {
                bytes,
                content_type,
                browser,
                created_at: Instant::now(),
            },
        );
    }

    /// Marks a key as in-flight; returns `true` if newly inserted, `false` if already running.
    pub async fn try_mark_in_flight(&self, key: &str) -> bool {
        let mut guard = self.in_flight.write().await;
        guard.insert(key.to_string())
    }

    pub async fn clear_in_flight(&self, key: &str) {
        let mut guard = self.in_flight.write().await;
        guard.remove(key);
    }
}
