use serde::Serialize;
use sqlx::SqlitePool;
use std::collections::{HashMap, HashSet};
use std::path::{Component, Path, PathBuf};
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::watch;

use crate::database::{
    apply_backfill_batch, delete_derivative_by_id, flush_derivative_touches,
    get_asset_for_derivative, get_cache_cap_bytes, get_cache_used_bytes, get_derivative,
    list_derivatives_needing_backfill, list_eviction_candidates, mark_asset_error, now_ms,
    reconcile_decoder_signature_and_reset_errors, upsert_derivative, DerivativeRow,
};
use crate::domain::{AssetId, AssetStatus, CatalogueError, FileStatus, RootStatus};
use crate::filesystem::blob_to_native;
use crate::image_pipeline::queue::GenerationQueue;
use crate::image_pipeline::{
    DerivativeGenError, DerivativeKind, ImageProcessor, ThumbnailGenOptions, PROCESSOR_VERSION,
};
use crate::metadata::{
    looks_like_jpeg, RawPreviewError, RawPreviewExtractor, SystemRawPreviewExtractor,
    MAX_RAW_PREVIEW_BYTES,
};
use crate::scanner::is_raw_extension;

// Shipped worker count from A2(k) benchmark on 2-6 MB JPEGs (V1: 1w=37.55/s, 2w=74.48/s, 4w=133.89/s;
// smallest count >= 90% of best 133.89/s is 4).
pub const GENERATION_CONCURRENCY_LIMIT: usize = 4;
pub const GENERATION_TIMEOUT: Duration = Duration::from_secs(30);
pub const TOUCH_FLUSH_INTERVAL: Duration = Duration::from_secs(30);
pub const EVICTION_THROTTLE: Duration = Duration::from_secs(10);
pub const EVICTION_RECENT_USE_GRACE_MS: i64 = 60_000;
const BACKFILL_BATCH_SIZE: i64 = 500;
const EVICTION_BATCH_SIZE: i64 = 200;

/// HTTP-level outcome for `asset-thumb` protocol error cases (always empty body).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ProtocolError {
    NotFound,
    ServiceUnavailable,
}

impl ProtocolError {
    pub fn status_code(self) -> http::StatusCode {
        match self {
            Self::NotFound => http::StatusCode::NOT_FOUND,
            Self::ServiceUnavailable => http::StatusCode::SERVICE_UNAVAILABLE,
        }
    }
}

/// Builds the freshness fingerprint string from the primary `files` row (TASK-2A i).
pub fn build_source_fingerprint(
    size_bytes: i64,
    modified_at_ms: i64,
    file_identity: Option<&str>,
) -> String {
    format!(
        "{}:{}:{}",
        size_bytes,
        modified_at_ms,
        file_identity.unwrap_or("-")
    )
}

/// Computes the canonical `/` relative cache path below `app_cache_dir()` (TASK-2A g).
/// Caller must ensure `asset_id` has already been validated as a UUID string.
pub fn cache_relative_path(asset_id: &AssetId, kind: DerivativeKind) -> String {
    let id_str = asset_id.as_str();
    let prefix = &id_str[..2];
    format!(
        "derivatives/{}/{}/{}.{}",
        kind.as_str(),
        prefix,
        id_str,
        kind.extension()
    )
}

/// Joins a `/` relative cache path onto `cache_dir` cleanly on both macOS and Windows.
pub fn resolve_cache_path(cache_dir: &Path, rel_path: &str) -> PathBuf {
    let mut path = cache_dir.to_path_buf();
    for segment in rel_path.split('/') {
        path.push(segment);
    }
    path
}

/// Validates that `cache_relative_path` is strictly a relative `/` path inside `derivatives/`
/// with no `..`, `.`, root/drive prefix, backslash, NUL byte, or empty segments (TASK-2B B q).
pub fn validate_derivative_relative_path(rel_path: &str) -> bool {
    if rel_path.is_empty()
        || rel_path.contains('\\')
        || rel_path.contains('\0')
        || rel_path.contains(':')
        || rel_path.starts_with('/')
        || rel_path.ends_with('/')
    {
        return false;
    }

    let mut segments = rel_path.split('/');
    let Some(first) = segments.next() else {
        return false;
    };
    if first != "derivatives" {
        return false;
    }

    let mut rest_count = 0usize;
    for seg in segments {
        if seg.is_empty() || seg == "." || seg == ".." {
            return false;
        }
        rest_count += 1;
    }
    if rest_count == 0 {
        return false;
    }

    Path::new(rel_path)
        .components()
        .all(|c| matches!(c, Component::Normal(_)))
}

/// Validates and parses an incoming `asset-thumb` URI scheme request (TASK-2A l).
///
/// Touches neither database nor filesystem. Any malformed method, host, path,
/// traversal attempt, non-UUID id, or unsupported kind returns `400` or `404`.
pub fn parse_asset_thumb_request(
    method: &http::Method,
    uri: &http::Uri,
) -> Result<(AssetId, DerivativeKind), http::StatusCode> {
    if method != http::Method::GET && method != http::Method::HEAD {
        return Err(http::StatusCode::BAD_REQUEST);
    }

    let scheme = uri.scheme_str().unwrap_or("");
    let authority = uri.authority().map(|a| a.as_str());
    let valid_origin = matches!(
        (scheme, authority),
        ("asset-thumb", Some("localhost")) | ("http", Some("asset-thumb.localhost"))
    );
    if !valid_origin {
        return Err(http::StatusCode::BAD_REQUEST);
    }

    let raw_path = uri.path();
    if raw_path.len() > 128
        || raw_path.contains('\\')
        || raw_path.contains('%')
        || raw_path.contains("..")
        || raw_path.contains(':')
        || raw_path.contains('\0')
    {
        return Err(http::StatusCode::BAD_REQUEST);
    }

    let trimmed = raw_path
        .strip_prefix('/')
        .ok_or(http::StatusCode::BAD_REQUEST)?;
    let mut parts = trimmed.split('/');
    let id_str = parts.next().ok_or(http::StatusCode::BAD_REQUEST)?;
    let kind_str = parts.next().ok_or(http::StatusCode::BAD_REQUEST)?;
    if parts.next().is_some() || id_str.is_empty() || kind_str.is_empty() {
        return Err(http::StatusCode::BAD_REQUEST);
    }

    // Require canonical 36-char hyphenated UUID syntax so non-standard UUID forms
    // (braces, URNs, uppercase/hex variants without hyphens) are rejected.
    if id_str.len() != 36
        || !id_str.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-')
        || uuid::Uuid::parse_str(id_str).is_err()
    {
        return Err(http::StatusCode::BAD_REQUEST);
    }

    let kind = DerivativeKind::from_str(kind_str).map_err(|_| http::StatusCode::NOT_FOUND)?;
    Ok((AssetId::from(id_str), kind))
}

fn empty_response(status: http::StatusCode) -> http::Response<Vec<u8>> {
    let mut resp = http::Response::new(Vec::new());
    *resp.status_mut() = status;
    resp
}

fn success_webp_response(bytes: Vec<u8>, is_head: bool) -> http::Response<Vec<u8>> {
    let body = if is_head { Vec::new() } else { bytes };
    let mut resp = http::Response::new(body);
    *resp.status_mut() = http::StatusCode::OK;
    let headers = resp.headers_mut();
    headers.insert(
        http::header::CONTENT_TYPE,
        http::HeaderValue::from_static("image/webp"),
    );
    headers.insert(
        http::header::CACHE_CONTROL,
        http::HeaderValue::from_static("private, max-age=31536000, immutable"),
    );
    headers.insert(
        http::HeaderName::from_static("x-content-type-options"),
        http::HeaderValue::from_static("nosniff"),
    );
    resp
}

type InFlightSender = watch::Sender<Option<Result<Vec<u8>, ProtocolError>>>;
type InFlightReceiver = watch::Receiver<Option<Result<Vec<u8>, ProtocolError>>>;

/// Numeric counters exposed by `get_thumbnail_stats` (TASK-2B A2 j; zero paths or IDs).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ThumbnailStats {
    pub requested: u64,
    pub started: u64,
    pub completed: u64,
    pub dropped: u64,
    pub failed: u64,
    pub queued_now: u64,
    pub queued_max: u64,
}

struct PendingJob {
    tx: InFlightSender,
    orig_path: PathBuf,
    abs_path: PathBuf,
    rel_path: String,
    fingerprint: String,
    file_extension: String,
}

struct SchedulerState {
    queue: GenerationQueue,
    pending: HashMap<(AssetId, DerivativeKind), PendingJob>,
    in_flight: HashMap<(AssetId, DerivativeKind), InFlightSender>,
    active_workers: usize,
    max_workers: usize,
    stats: ThumbnailStats,
    pending_touches: HashMap<String, i64>,
    last_touch_flush_at: Option<Instant>,
    touch_flush_count: u64,
    last_eviction_at: Option<Instant>,
}

/// Summary returned by an eviction pass (useful for diagnostics and tests).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct EvictionReport {
    pub used_bytes_before: i64,
    pub used_bytes_after: i64,
    pub cap_bytes: i64,
    pub evicted_rows: usize,
    pub refused_rows: usize,
    pub skipped_io_errors: usize,
}

struct SchedulerShared {
    pool: SqlitePool,
    cache_dir: PathBuf,
    processor: Arc<dyn ImageProcessor>,
    raw_extractor: Arc<dyn RawPreviewExtractor>,
    raw_extract_locks: Mutex<HashMap<AssetId, Arc<tokio::sync::Mutex<()>>>>,
    state: Mutex<SchedulerState>,
    eviction_lock: tokio::sync::Mutex<()>,
    generation_timeout: Duration,
    processor_version: i64,
    #[cfg(test)]
    test_fail_remove_ids: Mutex<HashSet<String>>,
    #[cfg(test)]
    test_crash_after_first_eviction_step: std::sync::atomic::AtomicBool,
}

/// Coordinates on-demand derivative lookup, single-flight deduplication,
/// priority scheduling with wanted-set drops, bounded workers, timeout handling,
/// and atomic cache writes (TASK-2A f-k, TASK-2B A2 f-k).
pub struct DerivativeService {
    pool: SqlitePool,
    cache_dir: PathBuf,
    shared: Arc<SchedulerShared>,
}

impl DerivativeService {
    pub fn new(pool: SqlitePool, cache_dir: PathBuf, processor: Arc<dyn ImageProcessor>) -> Self {
        Self::new_with_workers(
            pool,
            cache_dir,
            processor,
            GENERATION_TIMEOUT,
            PROCESSOR_VERSION,
            GENERATION_CONCURRENCY_LIMIT,
        )
    }

    #[cfg(test)]
    pub fn new_with_config(
        pool: SqlitePool,
        cache_dir: PathBuf,
        processor: Arc<dyn ImageProcessor>,
        generation_timeout: Duration,
        processor_version: i64,
    ) -> Self {
        Self::new_with_workers(
            pool,
            cache_dir,
            processor,
            generation_timeout,
            processor_version,
            GENERATION_CONCURRENCY_LIMIT,
        )
    }

    pub fn new_with_workers(
        pool: SqlitePool,
        cache_dir: PathBuf,
        processor: Arc<dyn ImageProcessor>,
        generation_timeout: Duration,
        processor_version: i64,
        max_workers: usize,
    ) -> Self {
        Self::new_with_extractors(
            pool,
            cache_dir,
            processor,
            Arc::new(SystemRawPreviewExtractor),
            generation_timeout,
            processor_version,
            max_workers,
        )
    }

    pub fn new_with_extractors(
        pool: SqlitePool,
        cache_dir: PathBuf,
        processor: Arc<dyn ImageProcessor>,
        raw_extractor: Arc<dyn RawPreviewExtractor>,
        generation_timeout: Duration,
        processor_version: i64,
        max_workers: usize,
    ) -> Self {
        let shared = Arc::new(SchedulerShared {
            pool: pool.clone(),
            cache_dir: cache_dir.clone(),
            processor,
            raw_extractor,
            raw_extract_locks: Mutex::new(HashMap::new()),
            state: Mutex::new(SchedulerState {
                queue: GenerationQueue::new(),
                pending: HashMap::new(),
                in_flight: HashMap::new(),
                active_workers: 0,
                max_workers: max_workers.max(1),
                stats: ThumbnailStats::default(),
                pending_touches: HashMap::new(),
                last_touch_flush_at: Some(Instant::now()),
                touch_flush_count: 0,
                last_eviction_at: None,
            }),
            eviction_lock: tokio::sync::Mutex::new(()),
            generation_timeout,
            processor_version,
            #[cfg(test)]
            test_fail_remove_ids: Mutex::new(HashSet::new()),
            #[cfg(test)]
            test_crash_after_first_eviction_step: std::sync::atomic::AtomicBool::new(false),
        });
        Self {
            pool,
            cache_dir,
            shared,
        }
    }

    #[cfg(test)]
    pub fn available_permits(&self) -> usize {
        let guard = self
            .shared
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        guard.max_workers.saturating_sub(guard.active_workers)
    }

    #[cfg(test)]
    pub fn in_flight_len(&self) -> usize {
        self.shared
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .in_flight
            .len()
    }

    #[cfg(test)]
    pub fn touch_flush_count(&self) -> u64 {
        self.shared
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .touch_flush_count
    }

    #[cfg(test)]
    pub fn set_fail_remove_for_id(&self, id: &str, fail: bool) {
        let mut guard = self
            .shared
            .test_fail_remove_ids
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if fail {
            guard.insert(id.to_string());
        } else {
            guard.remove(id);
        }
    }

    #[cfg(test)]
    pub fn set_crash_after_first_eviction_step(&self, crash: bool) {
        self.shared
            .test_crash_after_first_eviction_step
            .store(crash, std::sync::atomic::Ordering::SeqCst);
    }
}

fn record_touch_shared(shared: &SchedulerShared, derivative_id: &str, ts_ms: i64) {
    let mut state = shared
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    let entry = state
        .pending_touches
        .entry(derivative_id.to_string())
        .or_insert(ts_ms);
    if ts_ms > *entry {
        *entry = ts_ms;
    }
}

impl DerivativeService {
    /// Records a cache-hit last-use timestamp in memory (never writes SQLite per serve).
    pub fn record_touch(&self, derivative_id: &str, ts_ms: i64) {
        record_touch_shared(&self.shared, derivative_id, ts_ms);
    }

    /// Flushes dirty in-memory `last_used_at_ms` touches in one SQLite transaction.
    pub async fn flush_touches_now(&self) -> Result<usize, CatalogueError> {
        let touches: Vec<(String, i64)> = {
            let mut state = self
                .shared
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            state.last_touch_flush_at = Some(Instant::now());
            if state.pending_touches.is_empty() {
                return Ok(0);
            }
            state.pending_touches.drain().collect()
        };

        let mut conn = match self.pool.acquire().await {
            Ok(c) => c,
            Err(e) => {
                self.restore_pending_touches(touches);
                return Err(CatalogueError::Database(e));
            }
        };

        if let Err(e) = flush_derivative_touches(&mut conn, &touches).await {
            self.restore_pending_touches(touches);
            return Err(e);
        }

        let mut state = self
            .shared
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.touch_flush_count += 1;
        Ok(touches.len())
    }

    fn restore_pending_touches(&self, touches: Vec<(String, i64)>) {
        let mut state = self
            .shared
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for (id, ts_ms) in touches {
            let entry = state.pending_touches.entry(id).or_insert(ts_ms);
            if ts_ms > *entry {
                *entry = ts_ms;
            }
        }
    }

    /// Flushes dirty touches if at least `TOUCH_FLUSH_INTERVAL` (30 s) has elapsed.
    pub async fn flush_touches_if_due(&self) {
        let is_due = {
            let state = self
                .shared
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            !state.pending_touches.is_empty()
                && state
                    .last_touch_flush_at
                    .is_none_or(|t| t.elapsed() >= TOUCH_FLUSH_INTERVAL)
        };
        if is_due {
            let _ = self.flush_touches_now().await;
        }
    }

    /// Backfills `size_bytes = 0` rows in batches of 500 without holding a write transaction
    /// across filesystem `metadata()` calls; drops rows whose cache file is missing (TASK-2B B n).
    pub async fn backfill_derivative_sizes(&self) -> Result<usize, CatalogueError> {
        let mut processed = 0usize;
        loop {
            let batch = {
                let mut conn = self.pool.acquire().await?;
                list_derivatives_needing_backfill(&mut conn, BACKFILL_BATCH_SIZE).await?
            };
            if batch.is_empty() {
                break;
            }
            let batch_len = batch.len();
            let cache_dir = self.cache_dir.clone();

            let (updates, deletes) = tokio::task::spawn_blocking(move || {
                let mut updates = Vec::new();
                let mut deletes = Vec::new();
                for cand in batch {
                    if !validate_derivative_relative_path(&cand.cache_relative_path) {
                        deletes.push(cand.id);
                        continue;
                    }
                    let abs = resolve_cache_path(&cache_dir, &cand.cache_relative_path);
                    match std::fs::metadata(&abs) {
                        Ok(meta) if meta.is_file() && meta.len() > 0 => {
                            let sz = i64::try_from(meta.len()).unwrap_or(i64::MAX);
                            updates.push((cand.id, sz, cand.generated_at_ms));
                        }
                        _ => deletes.push(cand.id),
                    }
                }
                (updates, deletes)
            })
            .await
            .map_err(|_| CatalogueError::InvalidEnum("backfill_join".to_string()))?;

            {
                let mut conn = self.pool.acquire().await?;
                apply_backfill_batch(&mut conn, &updates, &deletes).await?;
            }
            processed += batch_len;
            if batch_len < BACKFILL_BATCH_SIZE as usize {
                break;
            }
        }
        Ok(processed)
    }

    /// Runs an LRU cache eviction pass if `used > cap`, keeping at most `90%` of cap.
    pub async fn evict_if_over_cap(
        &self,
        bypass_throttle: bool,
    ) -> Result<EvictionReport, CatalogueError> {
        let ts = now_ms().unwrap_or(0);
        self.evict_if_over_cap_at(bypass_throttle, ts).await
    }

    /// Runs an LRU cache eviction pass evaluated at explicit `now_ms` (testable without clocks).
    pub async fn evict_if_over_cap_at(
        &self,
        bypass_throttle: bool,
        now_ms: i64,
    ) -> Result<EvictionReport, CatalogueError> {
        evict_if_over_cap_shared(&self.shared, bypass_throttle, now_ms).await
    }

    /// Updates the in-memory wanted set and immediately drops unstarted `thumb_grid` items
    /// that arrived before this set and are no longer in it (503 to waiters).
    pub fn set_wanted_thumbnails(&self, seq: u64, ids: Vec<AssetId>) {
        let mut dropped_senders = Vec::new();
        {
            let mut state = self
                .shared
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            let res = state.queue.apply_wanted(seq, &ids);
            if !res.applied {
                return;
            }
            for key in res.dropped {
                state.pending.remove(&key);
                if let Some(tx) = state.in_flight.remove(&key) {
                    dropped_senders.push(tx);
                }
                state.stats.dropped += 1;
            }
            state.stats.queued_now = state.queue.len() as u64;
        }

        // Notify dropped waiters outside the scheduler lock.
        for tx in dropped_senders {
            let _ = tx.send(Some(Err(ProtocolError::ServiceUnavailable)));
        }
    }

    /// Returns a snapshot of thumbnail queue counters (numbers only).
    pub fn get_thumbnail_stats(&self) -> ThumbnailStats {
        let state = self
            .shared
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let mut stats = state.stats;
        stats.queued_now = state.queue.len() as u64;
        stats
    }

    pub async fn get_or_generate(
        &self,
        asset_id: &AssetId,
        kind: DerivativeKind,
    ) -> Result<Vec<u8>, ProtocolError> {
        // 1. Inspect catalogue state and existing derivative metadata.
        let (src_opt, deriv_opt) = {
            let mut conn = self
                .pool
                .acquire()
                .await
                .map_err(|_| ProtocolError::ServiceUnavailable)?;
            let src = get_asset_for_derivative(&mut conn, asset_id)
                .await
                .map_err(|_| ProtocolError::NotFound)?;
            let deriv = get_derivative(&mut conn, asset_id, kind.as_str())
                .await
                .map_err(|_| ProtocolError::NotFound)?;
            (src, deriv)
        };

        let Some(src) = src_opt else {
            return Err(ProtocolError::NotFound);
        };

        if matches!(
            src.asset_status,
            AssetStatus::Missing | AssetStatus::Unsupported
        ) || src.file_status == FileStatus::Missing
            || src.root_status == RootStatus::Removed
        {
            return Err(ProtocolError::NotFound);
        }

        // Do not retry decoding an asset marked `error` until a scan sees a fingerprint change.
        if src.asset_status == AssetStatus::Error {
            return Err(ProtocolError::NotFound);
        }

        let fingerprint = build_source_fingerprint(
            src.file_size_bytes,
            src.file_modified_at_ms,
            src.file_identity.as_deref(),
        );

        let rel_path = cache_relative_path(asset_id, kind);
        let abs_path = resolve_cache_path(&self.cache_dir, &rel_path);

        // 2. Serve a fresh cached derivative even when the root is offline (TASK-2A j).
        if let Some(row) = deriv_opt {
            if row.source_fingerprint == fingerprint
                && row.processor_version == self.shared.processor_version
            {
                if let Ok(bytes) = tokio::fs::read(&abs_path).await {
                    if !bytes.is_empty() {
                        self.record_touch(&row.id, now_ms().unwrap_or(0));
                        return Ok(bytes);
                    }
                }
            }
        }

        // 3. Do not attempt disk reads or mark errors when the root is not Active.
        if src.root_status != RootStatus::Active || src.file_status == FileStatus::Inaccessible {
            return Err(ProtocolError::NotFound);
        }

        let orig_path =
            blob_to_native(&src.root_path_native).join(blob_to_native(&src.file_rel_path_native));

        // 4. Single-flight deduplication and priority queue scheduling per (asset_id, kind).
        let key = (asset_id.clone(), kind);
        let (tx_for_guard, rx) = {
            let mut state = self
                .shared
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(existing_tx) = state.in_flight.get(&key) {
                (existing_tx.clone(), existing_tx.subscribe())
            } else {
                let (tx, rx) = watch::channel(None);
                state.in_flight.insert(key.clone(), tx.clone());
                state.pending.insert(
                    key.clone(),
                    PendingJob {
                        tx: tx.clone(),
                        orig_path,
                        abs_path,
                        rel_path,
                        fingerprint,
                        file_extension: src.file_extension,
                    },
                );
                state.queue.enqueue(key.clone());
                state.stats.requested += 1;
                let qlen = state.queue.len() as u64;
                state.stats.queued_now = qlen;
                state.stats.queued_max = state.stats.queued_max.max(qlen);
                let runtime = tokio::runtime::Handle::current();
                try_dispatch_locked(&self.shared, &mut state, &runtime);
                (tx, rx)
            }
        };

        // If every waiter drops while the key is still queued (unstarted), drop it cleanly (R12).
        struct WaiterDropGuard {
            shared: Arc<SchedulerShared>,
            key: (AssetId, DerivativeKind),
            tx: InFlightSender,
            rx: Option<InFlightReceiver>,
        }
        impl Drop for WaiterDropGuard {
            fn drop(&mut self) {
                // Drop `rx` first so `tx.receiver_count()` reflects remaining waiters accurately.
                drop(self.rx.take());
                if self.tx.receiver_count() == 0 {
                    let mut state = self
                        .shared
                        .state
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    if let Some(pending) = state.pending.get(&self.key) {
                        if pending.tx.same_channel(&self.tx) {
                            state.queue.remove(&self.key);
                            state.pending.remove(&self.key);
                            if state
                                .in_flight
                                .get(&self.key)
                                .is_some_and(|cur| cur.same_channel(&self.tx))
                            {
                                state.in_flight.remove(&self.key);
                            }
                            state.stats.queued_now = state.queue.len() as u64;
                        }
                    }
                }
            }
        }

        let mut waiter = WaiterDropGuard {
            shared: Arc::clone(&self.shared),
            key,
            tx: tx_for_guard,
            rx: Some(rx),
        };

        let Some(rx_ref) = waiter.rx.as_mut() else {
            return Err(ProtocolError::NotFound);
        };
        let waited = rx_ref.wait_for(|opt| opt.is_some()).await;
        match waited {
            Ok(ref_val) => ref_val
                .as_ref()
                .cloned()
                .unwrap_or(Err(ProtocolError::NotFound)),
            Err(_) => Err(ProtocolError::NotFound),
        }
    }
}

fn try_dispatch_locked(
    shared: &Arc<SchedulerShared>,
    state: &mut SchedulerState,
    runtime: &tokio::runtime::Handle,
) {
    while state.active_workers < state.max_workers {
        let Some(key) = state.queue.next() else {
            break;
        };
        state.stats.queued_now = state.queue.len() as u64;

        let Some(job) = state.pending.remove(&key) else {
            continue;
        };

        if job.tx.receiver_count() == 0 {
            if state
                .in_flight
                .get(&key)
                .is_some_and(|cur| cur.same_channel(&job.tx))
            {
                state.in_flight.remove(&key);
            }
            continue;
        }

        state.active_workers += 1;
        state.stats.started += 1;
        runtime.spawn(run_dispatched_job(
            Arc::clone(shared),
            key,
            job,
            runtime.clone(),
        ));
    }
}

struct ActiveSlotGuard {
    shared: Arc<SchedulerShared>,
    runtime: tokio::runtime::Handle,
    released: bool,
}

impl ActiveSlotGuard {
    fn release_inner(&mut self) {
        if self.released {
            return;
        }
        self.released = true;
        let mut state = self
            .shared
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.active_workers = state.active_workers.saturating_sub(1);
        try_dispatch_locked(&self.shared, &mut state, &self.runtime);
    }
}

impl Drop for ActiveSlotGuard {
    fn drop(&mut self) {
        self.release_inner();
    }
}

async fn run_dispatched_job(
    shared: Arc<SchedulerShared>,
    key: (AssetId, DerivativeKind),
    job: PendingJob,
    runtime: tokio::runtime::Handle,
) {
    let slot_guard = ActiveSlotGuard {
        shared: Arc::clone(&shared),
        runtime,
        released: false,
    };

    let res = execute_generation_job(&shared, &key, &job, slot_guard).await;
    if let Some(final_res) = res {
        let _ = job.tx.send(Some(final_res));
    }
}

/// Shared R11(a) / D46(a) helper: verifies off-executor that the original file is still
/// openable and that its root and file are still active/accessible in the catalogue.
pub async fn is_original_and_root_still_accessible(
    pool: &SqlitePool,
    asset_id: &AssetId,
    orig_path: &Path,
) -> bool {
    let orig_for_recheck = orig_path.to_path_buf();
    let still_openable =
        tokio::task::spawn_blocking(move || std::fs::File::open(&orig_for_recheck).is_ok())
            .await
            .unwrap_or(false);

    if !still_openable {
        return false;
    }

    if let Ok(mut conn) = pool.acquire().await {
        return matches!(
            get_asset_for_derivative(&mut conn, asset_id).await,
            Ok(Some(src))
                if src.root_status == RootStatus::Active
                    && src.file_status != FileStatus::Inaccessible
                    && src.file_status != FileStatus::Missing
        );
    }
    false
}

async fn mark_asset_error_if_openable(
    shared: &Arc<SchedulerShared>,
    asset_id: &AssetId,
    orig_path: &Path,
) {
    if is_original_and_root_still_accessible(&shared.pool, asset_id, orig_path).await {
        if let Ok(mut conn) = shared.pool.acquire().await {
            let ts = now_ms().unwrap_or(0);
            let _ = mark_asset_error(&mut conn, asset_id, ts).await;
        }
    }
}

fn write_bytes_atomic(abs_path: &Path, bytes: &[u8]) -> Result<(), std::io::Error> {
    use std::io::Write;
    let parent = abs_path
        .parent()
        .ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "missing parent"))?;
    std::fs::create_dir_all(parent)?;
    let tmp_path = parent.join(format!(".tmp-{}.jpg", uuid::Uuid::now_v7()));
    struct TmpCleanup<'a>(&'a Path);
    impl Drop for TmpCleanup<'_> {
        fn drop(&mut self) {
            let _ = std::fs::remove_file(self.0);
        }
    }
    let cleanup = TmpCleanup(&tmp_path);
    let mut f = std::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&tmp_path)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp_path, abs_path)?;
    std::mem::forget(cleanup);
    Ok(())
}

async fn ensure_raw_preview_cached(
    shared: &Arc<SchedulerShared>,
    asset_id: &AssetId,
    orig_path: &Path,
    fingerprint: &str,
    deadline: tokio::time::Instant,
) -> Result<PathBuf, RawPreviewError> {
    let lock = {
        let mut map = shared
            .raw_extract_locks
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        Arc::clone(
            map.entry(asset_id.clone())
                .or_insert_with(|| Arc::new(tokio::sync::Mutex::new(()))),
        )
    };
    let _guard = lock.lock().await;

    let rel_raw = cache_relative_path(asset_id, DerivativeKind::RawPreview);
    let abs_raw = resolve_cache_path(&shared.cache_dir, &rel_raw);

    let existing_row = if let Ok(mut conn) = shared.pool.acquire().await {
        get_derivative(&mut conn, asset_id, DerivativeKind::RawPreview.as_str())
            .await
            .ok()
            .flatten()
    } else {
        None
    };

    if let Some(row) = existing_row {
        if row.source_fingerprint == fingerprint
            && row.processor_version == shared.processor_version
        {
            let check_path = abs_raw.clone();
            let valid_on_disk = tokio::task::spawn_blocking(move || {
                std::fs::read(&check_path)
                    .ok()
                    .is_some_and(|b| looks_like_jpeg(&b))
            })
            .await
            .unwrap_or(false);
            if valid_on_disk {
                record_touch_shared(shared, &row.id, now_ms().unwrap_or(0));
                return Ok(abs_raw);
            }
        }
    }

    let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
    if remaining.is_zero() {
        return Err(RawPreviewError::Timeout);
    }

    let extracted = shared
        .raw_extractor
        .extract_raw_preview(orig_path, remaining)
        .await?;

    if extracted.bytes.len() > MAX_RAW_PREVIEW_BYTES {
        return Err(RawPreviewError::TooLarge);
    }
    if !looks_like_jpeg(&extracted.bytes) {
        return Err(RawPreviewError::NoPreview);
    }

    let bytes_len = extracted.bytes.len();
    let write_path = abs_raw.clone();
    let bytes_to_write = extracted.bytes;
    let write_res =
        tokio::task::spawn_blocking(move || write_bytes_atomic(&write_path, &bytes_to_write))
            .await
            .map_err(|_| RawPreviewError::Failed)?
            .map_err(|_| RawPreviewError::Failed);
    write_res?;

    let ts = now_ms().unwrap_or(0);
    let row = DerivativeRow {
        id: crate::domain::new_id(),
        asset_id: asset_id.clone(),
        kind: DerivativeKind::RawPreview.as_str().to_string(),
        cache_relative_path: rel_raw,
        width: 0,
        height: 0,
        source_fingerprint: fingerprint.to_string(),
        processor_version: shared.processor_version,
        generated_at_ms: ts,
        size_bytes: i64::try_from(bytes_len).unwrap_or(i64::MAX),
        last_used_at_ms: ts,
    };
    if let Ok(mut conn) = shared.pool.acquire().await {
        let _ = upsert_derivative(&mut conn, &row).await;
    }

    Ok(abs_raw)
}

async fn execute_generation_job(
    shared: &Arc<SchedulerShared>,
    key: &(AssetId, DerivativeKind),
    job: &PendingJob,
    slot_guard: ActiveSlotGuard,
) -> Option<Result<Vec<u8>, ProtocolError>> {
    let asset_id = &key.0;
    let kind = key.1;
    let options = kind.options();
    let processor = Arc::clone(&shared.processor);
    let deadline = tokio::time::Instant::now() + shared.generation_timeout;

    let decode_input_path = if is_raw_extension(&job.file_extension) {
        match ensure_raw_preview_cached(
            shared,
            asset_id,
            &job.orig_path,
            &job.fingerprint,
            deadline,
        )
        .await
        {
            Ok(raw_path) => raw_path,
            Err(RawPreviewError::Timeout | RawPreviewError::ExifToolUnavailable) => {
                finalize_in_flight(shared, key, &job.tx, false);
                return Some(Err(ProtocolError::ServiceUnavailable));
            }
            Err(RawPreviewError::TooLarge) => {
                finalize_in_flight(shared, key, &job.tx, false);
                return Some(Err(ProtocolError::NotFound));
            }
            Err(RawPreviewError::NoPreview | RawPreviewError::Failed) => {
                mark_asset_error_if_openable(shared, asset_id, &job.orig_path).await;
                finalize_in_flight(shared, key, &job.tx, false);
                return Some(Err(ProtocolError::NotFound));
            }
        }
    } else {
        job.orig_path.clone()
    };

    let abs_path_for_blocking = job.abs_path.clone();

    // Move `slot_guard` into `spawn_blocking` so on timeout it stays held until the
    // blocking call finishes and immediately frees the worker slot upon return.
    let blocking_handle = tokio::task::spawn_blocking(move || {
        let _held_slot = slot_guard;
        processor.generate_derivative_atomic(&decode_input_path, &abs_path_for_blocking, options)
    });

    let remaining = deadline.saturating_duration_since(tokio::time::Instant::now());
    let timed = tokio::time::timeout(remaining, blocking_handle).await;

    let thumb_res = match timed {
        Err(_elapsed) => {
            // Timeout answers 503 immediately and does NOT mark the asset as `error`.
            {
                let mut state = shared
                    .state
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                if state
                    .in_flight
                    .get(key)
                    .is_some_and(|cur| cur.same_channel(&job.tx))
                {
                    state.in_flight.remove(key);
                }
                state.stats.failed += 1;
            }
            let _ = job.tx.send(Some(Err(ProtocolError::ServiceUnavailable)));
            return None;
        }
        Ok(Err(_join_err)) => {
            finalize_in_flight(shared, key, &job.tx, false);
            return Some(Err(ProtocolError::NotFound));
        }
        Ok(Ok(Err(gen_err))) => {
            match gen_err {
                DerivativeGenError::DecodeFailed => {
                    // R11a / D46a: re-check off-executor that the original is still readable
                    // and the root is still Active before persisting `assets.status = 'error'`.
                    mark_asset_error_if_openable(shared, asset_id, &job.orig_path).await;
                }
                DerivativeGenError::OriginalUnreadable
                | DerivativeGenError::TooManyPixels
                | DerivativeGenError::IoFailed => {}
            }
            finalize_in_flight(shared, key, &job.tx, false);
            return Some(Err(ProtocolError::NotFound));
        }
        Ok(Ok(Ok(res))) => res,
    };

    let bytes = match tokio::fs::read(&job.abs_path).await {
        Ok(b) if !b.is_empty() => b,
        _ => {
            finalize_in_flight(shared, key, &job.tx, false);
            return Some(Err(ProtocolError::NotFound));
        }
    };

    let generated_at = now_ms().unwrap_or(0);
    let size_bytes = i64::try_from(bytes.len()).unwrap_or(i64::MAX);
    let row = DerivativeRow {
        id: crate::domain::new_id(),
        asset_id: asset_id.clone(),
        kind: kind.as_str().to_string(),
        cache_relative_path: job.rel_path.clone(),
        width: i64::from(thumb_res.width),
        height: i64::from(thumb_res.height),
        source_fingerprint: job.fingerprint.clone(),
        processor_version: shared.processor_version,
        generated_at_ms: generated_at,
        size_bytes,
        last_used_at_ms: generated_at,
    };

    if let Ok(mut conn) = shared.pool.acquire().await {
        let _ = upsert_derivative(&mut conn, &row).await;
    }

    finalize_in_flight(shared, key, &job.tx, true);

    // Check throttled eviction in background after generation (at most once per 10 s).
    let should_check_eviction = {
        let state = shared
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state
            .last_eviction_at
            .is_none_or(|t| t.elapsed() >= EVICTION_THROTTLE)
    };
    if should_check_eviction {
        let shared_for_evict = Arc::clone(shared);
        tokio::spawn(async move {
            let ts = now_ms().unwrap_or(0);
            let _ = evict_if_over_cap_shared(&shared_for_evict, false, ts).await;
        });
    }

    Some(Ok(bytes))
}

async fn flush_touches_shared(shared: &Arc<SchedulerShared>) -> Result<usize, CatalogueError> {
    let touches: Vec<(String, i64)> = {
        let mut state = shared
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.last_touch_flush_at = Some(Instant::now());
        if state.pending_touches.is_empty() {
            return Ok(0);
        }
        state.pending_touches.drain().collect()
    };

    let mut conn = match shared.pool.acquire().await {
        Ok(c) => c,
        Err(e) => {
            let mut state = shared
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            for (id, ts_ms) in touches {
                let entry = state.pending_touches.entry(id).or_insert(ts_ms);
                if ts_ms > *entry {
                    *entry = ts_ms;
                }
            }
            return Err(CatalogueError::Database(e));
        }
    };

    if let Err(e) = flush_derivative_touches(&mut conn, &touches).await {
        let mut state = shared
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        for (id, ts_ms) in touches {
            let entry = state.pending_touches.entry(id).or_insert(ts_ms);
            if ts_ms > *entry {
                *entry = ts_ms;
            }
        }
        return Err(e);
    }

    let mut state = shared
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    state.touch_flush_count += 1;
    Ok(touches.len())
}

async fn evict_if_over_cap_shared(
    shared: &Arc<SchedulerShared>,
    bypass_throttle: bool,
    now_ms: i64,
) -> Result<EvictionReport, CatalogueError> {
    let _evict_guard = shared.eviction_lock.lock().await;

    {
        let mut state = shared
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if !bypass_throttle
            && state
                .last_eviction_at
                .is_some_and(|t| t.elapsed() < EVICTION_THROTTLE)
        {
            return Ok(EvictionReport::default());
        }
        state.last_eviction_at = Some(Instant::now());
    }

    let _ = flush_touches_shared(shared).await;

    let (mut used_bytes, cap_bytes) = {
        let mut conn = shared.pool.acquire().await?;
        let used = get_cache_used_bytes(&mut conn).await?;
        let cap = get_cache_cap_bytes(&mut conn).await?;
        (used, cap)
    };

    let mut report = EvictionReport {
        used_bytes_before: used_bytes,
        used_bytes_after: used_bytes,
        cap_bytes,
        ..Default::default()
    };

    if used_bytes <= cap_bytes {
        return Ok(report);
    }

    let target_bytes = (i128::from(cap_bytes) * 9 / 10) as i64;
    let recent_cutoff_ms = now_ms.saturating_sub(EVICTION_RECENT_USE_GRACE_MS);

    let in_flight_keys: HashSet<(AssetId, DerivativeKind)> = {
        let state = shared
            .state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        state.in_flight.keys().cloned().collect()
    };

    let mut after: Option<(i64, String)> = None;
    while used_bytes > target_bytes {
        let candidates = {
            let mut conn = shared.pool.acquire().await?;
            list_eviction_candidates(
                &mut conn,
                recent_cutoff_ms,
                after.as_ref().map(|(ts, id)| (*ts, id.as_str())),
                EVICTION_BATCH_SIZE,
            )
            .await?
        };

        if candidates.is_empty() {
            break;
        }
        let batch_len = candidates.len();

        for cand in candidates {
            after = Some((cand.last_used_at_ms, cand.id.clone()));

            if used_bytes <= target_bytes {
                break;
            }

            if let Ok(kind) = DerivativeKind::from_str(&cand.kind) {
                if in_flight_keys.contains(&(cand.asset_id.clone(), kind)) {
                    continue;
                }
            } else if cand.kind == DerivativeKind::RawPreview.as_str() {
                let locked = {
                    let map = shared
                        .raw_extract_locks
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    map.get(&cand.asset_id)
                        .is_some_and(|m| m.try_lock().is_err())
                };
                if locked {
                    continue;
                }
            }

            if !validate_derivative_relative_path(&cand.cache_relative_path) {
                // Invalid relative path: remove the row without touching the filesystem.
                let mut conn = shared.pool.acquire().await?;
                delete_derivative_by_id(&mut conn, &cand.id).await?;
                used_bytes = used_bytes.saturating_sub(cand.size_bytes);
                report.refused_rows += 1;
                continue;
            }

            let abs_path = resolve_cache_path(&shared.cache_dir, &cand.cache_relative_path);
            #[cfg(test)]
            let simulated_fail = shared
                .test_fail_remove_ids
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .contains(&cand.id);
            #[cfg(not(test))]
            let simulated_fail = false;

            let removed_file = if simulated_fail {
                false
            } else {
                tokio::task::spawn_blocking(move || match std::fs::remove_file(&abs_path) {
                    Ok(()) => true,
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => true,
                    Err(_) => false,
                })
                .await
                .unwrap_or(false)
            };

            if !removed_file {
                report.skipped_io_errors += 1;
                continue;
            }

            #[cfg(test)]
            if shared
                .test_crash_after_first_eviction_step
                .swap(false, std::sync::atomic::Ordering::SeqCst)
            {
                return Err(CatalogueError::InvalidEnum(
                    "simulated_crash_between_file_and_row".to_string(),
                ));
            }

            // Delete DB row strictly AFTER the file has been removed (TASK-2B B q).
            let mut conn = shared.pool.acquire().await?;
            delete_derivative_by_id(&mut conn, &cand.id).await?;
            used_bytes = used_bytes.saturating_sub(cand.size_bytes);
            report.evicted_rows += 1;
        }

        if batch_len < EVICTION_BATCH_SIZE as usize {
            break;
        }
    }

    report.used_bytes_after = {
        let mut conn = shared.pool.acquire().await?;
        get_cache_used_bytes(&mut conn).await?
    };

    Ok(report)
}

fn finalize_in_flight(
    shared: &Arc<SchedulerShared>,
    key: &(AssetId, DerivativeKind),
    tx: &InFlightSender,
    succeeded: bool,
) {
    let mut state = shared
        .state
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner);
    if state
        .in_flight
        .get(key)
        .is_some_and(|cur| cur.same_channel(tx))
    {
        state.in_flight.remove(key);
    }
    if succeeded {
        state.stats.completed += 1;
    } else {
        state.stats.failed += 1;
    }
}

/// Outcome of probing the bundled HEIC fixture at startup (R11b, D46b).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeicProbeOutcome {
    Supported,
    Unsupported,
    Unknown,
}

/// Returns the release-build candidate paths for the bundled HEIC fixture (risk 92).
/// When `resource_dir` is provided (all packaged Tauri builds), contains only `<Resources>/resources/fixtures/`.
pub fn release_heic_fixture_candidates(
    resource_dir: Option<&Path>,
    exe_path: Option<&Path>,
) -> Vec<PathBuf> {
    const NAME: &str = "image_orientation_6.heic";
    let mut out = Vec::new();

    if let Some(dir) = resource_dir {
        out.push(dir.join("resources").join("fixtures").join(NAME));
        return out;
    }

    if let Some(exe) = exe_path {
        if let Some(parent) = exe.parent() {
            if let Some(contents) = parent.parent() {
                out.push(
                    contents
                        .join("Resources")
                        .join("resources")
                        .join("fixtures")
                        .join(NAME),
                );
            }
            out.push(parent.join("resources").join("fixtures").join(NAME));
        }
    }

    out
}

#[cfg(any(debug_assertions, test))]
fn dev_heic_fixture_candidates() -> Vec<PathBuf> {
    const NAME: &str = "image_orientation_6.heic";
    let mut out = Vec::new();

    if let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR") {
        let base = PathBuf::from(manifest_dir);
        out.push(base.join("resources").join("fixtures").join(NAME));
        if let Some(repo_root) = base.parent() {
            out.push(
                repo_root
                    .join("tests")
                    .join("fixtures")
                    .join("generated")
                    .join(NAME),
            );
        }
    }

    let compile_manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    out.push(
        compile_manifest
            .join("resources")
            .join("fixtures")
            .join(NAME),
    );
    if let Some(repo_root) = compile_manifest.parent() {
        out.push(
            repo_root
                .join("tests")
                .join("fixtures")
                .join("generated")
                .join(NAME),
        );
    }

    out.push(
        PathBuf::from("tests")
            .join("fixtures")
            .join("generated")
            .join(NAME),
    );
    out
}

/// Locates the bundled `image_orientation_6.heic` fixture in packaged or dev builds.
pub fn find_bundled_heic_fixture(resource_dir: Option<&Path>) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok();
    for cand in release_heic_fixture_candidates(resource_dir, exe.as_deref()) {
        if cand.is_file() {
            return Some(cand);
        }
    }

    #[cfg(any(debug_assertions, test))]
    {
        dev_heic_fixture_candidates()
            .into_iter()
            .find(|cand| cand.is_file())
    }

    #[cfg(not(any(debug_assertions, test)))]
    None
}

/// Runs a real HEIC decode probe off the Tokio executor into `cache_dir`.
/// Missing fixture or non-decode errors return `Unknown` so they never reset `error` rows.
pub async fn probe_heic_decoder(
    processor: Arc<dyn ImageProcessor>,
    fixture_path: Option<PathBuf>,
    cache_dir: PathBuf,
) -> HeicProbeOutcome {
    let Some(path) = fixture_path else {
        return HeicProbeOutcome::Unknown;
    };
    if !path.is_file() {
        return HeicProbeOutcome::Unknown;
    }

    let probe_res = tokio::task::spawn_blocking(move || {
        if std::fs::create_dir_all(&cache_dir).is_err() {
            return HeicProbeOutcome::Unknown;
        }
        let probe_out = cache_dir.join(format!(".heic-probe-{}.webp", uuid::Uuid::now_v7()));
        let res = processor.generate_derivative_atomic(
            &path,
            &probe_out,
            ThumbnailGenOptions {
                max_edge: 64,
                quality: 80,
            },
        );
        let _ = std::fs::remove_file(&probe_out);
        match res {
            Ok(_) => HeicProbeOutcome::Supported,
            Err(DerivativeGenError::DecodeFailed) => HeicProbeOutcome::Unsupported,
            Err(
                DerivativeGenError::OriginalUnreadable
                | DerivativeGenError::IoFailed
                | DerivativeGenError::TooManyPixels,
            ) => HeicProbeOutcome::Unknown,
        }
    })
    .await;

    probe_res.unwrap_or(HeicProbeOutcome::Unknown)
}

/// Builds the persisted decoder signature from `processor_version` and a known probe outcome.
pub fn decoder_signature_from_probe(
    processor_version: i64,
    outcome: HeicProbeOutcome,
) -> Option<String> {
    match outcome {
        HeicProbeOutcome::Supported => Some(format!("v{processor_version}:heic=1")),
        HeicProbeOutcome::Unsupported => Some(format!("v{processor_version}:heic=0")),
        HeicProbeOutcome::Unknown => None,
    }
}

/// Probes the HEIC decoder off the UI thread and resets `assets.status = 'error'` once
/// whenever the decoder signature is missing or changed (R11b, D46b).
pub async fn startup_reconcile_decoder_signature(
    pool: &SqlitePool,
    processor: Arc<dyn ImageProcessor>,
    fixture_path: Option<PathBuf>,
    cache_dir: PathBuf,
    processor_version: i64,
) -> Result<bool, CatalogueError> {
    let outcome = probe_heic_decoder(processor, fixture_path, cache_dir).await;
    let signature = decoder_signature_from_probe(processor_version, outcome);
    let ts = now_ms().unwrap_or(0);
    reconcile_decoder_signature_and_reset_errors(pool, signature.as_deref(), ts).await
}

/// Handles an `asset-thumb` custom protocol request cleanly without Tauri runtime dependencies.
pub async fn handle_protocol_request(
    service: Option<&DerivativeService>,
    method: &http::Method,
    uri: &http::Uri,
) -> http::Response<Vec<u8>> {
    let (asset_id, kind) = match parse_asset_thumb_request(method, uri) {
        Ok(parsed) => parsed,
        Err(status) => return empty_response(status),
    };

    let Some(svc) = service else {
        return empty_response(http::StatusCode::SERVICE_UNAVAILABLE);
    };

    let is_head = method == http::Method::HEAD;
    match svc.get_or_generate(&asset_id, kind).await {
        Ok(bytes) => success_webp_response(bytes, is_head),
        Err(err) => empty_response(err.status_code()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{add_root_with_picker, DialogGuard};
    use crate::database::init_pool;
    use crate::domain::RootId;
    use crate::image_pipeline::vips::VipsImageProcessor;
    use crate::image_pipeline::{ImageProcessorError, ThumbnailGenOptions, ThumbnailResult};
    use crate::library::protected::ProtectedContext;
    use crate::scanner::{scan_root, ScanCancel, ScanOptions};
    use std::sync::atomic::{AtomicUsize, Ordering};
    use tempfile::{tempdir, TempDir};

    struct DerivativeFixture {
        _temp: TempDir,
        pool: SqlitePool,
        cache_dir: PathBuf,
        root_id: RootId,
        root_path: PathBuf,
    }

    fn test_context() -> ProtectedContext {
        if cfg!(windows) {
            ProtectedContext::synthetic_windows(
                &["c:", "appdata", "photos-manager"],
                &["c:", "users", "alice"],
                &["c:", "users"],
                &[&["c:", "windows"]],
            )
        } else {
            ProtectedContext::synthetic_unix(
                &["tmp", "test_app_data"],
                &["users", "alice"],
                &["users"],
                &["volumes"],
                &[&["system"]],
            )
        }
    }

    fn fixtures_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("workspace root")
            .join("tests")
            .join("fixtures")
            .join("generated")
    }

    async fn setup_scanned_fixture(files_to_copy: &[(&str, &str)]) -> DerivativeFixture {
        let temp = tempdir().expect("tempdir");
        let db_path = temp.path().join("catalogue.db");
        let cache_dir = temp.path().join("cache");
        std::fs::create_dir_all(&cache_dir).expect("create cache_dir");

        let pool = init_pool(&db_path).await.expect("init_pool");
        let ctx = test_context();
        let dialog_guard = DialogGuard::default();

        let root_path = temp.path().join("library_root");
        std::fs::create_dir_all(&root_path).expect("create root_path");

        let fixtures = fixtures_dir();
        for (src_name, dst_name) in files_to_copy {
            std::fs::copy(fixtures.join(src_name), root_path.join(dst_name)).expect("copy fixture");
        }

        let target = root_path.clone();
        let add_res = add_root_with_picker(&pool, &ctx, &dialog_guard, None, move || {
            let t = target.clone();
            async move { Some(t) }
        })
        .await
        .expect("add_root");
        let root_id = RootId::from(add_res.root_id.expect("root_id"));

        scan_root(
            &pool,
            &root_id,
            ScanOptions::default(),
            ScanCancel::new(),
            |_| {},
        )
        .await
        .expect("scan_root");

        DerivativeFixture {
            _temp: temp,
            pool,
            cache_dir,
            root_id,
            root_path,
        }
    }

    async fn first_asset_id(pool: &SqlitePool) -> AssetId {
        let row: (String,) = sqlx::query_as("SELECT id FROM assets LIMIT 1;")
            .fetch_one(pool)
            .await
            .expect("query asset id");
        AssetId::from(row.0)
    }

    struct CountingProcessor {
        inner: VipsImageProcessor,
        calls: AtomicUsize,
        delay: Duration,
    }

    impl CountingProcessor {
        fn new(delay: Duration) -> Self {
            Self {
                inner: VipsImageProcessor::new().expect("VipsImageProcessor"),
                calls: AtomicUsize::new(0),
                delay,
            }
        }

        fn call_count(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    impl ImageProcessor for CountingProcessor {
        fn generate_thumbnail(
            &self,
            input_path: &Path,
            output_path: &Path,
            max_edge: u32,
        ) -> Result<ThumbnailResult, ImageProcessorError> {
            self.inner
                .generate_thumbnail(input_path, output_path, max_edge)
        }

        fn generate_derivative_atomic(
            &self,
            input_path: &Path,
            output_path: &Path,
            options: ThumbnailGenOptions,
        ) -> Result<ThumbnailResult, DerivativeGenError> {
            self.calls.fetch_add(1, Ordering::SeqCst);
            if !self.delay.is_zero() {
                std::thread::sleep(self.delay);
            }
            self.inner
                .generate_derivative_atomic(input_path, output_path, options)
        }

        fn is_loader_supported(&self, loader: &str) -> bool {
            self.inner.is_loader_supported(loader)
        }

        fn query_supported_loaders(&self) -> Vec<String> {
            self.inner.query_supported_loaders()
        }
    }

    struct ControlledBlockingProcessor {
        started: AtomicUsize,
        finished: AtomicUsize,
        started_notify: Arc<tokio::sync::Notify>,
        finished_notify: Arc<tokio::sync::Notify>,
        release_gate: Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>,
    }

    impl ImageProcessor for ControlledBlockingProcessor {
        fn generate_thumbnail(
            &self,
            _input_path: &Path,
            _output_path: &Path,
            _max_edge: u32,
        ) -> Result<ThumbnailResult, ImageProcessorError> {
            unreachable!()
        }

        fn generate_derivative_atomic(
            &self,
            _input_path: &Path,
            _output_path: &Path,
            _options: ThumbnailGenOptions,
        ) -> Result<ThumbnailResult, DerivativeGenError> {
            self.started.fetch_add(1, Ordering::SeqCst);
            self.started_notify.notify_waiters();

            let (lock, cvar) = &*self.release_gate;
            let mut released = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            while !*released {
                released = cvar
                    .wait(released)
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
            }
            drop(released);

            self.finished.fetch_add(1, Ordering::SeqCst);
            self.finished_notify.notify_waiters();
            Err(DerivativeGenError::IoFailed)
        }

        fn is_loader_supported(&self, _loader: &str) -> bool {
            false
        }

        fn query_supported_loaders(&self) -> Vec<String> {
            Vec::new()
        }
    }

    #[tokio::test]
    async fn derivative_is_regenerated_when_fingerprint_changes() {
        let fix = setup_scanned_fixture(&[("image_plain.png", "photo.png")]).await;
        let asset_id = first_asset_id(&fix.pool).await;
        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new(fix.pool.clone(), fix.cache_dir.clone(), proc.clone());

        let first = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await
            .expect("first gen");
        assert!(!first.is_empty());
        assert_eq!(proc.call_count(), 1);

        // Second request with identical fingerprint uses cache
        let second = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await
            .expect("cached");
        assert_eq!(second, first);
        assert_eq!(proc.call_count(), 1);

        // Replace original with a different image and rescan to update fingerprint
        std::fs::copy(
            fixtures_dir().join("image_orientation_6.jpg"),
            fix.root_path.join("photo.png"),
        )
        .expect("overwrite photo");
        // Ensure mtime/size change triggers rescan update
        sqlx::query("UPDATE files SET size_bytes = size_bytes + 1;")
            .execute(&fix.pool)
            .await
            .expect("bump size");
        scan_root(
            &fix.pool,
            &fix.root_id,
            ScanOptions::default(),
            ScanCancel::new(),
            |_| {},
        )
        .await
        .expect("rescan");

        let third = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await
            .expect("regenerated");
        assert_ne!(third, first);
        assert_eq!(proc.call_count(), 2);
    }

    #[tokio::test]
    async fn derivative_is_regenerated_when_processor_version_changes() {
        let fix = setup_scanned_fixture(&[("image_plain.png", "photo.png")]).await;
        let asset_id = first_asset_id(&fix.pool).await;

        let proc1 = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc1 = DerivativeService::new_with_config(
            fix.pool.clone(),
            fix.cache_dir.clone(),
            proc1.clone(),
            GENERATION_TIMEOUT,
            1,
        );
        let _ = svc1
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await
            .expect("v1");
        assert_eq!(proc1.call_count(), 1);

        // Bump processor_version to 2: must regenerate even though fingerprint matches
        let proc2 = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc2 = DerivativeService::new_with_config(
            fix.pool.clone(),
            fix.cache_dir.clone(),
            proc2.clone(),
            GENERATION_TIMEOUT,
            2,
        );
        let _ = svc2
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await
            .expect("v2");
        assert_eq!(proc2.call_count(), 1);

        let stored_ver: (i64,) =
            sqlx::query_as("SELECT processor_version FROM derivatives WHERE asset_id = ?;")
                .bind(asset_id.as_str())
                .fetch_one(&fix.pool)
                .await
                .expect("query version");
        assert_eq!(stored_ver.0, 2);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn concurrent_requests_for_one_asset_generate_once() {
        let fix = setup_scanned_fixture(&[("image_plain.png", "photo.png")]).await;
        let asset_id = first_asset_id(&fix.pool).await;
        let proc = Arc::new(CountingProcessor::new(Duration::from_millis(30)));
        let svc = Arc::new(DerivativeService::new(
            fix.pool.clone(),
            fix.cache_dir.clone(),
            proc.clone(),
        ));

        let mut handles = Vec::with_capacity(8);
        for _ in 0..8 {
            let s = Arc::clone(&svc);
            let id = asset_id.clone();
            handles.push(tokio::spawn(async move {
                s.get_or_generate(&id, DerivativeKind::ThumbGrid).await
            }));
        }

        let mut results = Vec::with_capacity(8);
        for h in handles {
            results.push(h.await.expect("join").expect("thumb ok"));
        }

        assert_eq!(
            proc.call_count(),
            1,
            "8 concurrent requests for the same asset+kind must generate only once"
        );
        for res in &results {
            assert_eq!(res, &results[0]);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn aborted_requester_does_not_cancel_generation() {
        let fix = setup_scanned_fixture(&[("image_plain.png", "photo.png")]).await;
        let asset_id = first_asset_id(&fix.pool).await;
        let proc = Arc::new(CountingProcessor::new(Duration::from_millis(120)));
        let svc = Arc::new(DerivativeService::new(
            fix.pool.clone(),
            fix.cache_dir.clone(),
            proc.clone(),
        ));

        // First requester starts generation and is aborted after 20ms
        let s1 = Arc::clone(&svc);
        let id1 = asset_id.clone();
        let h1 = tokio::spawn(async move {
            let _ = s1.get_or_generate(&id1, DerivativeKind::ThumbGrid).await;
        });

        // Second requester joins the same in-flight generation
        let s2 = Arc::clone(&svc);
        let id2 = asset_id.clone();
        let h2 = tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(10)).await;
            s2.get_or_generate(&id2, DerivativeKind::ThumbGrid).await
        });

        tokio::time::sleep(Duration::from_millis(20)).await;
        h1.abort();
        let _ = h1.await;

        let res2 = h2
            .await
            .expect("join h2")
            .expect("second requester succeeds");
        assert!(!res2.is_empty());
        assert_eq!(proc.call_count(), 1);
    }

    #[tokio::test]
    async fn corrupt_file_marks_asset_error_and_later_requests_do_not_decode_again() {
        let fix = setup_scanned_fixture(&[("corrupt_truncated.jpg", "bad.jpg")]).await;
        let asset_id = first_asset_id(&fix.pool).await;
        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new(fix.pool.clone(), fix.cache_dir.clone(), proc.clone());

        let err1 = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await
            .expect_err("corrupt file must fail");
        assert_eq!(err1, ProtocolError::NotFound);
        assert_eq!(proc.call_count(), 1);

        let status: (String,) = sqlx::query_as("SELECT status FROM assets WHERE id = ?;")
            .bind(asset_id.as_str())
            .fetch_one(&fix.pool)
            .await
            .expect("query asset status");
        assert_eq!(status.0, "error");

        // Second request must immediately return 404 without invoking decoder again
        let err2 = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await
            .expect_err("second request must return 404");
        assert_eq!(err2, ProtocolError::NotFound);
        assert_eq!(proc.call_count(), 1, "must not retry decoding error asset");

        // Replacing the file with a valid image + rescanning resets status to present
        std::fs::copy(
            fixtures_dir().join("image_orientation_1.jpg"),
            fix.root_path.join("bad.jpg"),
        )
        .expect("replace bad.jpg");
        scan_root(
            &fix.pool,
            &fix.root_id,
            ScanOptions::default(),
            ScanCancel::new(),
            |_| {},
        )
        .await
        .expect("rescan");

        let ok = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await
            .expect("repaired file succeeds after scan");
        assert!(!ok.is_empty());
        assert_eq!(proc.call_count(), 2);
    }

    #[tokio::test]
    async fn offline_root_returns_404_and_does_not_mark_error() {
        let fix = setup_scanned_fixture(&[("image_plain.png", "photo.png")]).await;
        let asset_id = first_asset_id(&fix.pool).await;

        sqlx::query("UPDATE library_roots SET status = 'offline' WHERE id = ?;")
            .bind(fix.root_id.as_str())
            .execute(&fix.pool)
            .await
            .expect("set root offline");

        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new(fix.pool.clone(), fix.cache_dir.clone(), proc.clone());

        let uri: http::Uri = format!("asset-thumb://localhost/{asset_id}/thumb_grid")
            .parse()
            .expect("uri");
        let resp = handle_protocol_request(Some(&svc), &http::Method::GET, &uri).await;
        assert_eq!(resp.status(), http::StatusCode::NOT_FOUND);
        assert!(resp.body().is_empty());
        assert_eq!(proc.call_count(), 0);

        let status: (String,) = sqlx::query_as("SELECT status FROM assets WHERE id = ?;")
            .bind(asset_id.as_str())
            .fetch_one(&fix.pool)
            .await
            .expect("query asset status");
        assert_eq!(
            status.0, "present",
            "offline root must never mark asset error"
        );
    }

    #[tokio::test]
    async fn cached_thumbnail_is_served_when_root_is_offline() {
        let fix = setup_scanned_fixture(&[("image_plain.png", "photo.png")]).await;
        let asset_id = first_asset_id(&fix.pool).await;
        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new(fix.pool.clone(), fix.cache_dir.clone(), proc.clone());

        let generated = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await
            .expect("generate while active");
        assert_eq!(proc.call_count(), 1);

        // Now mark root offline
        sqlx::query("UPDATE library_roots SET status = 'offline' WHERE id = ?;")
            .bind(fix.root_id.as_str())
            .execute(&fix.pool)
            .await
            .expect("set root offline");

        let uri: http::Uri = format!("asset-thumb://localhost/{asset_id}/thumb_grid")
            .parse()
            .expect("uri");
        let resp = handle_protocol_request(Some(&svc), &http::Method::GET, &uri).await;
        assert_eq!(resp.status(), http::StatusCode::OK);
        assert_eq!(resp.body(), &generated);
        assert_eq!(proc.call_count(), 1);
    }

    #[tokio::test]
    async fn protocol_rejects_every_malformed_url() {
        let valid_id = crate::domain::new_id();
        let bad_cases: Vec<(&str, String)> = vec![
            (
                "POST",
                format!("asset-thumb://localhost/{valid_id}/thumb_grid"),
            ),
            (
                "DELETE",
                format!("asset-thumb://localhost/{valid_id}/thumb_grid"),
            ),
            ("PUT", format!("asset-thumb://localhost/{valid_id}/preview")),
            (
                "GET",
                format!("asset-thumb://evil.example/{valid_id}/thumb_grid"),
            ),
            ("GET", format!("http://localhost/{valid_id}/thumb_grid")),
            (
                "GET",
                format!("https://asset-thumb.localhost/{valid_id}/thumb_grid"),
            ),
            (
                "GET",
                format!("asset-thumb://localhost/{valid_id}/thumb_grid/extra"),
            ),
            (
                "GET",
                format!("asset-thumb://localhost/{valid_id}/thumb_grid/"),
            ),
            ("GET", format!("asset-thumb://localhost/{valid_id}")),
            ("GET", "asset-thumb://localhost/".to_string()),
            ("GET", "asset-thumb://localhost//thumb_grid".to_string()),
            ("GET", format!("asset-thumb://localhost/{valid_id}/")),
            (
                "GET",
                format!("asset-thumb://localhost/{valid_id}/original"),
            ),
            (
                "GET",
                format!("asset-thumb://localhost/{valid_id}/raw_preview"),
            ),
            (
                "GET",
                "asset-thumb://localhost/../../etc/passwd/thumb_grid".to_string(),
            ),
            ("GET", format!("asset-thumb://localhost/{valid_id}/..")),
            ("GET", format!("asset-thumb://localhost/%2e%2e/thumb_grid")),
            (
                "GET",
                format!("asset-thumb://localhost/{valid_id}%2fpreview/thumb_grid"),
            ),
            (
                "GET",
                format!("asset-thumb://localhost/{valid_id}\\thumb_grid"),
            ),
            (
                "GET",
                "asset-thumb://localhost/C:/Windows/System32/thumb_grid".to_string(),
            ),
            (
                "GET",
                "asset-thumb://localhost/not-a-uuid/thumb_grid".to_string(),
            ),
            (
                "GET",
                format!("asset-thumb://localhost/{{{valid_id}}}/thumb_grid"),
            ),
            (
                "GET",
                format!("asset-thumb://localhost/{}/thumb_grid", "a".repeat(200)),
            ),
        ];

        assert!(
            bad_cases.len() >= 20,
            "must have at least 20 malformed cases"
        );

        for (method_str, uri_str) in bad_cases {
            let method: http::Method = method_str.parse().expect("method");
            let uri: http::Uri = uri_str.parse().expect("uri");
            // Pass `service = None` to prove parser rejects before touching DB or disk
            let resp = handle_protocol_request(None, &method, &uri).await;
            assert!(
                resp.status() == http::StatusCode::BAD_REQUEST
                    || resp.status() == http::StatusCode::NOT_FOUND,
                "Expected 400 or 404 for {method_str} {uri_str}, got {}",
                resp.status()
            );
            assert!(
                resp.body().is_empty(),
                "Rejected response for {uri_str} must have empty body"
            );
        }
    }

    #[tokio::test]
    async fn protocol_success_headers_and_body_are_exact() {
        let fix = setup_scanned_fixture(&[("image_plain.png", "photo.png")]).await;
        let asset_id = first_asset_id(&fix.pool).await;
        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new(fix.pool.clone(), fix.cache_dir.clone(), proc);

        for uri_str in [
            format!("asset-thumb://localhost/{asset_id}/thumb_grid?v=12345"),
            format!("http://asset-thumb.localhost/{asset_id}/thumb_grid?v=999"),
        ] {
            let uri: http::Uri = uri_str.parse().expect("uri");
            let resp = handle_protocol_request(Some(&svc), &http::Method::GET, &uri).await;
            assert_eq!(resp.status(), http::StatusCode::OK);
            assert_eq!(
                resp.headers()
                    .get(http::header::CONTENT_TYPE)
                    .and_then(|v| v.to_str().ok()),
                Some("image/webp")
            );
            assert_eq!(
                resp.headers()
                    .get(http::header::CACHE_CONTROL)
                    .and_then(|v| v.to_str().ok()),
                Some("private, max-age=31536000, immutable")
            );
            assert_eq!(
                resp.headers()
                    .get("x-content-type-options")
                    .and_then(|v| v.to_str().ok()),
                Some("nosniff")
            );
            // WebP starts with "RIFF....WEBP"
            assert!(resp.body().len() > 12);
            assert_eq!(&resp.body()[0..4], b"RIFF");
            assert_eq!(&resp.body()[8..12], b"WEBP");

            let head_resp = handle_protocol_request(Some(&svc), &http::Method::HEAD, &uri).await;
            assert_eq!(head_resp.status(), http::StatusCode::OK);
            assert!(head_resp.body().is_empty());
        }
    }

    #[tokio::test]
    async fn protocol_response_and_logs_contain_no_path() {
        let fix = setup_scanned_fixture(&[("corrupt_truncated.jpg", "secret_dir_photo.jpg")]).await;
        let asset_id = first_asset_id(&fix.pool).await;
        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new(fix.pool.clone(), fix.cache_dir.clone(), proc);

        let uri: http::Uri = format!("asset-thumb://localhost/{asset_id}/thumb_grid")
            .parse()
            .expect("uri");
        let resp = handle_protocol_request(Some(&svc), &http::Method::GET, &uri).await;
        assert_eq!(resp.status(), http::StatusCode::NOT_FOUND);
        assert!(resp.body().is_empty());

        let root_str = fix.root_path.to_string_lossy();
        let cache_str = fix.cache_dir.to_string_lossy();
        for (_name, val) in resp.headers() {
            let s = val.to_str().unwrap_or("");
            assert!(!s.contains(root_str.as_ref()));
            assert!(!s.contains(cache_str.as_ref()));
            assert!(!s.contains("secret_dir_photo.jpg"));
        }

        // Also check DerivativeGenError Display contains no path or libvips text
        for err in [
            DerivativeGenError::OriginalUnreadable,
            DerivativeGenError::TooManyPixels,
            DerivativeGenError::DecodeFailed,
            DerivativeGenError::IoFailed,
        ] {
            let msg = err.to_string();
            assert!(!msg.contains('/'));
            assert!(!msg.contains('\\'));
            assert!(!msg.contains("vips"));
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn timeout_returns_503_does_not_mark_error_and_holds_permit_until_blocking_ends() {
        let fix = setup_scanned_fixture(&[("image_plain.png", "photo.png")]).await;
        let asset_id = first_asset_id(&fix.pool).await;
        let started_notify = Arc::new(tokio::sync::Notify::new());
        let finished_notify = Arc::new(tokio::sync::Notify::new());
        let release_gate = Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));

        let slow_proc = Arc::new(ControlledBlockingProcessor {
            started: AtomicUsize::new(0),
            finished: AtomicUsize::new(0),
            started_notify: Arc::clone(&started_notify),
            finished_notify: Arc::clone(&finished_notify),
            release_gate: Arc::clone(&release_gate),
        });
        let svc = Arc::new(DerivativeService::new_with_workers(
            fix.pool.clone(),
            fix.cache_dir.clone(),
            slow_proc.clone(),
            Duration::from_millis(200),
            PROCESSOR_VERSION,
            2,
        ));

        let uri: http::Uri = format!("asset-thumb://localhost/{asset_id}/thumb_grid")
            .parse()
            .expect("uri");
        let resp = handle_protocol_request(Some(&svc), &http::Method::GET, &uri).await;
        assert_eq!(resp.status(), http::StatusCode::SERVICE_UNAVAILABLE);
        assert!(resp.body().is_empty());

        // Blocking call is deterministically paused on release_gate and MUST hold its permit
        assert_eq!(slow_proc.started.load(Ordering::SeqCst), 1);
        assert_eq!(slow_proc.finished.load(Ordering::SeqCst), 0);
        assert_eq!(
            svc.available_permits(),
            1,
            "permit must stay held until the blocking call really ends"
        );

        // Asset status must NOT be marked error on timeout
        let status: (String,) = sqlx::query_as("SELECT status FROM assets WHERE id = ?;")
            .bind(asset_id.as_str())
            .fetch_one(&fix.pool)
            .await
            .expect("query asset status");
        assert_eq!(status.0, "present");

        // Release the blocking thread and wait for it to signal completion (no clock wait)
        let notified = finished_notify.notified();
        {
            let (lock, cvar) = &*release_gate;
            let mut released = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *released = true;
            cvar.notify_all();
        }
        notified.await;

        // Wait briefly on task yield for the blocking closure to drop `_held_permit` after returning
        for _ in 0..100 {
            if svc.available_permits() == 2 {
                break;
            }
            tokio::task::yield_now().await;
        }
        assert_eq!(slow_proc.finished.load(Ordering::SeqCst), 1);
        assert_eq!(svc.available_permits(), 2);
    }

    struct VanishingOriginalProcessor;

    impl ImageProcessor for VanishingOriginalProcessor {
        fn generate_thumbnail(
            &self,
            _input_path: &Path,
            _output_path: &Path,
            _max_edge: u32,
        ) -> Result<ThumbnailResult, ImageProcessorError> {
            unreachable!()
        }

        fn generate_derivative_atomic(
            &self,
            input_path: &Path,
            _output_path: &Path,
            _options: ThumbnailGenOptions,
        ) -> Result<ThumbnailResult, DerivativeGenError> {
            let _ = std::fs::remove_file(input_path);
            Err(DerivativeGenError::DecodeFailed)
        }

        fn is_loader_supported(&self, _loader: &str) -> bool {
            true
        }

        fn query_supported_loaders(&self) -> Vec<String> {
            vec!["jpegload".to_string()]
        }
    }

    struct FixedProbeProcessor {
        outcome: Result<ThumbnailResult, DerivativeGenError>,
    }

    impl ImageProcessor for FixedProbeProcessor {
        fn generate_thumbnail(
            &self,
            _input_path: &Path,
            _output_path: &Path,
            _max_edge: u32,
        ) -> Result<ThumbnailResult, ImageProcessorError> {
            unreachable!()
        }

        fn generate_derivative_atomic(
            &self,
            _input_path: &Path,
            _output_path: &Path,
            _options: ThumbnailGenOptions,
        ) -> Result<ThumbnailResult, DerivativeGenError> {
            self.outcome.clone()
        }

        fn is_loader_supported(&self, _loader: &str) -> bool {
            true
        }

        fn query_supported_loaders(&self) -> Vec<String> {
            vec!["heifload".to_string()]
        }
    }

    #[tokio::test]
    async fn decode_failure_with_vanishing_original_does_not_mark_error() {
        let fix = setup_scanned_fixture(&[("image_plain.png", "photo.png")]).await;
        let asset_id = first_asset_id(&fix.pool).await;
        let proc = Arc::new(VanishingOriginalProcessor);
        let svc = DerivativeService::new(fix.pool.clone(), fix.cache_dir.clone(), proc);

        let err = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await
            .expect_err("vanishing file returns 404");
        assert_eq!(err, ProtocolError::NotFound);

        let status: (String,) = sqlx::query_as("SELECT status FROM assets WHERE id = ?;")
            .bind(asset_id.as_str())
            .fetch_one(&fix.pool)
            .await
            .expect("query asset status");
        assert_eq!(
            status.0, "present",
            "vanishing original must be treated as OriginalUnreadable, not error"
        );
    }

    #[tokio::test]
    async fn error_rows_reset_when_decoder_signature_changes() {
        let fix = setup_scanned_fixture(&[
            ("corrupt_truncated.jpg", "bad.jpg"),
            ("image_plain.png", "good.png"),
        ])
        .await;

        sqlx::query("UPDATE assets SET status = 'error';")
            .execute(&fix.pool)
            .await
            .expect("mark all error");
        sqlx::query(
            "INSERT INTO app_settings (key, value_json, updated_at_ms) VALUES (?, ?, 100);",
        )
        .bind(crate::database::DECODER_SIGNATURE_SETTING_KEY)
        .bind(serde_json::to_string("v1:heic=0").unwrap())
        .execute(&fix.pool)
        .await
        .expect("seed old signature");

        let heic_fixture = find_bundled_heic_fixture(None).expect("bundled heic fixture");
        let proc = Arc::new(FixedProbeProcessor {
            outcome: Ok(ThumbnailResult {
                width: 48,
                height: 64,
            }),
        });
        let did_reset = startup_reconcile_decoder_signature(
            &fix.pool,
            proc,
            Some(heic_fixture),
            fix.cache_dir.clone(),
            1,
        )
        .await
        .expect("reconcile");
        assert!(did_reset);

        let error_count: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM assets WHERE status = 'error';")
                .fetch_one(&fix.pool)
                .await
                .expect("count error");
        assert_eq!(error_count.0, 0);

        let stored: (String,) =
            sqlx::query_as("SELECT value_json FROM app_settings WHERE key = ?;")
                .bind(crate::database::DECODER_SIGNATURE_SETTING_KEY)
                .fetch_one(&fix.pool)
                .await
                .expect("read sig");
        assert_eq!(stored.0, r#""v1:heic=1""#);
    }

    #[tokio::test]
    async fn error_rows_kept_when_signature_unchanged() {
        let fix = setup_scanned_fixture(&[("corrupt_truncated.jpg", "bad.jpg")]).await;
        let asset_id = first_asset_id(&fix.pool).await;

        sqlx::query("UPDATE assets SET status = 'error' WHERE id = ?;")
            .bind(asset_id.as_str())
            .execute(&fix.pool)
            .await
            .expect("mark error");
        sqlx::query(
            "INSERT INTO app_settings (key, value_json, updated_at_ms) VALUES (?, ?, 100);",
        )
        .bind(crate::database::DECODER_SIGNATURE_SETTING_KEY)
        .bind(serde_json::to_string("v1:heic=1").unwrap())
        .execute(&fix.pool)
        .await
        .expect("seed matching signature");

        let heic_fixture = find_bundled_heic_fixture(None).expect("bundled heic fixture");
        let proc = Arc::new(FixedProbeProcessor {
            outcome: Ok(ThumbnailResult {
                width: 48,
                height: 64,
            }),
        });
        let did_reset = startup_reconcile_decoder_signature(
            &fix.pool,
            proc,
            Some(heic_fixture),
            fix.cache_dir.clone(),
            1,
        )
        .await
        .expect("reconcile");
        assert!(!did_reset);

        let status: (String,) = sqlx::query_as("SELECT status FROM assets WHERE id = ?;")
            .bind(asset_id.as_str())
            .fetch_one(&fix.pool)
            .await
            .expect("status");
        assert_eq!(status.0, "error");
    }

    #[tokio::test]
    async fn missing_signature_resets_once() {
        let fix = setup_scanned_fixture(&[("corrupt_truncated.jpg", "bad.jpg")]).await;
        let asset_id = first_asset_id(&fix.pool).await;

        sqlx::query("UPDATE assets SET status = 'error' WHERE id = ?;")
            .bind(asset_id.as_str())
            .execute(&fix.pool)
            .await
            .expect("mark error");

        let heic_fixture = find_bundled_heic_fixture(None).expect("bundled heic fixture");
        let proc = Arc::new(FixedProbeProcessor {
            outcome: Err(DerivativeGenError::DecodeFailed),
        });

        let first_reset = startup_reconcile_decoder_signature(
            &fix.pool,
            proc.clone(),
            Some(heic_fixture.clone()),
            fix.cache_dir.clone(),
            1,
        )
        .await
        .expect("first reconcile");
        assert!(first_reset);

        let status_after_first: (String,) =
            sqlx::query_as("SELECT status FROM assets WHERE id = ?;")
                .bind(asset_id.as_str())
                .fetch_one(&fix.pool)
                .await
                .expect("status");
        assert_eq!(status_after_first.0, "present");

        // Mark error again and run startup check a second time: must NOT reset again
        sqlx::query("UPDATE assets SET status = 'error' WHERE id = ?;")
            .bind(asset_id.as_str())
            .execute(&fix.pool)
            .await
            .expect("re-mark error");

        let second_reset = startup_reconcile_decoder_signature(
            &fix.pool,
            proc,
            Some(heic_fixture),
            fix.cache_dir.clone(),
            1,
        )
        .await
        .expect("second reconcile");
        assert!(!second_reset);

        let status_after_second: (String,) =
            sqlx::query_as("SELECT status FROM assets WHERE id = ?;")
                .bind(asset_id.as_str())
                .fetch_one(&fix.pool)
                .await
                .expect("status");
        assert_eq!(status_after_second.0, "error");
    }

    #[tokio::test]
    async fn unknown_probe_result_changes_nothing() {
        let fix = setup_scanned_fixture(&[("corrupt_truncated.jpg", "bad.jpg")]).await;
        let asset_id = first_asset_id(&fix.pool).await;

        sqlx::query("UPDATE assets SET status = 'error' WHERE id = ?;")
            .bind(asset_id.as_str())
            .execute(&fix.pool)
            .await
            .expect("mark error");

        // Case 1: missing fixture with no stored signature
        let ok_proc = Arc::new(FixedProbeProcessor {
            outcome: Ok(ThumbnailResult {
                width: 48,
                height: 64,
            }),
        });
        let did_reset_missing =
            startup_reconcile_decoder_signature(&fix.pool, ok_proc, None, fix.cache_dir.clone(), 1)
                .await
                .expect("missing fixture reconcile");
        assert!(!did_reset_missing);

        let sig_row: Option<(String,)> =
            sqlx::query_as("SELECT value_json FROM app_settings WHERE key = ?;")
                .bind(crate::database::DECODER_SIGNATURE_SETTING_KEY)
                .fetch_optional(&fix.pool)
                .await
                .expect("check sig");
        assert!(sig_row.is_none());

        // Seed existing signature, then run with non-decode probe error (IoFailed)
        sqlx::query(
            "INSERT INTO app_settings (key, value_json, updated_at_ms) VALUES (?, ?, 100);",
        )
        .bind(crate::database::DECODER_SIGNATURE_SETTING_KEY)
        .bind(serde_json::to_string("v1:heic=0").unwrap())
        .execute(&fix.pool)
        .await
        .expect("seed sig");

        let heic_fixture = find_bundled_heic_fixture(None).expect("bundled heic fixture");
        let io_proc = Arc::new(FixedProbeProcessor {
            outcome: Err(DerivativeGenError::IoFailed),
        });
        let did_reset_io = startup_reconcile_decoder_signature(
            &fix.pool,
            io_proc,
            Some(heic_fixture),
            fix.cache_dir.clone(),
            1,
        )
        .await
        .expect("io error reconcile");
        assert!(!did_reset_io);

        let status: (String,) = sqlx::query_as("SELECT status FROM assets WHERE id = ?;")
            .bind(asset_id.as_str())
            .fetch_one(&fix.pool)
            .await
            .expect("status");
        assert_eq!(status.0, "error");

        let stored: (String,) =
            sqlx::query_as("SELECT value_json FROM app_settings WHERE key = ?;")
                .bind(crate::database::DECODER_SIGNATURE_SETTING_KEY)
                .fetch_one(&fix.pool)
                .await
                .expect("read sig");
        assert_eq!(stored.0, r#""v1:heic=0""#);
    }

    struct QueuedDropTestProcessor {
        inner: VipsImageProcessor,
        blocker_names: std::collections::HashSet<String>,
        entered_tx: tokio::sync::mpsc::UnboundedSender<String>,
        release_gate: Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>,
    }

    impl ImageProcessor for QueuedDropTestProcessor {
        fn generate_thumbnail(
            &self,
            input_path: &Path,
            output_path: &Path,
            max_edge: u32,
        ) -> Result<ThumbnailResult, ImageProcessorError> {
            self.inner
                .generate_thumbnail(input_path, output_path, max_edge)
        }

        fn generate_derivative_atomic(
            &self,
            input_path: &Path,
            output_path: &Path,
            options: ThumbnailGenOptions,
        ) -> Result<ThumbnailResult, DerivativeGenError> {
            let name = input_path
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_string();
            let _ = self.entered_tx.send(name.clone());

            if self.blocker_names.contains(&name) {
                let (lock, cvar) = &*self.release_gate;
                let mut released = lock
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                while !*released {
                    released = cvar
                        .wait(released)
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                }
            }

            self.inner
                .generate_derivative_atomic(input_path, output_path, options)
        }

        fn is_loader_supported(&self, loader: &str) -> bool {
            self.inner.is_loader_supported(loader)
        }

        fn query_supported_loaders(&self) -> Vec<String> {
            self.inner.query_supported_loaders()
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn queued_generation_with_no_waiter_is_dropped() {
        let fix = setup_scanned_fixture(&[
            ("image_plain.png", "b1.png"),
            ("image_plain.png", "b2.png"),
            ("image_plain.png", "q1.png"),
            ("image_plain.png", "q2.png"),
            ("image_plain.png", "q3.png"),
            ("image_plain.png", "stay.png"),
        ])
        .await;

        let rows: Vec<(String, String)> = sqlx::query_as(
            "SELECT a.id, f.name FROM assets a JOIN files f ON a.primary_file_id = f.id;",
        )
        .fetch_all(&fix.pool)
        .await
        .expect("fetch assets");
        let id_for = |name: &str| -> AssetId {
            let found = rows.iter().find(|(_, n)| n == name).expect("asset present");
            AssetId::from(found.0.clone())
        };

        let (entered_tx, mut entered_rx) = tokio::sync::mpsc::unbounded_channel();
        let release_gate = Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
        let blocker_names = ["b1.png".to_string(), "b2.png".to_string()]
            .into_iter()
            .collect();

        let proc = Arc::new(QueuedDropTestProcessor {
            inner: VipsImageProcessor::new().expect("VipsImageProcessor"),
            blocker_names,
            entered_tx,
            release_gate: Arc::clone(&release_gate),
        });
        let svc = Arc::new(DerivativeService::new_with_workers(
            fix.pool.clone(),
            fix.cache_dir.clone(),
            proc,
            GENERATION_TIMEOUT,
            PROCESSOR_VERSION,
            2,
        ));

        // 1. Occupy all generation permits (2) with b1 and b2
        let mut blocker_handles = Vec::new();
        for name in ["b1.png", "b2.png"] {
            let s = Arc::clone(&svc);
            let id = id_for(name);
            blocker_handles.push(tokio::spawn(async move {
                s.get_or_generate(&id, DerivativeKind::ThumbGrid).await
            }));
        }

        // Wait via channel until both permits are occupied inside generate_derivative_atomic
        let mut entered = Vec::new();
        for _ in 0..2 {
            entered.push(entered_rx.recv().await.expect("blocker entered"));
        }
        assert_eq!(svc.available_permits(), 0);

        // 2. Queue N=3 requests to be aborted plus 1 live waiter while permits are taken
        let mut aborted_handles = Vec::new();
        for name in ["q1.png", "q2.png", "q3.png"] {
            let s = Arc::clone(&svc);
            let id = id_for(name);
            aborted_handles.push(tokio::spawn(async move {
                s.get_or_generate(&id, DerivativeKind::ThumbGrid).await
            }));
        }
        let stay_id = id_for("stay.png");
        let stay_svc = Arc::clone(&svc);
        let stay_handle = tokio::spawn(async move {
            stay_svc
                .get_or_generate(&stay_id, DerivativeKind::ThumbGrid)
                .await
        });

        while svc.in_flight_len() < 6 {
            tokio::task::yield_now().await;
        }

        // 3. Abort the 3 queued requests and await cancellation before releasing permits
        for h in aborted_handles {
            h.abort();
            let _ = h.await;
        }

        // 4. Release the blocked permits
        {
            let (lock, cvar) = &*release_gate;
            let mut released = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *released = true;
            cvar.notify_all();
        }

        for h in blocker_handles {
            let res = h.await.expect("join blocker").expect("blocker ok");
            assert!(!res.is_empty());
        }
        let stay_res = stay_handle.await.expect("join stay").expect("stay ok");
        assert!(!stay_res.is_empty());

        while let Ok(name) = entered_rx.try_recv() {
            entered.push(name);
        }
        entered.sort();
        assert_eq!(
            entered,
            vec![
                "b1.png".to_string(),
                "b2.png".to_string(),
                "stay.png".to_string(),
            ],
            "aborted queued generations must be dropped without touching disk or libvips"
        );
    }

    struct ReleaseGateGuard(Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>);
    impl Drop for ReleaseGateGuard {
        fn drop(&mut self) {
            let (lock, cvar) = &*self.0;
            let mut released = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *released = true;
            cvar.notify_all();
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn started_generation_finishes_and_is_cached_after_a_drop() {
        let fix = setup_scanned_fixture(&[("image_plain.png", "b1.png")]).await;
        let b1_id = id_for_name(&fix.pool, "b1.png").await;

        let (entered_tx, mut entered_rx) = tokio::sync::mpsc::unbounded_channel();
        let release_gate = Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
        let _gate_guard = ReleaseGateGuard(Arc::clone(&release_gate));
        let proc = Arc::new(QueuedDropTestProcessor {
            inner: VipsImageProcessor::new().expect("VipsImageProcessor"),
            blocker_names: ["b1.png".to_string()].into_iter().collect(),
            entered_tx,
            release_gate: Arc::clone(&release_gate),
        });
        let svc = Arc::new(DerivativeService::new_with_workers(
            fix.pool.clone(),
            fix.cache_dir.clone(),
            proc,
            GENERATION_TIMEOUT,
            PROCESSOR_VERSION,
            1,
        ));

        let s = Arc::clone(&svc);
        let id_clone = b1_id.clone();
        let handle = tokio::spawn(async move {
            s.get_or_generate(&id_clone, DerivativeKind::ThumbGrid)
                .await
        });

        let started_name = entered_rx.recv().await.expect("b1 started");
        assert_eq!(started_name, "b1.png");

        // Send an empty wanted set after b1 already started: must NOT drop started work.
        svc.set_wanted_thumbnails(1, Vec::new());

        {
            let (lock, cvar) = &*release_gate;
            let mut released = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *released = true;
            cvar.notify_all();
        }

        let res = handle.await.expect("join").expect("started b1 succeeds");
        assert!(!res.is_empty());
        assert_eq!(svc.get_thumbnail_stats().dropped, 0);

        let deriv = {
            let mut conn = fix.pool.acquire().await.expect("acquire");
            get_derivative(&mut conn, &b1_id, DerivativeKind::ThumbGrid.as_str())
                .await
                .expect("query deriv")
        };
        assert!(deriv.is_some(), "started generation must be cached");
    }

    async fn id_for_name(pool: &SqlitePool, name: &str) -> AssetId {
        let row: (String,) = sqlx::query_as(
            "SELECT a.id FROM assets a JOIN files f ON a.primary_file_id = f.id WHERE f.name = ?;",
        )
        .bind(name)
        .fetch_one(pool)
        .await
        .expect("asset by name");
        AssetId::from(row.0)
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn dropped_waiters_get_503_and_asset_is_not_marked() {
        let fix = setup_scanned_fixture(&[
            ("image_plain.png", "b1.png"),
            ("image_plain.png", "drop_me.png"),
        ])
        .await;
        let b1_id = id_for_name(&fix.pool, "b1.png").await;
        let drop_id = id_for_name(&fix.pool, "drop_me.png").await;

        let (entered_tx, mut entered_rx) = tokio::sync::mpsc::unbounded_channel();
        let release_gate = Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
        let _gate_guard = ReleaseGateGuard(Arc::clone(&release_gate));
        let proc = Arc::new(QueuedDropTestProcessor {
            inner: VipsImageProcessor::new().expect("VipsImageProcessor"),
            blocker_names: ["b1.png".to_string()].into_iter().collect(),
            entered_tx,
            release_gate: Arc::clone(&release_gate),
        });
        let svc = Arc::new(DerivativeService::new_with_workers(
            fix.pool.clone(),
            fix.cache_dir.clone(),
            proc,
            GENERATION_TIMEOUT,
            PROCESSOR_VERSION,
            1,
        ));

        let s1 = Arc::clone(&svc);
        let b1_clone = b1_id.clone();
        let b1_handle = tokio::spawn(async move {
            s1.get_or_generate(&b1_clone, DerivativeKind::ThumbGrid)
                .await
        });
        assert_eq!(entered_rx.recv().await.expect("b1"), "b1.png");

        let s2 = Arc::clone(&svc);
        let drop_clone = drop_id.clone();
        let drop_handle = tokio::spawn(async move {
            let uri: http::Uri = format!("asset-thumb://localhost/{drop_clone}/thumb_grid")
                .parse()
                .expect("uri");
            handle_protocol_request(Some(&s2), &http::Method::GET, &uri).await
        });

        while svc.in_flight_len() < 2 {
            tokio::task::yield_now().await;
        }

        // Wanted set excludes drop_me -> unstarted waiter gets 503 immediately
        svc.set_wanted_thumbnails(1, vec![b1_id]);
        let drop_resp = drop_handle.await.expect("join drop");
        assert_eq!(drop_resp.status(), http::StatusCode::SERVICE_UNAVAILABLE);
        assert!(drop_resp.body().is_empty());

        let status: (String,) = sqlx::query_as("SELECT status FROM assets WHERE id = ?;")
            .bind(drop_id.as_str())
            .fetch_one(&fix.pool)
            .await
            .expect("asset status");
        assert_eq!(
            status.0, "present",
            "dropped asset must not be marked error"
        );

        let stats = svc.get_thumbnail_stats();
        assert_eq!(stats.dropped, 1);

        {
            let (lock, cvar) = &*release_gate;
            let mut released = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *released = true;
            cvar.notify_all();
        }
        let _ = b1_handle.await.expect("b1 join").expect("b1 ok");
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn burst_of_500_then_wanted_30_serves_the_30_first() {
        let temp = tempdir().expect("tempdir");
        let db_path = temp.path().join("burst500.db");
        let cache_dir = temp.path().join("cache");
        std::fs::create_dir_all(&cache_dir).expect("cache dir");
        let pool = init_pool(&db_path).await.expect("init_pool");

        let root_path = temp.path().join("root");
        std::fs::create_dir_all(&root_path).expect("root dir");
        let root_id = crate::domain::RootId::from(crate::domain::new_id());
        let root_bytes = crate::filesystem::native_to_blob(&root_path);
        sqlx::query(
            "INSERT INTO library_roots (
               id, label, path_display, path_native, status,
               follow_symlinks, include_hidden, created_at_ms, updated_at_ms
             ) VALUES (?, 'Burst', '/burst', ?, 'active', 0, 0, 1000, 1000);",
        )
        .bind(root_id.as_str())
        .bind(&root_bytes)
        .execute(&pool)
        .await
        .expect("insert root");
        sqlx::query(
            "INSERT INTO folders (
               id, root_id, parent_id, name, rel_path_display, rel_path_native, path_key, status
             ) VALUES ('froot', ?, NULL, '', '', X'', X'', 'present');",
        )
        .bind(root_id.as_str())
        .execute(&pool)
        .await
        .expect("insert folder");

        // Create 1 blocker + 500 distinct queued assets
        let mut asset_ids = Vec::with_capacity(500);
        let blocker_id = AssetId::from(crate::domain::new_id());
        let mut tx = pool.begin().await.expect("begin");

        async fn insert_test_pair(
            tx: &mut sqlx::Transaction<'_, sqlx::Sqlite>,
            rid: &str,
            fid: &str,
            aid: &str,
            name: &str,
            key: &[u8],
        ) {
            let rel_native = crate::filesystem::native_to_blob(Path::new(name));
            sqlx::query(
                "INSERT INTO files (
                   id, root_id, folder_id, name, extension, rel_path_display, rel_path_native, path_key,
                   size_bytes, modified_at_ms, status, created_in_catalog_at_ms, updated_at_ms
                 ) VALUES (?, ?, 'froot', ?, 'jpg', ?, ?, ?, 1024, 1000, 'present', 1000, 1000);",
            )
            .bind(fid)
            .bind(rid)
            .bind(name)
            .bind(name)
            .bind(&rel_native)
            .bind(key)
            .execute(&mut **tx)
            .await
            .expect("insert file");

            sqlx::query(
                "INSERT INTO assets (
                   id, kind, primary_file_id, format, is_favorite, status,
                   created_in_catalog_at_ms, updated_at_ms
                 ) VALUES (?, 'image', ?, 'jpeg', 0, 'present', 1000, 1000);",
            )
            .bind(aid)
            .bind(fid)
            .execute(&mut **tx)
            .await
            .expect("insert asset");
        }

        std::fs::write(root_path.join("blocker.jpg"), b"x").expect("write blocker");
        insert_test_pair(
            &mut tx,
            root_id.as_str(),
            &crate::domain::new_id(),
            blocker_id.as_str(),
            "blocker.jpg",
            b"blocker.jpg",
        )
        .await;

        for i in 0..500usize {
            let name = format!("img_{i:03}.jpg");
            std::fs::write(root_path.join(&name), b"x").expect("write img");
            let aid = AssetId::from(crate::domain::new_id());
            asset_ids.push(aid.clone());
            insert_test_pair(
                &mut tx,
                root_id.as_str(),
                &crate::domain::new_id(),
                aid.as_str(),
                &name,
                name.as_bytes(),
            )
            .await;
        }
        tx.commit().await.expect("commit");

        struct FakeSlowBurstProcessor {
            started_names: Arc<Mutex<Vec<String>>>,
            blocker_entered_tx: tokio::sync::mpsc::UnboundedSender<String>,
            release_gate: Arc<(std::sync::Mutex<bool>, std::sync::Condvar)>,
        }
        impl ImageProcessor for FakeSlowBurstProcessor {
            fn generate_thumbnail(
                &self,
                _input_path: &Path,
                _output_path: &Path,
                _max_edge: u32,
            ) -> Result<ThumbnailResult, ImageProcessorError> {
                unreachable!()
            }
            fn generate_derivative_atomic(
                &self,
                input_path: &Path,
                output_path: &Path,
                _options: ThumbnailGenOptions,
            ) -> Result<ThumbnailResult, DerivativeGenError> {
                let name = input_path
                    .file_name()
                    .and_then(|s| s.to_str())
                    .unwrap_or("")
                    .to_string();
                if name == "blocker.jpg" {
                    let _ = self.blocker_entered_tx.send(name);
                    let (lock, cvar) = &*self.release_gate;
                    let mut released = lock
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner);
                    while !*released {
                        released = cvar
                            .wait(released)
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                    }
                } else {
                    self.started_names
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .push(name);
                }
                if let Some(parent) = output_path.parent() {
                    let _ = std::fs::create_dir_all(parent);
                }
                std::fs::write(output_path, b"RIFF0000WEBP").expect("write fake webp");
                Ok(ThumbnailResult {
                    width: 64,
                    height: 64,
                })
            }
            fn is_loader_supported(&self, _loader: &str) -> bool {
                true
            }
            fn query_supported_loaders(&self) -> Vec<String> {
                vec!["jpegload".to_string()]
            }
        }

        let started_names = Arc::new(Mutex::new(Vec::new()));
        let (blocker_tx, mut blocker_rx) = tokio::sync::mpsc::unbounded_channel();
        let release_gate = Arc::new((std::sync::Mutex::new(false), std::sync::Condvar::new()));
        let _gate_guard = ReleaseGateGuard(Arc::clone(&release_gate));
        let proc = Arc::new(FakeSlowBurstProcessor {
            started_names: Arc::clone(&started_names),
            blocker_entered_tx: blocker_tx,
            release_gate: Arc::clone(&release_gate),
        });
        let svc = Arc::new(DerivativeService::new_with_workers(
            pool,
            cache_dir,
            proc,
            GENERATION_TIMEOUT,
            PROCESSOR_VERSION,
            1,
        ));

        let s_blocker = Arc::clone(&svc);
        let b_id = blocker_id.clone();
        let blocker_handle = tokio::spawn(async move {
            s_blocker
                .get_or_generate(&b_id, DerivativeKind::ThumbGrid)
                .await
        });
        assert_eq!(blocker_rx.recv().await.expect("blocker"), "blocker.jpg");

        // Enqueue 500 distinct requests while worker 1 is busy on blocker.jpg
        let mut handles = Vec::with_capacity(500);
        for aid in &asset_ids {
            let s = Arc::clone(&svc);
            let id = aid.clone();
            handles.push(tokio::spawn(async move {
                s.get_or_generate(&id, DerivativeKind::ThumbGrid).await
            }));
        }

        while svc.in_flight_len() < 501 {
            tokio::task::yield_now().await;
        }

        // Send a wanted set of 30 items in reverse order from tail of the 500
        let wanted_30: Vec<AssetId> = (470..500).rev().map(|i| asset_ids[i].clone()).collect();
        let expected_names: Vec<String> = (470..500)
            .rev()
            .map(|i| format!("img_{i:03}.jpg"))
            .collect();
        svc.set_wanted_thumbnails(1, wanted_30);

        // Release the blocker so all remaining queued items run
        {
            let (lock, cvar) = &*release_gate;
            let mut released = lock
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            *released = true;
            cvar.notify_all();
        }

        blocker_handle
            .await
            .expect("blocker join")
            .expect("blocker ok");
        let mut ok_count = 0usize;
        let mut err_503_count = 0usize;
        for h in handles {
            match h.await.expect("join") {
                Ok(_) => ok_count += 1,
                Err(ProtocolError::ServiceUnavailable) => err_503_count += 1,
                Err(other) => panic!("unexpected error: {other:?}"),
            }
        }

        assert_eq!(ok_count, 30);
        assert_eq!(err_503_count, 470);
        let ran = started_names
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        assert_eq!(
            ran, expected_names,
            "all 30 wanted items must run in exact wanted order and the other 470 must be dropped"
        );

        let stats = svc.get_thumbnail_stats();
        assert_eq!(stats.requested, 501);
        assert_eq!(stats.started, 31);
        assert_eq!(stats.completed, 31);
        assert_eq!(stats.dropped, 470);
        assert_eq!(stats.queued_now, 0);
    }

    #[test]
    fn release_heic_fixture_candidates_contains_only_resources_fixtures() {
        let res_dir = Path::new("/App/Contents/Resources");
        let exe_path = Path::new("/App/Contents/MacOS/photos-manager");
        let cands = release_heic_fixture_candidates(Some(res_dir), Some(exe_path));
        assert_eq!(
            cands,
            vec![PathBuf::from(
                "/App/Contents/Resources/resources/fixtures/image_orientation_6.heic"
            )]
        );
    }

    async fn setup_cache_test_assets(count: usize) -> (DerivativeFixture, Vec<AssetId>) {
        let temp = tempdir().expect("tempdir");
        let db_path = temp.path().join("cache_test.db");
        let cache_dir = temp.path().join("cache");
        std::fs::create_dir_all(&cache_dir).expect("create cache_dir");
        let pool = init_pool(&db_path).await.expect("init_pool");
        let root_path = temp.path().join("root");
        std::fs::create_dir_all(&root_path).expect("create root_path");
        let root_id = RootId::from(crate::domain::new_id());
        let root_bytes = crate::filesystem::native_to_blob(&root_path);

        sqlx::query(
            "INSERT INTO library_roots (
               id, label, path_display, path_native, status,
               follow_symlinks, include_hidden, created_at_ms, updated_at_ms
             ) VALUES (?, 'CacheRoot', '/cache_root', ?, 'active', 0, 0, 1000, 1000);",
        )
        .bind(root_id.as_str())
        .bind(&root_bytes)
        .execute(&pool)
        .await
        .expect("insert root");

        sqlx::query(
            "INSERT INTO folders (
               id, root_id, parent_id, name, rel_path_display, rel_path_native, path_key, status
             ) VALUES ('froot', ?, NULL, '', '', X'', X'', 'present');",
        )
        .bind(root_id.as_str())
        .execute(&pool)
        .await
        .expect("insert folder");

        let mut asset_ids = Vec::with_capacity(count);
        let src_jpg = fixtures_dir().join("image_orientation_1.jpg");
        let mut tx = pool.begin().await.expect("begin");
        for i in 0..count {
            let name = format!("p_{i:03}.jpg");
            std::fs::copy(&src_jpg, root_path.join(&name)).expect("copy fixture");
            let fid = crate::domain::new_id();
            let aid = AssetId::from(crate::domain::new_id());
            let key = name.as_bytes();
            let rel_native = crate::filesystem::native_to_blob(Path::new(&name));
            sqlx::query(
                "INSERT INTO files (
                   id, root_id, folder_id, name, extension, rel_path_display, rel_path_native, path_key,
                   size_bytes, modified_at_ms, status, created_in_catalog_at_ms, updated_at_ms
                 ) VALUES (?, ?, 'froot', ?, 'jpg', ?, ?, ?, 1024, 1000, 'present', 1000, 1000);",
            )
            .bind(&fid)
            .bind(root_id.as_str())
            .bind(&name)
            .bind(&name)
            .bind(&rel_native)
            .bind(key)
            .execute(&mut *tx)
            .await
            .expect("insert file");

            sqlx::query(
                "INSERT INTO assets (
                   id, kind, primary_file_id, format, is_favorite, status,
                   created_in_catalog_at_ms, updated_at_ms
                 ) VALUES (?, 'image', ?, 'jpeg', 0, 'present', 1000, 1000);",
            )
            .bind(aid.as_str())
            .bind(&fid)
            .execute(&mut *tx)
            .await
            .expect("insert asset");

            asset_ids.push(aid);
        }
        tx.commit().await.expect("commit");

        (
            DerivativeFixture {
                _temp: temp,
                pool,
                cache_dir,
                root_id,
                root_path,
            },
            asset_ids,
        )
    }

    async fn seed_derivative_with_bytes(
        pool: &SqlitePool,
        cache_dir: &Path,
        asset_id: &AssetId,
        kind: DerivativeKind,
        byte_len: usize,
        last_used_at_ms: i64,
    ) -> String {
        let id = crate::domain::new_id();
        let rel_path = cache_relative_path(asset_id, kind);
        let abs_path = resolve_cache_path(cache_dir, &rel_path);
        if let Some(parent) = abs_path.parent() {
            std::fs::create_dir_all(parent).expect("create parent");
        }
        let mut payload = vec![b'X'; byte_len];
        if payload.len() >= 12 {
            payload[0..4].copy_from_slice(b"RIFF");
            payload[8..12].copy_from_slice(b"WEBP");
        }
        std::fs::write(&abs_path, &payload).expect("write cache file");

        let row = DerivativeRow {
            id: id.clone(),
            asset_id: asset_id.clone(),
            kind: kind.as_str().to_string(),
            cache_relative_path: rel_path,
            width: 256,
            height: 256,
            source_fingerprint: "1024:1000:-".to_string(),
            processor_version: PROCESSOR_VERSION,
            generated_at_ms: last_used_at_ms,
            size_bytes: byte_len as i64,
            last_used_at_ms,
        };
        let mut conn = pool.acquire().await.expect("acquire");
        upsert_derivative(&mut conn, &row).await.expect("upsert");
        id
    }

    fn sum_cache_files_on_disk(cache_dir: &Path) -> i64 {
        let deriv_dir = cache_dir.join("derivatives");
        if !deriv_dir.exists() {
            return 0;
        }
        let mut stack = vec![deriv_dir];
        let mut total: u64 = 0;
        while let Some(dir) = stack.pop() {
            if let Ok(entries) = std::fs::read_dir(dir) {
                for entry in entries.flatten() {
                    let path = entry.path();
                    if path.is_dir() {
                        stack.push(path);
                    } else if path.is_file() {
                        total += entry.metadata().map(|m| m.len()).unwrap_or(0);
                    }
                }
            }
        }
        total as i64
    }

    #[tokio::test]
    async fn new_derivative_row_records_size_and_last_use() {
        let fix = setup_scanned_fixture(&[("image_plain.png", "photo.png")]).await;
        let asset_id = first_asset_id(&fix.pool).await;
        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new(fix.pool.clone(), fix.cache_dir.clone(), proc);

        let bytes = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await
            .expect("generate");

        let mut conn = fix.pool.acquire().await.expect("acquire");
        let row = get_derivative(&mut conn, &asset_id, DerivativeKind::ThumbGrid.as_str())
            .await
            .expect("get_derivative")
            .expect("row present");
        assert_eq!(row.size_bytes, bytes.len() as i64);
        assert!(row.size_bytes > 0);
        assert_eq!(row.last_used_at_ms, row.generated_at_ms);
        assert!(row.last_used_at_ms > 0);
    }

    #[tokio::test]
    async fn backfill_sizes_existing_rows_and_drops_rows_without_file() {
        let (fix, ids) = setup_cache_test_assets(2).await;
        let present_id = seed_derivative_with_bytes(
            &fix.pool,
            &fix.cache_dir,
            &ids[0],
            DerivativeKind::ThumbGrid,
            12_345,
            1000,
        )
        .await;
        let missing_id = seed_derivative_with_bytes(
            &fix.pool,
            &fix.cache_dir,
            &ids[1],
            DerivativeKind::ThumbGrid,
            9_999,
            1000,
        )
        .await;

        // Simulate legacy rows before migration 7 (size_bytes = 0, last_used_at_ms = 0)
        // and remove the second file on disk.
        sqlx::query("UPDATE derivatives SET size_bytes = 0, last_used_at_ms = 0;")
            .execute(&fix.pool)
            .await
            .expect("reset size_bytes");
        let missing_abs = resolve_cache_path(
            &fix.cache_dir,
            &cache_relative_path(&ids[1], DerivativeKind::ThumbGrid),
        );
        std::fs::remove_file(&missing_abs).expect("remove missing file");

        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new(fix.pool.clone(), fix.cache_dir.clone(), proc);
        let processed = svc.backfill_derivative_sizes().await.expect("backfill");
        assert_eq!(processed, 2);

        let present_row: (i64, i64) =
            sqlx::query_as("SELECT size_bytes, last_used_at_ms FROM derivatives WHERE id = ?;")
                .bind(&present_id)
                .fetch_one(&fix.pool)
                .await
                .expect("present row remains");
        assert_eq!(present_row, (12_345, 1000));

        let missing_row: Option<(String,)> =
            sqlx::query_as("SELECT id FROM derivatives WHERE id = ?;")
                .bind(&missing_id)
                .fetch_optional(&fix.pool)
                .await
                .expect("query missing row");
        assert!(missing_row.is_none(), "row without file must be deleted");
    }

    #[tokio::test]
    async fn eviction_removes_least_recently_used_first() {
        let (fix, ids) = setup_cache_test_assets(3).await;
        // 3 files x 10_000_000 = 30_000_000 > cap 20_000_000 (90% target = 18_000_000)
        // Oldest is ids[1] (1000), then ids[2] (2000), newest is ids[0] (3000).
        seed_derivative_with_bytes(
            &fix.pool,
            &fix.cache_dir,
            &ids[0],
            DerivativeKind::ThumbGrid,
            10_000_000,
            3000,
        )
        .await;
        seed_derivative_with_bytes(
            &fix.pool,
            &fix.cache_dir,
            &ids[1],
            DerivativeKind::ThumbGrid,
            10_000_000,
            1000,
        )
        .await;
        seed_derivative_with_bytes(
            &fix.pool,
            &fix.cache_dir,
            &ids[2],
            DerivativeKind::ThumbGrid,
            10_000_000,
            2000,
        )
        .await;

        {
            let mut conn = fix.pool.acquire().await.expect("acquire");
            crate::database::set_cache_cap_bytes(&mut conn, 20_000_000, 10_000)
                .await
                .expect("set cap");
        }

        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new(fix.pool.clone(), fix.cache_dir.clone(), proc);
        let report = svc
            .evict_if_over_cap_at(true, 1_000_000)
            .await
            .expect("evict");
        assert_eq!(report.evicted_rows, 2);
        assert_eq!(report.used_bytes_after, 10_000_000);

        let remaining: Vec<(String,)> = sqlx::query_as("SELECT asset_id FROM derivatives;")
            .fetch_all(&fix.pool)
            .await
            .expect("remaining");
        assert_eq!(remaining, vec![(ids[0].as_str().to_string(),)]);
    }

    #[tokio::test]
    async fn eviction_stops_at_ninety_percent_of_cap() {
        let (fix, ids) = setup_cache_test_assets(5).await;
        // 5 files x 5_000_000 = 25_000_000 > cap 20_000_000; 90% of cap = 18_000_000.
        // Removing 1 leaves 20M (> 18M); removing 2 leaves 15M (<= 18M) and must stop.
        for (i, id) in ids.iter().enumerate() {
            seed_derivative_with_bytes(
                &fix.pool,
                &fix.cache_dir,
                id,
                DerivativeKind::ThumbGrid,
                5_000_000,
                (i as i64 + 1) * 1000,
            )
            .await;
        }
        {
            let mut conn = fix.pool.acquire().await.expect("acquire");
            crate::database::set_cache_cap_bytes(&mut conn, 20_000_000, 10_000)
                .await
                .expect("set cap");
        }

        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new(fix.pool.clone(), fix.cache_dir.clone(), proc);
        let report = svc
            .evict_if_over_cap_at(true, 1_000_000)
            .await
            .expect("evict");
        assert_eq!(report.evicted_rows, 2);
        assert_eq!(report.used_bytes_after, 15_000_000);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn eviction_skips_recently_used_and_in_flight() {
        let (fix, ids) = setup_cache_test_assets(3).await;
        // ids[0]: old (last_used 1000), but currently IN FLIGHT (Preview kind)
        // ids[1]: used within last 60s (last_used = 950_000 at now_ms = 1_000_000)
        // ids[2]: old and idle (last_used 2000) -> ONLY ids[2] may be evicted
        seed_derivative_with_bytes(
            &fix.pool,
            &fix.cache_dir,
            &ids[0],
            DerivativeKind::ThumbGrid,
            10_000_000,
            1000,
        )
        .await;
        seed_derivative_with_bytes(
            &fix.pool,
            &fix.cache_dir,
            &ids[1],
            DerivativeKind::ThumbGrid,
            10_000_000,
            950_000,
        )
        .await;
        seed_derivative_with_bytes(
            &fix.pool,
            &fix.cache_dir,
            &ids[2],
            DerivativeKind::ThumbGrid,
            10_000_000,
            2000,
        )
        .await;

        {
            let mut conn = fix.pool.acquire().await.expect("acquire");
            crate::database::set_cache_cap_bytes(&mut conn, 20_000_000, 10_000)
                .await
                .expect("set cap");
        }

        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new(fix.pool.clone(), fix.cache_dir.clone(), proc);

        // Mark (ids[0], ThumbGrid) in flight in scheduler state
        {
            let (tx, _rx) = watch::channel(None);
            let mut state = svc
                .shared
                .state
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            state
                .in_flight
                .insert((ids[0].clone(), DerivativeKind::ThumbGrid), tx);
        }

        let report = svc
            .evict_if_over_cap_at(true, 1_000_000)
            .await
            .expect("evict");
        assert_eq!(report.evicted_rows, 1);
        assert_eq!(report.used_bytes_after, 20_000_000);

        let mut remaining: Vec<String> = sqlx::query_scalar("SELECT asset_id FROM derivatives;")
            .fetch_all(&fix.pool)
            .await
            .expect("remaining");
        remaining.sort();
        let mut expected = vec![ids[0].as_str().to_string(), ids[1].as_str().to_string()];
        expected.sort();
        assert_eq!(remaining, expected);
    }

    #[tokio::test]
    async fn eviction_never_touches_paths_outside_the_cache() {
        let (fix, ids) = setup_cache_test_assets(5).await;
        let temp_parent = fix.cache_dir.parent().expect("parent");
        let planted_outside = temp_parent.join("planted_outside.txt");
        std::fs::write(&planted_outside, b"do-not-delete").expect("write planted outside");

        let planted_str = planted_outside.to_string_lossy().into_owned();
        let bad_paths = [
            "../planted_outside.txt",
            planted_str.as_str(),
            "derivatives\\bad\\x.webp",
            "",
        ];
        for (idx, bad) in bad_paths.iter().enumerate() {
            let mut conn = fix.pool.acquire().await.expect("acquire");
            upsert_derivative(
                &mut conn,
                &DerivativeRow {
                    id: crate::domain::new_id(),
                    asset_id: ids[idx].clone(),
                    kind: DerivativeKind::ThumbGrid.as_str().to_string(),
                    cache_relative_path: (*bad).to_string(),
                    width: 64,
                    height: 64,
                    source_fingerprint: "1024:1000:-".to_string(),
                    processor_version: PROCESSOR_VERSION,
                    generated_at_ms: 100,
                    size_bytes: 1_000_000,
                    last_used_at_ms: 100 + idx as i64,
                },
            )
            .await
            .expect("insert bad path row");
        }
        // Plus one valid derivative (18M) so total = 22M > 20M (90% target = 18M);
        // all 4 bad rows (1M each, oldest) are checked and refused.
        seed_derivative_with_bytes(
            &fix.pool,
            &fix.cache_dir,
            &ids[4],
            DerivativeKind::ThumbGrid,
            18_000_000,
            500,
        )
        .await;

        {
            let mut conn = fix.pool.acquire().await.expect("acquire");
            crate::database::set_cache_cap_bytes(&mut conn, 20_000_000, 10_000)
                .await
                .expect("set cap");
        }

        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new(fix.pool.clone(), fix.cache_dir.clone(), proc);
        let report = svc
            .evict_if_over_cap_at(true, 1_000_000)
            .await
            .expect("evict");

        assert_eq!(report.refused_rows, 4);
        assert!(
            planted_outside.exists(),
            "file planted next to cache directory must never be touched"
        );
        assert_eq!(
            std::fs::read(&planted_outside).expect("read planted"),
            b"do-not-delete"
        );
        let left: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM derivatives;")
            .fetch_one(&fix.pool)
            .await
            .expect("count");
        assert_eq!(left.0, 1);
    }

    #[tokio::test]
    async fn eviction_failure_to_remove_a_file_is_retried_not_fatal() {
        let (fix, ids) = setup_cache_test_assets(3).await;
        let locked_id = seed_derivative_with_bytes(
            &fix.pool,
            &fix.cache_dir,
            &ids[0],
            DerivativeKind::ThumbGrid,
            10_000_000,
            1000,
        )
        .await;
        seed_derivative_with_bytes(
            &fix.pool,
            &fix.cache_dir,
            &ids[1],
            DerivativeKind::ThumbGrid,
            10_000_000,
            2000,
        )
        .await;
        seed_derivative_with_bytes(
            &fix.pool,
            &fix.cache_dir,
            &ids[2],
            DerivativeKind::ThumbGrid,
            10_000_000,
            3000,
        )
        .await;

        {
            let mut conn = fix.pool.acquire().await.expect("acquire");
            crate::database::set_cache_cap_bytes(&mut conn, 20_000_000, 10_000)
                .await
                .expect("set cap");
        }

        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new(fix.pool.clone(), fix.cache_dir.clone(), proc);
        svc.set_fail_remove_for_id(&locked_id, true);

        let first = svc
            .evict_if_over_cap_at(true, 1_000_000)
            .await
            .expect("eviction must not fail");
        assert_eq!(first.skipped_io_errors, 1);
        assert_eq!(first.evicted_rows, 2);
        // Locked row & file remain intact for retry
        let locked_still_in_db: Option<(String,)> =
            sqlx::query_as("SELECT id FROM derivatives WHERE id = ?;")
                .bind(&locked_id)
                .fetch_optional(&fix.pool)
                .await
                .expect("query locked");
        assert!(locked_still_in_db.is_some());

        // Unlock and lower cap won't skip it; raise another file to exceed cap and verify retry removes it
        svc.set_fail_remove_for_id(&locked_id, false);
        seed_derivative_with_bytes(
            &fix.pool,
            &fix.cache_dir,
            &ids[1],
            DerivativeKind::ThumbGrid,
            15_000_000,
            5000,
        )
        .await;
        let second = svc
            .evict_if_over_cap_at(true, 1_000_000)
            .await
            .expect("retry eviction");
        assert_eq!(second.skipped_io_errors, 0);
        assert!(second.evicted_rows >= 1);
        let locked_after: Option<(String,)> =
            sqlx::query_as("SELECT id FROM derivatives WHERE id = ?;")
                .bind(&locked_id)
                .fetch_optional(&fix.pool)
                .await
                .expect("query locked after");
        assert!(locked_after.is_none());
    }

    #[tokio::test]
    async fn touches_are_batched_not_one_write_per_serve() {
        let fix = setup_scanned_fixture(&[("image_plain.png", "photo.png")]).await;
        let asset_id = first_asset_id(&fix.pool).await;
        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new(fix.pool.clone(), fix.cache_dir.clone(), proc);

        let _ = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await
            .expect("initial generate");

        // Pin last_used_at_ms to an old sentinel in SQLite to observe exact DB writes.
        sqlx::query("UPDATE derivatives SET last_used_at_ms = 12345;")
            .execute(&fix.pool)
            .await
            .expect("seed old last_used");

        for _ in 0..1000 {
            let bytes = svc
                .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
                .await
                .expect("cached serve");
            assert!(!bytes.is_empty());
        }

        // Zero DB touch flush transactions may occur during the 1000 cached serves.
        assert_eq!(svc.touch_flush_count(), 0);
        let before_flush: (i64,) =
            sqlx::query_as("SELECT last_used_at_ms FROM derivatives WHERE asset_id = ?;")
                .bind(asset_id.as_str())
                .fetch_one(&fix.pool)
                .await
                .expect("query before flush");
        assert_eq!(before_flush.0, 12345);

        let flushed = svc.flush_touches_now().await.expect("flush touches");
        assert_eq!(flushed, 1);
        assert_eq!(svc.touch_flush_count(), 1);

        let after_flush: (i64,) =
            sqlx::query_as("SELECT last_used_at_ms FROM derivatives WHERE asset_id = ?;")
                .bind(asset_id.as_str())
                .fetch_one(&fix.pool)
                .await
                .expect("query after flush");
        assert!(after_flush.0 > 12345);
    }

    #[tokio::test]
    async fn used_bytes_equals_sum_of_files_on_disk_after_eviction() {
        let (fix, ids) = setup_cache_test_assets(6).await;
        let sizes = [
            3_100_000usize,
            4_200_000,
            5_300_000,
            6_400_000,
            7_500_000,
            2_100_000,
        ];
        for (i, (&sz, id)) in sizes.iter().zip(ids.iter()).enumerate() {
            seed_derivative_with_bytes(
                &fix.pool,
                &fix.cache_dir,
                id,
                DerivativeKind::ThumbGrid,
                sz,
                (i as i64 + 1) * 1000,
            )
            .await;
        }
        {
            let mut conn = fix.pool.acquire().await.expect("acquire");
            crate::database::set_cache_cap_bytes(&mut conn, 20_000_000, 10_000)
                .await
                .expect("set cap");
        }

        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new(fix.pool.clone(), fix.cache_dir.clone(), proc);
        let report = svc
            .evict_if_over_cap_at(true, 1_000_000)
            .await
            .expect("evict");

        let disk_sum = sum_cache_files_on_disk(&fix.cache_dir);
        let db_sum = {
            let mut conn = fix.pool.acquire().await.expect("acquire");
            get_cache_used_bytes(&mut conn).await.expect("used")
        };
        assert_eq!(report.used_bytes_after, disk_sum);
        assert_eq!(db_sum, disk_sum);
        assert!(db_sum <= 18_000_000);
    }

    #[tokio::test]
    async fn crash_between_file_and_row_leaves_a_row_that_regenerates() {
        let (fix, ids) = setup_cache_test_assets(2).await;
        seed_derivative_with_bytes(
            &fix.pool,
            &fix.cache_dir,
            &ids[0],
            DerivativeKind::ThumbGrid,
            15_000_000,
            1000,
        )
        .await;
        seed_derivative_with_bytes(
            &fix.pool,
            &fix.cache_dir,
            &ids[1],
            DerivativeKind::ThumbGrid,
            10_000_000,
            2000,
        )
        .await;
        {
            let mut conn = fix.pool.acquire().await.expect("acquire");
            crate::database::set_cache_cap_bytes(&mut conn, 20_000_000, 10_000)
                .await
                .expect("set cap");
        }

        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new(fix.pool.clone(), fix.cache_dir.clone(), proc.clone());
        svc.set_crash_after_first_eviction_step(true);

        let err = svc
            .evict_if_over_cap_at(true, 1_000_000)
            .await
            .expect_err("simulated crash after step 1");
        assert!(matches!(err, CatalogueError::InvalidEnum(_)));

        // File-first order: ids[0]'s file was deleted on disk, while its DB row remains.
        let path0 = resolve_cache_path(
            &fix.cache_dir,
            &cache_relative_path(&ids[0], DerivativeKind::ThumbGrid),
        );
        assert!(!path0.exists(), "file must be removed before row on disk");
        assert_eq!(sum_cache_files_on_disk(&fix.cache_dir), 10_000_000);

        // Requesting ids[0] again regenerates cleanly and updates DB/disk.
        let regenerated = svc
            .get_or_generate(&ids[0], DerivativeKind::ThumbGrid)
            .await
            .expect("regenerates after crash");
        assert!(!regenerated.is_empty());
        assert_eq!(proc.call_count(), 1);
    }

    struct FakeRawExtractor {
        calls: AtomicUsize,
        outcome: Mutex<
            Box<
                dyn Fn() -> Result<crate::metadata::ExtractedRawPreview, RawPreviewError>
                    + Send
                    + Sync,
            >,
        >,
    }

    impl FakeRawExtractor {
        fn returning_jpeg(bytes: Vec<u8>) -> Arc<Self> {
            Arc::new(Self {
                calls: AtomicUsize::new(0),
                outcome: Mutex::new(Box::new(move || {
                    Ok(crate::metadata::ExtractedRawPreview {
                        tag: "JpgFromRaw".to_string(),
                        bytes: bytes.clone(),
                    })
                })),
            })
        }

        fn returning_err(err: RawPreviewError) -> Arc<Self> {
            Arc::new(Self {
                calls: AtomicUsize::new(0),
                outcome: Mutex::new(Box::new(move || Err(err.clone()))),
            })
        }

        fn calls(&self) -> usize {
            self.calls.load(Ordering::SeqCst)
        }
    }

    impl RawPreviewExtractor for FakeRawExtractor {
        fn extract_raw_preview<'a>(
            &'a self,
            _file_path: &'a Path,
            _timeout: Duration,
        ) -> std::pin::Pin<
            Box<
                dyn std::future::Future<
                        Output = Result<crate::metadata::ExtractedRawPreview, RawPreviewError>,
                    > + Send
                    + 'a,
            >,
        > {
            self.calls.fetch_add(1, Ordering::SeqCst);
            let res = (self
                .outcome
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner))();
            Box::pin(async move { res })
        }
    }

    async fn asset_status_of(pool: &SqlitePool, asset_id: &AssetId) -> String {
        let row: (String,) = sqlx::query_as("SELECT status FROM assets WHERE id = ?;")
            .bind(asset_id.as_str())
            .fetch_one(pool)
            .await
            .expect("query status");
        row.0
    }

    #[tokio::test]
    async fn non_image_dng_becomes_error_404() {
        let fix = setup_scanned_fixture(&[("not_an_image.txt", "x.dng")]).await;
        let asset_id = first_asset_id(&fix.pool).await;
        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new(fix.pool.clone(), fix.cache_dir.clone(), proc.clone());

        let res = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await;
        assert_eq!(res, Err(ProtocolError::NotFound));
        assert_eq!(asset_status_of(&fix.pool, &asset_id).await, "error");
        assert_eq!(proc.call_count(), 0);
    }

    #[tokio::test]
    async fn raw_preview_is_extracted_once_for_two_kinds() {
        let fix = setup_scanned_fixture(&[("not_an_image.txt", "shot.dng")]).await;
        let asset_id = first_asset_id(&fix.pool).await;
        let jpeg = std::fs::read(fixtures_dir().join("image_orientation_6.jpg")).expect("read jpg");
        let extractor = FakeRawExtractor::returning_jpeg(jpeg);
        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new_with_extractors(
            fix.pool.clone(),
            fix.cache_dir.clone(),
            proc.clone(),
            extractor.clone(),
            GENERATION_TIMEOUT,
            PROCESSOR_VERSION,
            GENERATION_CONCURRENCY_LIMIT,
        );

        let (g, p) = tokio::join!(
            svc.get_or_generate(&asset_id, DerivativeKind::ThumbGrid),
            svc.get_or_generate(&asset_id, DerivativeKind::Preview),
        );
        let grid_bytes = g.expect("thumb_grid");
        let prev_bytes = p.expect("preview");
        assert!(!grid_bytes.is_empty() && !prev_bytes.is_empty());
        assert_eq!(extractor.calls(), 1, "raw preview must be extracted once");
        assert_eq!(proc.call_count(), 2);
    }

    #[tokio::test]
    async fn raw_thumbnail_comes_from_the_extracted_jpeg_and_is_upright() {
        let fix = setup_scanned_fixture(&[("not_an_image.txt", "shot.dng")]).await;
        let asset_id = first_asset_id(&fix.pool).await;
        let jpeg = std::fs::read(fixtures_dir().join("image_orientation_6.jpg")).expect("read jpg");
        let extractor = FakeRawExtractor::returning_jpeg(jpeg);
        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new_with_extractors(
            fix.pool.clone(),
            fix.cache_dir.clone(),
            proc,
            extractor.clone(),
            GENERATION_TIMEOUT,
            PROCESSOR_VERSION,
            GENERATION_CONCURRENCY_LIMIT,
        );

        let _ = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await
            .expect("thumb_grid");
        assert_eq!(extractor.calls(), 1);

        // Resulting thumb_grid from orientation 6 JPEG (640x480 landscape -> portrait 192x256).
        let thumb_path = resolve_cache_path(
            &fix.cache_dir,
            &cache_relative_path(&asset_id, DerivativeKind::ThumbGrid),
        );
        let thumb_img =
            libvips::VipsImage::new_from_file(thumb_path.to_str().unwrap()).expect("open webp");
        assert_eq!(thumb_img.get_width(), 192);
        assert_eq!(thumb_img.get_height(), 256);
    }

    #[tokio::test]
    async fn raw_preview_kind_is_not_servable_by_url() {
        let fix = setup_scanned_fixture(&[("not_an_image.txt", "shot.cr3")]).await;
        let asset_id = first_asset_id(&fix.pool).await;
        let jpeg = std::fs::read(fixtures_dir().join("image_orientation_1.jpg")).expect("read jpg");
        let extractor = FakeRawExtractor::returning_jpeg(jpeg);
        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new_with_extractors(
            fix.pool.clone(),
            fix.cache_dir.clone(),
            proc,
            extractor,
            GENERATION_TIMEOUT,
            PROCESSOR_VERSION,
            GENERATION_CONCURRENCY_LIMIT,
        );
        let _ = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await
            .expect("thumb_grid");

        let uri: http::Uri = format!("asset-thumb://localhost/{}/raw_preview", asset_id.as_str())
            .parse()
            .expect("uri");
        let resp = handle_protocol_request(Some(&svc), &http::Method::GET, &uri).await;
        assert_eq!(resp.status(), http::StatusCode::NOT_FOUND);
        assert!(resp.body().is_empty());
    }

    #[tokio::test]
    async fn no_preview_marks_error_and_is_not_retried() {
        let fix = setup_scanned_fixture(&[("not_an_image.txt", "noprev.dng")]).await;
        let asset_id = first_asset_id(&fix.pool).await;
        let extractor = FakeRawExtractor::returning_err(RawPreviewError::NoPreview);
        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new_with_extractors(
            fix.pool.clone(),
            fix.cache_dir.clone(),
            proc,
            extractor.clone(),
            GENERATION_TIMEOUT,
            PROCESSOR_VERSION,
            GENERATION_CONCURRENCY_LIMIT,
        );

        let first = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await;
        assert_eq!(first, Err(ProtocolError::NotFound));
        assert_eq!(asset_status_of(&fix.pool, &asset_id).await, "error");
        assert_eq!(extractor.calls(), 1);

        // Once marked `error`, subsequent requests return 404 without re-running extraction.
        let second = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await;
        assert_eq!(second, Err(ProtocolError::NotFound));
        assert_eq!(extractor.calls(), 1, "error RAW must not be retried");
    }

    #[tokio::test]
    async fn raw_preview_rejects_short_or_bad_header_bytes_and_marks_error() {
        let mut short = vec![0xFFu8, 0xD8, 0xFF, 0xE0];
        short.resize(100, 0);
        for bad_bytes in [short, vec![0x89u8; 5000]] {
            let fix = setup_scanned_fixture(&[("not_an_image.txt", "bad.nef")]).await;
            let asset_id = first_asset_id(&fix.pool).await;
            let extractor = FakeRawExtractor::returning_jpeg(bad_bytes);
            let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
            let svc = DerivativeService::new_with_extractors(
                fix.pool.clone(),
                fix.cache_dir.clone(),
                proc,
                extractor,
                GENERATION_TIMEOUT,
                PROCESSOR_VERSION,
                GENERATION_CONCURRENCY_LIMIT,
            );

            let res = svc
                .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
                .await;
            assert_eq!(res, Err(ProtocolError::NotFound));
            assert_eq!(asset_status_of(&fix.pool, &asset_id).await, "error");
        }
    }

    #[tokio::test]
    async fn raw_preview_over_64mb_returns_404_without_writing_cache() {
        let fix = setup_scanned_fixture(&[("not_an_image.txt", "huge.arw")]).await;
        let asset_id = first_asset_id(&fix.pool).await;
        let extractor = FakeRawExtractor::returning_err(RawPreviewError::TooLarge);
        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new_with_extractors(
            fix.pool.clone(),
            fix.cache_dir.clone(),
            proc,
            extractor,
            GENERATION_TIMEOUT,
            PROCESSOR_VERSION,
            GENERATION_CONCURRENCY_LIMIT,
        );

        let res = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await;
        assert_eq!(res, Err(ProtocolError::NotFound));
        let raw_cache = resolve_cache_path(
            &fix.cache_dir,
            &cache_relative_path(&asset_id, DerivativeKind::RawPreview),
        );
        assert!(!raw_cache.exists());
    }

    #[tokio::test]
    async fn exiftool_unavailable_does_not_mark_error() {
        let fix = setup_scanned_fixture(&[("not_an_image.txt", "missing_tool.raf")]).await;
        let asset_id = first_asset_id(&fix.pool).await;
        let extractor = FakeRawExtractor::returning_err(RawPreviewError::ExifToolUnavailable);
        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new_with_extractors(
            fix.pool.clone(),
            fix.cache_dir.clone(),
            proc,
            extractor,
            GENERATION_TIMEOUT,
            PROCESSOR_VERSION,
            GENERATION_CONCURRENCY_LIMIT,
        );

        let res = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await;
        assert_eq!(res, Err(ProtocolError::ServiceUnavailable));
        assert_eq!(asset_status_of(&fix.pool, &asset_id).await, "present");
    }

    #[tokio::test]
    async fn exiftool_timeout_does_not_mark_error() {
        let fix = setup_scanned_fixture(&[("not_an_image.txt", "slow.raf")]).await;
        let asset_id = first_asset_id(&fix.pool).await;
        let extractor = FakeRawExtractor::returning_err(RawPreviewError::Timeout);
        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new_with_extractors(
            fix.pool.clone(),
            fix.cache_dir.clone(),
            proc,
            extractor,
            GENERATION_TIMEOUT,
            PROCESSOR_VERSION,
            GENERATION_CONCURRENCY_LIMIT,
        );

        let res = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await;
        assert_eq!(res, Err(ProtocolError::ServiceUnavailable));
        assert_eq!(asset_status_of(&fix.pool, &asset_id).await, "present");
    }

    #[tokio::test]
    async fn small_embedded_preview_is_served_not_failed() {
        let fix = setup_scanned_fixture(&[("not_an_image.txt", "tiny_preview.dng")]).await;
        let asset_id = first_asset_id(&fix.pool).await;

        // Build a valid 160x120 JPEG >= 4 KB (smaller than 256px thumb_grid and 2048px preview).
        let mut rgb = vec![0u8; 160 * 120 * 3];
        let mut state: u64 = 0x1234_5678_9ABC_DEF0;
        for px in &mut rgb {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            *px = (state & 0xFF) as u8;
        }
        let temp = tempdir().expect("tempdir");
        let small_jpg_path = temp.path().join("small_160x120.jpg");
        let vips = VipsImageProcessor::new().expect("VipsImageProcessor");
        vips.write_rgb_jpeg(&rgb, 160, 120, &small_jpg_path, 95)
            .expect("write small jpeg");
        let small_bytes = std::fs::read(&small_jpg_path).expect("read small jpeg");
        assert!(
            small_bytes.len() >= crate::metadata::MIN_RAW_PREVIEW_BYTES,
            "small JPEG must meet 4 KB floor (was {} bytes)",
            small_bytes.len()
        );

        let extractor = FakeRawExtractor::returning_jpeg(small_bytes);
        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new_with_extractors(
            fix.pool.clone(),
            fix.cache_dir.clone(),
            proc,
            extractor,
            GENERATION_TIMEOUT,
            PROCESSOR_VERSION,
            GENERATION_CONCURRENCY_LIMIT,
        );

        let thumb = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await
            .expect("small embedded preview thumb_grid must succeed");
        let prev = svc
            .get_or_generate(&asset_id, DerivativeKind::Preview)
            .await
            .expect("small embedded preview viewer preview must succeed");
        assert!(!thumb.is_empty() && !prev.is_empty());
        assert_eq!(asset_status_of(&fix.pool, &asset_id).await, "present");

        let thumb_path = resolve_cache_path(
            &fix.cache_dir,
            &cache_relative_path(&asset_id, DerivativeKind::ThumbGrid),
        );
        let thumb_img =
            libvips::VipsImage::new_from_file(thumb_path.to_str().unwrap()).expect("open webp");
        assert_eq!((thumb_img.get_width(), thumb_img.get_height()), (160, 120));
    }

    #[tokio::test]
    async fn raw_preview_row_is_evictable_and_regenerates() {
        let fix = setup_scanned_fixture(&[("not_an_image.txt", "cam.orf")]).await;
        let asset_id = first_asset_id(&fix.pool).await;
        let jpeg = std::fs::read(fixtures_dir().join("image_orientation_1.jpg")).expect("read jpg");
        let extractor = FakeRawExtractor::returning_jpeg(jpeg);
        let proc = Arc::new(CountingProcessor::new(Duration::ZERO));
        let svc = DerivativeService::new_with_extractors(
            fix.pool.clone(),
            fix.cache_dir.clone(),
            proc.clone(),
            extractor.clone(),
            GENERATION_TIMEOUT,
            PROCESSOR_VERSION,
            GENERATION_CONCURRENCY_LIMIT,
        );

        let _ = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await
            .expect("first gen");
        assert_eq!(extractor.calls(), 1);

        // Changing fingerprint invalidates both webp and raw_preview.
        let mut conn = fix.pool.acquire().await.expect("acquire");
        sqlx::query("UPDATE files SET size_bytes = size_bytes + 123;")
            .execute(&mut *conn)
            .await
            .expect("bump size");
        drop(conn);

        let _ = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await
            .expect("regen after fingerprint change");
        assert_eq!(extractor.calls(), 2);

        // Eviction tracks `raw_preview` bytes and removes old rows when over cap.
        let raw_path = resolve_cache_path(
            &fix.cache_dir,
            &cache_relative_path(&asset_id, DerivativeKind::RawPreview),
        );
        let thumb_path = resolve_cache_path(
            &fix.cache_dir,
            &cache_relative_path(&asset_id, DerivativeKind::ThumbGrid),
        );
        assert!(raw_path.exists());
        let mut conn = fix.pool.acquire().await.expect("acquire");
        sqlx::query("UPDATE derivatives SET size_bytes = 25000000, last_used_at_ms = 100 WHERE kind = 'raw_preview';")
            .execute(&mut *conn)
            .await
            .expect("inflate raw size");
        sqlx::query("UPDATE derivatives SET size_bytes = 25000000, last_used_at_ms = 200 WHERE kind = 'thumb_grid';")
            .execute(&mut *conn)
            .await
            .expect("inflate thumb size");
        crate::database::set_cache_cap_bytes(&mut conn, 20_000_000, 10_000)
            .await
            .expect("set cap");
        drop(conn);

        let report = svc
            .evict_if_over_cap_at(true, 1_000_000)
            .await
            .expect("evict");
        assert_eq!(report.evicted_rows, 2);
        assert!(!raw_path.exists());
        assert!(!thumb_path.exists());

        // Requesting thumb_grid again after eviction regenerates both raw_preview and thumb_grid.
        let regen = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await
            .expect("regen after eviction");
        assert!(!regen.is_empty());
        assert!(raw_path.exists());
        assert_eq!(extractor.calls(), 3);
    }

    #[tokio::test]
    #[ignore = "Manual RAW probe against PM_RAW_SAMPLE (TASK-2B D / amendment 35 §5)"]
    async fn raw_sample_probe() {
        let sample_env = std::env::var("PM_RAW_SAMPLE")
            .expect("PM_RAW_SAMPLE must be set to a single RAW file path");
        assert!(
            !sample_env.trim().is_empty(),
            "PM_RAW_SAMPLE must not be empty"
        );
        let sample_path = PathBuf::from(&sample_env);
        assert!(sample_path.is_file(), "PM_RAW_SAMPLE target must exist");

        let adapter =
            crate::metadata::ExifToolAdapter::new().expect("ExifTool must be available for probe");
        let raw_meta = adapter
            .extract_metadata(&sample_path, Some(Duration::from_secs(30)))
            .await
            .expect("extract RAW metadata");
        let extracted = adapter
            .extract_raw_preview(&sample_path, Duration::from_secs(30))
            .await
            .expect("extract embedded JPEG preview");

        let temp = tempdir().expect("tempdir");
        let preview_jpg = temp.path().join("extracted_preview.jpg");
        std::fs::write(&preview_jpg, &extracted.bytes).expect("write temp preview");
        let preview_meta = adapter
            .extract_metadata(&preview_jpg, Some(Duration::from_secs(10)))
            .await
            .expect("extract preview JPEG metadata");

        let vips = VipsImageProcessor::new().expect("VipsImageProcessor");
        let thumb_out = temp.path().join("thumb_256.webp");
        let thumb_res = vips
            .generate_derivative_atomic(
                &preview_jpg,
                &thumb_out,
                ThumbnailGenOptions {
                    max_edge: 256,
                    quality: 80,
                },
            )
            .expect("generate 256px thumb");
        let prev_out = temp.path().join("preview_2048.webp");
        let prev_res = vips
            .generate_derivative_atomic(
                &preview_jpg,
                &prev_out,
                ThumbnailGenOptions {
                    max_edge: 2048,
                    quality: 85,
                },
            )
            .expect("generate 2048px preview");

        // Never print sample_env, folder, or file name (amendment §5).
        println!(
            "RAW_PROBE tag={} preview_bytes={} raw_w={:?} raw_h={:?} raw_orientation={:?} preview_w={:?} preview_h={:?} preview_orientation={:?} thumb_out={}x{} preview_out={}x{}",
            extracted.tag,
            extracted.bytes.len(),
            raw_meta.width,
            raw_meta.height,
            raw_meta.orientation,
            preview_meta.width,
            preview_meta.height,
            preview_meta.orientation,
            thumb_res.width,
            thumb_res.height,
            prev_res.width,
            prev_res.height,
        );
    }

    #[derive(Debug, PartialEq, Eq)]
    struct TreeSnapshot {
        dirs: Vec<PathBuf>,
        files: Vec<(PathBuf, Vec<u8>, std::time::SystemTime)>,
    }

    fn collect_tree_snapshot(
        root: &Path,
        current: &Path,
        dirs: &mut Vec<PathBuf>,
        files: &mut Vec<(PathBuf, Vec<u8>, std::time::SystemTime)>,
    ) {
        let mut entries: Vec<_> = std::fs::read_dir(current)
            .expect("read_dir")
            .map(|res| res.expect("dir entry"))
            .collect();
        entries.sort_by_key(|e| e.file_name());

        for entry in entries {
            let path = entry.path();
            let rel = path.strip_prefix(root).expect("strip prefix").to_path_buf();
            let ftype = entry.file_type().expect("file_type");
            if ftype.is_dir() {
                dirs.push(rel);
                collect_tree_snapshot(root, &path, dirs, files);
            } else {
                let bytes = std::fs::read(&path).expect("read original bytes");
                let modified = std::fs::metadata(&path)
                    .expect("metadata")
                    .modified()
                    .expect("modified time");
                files.push((rel, bytes, modified));
            }
        }
    }

    fn snapshot_tree(root: &Path) -> TreeSnapshot {
        let mut dirs = Vec::new();
        let mut files = Vec::new();
        collect_tree_snapshot(root, root, &mut dirs, &mut files);
        dirs.sort();
        files.sort_by(|a, b| a.0.cmp(&b.0));
        TreeSnapshot { dirs, files }
    }

    fn assert_tree_unchanged(root: &Path, before: &TreeSnapshot) {
        let after = snapshot_tree(root);
        assert_eq!(
            after.dirs, before.dirs,
            "directory listing changed in original root"
        );
        assert_eq!(
            after.files.len(),
            before.files.len(),
            "file count changed in original root"
        );
        for (a, b) in after.files.iter().zip(before.files.iter()) {
            assert_eq!(a.0, b.0, "file listing mismatch");
            assert_eq!(a.1, b.1, "bytes changed for original {:?}", a.0);
            assert_eq!(a.2, b.2, "modified time changed for original {:?}", a.0);
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn originals_are_never_modified_by_scan_derivatives_or_raw_preview() {
        let temp = tempdir().expect("tempdir");
        let db_path = temp.path().join("catalogue.db");
        let cache_dir = temp.path().join("cache");
        let probe_cache = temp.path().join("probe_cache");
        std::fs::create_dir_all(&cache_dir).expect("create cache_dir");

        let pool = init_pool(&db_path).await.expect("init_pool");
        let ctx = test_context();
        let dialog_guard = DialogGuard::default();

        let root_path = temp.path().join("originals_root");
        let sub_dir = root_path.join("sub");
        std::fs::create_dir_all(&sub_dir).expect("create sub_dir");

        let fixtures = fixtures_dir();
        std::fs::copy(
            fixtures.join("image_orientation_1.jpg"),
            root_path.join("photo_1.jpg"),
        )
        .expect("copy jpg1");
        std::fs::copy(
            fixtures.join("image_orientation_6.jpg"),
            sub_dir.join("photo_6.jpg"),
        )
        .expect("copy jpg6");
        std::fs::copy(
            fixtures.join("image_plain.png"),
            root_path.join("plain.png"),
        )
        .expect("copy png");
        std::fs::copy(
            fixtures.join("corrupt_truncated.jpg"),
            root_path.join("corrupt.jpg"),
        )
        .expect("copy corrupt");
        std::fs::copy(
            fixtures.join("not_an_image.txt"),
            root_path.join("notes.txt"),
        )
        .expect("copy txt");
        std::fs::copy(
            fixtures.join("fixture_blocked.svg"),
            root_path.join("blocked.svg"),
        )
        .expect("copy svg");
        std::fs::copy(fixtures.join("not_an_image.txt"), sub_dir.join("shot.dng"))
            .expect("copy dng placeholder");

        let processor = Arc::new(VipsImageProcessor::new().expect("VipsImageProcessor"));
        // Generate a real WebP fixture inside the root before taking the original snapshot.
        processor
            .generate_derivative_atomic(
                &fixtures.join("image_plain.png"),
                &root_path.join("photo.webp"),
                ThumbnailGenOptions {
                    max_edge: 128,
                    quality: 80,
                },
            )
            .expect("create webp original fixture");

        let heic_outcome = probe_heic_decoder(
            processor.clone(),
            Some(fixtures.join("image_orientation_6.heic")),
            probe_cache,
        )
        .await;
        if std::env::var("REQUIRE_HEIC").as_deref() == Ok("1") {
            assert_eq!(
                heic_outcome,
                HeicProbeOutcome::Supported,
                "REQUIRE_HEIC=1 but HEIC decoding is unsupported"
            );
        }
        if heic_outcome == HeicProbeOutcome::Supported {
            std::fs::copy(
                fixtures.join("image_orientation_6.heic"),
                root_path.join("orient6.heic"),
            )
            .expect("copy heic6");
            std::fs::copy(
                fixtures.join("image_display_p3.heic"),
                sub_dir.join("p3.heic"),
            )
            .expect("copy heic p3");
        }

        let target = root_path.clone();
        let add_res = add_root_with_picker(&pool, &ctx, &dialog_guard, None, move || {
            let t = target.clone();
            async move { Some(t) }
        })
        .await
        .expect("add_root");
        let root_id = RootId::from(add_res.root_id.expect("root_id"));

        // Record full bytes, modified times, and directory listing before any processing.
        let before = snapshot_tree(&root_path);

        scan_root(
            &pool,
            &root_id,
            ScanOptions::default(),
            ScanCancel::new(),
            |_| {},
        )
        .await
        .expect("scan_root");

        let jpeg_preview =
            std::fs::read(fixtures.join("image_orientation_6.jpg")).expect("read jpg for dng");
        let raw_extractor = FakeRawExtractor::returning_jpeg(jpeg_preview);
        let svc = DerivativeService::new_with_extractors(
            pool.clone(),
            cache_dir,
            processor,
            raw_extractor.clone(),
            GENERATION_TIMEOUT,
            PROCESSOR_VERSION,
            GENERATION_CONCURRENCY_LIMIT,
        );

        let asset_rows: Vec<(String, Option<String>)> =
            sqlx::query_as("SELECT id, format FROM assets ORDER BY id;")
                .fetch_all(&pool)
                .await
                .expect("list scanned assets");
        assert!(
            asset_rows.len() >= 5,
            "expected at least 5 scanned assets (jpg1, jpg6, png, webp, dng, corrupt)"
        );

        let mut ok_count = 0usize;
        for (id_str, fmt) in &asset_rows {
            let asset_id = AssetId::from(id_str.clone());
            let thumb_res = svc
                .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
                .await;
            let preview_res = svc
                .get_or_generate(&asset_id, DerivativeKind::Preview)
                .await;
            if fmt.as_deref() == Some("dng") {
                assert!(thumb_res.is_ok(), "dng thumb_grid must succeed");
                assert!(preview_res.is_ok(), "dng preview must succeed");
                assert_eq!(raw_extractor.calls(), 1, "raw_preview cached and reused");
            }
            if thumb_res.is_ok() && preview_res.is_ok() {
                ok_count += 1;
            }
        }
        assert!(ok_count >= 5, "good originals must produce derivatives");

        // Commit 1 extension (TASK-3A A): run the real metadata job over the same originals tree.
        let _ = crate::metadata::ExifToolAdapter::new().expect("ExifTool must be available for T0");
        let cancel_flag = std::sync::atomic::AtomicBool::new(false);
        let meta_outcome = crate::jobs::metadata::run_metadata_job_for_root(
            &pool,
            &root_id,
            &crate::metadata::SystemBatchExtractor,
            &cancel_flag,
            |_| {},
        )
        .await;
        assert_eq!(
            meta_outcome,
            crate::jobs::metadata::MetadataJobOutcome::Completed,
            "metadata job over T0 tree must complete"
        );

        assert_tree_unchanged(&root_path, &before);
    }
}
