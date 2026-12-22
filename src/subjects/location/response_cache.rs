//! Cache decoded `GeoNames` replies in memory and in the shared TTL directory.
//!
//! A disk hit never renews a record. Only a successful write starts a local
//! monotonic timer, so a failed write cannot leave a memory-only success.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use super::{GeonamesReply, TransportError, cache_store_name, should_cache_response};
use crate::foundation::error::{KerykeionError, Result};

/// Ignore records written with a different JSON layout.
const CACHE_RECORD_VERSION: u32 = 1;

/// Convert whole days to elapsed time, independently of local civil time.
fn lifetime(days: u32) -> Duration {
    Duration::from_secs(u64::from(days) * 86_400)
}

/// Return whole Unix seconds, clamping a pre-epoch clock to zero.
fn now_unix_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// Use the existing FNV-1a filename, never a username or a process-local hash.
fn entry_path(store: &Path, key: &str) -> PathBuf {
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in key.bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    store.join(format!("{hash:016x}.json"))
}

/// Versioned record shared by clients and processes, in wire order.
#[derive(Serialize, Deserialize)]
struct CacheRecord {
    /// Layout used by the writer.
    version: u32,
    /// Complete request identity, checked on read to reject hash collisions.
    key: String,
    /// Wall-clock time at insertion, in whole Unix seconds.
    written_unix: u64,
    /// Lifetime assigned by the writer in whole days, never extended on read.
    ttl_days: u32,
    /// Decoded response including any stable negative status.
    body: Value,
}

/// Treat missing, unreadable, malformed or foreign records as misses. Only
/// expired records with a matching identity are removed, on a best-effort basis.
fn read_store_entry(store: &Path, key: &str, now: u64) -> Option<Value> {
    let path = entry_path(store, key);
    let bytes = std::fs::read(&path).ok()?;
    let record: CacheRecord = serde_json::from_slice(&bytes).ok()?;
    if record.version != CACHE_RECORD_VERSION || record.key != key || record.ttl_days == 0 {
        return None;
    }
    let expiry = record
        .written_unix
        .saturating_add(lifetime(record.ttl_days).as_secs());
    if expiry <= now {
        let _ = std::fs::remove_file(&path);
        return None;
    }
    Some(record.body)
}

/// Hold one client's recent responses and the shared location selected at construction.
#[derive(Debug)]
pub(super) struct ResponseCache {
    /// Directory segregated by configured lifetime.
    store: PathBuf,
    /// Lifetime of newly written replies in whole days; zero disables writes.
    ttl_days: u32,
    /// Locally written replies and the monotonic time each write completed.
    memory: HashMap<String, (Instant, Value)>,
}

impl ResponseCache {
    /// Select a store without reading or creating files.
    pub(super) fn new(base: &Path, ttl_days: u32) -> Self {
        Self {
            store: cache_store_name(base, ttl_days),
            ttl_days,
            memory: HashMap::new(),
        }
    }

    /// Return the TTL-specific directory, even before the first write.
    pub(super) fn store_name(&self) -> &Path {
        &self.store
    }

    /// Read memory first, then check for a live record from any client.
    fn cached(&mut self, key: &str) -> Option<Value> {
        if let Some((written, body)) = self.memory.get(key) {
            if written.elapsed() < lifetime(self.ttl_days) {
                return Some(body.clone());
            }
            self.memory.remove(key);
        }
        read_store_entry(&self.store, key, now_unix_secs())
    }

    /// Fetch only on a miss. Both endpoints apply the same status filter and
    /// report a cache hit only when no transport call was necessary.
    ///
    /// # Errors
    ///
    /// Transport failures become network errors. A failed write propagates
    /// its I/O error instead of returning an uncommitted reply.
    pub(super) fn reply(
        &mut self,
        key: String,
        fetch: impl FnOnce() -> std::result::Result<Value, TransportError>,
    ) -> Result<GeonamesReply> {
        if let Some(payload) = self.cached(&key) {
            return Ok(GeonamesReply {
                payload,
                from_cache: true,
            });
        }
        let payload = fetch().map_err(|error| KerykeionError::NetworkError(error.to_string()))?;
        if self.ttl_days != 0 && should_cache_response(&payload) {
            self.store_reply(key, &payload)?;
        }
        Ok(GeonamesReply {
            payload,
            from_cache: false,
        })
    }

    /// Persist an admitted reply before making it visible in memory. Move the
    /// record's key and body into the map rather than cloning both again.
    ///
    /// # Errors
    ///
    /// Returns an I/O error with its path and cause if directory creation,
    /// JSON encoding or the write fails.
    fn store_reply(&mut self, key: String, body: &Value) -> Result<()> {
        std::fs::create_dir_all(&self.store).map_err(|error| {
            KerykeionError::from_io(
                self.store.display().to_string(),
                format!("cannot create GeoNames cache store: {error}"),
                error,
            )
        })?;
        let record = CacheRecord {
            version: CACHE_RECORD_VERSION,
            key,
            written_unix: now_unix_secs(),
            ttl_days: self.ttl_days,
            body: body.clone(),
        };
        let bytes = serde_json::to_vec(&record).map_err(|error| {
            KerykeionError::io_with_source(
                self.store.display().to_string(),
                format!("cannot encode GeoNames cache entry: {error}"),
                std::io::ErrorKind::InvalidData,
                error,
            )
        })?;
        let path = entry_path(&self.store, &record.key);
        std::fs::write(&path, bytes).map_err(|error| {
            KerykeionError::from_io(
                path.display().to_string(),
                format!("cannot write GeoNames cache entry: {error}"),
                error,
            )
        })?;
        self.memory
            .insert(record.key, (Instant::now(), record.body));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    //! Read historical bytes directly so a matching change to both reader and
    //! writer cannot hide a filename or record-layout regression.

    use super::*;

    /// A one-day record is live through the preceding second only. A key
    /// collision is a miss, not permission to evict another request's data.
    #[test]
    fn shared_record_expires_at_the_exact_second() -> std::io::Result<()> {
        let store = super::super::tests::temp_store_base();
        std::fs::create_dir(&store)?;
        let path = store.join("a430d84680aabd0b.json"); // FNV-1a of "hello"
        std::fs::write(
            &path,
            br#"{"version":1,"key":"other","written_unix":10,"ttl_days":1,"body":true}"#,
        )?;
        assert_eq!(read_store_entry(&store, "hello", 86_410), None);
        assert!(path.exists());
        std::fs::write(
            &path,
            br#"{"version":1,"key":"hello","written_unix":10,"ttl_days":1,"body":true}"#,
        )?;
        assert_eq!(
            read_store_entry(&store, "hello", 86_409),
            Some(Value::Bool(true))
        );
        assert_eq!(read_store_entry(&store, "hello", 86_410), None);
        assert!(!path.exists());
        std::fs::remove_dir(store)
    }
}
