//! Bounded in-memory JSON response cache with weak/strong `ETag` (`304 Not Modified`) support.
//!
//! Designed specifically for single-node deployments under tight RAM budgets:
//! total cached payload bytes never exceed `MAX_CACHE_BYTES` (8 MiB), entry
//! count never exceeds `MAX_ENTRIES` (2,048), and individual payloads over
//! `MAX_SINGLE_ENTRY_BYTES` (512 KiB) bypass caching so one large response
//! never evicts the warm working set.

use std::collections::HashMap;
use std::sync::{Arc, RwLock};
use std::time::{Duration, Instant};

use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use serde::Serialize;
use uuid::Uuid;

use super::crypto::sha256_hex;
use super::error::{AppError, AppResult};

pub const MAX_CACHE_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_ENTRIES: usize = 2_048;
pub const MAX_SINGLE_ENTRY_BYTES: usize = 512 * 1024;
pub const MAX_KEY_BYTES: usize = 256;
pub const MAX_ENTRIES_PER_COMPANY: usize = 256;

#[derive(Clone)]
pub struct CachedJsonEntry {
    pub body: Bytes,
    pub etag: HeaderValue,
    expires_at: Instant,
    company_id: Option<Uuid>,
    namespace: &'static str,
}

impl CachedJsonEntry {
    fn from_vec(
        bytes: Vec<u8>,
        expires_at: Instant,
        company_id: Option<Uuid>,
        namespace: &'static str,
    ) -> AppResult<Self> {
        let digest = sha256_hex(&bytes);
        let etag_str = format!("\"{}\"", &digest[..16]);
        let etag = HeaderValue::from_str(&etag_str)
            .map_err(|e| AppError::Internal(format!("Invalid ETag header value: {e}")))?;
        Ok(Self {
            body: Bytes::from(bytes),
            etag,
            expires_at,
            company_id,
            namespace,
        })
    }

    /// Pre-serialize a static process-wide value once for ETag/304 serving.
    pub fn from_static_json<T: Serialize>(value: &T) -> AppResult<Self> {
        let bytes = serde_json::to_vec(value)
            .map_err(|e| AppError::Internal(format!("Cache serialization error: {e}")))?;
        Self::from_vec(
            bytes,
            Instant::now() + Duration::from_secs(86_400 * 365),
            None,
            "static",
        )
    }
}

#[derive(Default)]
struct CacheStore {
    entries: HashMap<String, CachedJsonEntry>,
    total_bytes: usize,
}

impl CacheStore {
    fn entry_bytes(key_len: usize, entry: &CachedJsonEntry) -> usize {
        key_len.saturating_add(entry.body.len())
    }

    fn remove_key(&mut self, key: &str) {
        if let Some(old) = self.entries.remove(key) {
            let old_bytes = Self::entry_bytes(key.len(), &old);
            self.total_bytes = self.total_bytes.saturating_sub(old_bytes);
        }
    }

    fn purge_expired(&mut self, now: Instant) {
        let expired: Vec<String> = self
            .entries
            .iter()
            .filter(|(_, v)| now >= v.expires_at)
            .map(|(k, _)| k.clone())
            .collect();
        for k in expired {
            self.remove_key(&k);
        }
    }

    fn insert(&mut self, key: String, entry: CachedJsonEntry, now: Instant) {
        self.remove_key(&key);
        if key.len() > MAX_KEY_BYTES {
            return;
        }
        let needed = Self::entry_bytes(key.len(), &entry);
        if needed > MAX_SINGLE_ENTRY_BYTES {
            return;
        }
        if let Some(cid) = entry.company_id {
            let mut company_count = self
                .entries
                .values()
                .filter(|v| v.company_id == Some(cid))
                .count();
            if company_count >= MAX_ENTRIES_PER_COMPANY {
                self.purge_expired(now);
                company_count = self
                    .entries
                    .values()
                    .filter(|v| v.company_id == Some(cid))
                    .count();
            }
            while company_count >= MAX_ENTRIES_PER_COMPANY {
                let Some(oldest_company_key) = self
                    .entries
                    .iter()
                    .filter(|(_, v)| v.company_id == Some(cid))
                    .min_by_key(|(_, v)| v.expires_at)
                    .map(|(k, _)| k.clone())
                else {
                    break;
                };
                self.remove_key(&oldest_company_key);
                company_count = company_count.saturating_sub(1);
            }
        }
        if self.total_bytes + needed > MAX_CACHE_BYTES || self.entries.len() >= MAX_ENTRIES {
            self.purge_expired(now);
        }
        while !self.entries.is_empty()
            && (self.total_bytes + needed > MAX_CACHE_BYTES || self.entries.len() >= MAX_ENTRIES)
        {
            let Some(oldest_key) = self
                .entries
                .iter()
                .min_by_key(|(_, v)| v.expires_at)
                .map(|(k, _)| k.clone())
            else {
                break;
            };
            self.remove_key(&oldest_key);
        }
        if self.total_bytes + needed <= MAX_CACHE_BYTES && self.entries.len() < MAX_ENTRIES {
            self.total_bytes += needed;
            self.entries.insert(key, entry);
        }
    }
}

#[derive(Clone, Default)]
pub struct ResponseCache(Arc<RwLock<CacheStore>>);

impl ResponseCache {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn get(&self, key: &str) -> Option<CachedJsonEntry> {
        let guard = self.0.read().unwrap_or_else(|e| e.into_inner());
        let entry = guard.entries.get(key)?;
        if Instant::now() >= entry.expires_at {
            return None;
        }
        Some(entry.clone())
    }

    pub fn put_json<T: Serialize>(
        &self,
        key: String,
        company_id: Option<Uuid>,
        namespace: &'static str,
        value: &T,
        ttl: Duration,
    ) -> AppResult<CachedJsonEntry> {
        let bytes = serde_json::to_vec(value)
            .map_err(|e| AppError::Internal(format!("Cache serialization error: {e}")))?;
        let now = Instant::now();
        let entry = CachedJsonEntry::from_vec(bytes, now + ttl, company_id, namespace)?;
        if key.len() <= MAX_KEY_BYTES
            && key.len().saturating_add(entry.body.len()) <= MAX_SINGLE_ENTRY_BYTES
            && ttl > Duration::ZERO
        {
            let mut guard = self.0.write().unwrap_or_else(|e| e.into_inner());
            guard.insert(key, entry.clone(), now);
        }
        Ok(entry)
    }

    pub fn invalidate_namespace(&self, company_id: Option<Uuid>, namespace: &'static str) {
        let mut guard = self.0.write().unwrap_or_else(|e| e.into_inner());
        let keys: Vec<String> = guard
            .entries
            .iter()
            .filter(|(_, v)| v.namespace == namespace && v.company_id == company_id)
            .map(|(k, _)| k.clone())
            .collect();
        for k in keys {
            guard.remove_key(&k);
        }
    }

    pub fn invalidate_all_in_namespace(&self, namespace: &'static str) {
        let mut guard = self.0.write().unwrap_or_else(|e| e.into_inner());
        let keys: Vec<String> = guard
            .entries
            .iter()
            .filter(|(_, v)| v.namespace == namespace)
            .map(|(k, _)| k.clone())
            .collect();
        for k in keys {
            guard.remove_key(&k);
        }
    }

    pub fn invalidate_company(&self, company_id: Uuid) {
        let mut guard = self.0.write().unwrap_or_else(|e| e.into_inner());
        let keys: Vec<String> = guard
            .entries
            .iter()
            .filter(|(_, v)| v.company_id == Some(company_id))
            .map(|(k, _)| k.clone())
            .collect();
        for k in keys {
            guard.remove_key(&k);
        }
    }

    pub fn clear(&self) {
        let mut guard = self.0.write().unwrap_or_else(|e| e.into_inner());
        guard.entries.clear();
        guard.total_bytes = 0;
    }

    pub fn stats(&self) -> (usize, usize) {
        let guard = self.0.read().unwrap_or_else(|e| e.into_inner());
        (guard.entries.len(), guard.total_bytes)
    }
}

fn etag_matches(req_headers: &HeaderMap, current: &HeaderValue) -> bool {
    let Some(raw) = req_headers
        .get(header::IF_NONE_MATCH)
        .and_then(|v| v.to_str().ok())
    else {
        return false;
    };
    let Ok(current_str) = current.to_str() else {
        return false;
    };
    let normalized_current = current_str
        .trim()
        .strip_prefix("W/")
        .unwrap_or(current_str.trim());
    raw.split(',').any(|candidate| {
        let trimmed = candidate.trim();
        trimmed == "*" || trimmed.strip_prefix("W/").unwrap_or(trimmed) == normalized_current
    })
}

/// Serve a cached JSON payload with `ETag` and `304 Not Modified` handling.
///
/// Uses `private, no-cache` (never `no-store` / `no-transform`) so browsers
/// retain the `ETag` and send `If-None-Match` while still revalidating every read.
pub fn cached_json_response(
    req_headers: &HeaderMap,
    entry: &CachedJsonEntry,
    cache_control: &'static str,
) -> Response {
    if etag_matches(req_headers, &entry.etag) {
        return (
            StatusCode::NOT_MODIFIED,
            [
                (header::ETAG, entry.etag.clone()),
                (
                    header::CACHE_CONTROL,
                    HeaderValue::from_static(cache_control),
                ),
                (header::VARY, HeaderValue::from_static("Authorization")),
            ],
        )
            .into_response();
    }

    Response::builder()
        .status(StatusCode::OK)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::ETAG, entry.etag.clone())
        .header(header::CACHE_CONTROL, cache_control)
        .header(header::VARY, "Authorization")
        .body(Body::from(entry.body.clone()))
        .unwrap_or_else(|_| StatusCode::INTERNAL_SERVER_ERROR.into_response())
}
