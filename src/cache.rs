use std::{
    collections::{HashMap, HashSet},
    sync::Arc,
    time::{Duration, Instant},
};

use redis::aio::ConnectionManager;
use tokio::sync::RwLock;

pub const MIN_PREVIEW_TTL_SECS: u64 = 86_400; // 24 hours
const REDIS_KEY_PREFIX: &str = "ferrishot:preview:";

#[derive(Debug, Clone)]
pub struct CachedScreenshot {
    pub bytes: Vec<u8>,
    pub content_type: String,
    pub browser: String,
    pub created_at: Instant,
}

#[derive(Clone)]
pub struct ScreenshotCache {
    ttl: Duration,
    entries: Arc<RwLock<HashMap<String, CachedScreenshot>>>,
    in_flight: Arc<RwLock<HashSet<String>>>,
    redis: Option<ConnectionManager>,
}

impl ScreenshotCache {
    /// Creates an in-memory cache (used in tests or when Redis is not configured).
    pub fn new(ttl: Duration) -> Self {
        Self {
            ttl,
            entries: Arc::new(RwLock::new(HashMap::new())),
            in_flight: Arc::new(RwLock::new(HashSet::new())),
            redis: None,
        }
    }

    /// Creates a cache backed by Redis with an in-memory L1 cache.
    /// Falls back to in-memory only if Redis connection cannot be established.
    pub async fn with_redis(ttl: Duration, redis_url: Option<&str>) -> Self {
        let redis = match redis_url.map(str::trim).filter(|s| !s.is_empty()) {
            Some(url) => match redis::Client::open(url) {
                Ok(client) => match ConnectionManager::new(client).await {
                    Ok(mgr) => {
                        tracing::info!("connected to Redis preview cache");
                        Some(mgr)
                    }
                    Err(err) => {
                        tracing::warn!(error = %err, "failed to connect to Redis; using in-memory cache");
                        None
                    }
                },
                Err(err) => {
                    tracing::warn!(error = %err, "invalid Redis URL; using in-memory cache");
                    None
                }
            },
            None => None,
        };

        Self {
            ttl,
            entries: Arc::new(RwLock::new(HashMap::new())),
            in_flight: Arc::new(RwLock::new(HashSet::new())),
            redis,
        }
    }

    pub fn is_redis_enabled(&self) -> bool {
        self.redis.is_some()
    }

    pub async fn get(&self, key: &str) -> Option<CachedScreenshot> {
        {
            let guard = self.entries.read().await;
            if let Some(entry) = guard.get(key) {
                if entry.created_at.elapsed() < self.ttl {
                    return Some(entry.clone());
                }
            }
        }

        if let Some(mut conn) = self.redis.clone() {
            let redis_key = format!("{REDIS_KEY_PREFIX}{key}");
            match redis::cmd("GET")
                .arg(&redis_key)
                .query_async::<Option<Vec<u8>>>(&mut conn)
                .await
            {
                Ok(Some(payload)) => {
                    if let Some(entry) = decode_redis_payload(&payload) {
                        self.put_memory(key.to_string(), entry.clone()).await;
                        return Some(entry);
                    }
                }
                Ok(None) => {}
                Err(err) => {
                    tracing::warn!(error = %err, key = %redis_key, "Redis GET failed");
                }
            }
        }

        None
    }

    pub async fn put(
        &self,
        key: String,
        bytes: Vec<u8>,
        content_type: &str,
        browser: &str,
    ) {
        let entry = CachedScreenshot {
            bytes: bytes.clone(),
            content_type: content_type.to_string(),
            browser: browser.to_string(),
            created_at: Instant::now(),
        };
        self.put_memory(key.clone(), entry).await;

        if let Some(mut conn) = self.redis.clone() {
            let redis_key = format!("{REDIS_KEY_PREFIX}{key}");
            let payload = encode_redis_payload(content_type, browser, &bytes);
            let ttl_secs = self.ttl.as_secs().max(1);
            if let Err(err) = redis::cmd("SET")
                .arg(&redis_key)
                .arg(payload)
                .arg("EX")
                .arg(ttl_secs)
                .query_async::<()>(&mut conn)
                .await
            {
                tracing::warn!(error = %err, key = %redis_key, "Redis SET failed");
            }
        }
    }

    async fn put_memory(&self, key: String, entry: CachedScreenshot) {
        let mut guard = self.entries.write().await;
        if guard.len() > 256 {
            guard.retain(|_, v| v.created_at.elapsed() < self.ttl);
        }
        guard.insert(key, entry);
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

fn encode_redis_payload(content_type: &str, browser: &str, bytes: &[u8]) -> Vec<u8> {
    let header = format!("{content_type}|{browser}\n");
    let mut payload = Vec::with_capacity(header.len() + bytes.len());
    payload.extend_from_slice(header.as_bytes());
    payload.extend_from_slice(bytes);
    payload
}

fn decode_redis_payload(payload: &[u8]) -> Option<CachedScreenshot> {
    let newline_pos = payload.iter().position(|&b| b == b'\n')?;
    let header = std::str::from_utf8(&payload[..newline_pos]).ok()?;
    let (content_type, browser) = header.split_once('|')?;
    let bytes = payload[newline_pos + 1..].to_vec();
    Some(CachedScreenshot {
        bytes,
        content_type: content_type.to_string(),
        browser: browser.to_string(),
        created_at: Instant::now(),
    })
}
