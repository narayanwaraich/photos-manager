use serde::Serialize;
use sqlx::SqlitePool;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::watch;

use crate::database::{
    get_asset_for_derivative, get_derivative, mark_asset_error, now_ms,
    reconcile_decoder_signature_and_reset_errors, upsert_derivative, DerivativeRow,
};
use crate::domain::{AssetId, AssetStatus, CatalogueError, FileStatus, RootStatus};
use crate::filesystem::blob_to_native;
use crate::image_pipeline::queue::GenerationQueue;
use crate::image_pipeline::{
    DerivativeGenError, DerivativeKind, ImageProcessor, ThumbnailGenOptions, PROCESSOR_VERSION,
};

// Shipped worker count from A2(k) benchmark on 2-6 MB JPEGs (V1: 1w=37.55/s, 2w=74.48/s, 4w=133.89/s;
// smallest count >= 90% of best 133.89/s is 4).
pub const GENERATION_CONCURRENCY_LIMIT: usize = 4;
pub const GENERATION_TIMEOUT: Duration = Duration::from_secs(30);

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
    format!("derivatives/{}/{}/{}.webp", kind.as_str(), prefix, id_str)
}

/// Joins a `/` relative cache path onto `cache_dir` cleanly on both macOS and Windows.
pub fn resolve_cache_path(cache_dir: &Path, rel_path: &str) -> PathBuf {
    let mut path = cache_dir.to_path_buf();
    for segment in rel_path.split('/') {
        path.push(segment);
    }
    path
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
}

struct SchedulerState {
    queue: GenerationQueue,
    pending: HashMap<(AssetId, DerivativeKind), PendingJob>,
    in_flight: HashMap<(AssetId, DerivativeKind), InFlightSender>,
    active_workers: usize,
    max_workers: usize,
    stats: ThumbnailStats,
}

struct SchedulerShared {
    pool: SqlitePool,
    processor: Arc<dyn ImageProcessor>,
    state: Mutex<SchedulerState>,
    generation_timeout: Duration,
    processor_version: i64,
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
        let shared = Arc::new(SchedulerShared {
            pool: pool.clone(),
            processor,
            state: Mutex::new(SchedulerState {
                queue: GenerationQueue::new(),
                pending: HashMap::new(),
                in_flight: HashMap::new(),
                active_workers: 0,
                max_workers: max_workers.max(1),
                stats: ThumbnailStats::default(),
            }),
            generation_timeout,
            processor_version,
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
    let orig_path_for_blocking = job.orig_path.clone();
    let abs_path_for_blocking = job.abs_path.clone();

    // Move `slot_guard` into `spawn_blocking` so on timeout it stays held until the
    // blocking call finishes and immediately frees the worker slot upon return.
    let blocking_handle = tokio::task::spawn_blocking(move || {
        let _held_slot = slot_guard;
        processor.generate_derivative_atomic(
            &orig_path_for_blocking,
            &abs_path_for_blocking,
            options,
        )
    });

    let timed = tokio::time::timeout(shared.generation_timeout, blocking_handle).await;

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
                    let orig_for_recheck = job.orig_path.clone();
                    let still_openable = tokio::task::spawn_blocking(move || {
                        std::fs::File::open(&orig_for_recheck).is_ok()
                    })
                    .await
                    .unwrap_or(false);

                    if still_openable {
                        if let Ok(mut conn) = shared.pool.acquire().await {
                            let still_active = matches!(
                                get_asset_for_derivative(&mut conn, asset_id).await,
                                Ok(Some(src))
                                    if src.root_status == RootStatus::Active
                                        && src.file_status != FileStatus::Inaccessible
                                        && src.file_status != FileStatus::Missing
                            );
                            if still_active {
                                let ts = now_ms().unwrap_or(0);
                                let _ = mark_asset_error(&mut conn, asset_id, ts).await;
                            }
                        }
                    }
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
    };

    if let Ok(mut conn) = shared.pool.acquire().await {
        let _ = upsert_derivative(&mut conn, &row).await;
    }

    finalize_in_flight(shared, key, &job.tx, true);
    Some(Ok(bytes))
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
        let root_bytes = root_path.to_string_lossy().as_bytes().to_vec();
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
            .bind(key)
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
}
