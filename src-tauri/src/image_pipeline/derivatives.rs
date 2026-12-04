use sqlx::SqlitePool;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::{watch, Semaphore};

use crate::database::{
    get_asset_for_derivative, get_derivative, mark_asset_error, now_ms,
    reconcile_decoder_signature_and_reset_errors, upsert_derivative, DerivativeRow,
};
use crate::domain::{AssetId, AssetStatus, CatalogueError, FileStatus, RootStatus};
use crate::filesystem::blob_to_native;
use crate::image_pipeline::{
    DerivativeGenError, DerivativeKind, ImageProcessor, ThumbnailGenOptions, PROCESSOR_VERSION,
};

pub const GENERATION_CONCURRENCY_LIMIT: usize = 2;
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

/// Coordinates on-demand derivative lookup, single-flight deduplication,
/// bounded concurrency, timeout handling, and atomic cache writes (TASK-2A f-k).
pub struct DerivativeService {
    pool: SqlitePool,
    cache_dir: PathBuf,
    processor: Arc<dyn ImageProcessor>,
    semaphore: Arc<Semaphore>,
    in_flight: Arc<Mutex<HashMap<(AssetId, DerivativeKind), InFlightSender>>>,
    generation_timeout: Duration,
    processor_version: i64,
}

impl DerivativeService {
    pub fn new(pool: SqlitePool, cache_dir: PathBuf, processor: Arc<dyn ImageProcessor>) -> Self {
        Self {
            pool,
            cache_dir,
            processor,
            semaphore: Arc::new(Semaphore::new(GENERATION_CONCURRENCY_LIMIT)),
            in_flight: Arc::new(Mutex::new(HashMap::new())),
            generation_timeout: GENERATION_TIMEOUT,
            processor_version: PROCESSOR_VERSION,
        }
    }

    #[cfg(test)]
    pub fn new_with_config(
        pool: SqlitePool,
        cache_dir: PathBuf,
        processor: Arc<dyn ImageProcessor>,
        generation_timeout: Duration,
        processor_version: i64,
    ) -> Self {
        Self {
            pool,
            cache_dir,
            processor,
            semaphore: Arc::new(Semaphore::new(GENERATION_CONCURRENCY_LIMIT)),
            in_flight: Arc::new(Mutex::new(HashMap::new())),
            generation_timeout,
            processor_version,
        }
    }

    #[cfg(test)]
    pub fn available_permits(&self) -> usize {
        self.semaphore.available_permits()
    }

    #[cfg(test)]
    pub fn in_flight_len(&self) -> usize {
        self.in_flight
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .len()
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
                && row.processor_version == self.processor_version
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

        // 4. Single-flight deduplication per (asset_id, kind).
        // Generation runs in a detached task so aborting one requester does not cancel work
        // for other concurrent requesters or leave the cache half-done.
        let key = (asset_id.clone(), kind);
        let mut rx = {
            let mut guard = self
                .in_flight
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if let Some(existing_tx) = guard.get(&key) {
                existing_tx.subscribe()
            } else {
                let (tx, rx) = watch::channel(None);
                guard.insert(key.clone(), tx.clone());

                let pool = self.pool.clone();
                let processor = Arc::clone(&self.processor);
                let semaphore = Arc::clone(&self.semaphore);
                let in_flight = Arc::clone(&self.in_flight);
                let timeout = self.generation_timeout;
                let processor_version = self.processor_version;
                let spawned_key = key.clone();

                tokio::spawn(async move {
                    struct CleanupGuard {
                        key: (AssetId, DerivativeKind),
                        in_flight: Arc<Mutex<HashMap<(AssetId, DerivativeKind), InFlightSender>>>,
                        tx: InFlightSender,
                        sent: bool,
                    }
                    impl Drop for CleanupGuard {
                        fn drop(&mut self) {
                            let mut guard = self
                                .in_flight
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner);
                            if guard
                                .get(&self.key)
                                .is_some_and(|cur| cur.same_channel(&self.tx))
                            {
                                guard.remove(&self.key);
                            }
                            if !self.sent {
                                let _ = self.tx.send(Some(Err(ProtocolError::NotFound)));
                            }
                        }
                    }

                    let mut cleanup = CleanupGuard {
                        key: spawned_key.clone(),
                        in_flight: Arc::clone(&in_flight),
                        tx,
                        sent: false,
                    };

                    let res = run_generation_task(
                        &pool,
                        processor,
                        semaphore,
                        &in_flight,
                        &cleanup.tx,
                        timeout,
                        processor_version,
                        &spawned_key,
                        orig_path,
                        abs_path,
                        rel_path,
                        fingerprint,
                    )
                    .await;

                    let _ = cleanup.tx.send(Some(res));
                    cleanup.sent = true;
                });

                rx
            }
        };

        let waited = rx.wait_for(|opt| opt.is_some()).await;
        match waited {
            Ok(ref_val) => ref_val
                .as_ref()
                .cloned()
                .unwrap_or(Err(ProtocolError::NotFound)),
            Err(_) => Err(ProtocolError::NotFound),
        }
    }
}

#[allow(clippy::too_many_arguments)]
async fn run_generation_task(
    pool: &SqlitePool,
    processor: Arc<dyn ImageProcessor>,
    semaphore: Arc<Semaphore>,
    in_flight: &Arc<Mutex<HashMap<(AssetId, DerivativeKind), InFlightSender>>>,
    tx: &InFlightSender,
    generation_timeout: Duration,
    processor_version: i64,
    key: &(AssetId, DerivativeKind),
    orig_path: PathBuf,
    abs_path: PathBuf,
    rel_path: String,
    fingerprint: String,
) -> Result<Vec<u8>, ProtocolError> {
    let asset_id = &key.0;
    let kind = key.1;

    // R12 / D47: if every requester disappears while waiting for a permit, drop immediately
    // without touching disk or libvips.
    let permit = tokio::select! {
        biased;
        _ = tx.closed() => {
            let mut guard = in_flight
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if tx.receiver_count() == 0 {
                if guard.get(key).is_some_and(|cur| cur.same_channel(tx)) {
                    guard.remove(key);
                }
                return Err(ProtocolError::NotFound);
            }
            drop(guard);
            semaphore
                .acquire_owned()
                .await
                .map_err(|_| ProtocolError::ServiceUnavailable)?
        }
        acquired = Arc::clone(&semaphore).acquire_owned() => {
            acquired.map_err(|_| ProtocolError::ServiceUnavailable)?
        }
    };

    // Re-check under `in_flight` lock right after permit acquisition so a drop racing with
    // `acquire_owned()` also cancels before `spawn_blocking` starts.
    {
        let mut guard = in_flight
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if tx.receiver_count() == 0 {
            if guard.get(key).is_some_and(|cur| cur.same_channel(tx)) {
                guard.remove(key);
            }
            return Err(ProtocolError::NotFound);
        }
    }

    let options = kind.options();
    let abs_path_for_blocking = abs_path.clone();
    let orig_path_for_blocking = orig_path.clone();

    // Move `permit` into the blocking task so that on timeout it stays held until
    // the blocking libvips call finishes (TASK-2A j).
    let blocking_handle = tokio::task::spawn_blocking(move || {
        let _held_permit = permit;
        processor.generate_derivative_atomic(
            &orig_path_for_blocking,
            &abs_path_for_blocking,
            options,
        )
    });

    let timed = tokio::time::timeout(generation_timeout, blocking_handle).await;

    let thumb_res = match timed {
        Err(_elapsed) => {
            // Timeout answers 503 and does NOT mark the asset as `error`.
            return Err(ProtocolError::ServiceUnavailable);
        }
        Ok(Err(_join_err)) => {
            return Err(ProtocolError::NotFound);
        }
        Ok(Ok(Err(gen_err))) => {
            match gen_err {
                DerivativeGenError::DecodeFailed => {
                    // R11a / D46a: re-check off-executor that the original is still readable
                    // and the root is still Active before persisting `assets.status = 'error'`.
                    let orig_for_recheck = orig_path.clone();
                    let still_openable = tokio::task::spawn_blocking(move || {
                        std::fs::File::open(&orig_for_recheck).is_ok()
                    })
                    .await
                    .unwrap_or(false);

                    if still_openable {
                        if let Ok(mut conn) = pool.acquire().await {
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
            return Err(ProtocolError::NotFound);
        }
        Ok(Ok(Ok(res))) => res,
    };

    let bytes = tokio::fs::read(&abs_path)
        .await
        .map_err(|_| ProtocolError::NotFound)?;
    if bytes.is_empty() {
        return Err(ProtocolError::NotFound);
    }

    let generated_at = now_ms().unwrap_or(0);
    let row = DerivativeRow {
        id: crate::domain::new_id(),
        asset_id: asset_id.clone(),
        kind: kind.as_str().to_string(),
        cache_relative_path: rel_path,
        width: i64::from(thumb_res.width),
        height: i64::from(thumb_res.height),
        source_fingerprint: fingerprint,
        processor_version,
        generated_at_ms: generated_at,
    };

    if let Ok(mut conn) = pool.acquire().await {
        let _ = upsert_derivative(&mut conn, &row).await;
    }

    Ok(bytes)
}

/// Outcome of probing the bundled HEIC fixture at startup (R11b, D46b).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeicProbeOutcome {
    Supported,
    Unsupported,
    Unknown,
}

/// Locates the bundled `image_orientation_6.heic` fixture in packaged or dev builds.
pub fn find_bundled_heic_fixture(resource_dir: Option<&Path>) -> Option<PathBuf> {
    const NAME: &str = "image_orientation_6.heic";

    if let Some(dir) = resource_dir {
        for rel in [
            format!("resources/fixtures/{NAME}"),
            format!("fixtures/{NAME}"),
        ] {
            let cand = dir.join(rel);
            if cand.is_file() {
                return Some(cand);
            }
        }
    }

    if let Ok(exe) = std::env::current_exe() {
        if let Some(parent) = exe.parent() {
            if let Some(contents) = parent.parent() {
                for rel in [
                    format!("Resources/resources/fixtures/{NAME}"),
                    format!("Resources/fixtures/{NAME}"),
                ] {
                    let cand = contents.join(rel);
                    if cand.is_file() {
                        return Some(cand);
                    }
                }
            }
            for rel in [
                format!("resources/fixtures/{NAME}"),
                format!("fixtures/{NAME}"),
            ] {
                let cand = parent.join(rel);
                if cand.is_file() {
                    return Some(cand);
                }
            }
        }
    }

    if let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR") {
        let base = PathBuf::from(manifest_dir);
        let staged = base.join("resources").join("fixtures").join(NAME);
        if staged.is_file() {
            return Some(staged);
        }
        if let Some(repo_root) = base.parent() {
            let gen = repo_root
                .join("tests")
                .join("fixtures")
                .join("generated")
                .join(NAME);
            if gen.is_file() {
                return Some(gen);
            }
        }
    }

    let compile_manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    let compile_staged = compile_manifest
        .join("resources")
        .join("fixtures")
        .join(NAME);
    if compile_staged.is_file() {
        return Some(compile_staged);
    }
    if let Some(repo_root) = compile_manifest.parent() {
        let compile_gen = repo_root
            .join("tests")
            .join("fixtures")
            .join("generated")
            .join(NAME);
        if compile_gen.is_file() {
            return Some(compile_gen);
        }
    }

    let cwd_gen = PathBuf::from("tests")
        .join("fixtures")
        .join("generated")
        .join(NAME);
    if cwd_gen.is_file() {
        return Some(cwd_gen);
    }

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
        let svc = Arc::new(DerivativeService::new_with_config(
            fix.pool.clone(),
            fix.cache_dir.clone(),
            slow_proc.clone(),
            Duration::from_millis(200),
            PROCESSOR_VERSION,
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
            GENERATION_CONCURRENCY_LIMIT - 1,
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
            if svc.available_permits() == GENERATION_CONCURRENCY_LIMIT {
                break;
            }
            tokio::task::yield_now().await;
        }
        assert_eq!(slow_proc.finished.load(Ordering::SeqCst), 1);
        assert_eq!(svc.available_permits(), GENERATION_CONCURRENCY_LIMIT);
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
        let svc = Arc::new(DerivativeService::new(
            fix.pool.clone(),
            fix.cache_dir.clone(),
            proc,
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
        for _ in 0..GENERATION_CONCURRENCY_LIMIT {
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
}
