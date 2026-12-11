use sqlx::SqlitePool;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use crate::commands::error::fixed_message_for_code;
use crate::database::{
    self, FinalizeJobParams, MetadataQueueCursor, MetadataWriteItem, NewJobParams,
};
use crate::domain::{RootId, RootStatus};
use crate::filesystem::blob_to_native;
use crate::image_pipeline::derivatives::is_original_and_root_still_accessible;
use crate::metadata::{
    current_utc_year, extract_batch_with_bisection, fallback_failed_metadata,
    normalize_exiftool_item, BatchError, BatchExtractor, METADATA_BATCH_SIZE, METADATA_VERSION,
};
use crate::scanner::classify::is_raw_extension;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum MetadataJobOutcome {
    Completed,
    Cancelled,
    Failed { error_code: &'static str },
}

/// Executes a resumable, catalogue-queued metadata extraction job for `root_id` (TASK-3A A3, A7).
///
/// - Selects batches newest-first via keyset `(modified_at_ms, id) < (?, ?)`.
/// - Runs one batch at a time (at most one `EXIFTOOL_SEMAPHORE` permit).
/// - Never holds a SQLite write transaction while ExifTool runs.
/// - Re-checks vanished files and offline roots using R11(a)'s `is_original_and_root_still_accessible`
///   before writing any `failed` mark.
/// - Prunes finished `metadata` jobs independently of `scan` jobs (`keep_count = 20`).
pub async fn run_metadata_job_for_root<F>(
    pool: &SqlitePool,
    root_id: &RootId,
    extractor: &dyn BatchExtractor,
    cancel_flag: &AtomicBool,
    on_progress: F,
) -> MetadataJobOutcome
where
    F: Fn(u64) + Send + Sync,
{
    let job_id = uuid::Uuid::now_v7().to_string();
    let started_ms = database::now_ms().unwrap_or(0);
    let payload_json = serde_json::json!({ "root_id": root_id.as_str() }).to_string();

    {
        let mut conn = match pool.acquire().await {
            Ok(c) => c,
            Err(_) => {
                return MetadataJobOutcome::Failed {
                    error_code: "database",
                };
            }
        };
        if database::insert_job(
            &mut conn,
            &NewJobParams {
                id: &job_id,
                root_id: Some(root_id.as_str()),
                job_type: "metadata",
                status: "running",
                priority: 20,
                payload_json: &payload_json,
                now_ms: started_ms,
            },
        )
        .await
        .is_err()
        {
            return MetadataJobOutcome::Failed {
                error_code: "database",
            };
        }
    }

    let mut cursor: Option<MetadataQueueCursor> = None;
    let mut processed_total: i64 = 0;
    let mut error_total: u64 = 0;
    let mut last_db_progress = Instant::now();
    let now_year = current_utc_year();

    let mut terminal_status = "completed";
    let mut terminal_error_code: Option<&'static str> = None;

    loop {
        if cancel_flag.load(Ordering::SeqCst) {
            terminal_status = "cancelled";
            break;
        }

        // Verify root is still Active in DB and reachable on disk at each batch boundary.
        let root_ok = {
            let mut conn = match pool.acquire().await {
                Ok(c) => c,
                Err(_) => {
                    terminal_status = "failed";
                    terminal_error_code = Some("database");
                    break;
                }
            };
            match database::roots::get_root(&mut conn, root_id).await {
                Ok(Some(r)) if r.status == RootStatus::Active => {
                    let root_path = blob_to_native(&r.path_native);
                    tokio::task::spawn_blocking(move || root_path.is_dir())
                        .await
                        .unwrap_or(false)
                }
                _ => false,
            }
        };
        if !root_ok {
            terminal_status = "cancelled";
            break;
        }

        let batch = {
            let mut conn = match pool.acquire().await {
                Ok(c) => c,
                Err(_) => {
                    terminal_status = "failed";
                    terminal_error_code = Some("database");
                    break;
                }
            };
            match database::select_metadata_queue_batch(
                &mut conn,
                root_id,
                METADATA_VERSION,
                cursor.as_ref(),
                METADATA_BATCH_SIZE as i64,
            )
            .await
            {
                Ok(b) => b,
                Err(_) => {
                    terminal_status = "failed";
                    terminal_error_code = Some("database");
                    break;
                }
            }
        };

        if batch.is_empty() {
            break;
        }

        cursor = batch.last().map(|last| MetadataQueueCursor {
            modified_at_ms: last.modified_at_ms,
            file_id: last.file_id.clone(),
        });

        let mut abs_paths: Vec<PathBuf> = Vec::with_capacity(batch.len());
        for item in &batch {
            let root_path = blob_to_native(&item.root_path_native);
            let rel_path = blob_to_native(&item.rel_path_native);
            abs_paths.push(root_path.join(rel_path));
        }

        let extracted = match extract_batch_with_bisection(extractor, &abs_paths).await {
            Ok(res) => res,
            Err(BatchError::ExecutableNotFound) => {
                // Environmental failure (D46): stop job without marking any file failed.
                terminal_status = "failed";
                terminal_error_code = Some("exiftool_unavailable");
                break;
            }
            Err(other) => {
                terminal_status = "failed";
                terminal_error_code = Some(other.error_code());
                break;
            }
        };

        let extracted_at_ms = database::now_ms().unwrap_or(0);
        let mut normalized_rows = Vec::with_capacity(batch.len());
        let mut root_went_offline = false;

        for (idx, item) in batch.iter().enumerate() {
            let abs_path = &abs_paths[idx];
            match &extracted[idx] {
                Ok(map) => {
                    let is_raw = item.format.as_deref().is_some_and(is_raw_extension)
                        || PathBuf::from(&item.file_name)
                            .extension()
                            .and_then(|e| e.to_str())
                            .is_some_and(is_raw_extension);
                    let mut norm = normalize_exiftool_item(
                        map,
                        &item.file_name,
                        item.modified_at_ms,
                        is_raw,
                        now_year,
                    );
                    if norm.extraction_status == crate::metadata::MetadataExtractionStatus::Failed {
                        // Signal 3: Re-check original and root with the exact R11(a) helper before writing `failed`.
                        if !is_original_and_root_still_accessible(pool, &item.asset_id, abs_path)
                            .await
                        {
                            let root_path = blob_to_native(&item.root_path_native);
                            let root_dir_ok =
                                tokio::task::spawn_blocking(move || root_path.is_dir())
                                    .await
                                    .unwrap_or(false);
                            if !root_dir_ok {
                                root_went_offline = true;
                                break;
                            }
                            continue;
                        }
                        error_total += 1;
                    } else if norm.extraction_status
                        == crate::metadata::MetadataExtractionStatus::Unsupported
                    {
                        norm.error_code = None;
                    }
                    normalized_rows.push((idx, norm));
                }
                Err(code) => {
                    // Signal 3: Re-check original and root with the exact R11(a) helper before writing `failed`.
                    if !is_original_and_root_still_accessible(pool, &item.asset_id, abs_path).await
                    {
                        let root_path = blob_to_native(&item.root_path_native);
                        let root_dir_ok = tokio::task::spawn_blocking(move || root_path.is_dir())
                            .await
                            .unwrap_or(false);
                        if !root_dir_ok {
                            root_went_offline = true;
                            break;
                        }
                        continue;
                    }
                    error_total += 1;
                    normalized_rows.push((
                        idx,
                        fallback_failed_metadata(
                            &item.file_name,
                            item.modified_at_ms,
                            code,
                            now_year,
                        ),
                    ));
                }
            }
        }

        if root_went_offline {
            // Stop cleanly without writing `failed` marks when root went offline mid-batch.
            terminal_status = "cancelled";
            break;
        }

        if !normalized_rows.is_empty() {
            let mut tx = match pool.begin().await {
                Ok(t) => t,
                Err(_) => {
                    terminal_status = "failed";
                    terminal_error_code = Some("database");
                    break;
                }
            };
            let write_items: Vec<MetadataWriteItem<'_>> = normalized_rows
                .iter()
                .map(|(idx, norm)| {
                    let b = &batch[*idx];
                    MetadataWriteItem {
                        asset_id: &b.asset_id,
                        source_size_bytes: b.size_bytes,
                        source_modified_at_ms: b.modified_at_ms,
                        source_name: &b.file_name,
                        metadata_version: METADATA_VERSION,
                        extracted_at_ms,
                        normalized: norm,
                    }
                })
                .collect();

            if database::write_metadata_batch(&mut tx, &write_items)
                .await
                .is_err()
                || tx.commit().await.is_err()
            {
                terminal_status = "failed";
                terminal_error_code = Some("database");
                break;
            }

            let delta = write_items.len() as u64;
            processed_total += delta as i64;
            on_progress(delta);
        }

        if last_db_progress.elapsed() >= Duration::from_secs(1) {
            if let Ok(mut conn) = pool.acquire().await {
                let now = database::now_ms().unwrap_or(0);
                let _ =
                    database::update_job_progress(&mut conn, &job_id, processed_total, now).await;
                last_db_progress = Instant::now();
            }
        }
    }

    let finished_ms = database::now_ms().unwrap_or(0);
    let err_msg = terminal_error_code.map(fixed_message_for_code);
    if let Ok(mut tx) = pool.begin_with("BEGIN IMMEDIATE").await {
        let _ = database::finalize_job(
            &mut tx,
            &FinalizeJobParams {
                id: &job_id,
                status: terminal_status,
                progress_done: processed_total,
                warning_count: 0,
                error_count: error_total,
                error_code: terminal_error_code,
                error_message: err_msg,
                finished_at_ms: finished_ms,
                updated_at_ms: finished_ms,
            },
        )
        .await;
        let _ =
            database::prune_finished_jobs_for_kind(&mut tx, root_id.as_str(), "metadata", 20).await;
        let _ = tx.commit().await;
    }

    match terminal_status {
        "completed" => MetadataJobOutcome::Completed,
        "cancelled" => MetadataJobOutcome::Cancelled,
        _ => MetadataJobOutcome::Failed {
            error_code: terminal_error_code.unwrap_or("internal"),
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::commands::{
        add_root_with_picker, count_assets_impl, list_assets_impl, AssetFilterDto, DialogGuard,
        ListAssetsRequestDto,
    };
    use crate::database::{
        count_total_jobs, get_asset_metadata_details, init_pool, insert_asset_with_primary_file,
        insert_file, insert_folder, insert_job, insert_root, prune_finished_jobs, AssetRow,
        FileRow, FolderRow, RootRow,
    };
    use crate::domain::{
        AssetId, AssetKind, AssetStatus, FileId, FileStatus, FolderId, FolderStatus,
    };
    use crate::image_pipeline::derivatives::DerivativeService;
    use crate::image_pipeline::vips::VipsImageProcessor;
    use crate::image_pipeline::DerivativeKind;
    use crate::jobs::{JobManager, ScanEvent};
    use crate::library::ProtectedContext;
    use crate::metadata::{ExifToolAdapter, SystemBatchExtractor};
    use crate::scanner::{scan_root, ScanCancel, ScanOptions};
    use serde_json::{Map, Value};
    use std::collections::{BTreeMap, HashMap, HashSet};
    use std::future::Future;
    use std::path::Path;
    use std::pin::Pin;
    use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};
    use std::sync::{Arc, Mutex};
    use tempfile::tempdir;

    fn test_protected_ctx() -> ProtectedContext {
        ProtectedContext::synthetic_unix(
            &["tmp_app_data"],
            &["users", "alice"],
            &["users"],
            &["volumes"],
            &[&["system"]],
        )
    }

    fn fixtures_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .parent()
            .expect("workspace root")
            .join("tests")
            .join("fixtures")
            .join("generated")
            .canonicalize()
            .expect("canonicalize fixtures dir")
    }

    struct CountingBatchExtractor<E> {
        inner: E,
        calls: AtomicUsize,
    }

    impl<E> CountingBatchExtractor<E> {
        fn new(inner: E) -> Self {
            Self {
                inner,
                calls: AtomicUsize::new(0),
            }
        }
    }

    impl<E: BatchExtractor> BatchExtractor for CountingBatchExtractor<E> {
        fn extract_batch<'a>(
            &'a self,
            paths: &'a [PathBuf],
            timeout: Duration,
            max_output_bytes: usize,
        ) -> Pin<Box<dyn Future<Output = Result<Vec<Map<String, Value>>, BatchError>> + Send + 'a>>
        {
            self.calls.fetch_add(1, AtomicOrdering::SeqCst);
            self.inner.extract_batch(paths, timeout, max_output_bytes)
        }
    }

    struct StubBatchExtractor {
        calls: AtomicUsize,
        handler:
            Box<dyn Fn(&[PathBuf]) -> Result<Vec<Map<String, Value>>, BatchError> + Send + Sync>,
    }

    impl StubBatchExtractor {
        fn new<F>(handler: F) -> Self
        where
            F: Fn(&[PathBuf]) -> Result<Vec<Map<String, Value>>, BatchError>
                + Send
                + Sync
                + 'static,
        {
            Self {
                calls: AtomicUsize::new(0),
                handler: Box::new(handler),
            }
        }
    }

    impl BatchExtractor for StubBatchExtractor {
        fn extract_batch<'a>(
            &'a self,
            paths: &'a [PathBuf],
            _timeout: Duration,
            _max_output_bytes: usize,
        ) -> Pin<Box<dyn Future<Output = Result<Vec<Map<String, Value>>, BatchError>> + Send + 'a>>
        {
            self.calls.fetch_add(1, AtomicOrdering::SeqCst);
            let res = (self.handler)(paths);
            Box::pin(async move { res })
        }
    }

    async fn setup_scanned_root(
        files: &[(&str, &str)],
    ) -> (tempfile::TempDir, SqlitePool, RootId, PathBuf) {
        let temp = tempdir().expect("tempdir");
        let db_path = temp.path().join("cat.db");
        let pool = init_pool(&db_path).await.expect("init_pool");
        let root_path = temp.path().join("root");
        std::fs::create_dir_all(&root_path).expect("mkdir root");
        let fixtures = fixtures_dir();
        for (src, dst) in files {
            let dst_path = root_path.join(dst);
            if let Some(p) = dst_path.parent() {
                std::fs::create_dir_all(p).expect("mkdir parent");
            }
            std::fs::copy(fixtures.join(src), dst_path).expect("copy fixture");
        }
        let ctx = test_protected_ctx();
        let dg = DialogGuard::default();
        let target = root_path.clone();
        let add_res = add_root_with_picker(&pool, &ctx, &dg, None, move || {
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
        (temp, pool, root_id, root_path)
    }

    #[tokio::test]
    async fn exiftool_unavailable_does_not_mark_failed() {
        let (_temp, pool, root_id, _root_path) =
            setup_scanned_root(&[("image_orientation_1.jpg", "a.jpg")]).await;
        let extractor = StubBatchExtractor::new(|_| Err(BatchError::ExecutableNotFound));
        let cancel = AtomicBool::new(false);

        let outcome = run_metadata_job_for_root(&pool, &root_id, &extractor, &cancel, |_| {}).await;
        assert_eq!(
            outcome,
            MetadataJobOutcome::Failed {
                error_code: "exiftool_unavailable"
            }
        );

        let count_meta: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM asset_metadata;")
            .fetch_one(&pool)
            .await
            .expect("count asset_metadata");
        assert_eq!(
            count_meta.0, 0,
            "exiftool_unavailable must leave all assets queued with no failed marks"
        );
    }

    #[tokio::test]
    async fn vanished_file_is_not_marked_failed() {
        let (_temp, pool, root_id, root_path) =
            setup_scanned_root(&[("image_orientation_1.jpg", "vanished.jpg")]).await;
        // Delete original file on disk AFTER scan, before metadata job runs.
        std::fs::remove_file(root_path.join("vanished.jpg")).expect("remove original");

        let extractor = StubBatchExtractor::new(|_| Err(BatchError::Crashed));
        let cancel = AtomicBool::new(false);
        let outcome = run_metadata_job_for_root(&pool, &root_id, &extractor, &cancel, |_| {}).await;
        assert_eq!(outcome, MetadataJobOutcome::Completed);

        let count_meta: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM asset_metadata;")
            .fetch_one(&pool)
            .await
            .expect("count asset_metadata");
        assert_eq!(
            count_meta.0, 0,
            "vanished original must not receive a failed mark"
        );
    }

    #[tokio::test]
    async fn offline_root_stops_the_job_without_marks() {
        let (_temp, pool, root_id, root_path) =
            setup_scanned_root(&[("image_orientation_1.jpg", "a.jpg")]).await;
        // Remove the entire root directory to simulate an offline drive mid-run.
        std::fs::remove_dir_all(&root_path).expect("remove root dir");

        let extractor = StubBatchExtractor::new(|_| Err(BatchError::Crashed));
        let cancel = AtomicBool::new(false);
        let outcome = run_metadata_job_for_root(&pool, &root_id, &extractor, &cancel, |_| {}).await;
        assert_eq!(outcome, MetadataJobOutcome::Cancelled);

        let count_meta: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM asset_metadata;")
            .fetch_one(&pool)
            .await
            .expect("count asset_metadata");
        assert_eq!(count_meta.0, 0);
        assert_eq!(extractor.calls.load(AtomicOrdering::SeqCst), 0);
    }

    #[tokio::test]
    async fn changed_file_is_extracted_again() {
        let (_temp, pool, root_id, root_path) =
            setup_scanned_root(&[("image_orientation_1.jpg", "photo.jpg")]).await;

        let extractor = StubBatchExtractor::new(|batch| {
            Ok(batch
                .iter()
                .map(|_| {
                    let mut m = Map::new();
                    m.insert("File:ImageWidth".into(), Value::from(640));
                    m.insert("File:ImageHeight".into(), Value::from(480));
                    m
                })
                .collect())
        });
        let cancel = AtomicBool::new(false);
        run_metadata_job_for_root(&pool, &root_id, &extractor, &cancel, |_| {}).await;
        assert_eq!(extractor.calls.load(AtomicOrdering::SeqCst), 1);

        // Second run with nothing changed should not call extractor.
        run_metadata_job_for_root(&pool, &root_id, &extractor, &cancel, |_| {}).await;
        assert_eq!(extractor.calls.load(AtomicOrdering::SeqCst), 1);

        // Touch file's modified time (without changing size or name), rescan, and verify next run picks it up.
        let p = root_path.join("photo.jpg");
        let f = std::fs::OpenOptions::new()
            .write(true)
            .open(&p)
            .expect("open");
        f.set_modified(std::time::SystemTime::now() + Duration::from_secs(10))
            .expect("set_modified");
        drop(f);

        scan_root(
            &pool,
            &root_id,
            ScanOptions::default(),
            ScanCancel::new(),
            |_| {},
        )
        .await
        .expect("rescan");
        run_metadata_job_for_root(&pool, &root_id, &extractor, &cancel, |_| {}).await;
        assert_eq!(
            extractor.calls.load(AtomicOrdering::SeqCst),
            2,
            "changed file must be extracted again"
        );
    }

    #[tokio::test]
    async fn renamed_file_is_picked_up_again() {
        let (_temp, pool, root_id, root_path) =
            setup_scanned_root(&[("image_orientation_1.jpg", "old_name.jpg")]).await;

        let extractor = StubBatchExtractor::new(|batch| {
            Ok(batch
                .iter()
                .map(|_| {
                    let mut m = Map::new();
                    m.insert("File:ImageWidth".into(), Value::from(640));
                    m.insert("File:ImageHeight".into(), Value::from(480));
                    m
                })
                .collect())
        });
        let cancel = AtomicBool::new(false);
        run_metadata_job_for_root(&pool, &root_id, &extractor, &cancel, |_| {}).await;
        assert_eq!(extractor.calls.load(AtomicOrdering::SeqCst), 1);

        std::fs::rename(
            root_path.join("old_name.jpg"),
            root_path.join("new_name.jpg"),
        )
        .expect("rename");
        scan_root(
            &pool,
            &root_id,
            ScanOptions::default(),
            ScanCancel::new(),
            |_| {},
        )
        .await
        .expect("rescan");

        run_metadata_job_for_root(&pool, &root_id, &extractor, &cancel, |_| {}).await;
        assert_eq!(
            extractor.calls.load(AtomicOrdering::SeqCst),
            2,
            "renamed file must be picked up again because source_name differs"
        );
    }

    #[tokio::test]
    async fn old_metadata_version_is_extracted_again() {
        let (_temp, pool, root_id, _root_path) =
            setup_scanned_root(&[("image_orientation_1.jpg", "v.jpg")]).await;

        let extractor = StubBatchExtractor::new(|batch| {
            Ok(batch
                .iter()
                .map(|_| {
                    let mut m = Map::new();
                    m.insert("File:ImageWidth".into(), Value::from(640));
                    m.insert("File:ImageHeight".into(), Value::from(480));
                    m
                })
                .collect())
        });
        let cancel = AtomicBool::new(false);
        run_metadata_job_for_root(&pool, &root_id, &extractor, &cancel, |_| {}).await;
        assert_eq!(extractor.calls.load(AtomicOrdering::SeqCst), 1);

        // Downgrade metadata_version to 0 in DB.
        sqlx::query("UPDATE asset_metadata SET metadata_version = 0;")
            .execute(&pool)
            .await
            .expect("downgrade version");

        run_metadata_job_for_root(&pool, &root_id, &extractor, &cancel, |_| {}).await;
        assert_eq!(
            extractor.calls.load(AtomicOrdering::SeqCst),
            2,
            "older metadata_version must be re-extracted"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn metadata_job_uses_at_most_one_exiftool_permit() {
        // Setup 120 files (> METADATA_BATCH_SIZE) so multiple sequential batches run.
        let mut pairs = Vec::with_capacity(120);
        let names: Vec<String> = (0..120).map(|i| format!("img_{i:03}.jpg")).collect();
        for name in &names {
            pairs.push(("image_orientation_1.jpg", name.as_str()));
        }
        let (_temp, pool, root_id, _root_path) = setup_scanned_root(&pairs).await;

        let current_active = Arc::new(AtomicUsize::new(0));
        let max_active = Arc::new(AtomicUsize::new(0));
        let cur_c = Arc::clone(&current_active);
        let max_c = Arc::clone(&max_active);

        struct PermitCountingExtractor {
            cur: Arc<AtomicUsize>,
            max: Arc<AtomicUsize>,
        }

        impl BatchExtractor for PermitCountingExtractor {
            fn extract_batch<'a>(
                &'a self,
                paths: &'a [PathBuf],
                _timeout: Duration,
                _max_output_bytes: usize,
            ) -> Pin<
                Box<dyn Future<Output = Result<Vec<Map<String, Value>>, BatchError>> + Send + 'a>,
            > {
                Box::pin(async move {
                    let prev = self.cur.fetch_add(1, AtomicOrdering::SeqCst) + 1;
                    self.max.fetch_max(prev, AtomicOrdering::SeqCst);
                    tokio::task::yield_now().await;
                    let out = paths
                        .iter()
                        .map(|_| {
                            let mut m = Map::new();
                            m.insert("File:ImageWidth".into(), Value::from(640));
                            m.insert("File:ImageHeight".into(), Value::from(480));
                            m
                        })
                        .collect();
                    self.cur.fetch_sub(1, AtomicOrdering::SeqCst);
                    Ok(out)
                })
            }
        }

        let extractor = PermitCountingExtractor {
            cur: cur_c,
            max: max_c,
        };
        let cancel = AtomicBool::new(false);
        let outcome = run_metadata_job_for_root(&pool, &root_id, &extractor, &cancel, |_| {}).await;
        assert_eq!(outcome, MetadataJobOutcome::Completed);
        assert_eq!(
            max_active.load(AtomicOrdering::SeqCst),
            1,
            "metadata job must run one batch at a time (at most 1 ExifTool permit)"
        );
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn metadata_job_is_cancelled_by_a_scan_at_a_batch_boundary() {
        let mut pairs = Vec::with_capacity(110);
        let names: Vec<String> = (0..110).map(|i| format!("c_{i:03}.jpg")).collect();
        for name in &names {
            pairs.push(("image_orientation_1.jpg", name.as_str()));
        }
        let (_temp, pool, root_id, _root_path) = setup_scanned_root(&pairs).await;

        let (entered_tx, entered_rx) = tokio::sync::oneshot::channel::<()>();
        let entered_tx = Arc::new(Mutex::new(Some(entered_tx)));
        let release_notify = Arc::new(tokio::sync::Notify::new());

        struct BlockingFirstBatchExtractor {
            entered_tx: Arc<Mutex<Option<tokio::sync::oneshot::Sender<()>>>>,
            release: Arc<tokio::sync::Notify>,
            calls: AtomicUsize,
        }

        impl BatchExtractor for BlockingFirstBatchExtractor {
            fn extract_batch<'a>(
                &'a self,
                paths: &'a [PathBuf],
                _timeout: Duration,
                _max_output_bytes: usize,
            ) -> Pin<
                Box<dyn Future<Output = Result<Vec<Map<String, Value>>, BatchError>> + Send + 'a>,
            > {
                Box::pin(async move {
                    let call_idx = self.calls.fetch_add(1, AtomicOrdering::SeqCst);
                    if call_idx == 0 {
                        if let Some(tx) = self
                            .entered_tx
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner)
                            .take()
                        {
                            let _ = tx.send(());
                        }
                        self.release.notified().await;
                    }
                    Ok(paths
                        .iter()
                        .map(|_| {
                            let mut m = Map::new();
                            m.insert("File:ImageWidth".into(), Value::from(640));
                            m.insert("File:ImageHeight".into(), Value::from(480));
                            m
                        })
                        .collect())
                })
            }
        }

        let extractor = Arc::new(BlockingFirstBatchExtractor {
            entered_tx,
            release: Arc::clone(&release_notify),
            calls: AtomicUsize::new(0),
        });
        let bg = crate::jobs::BackgroundCoordinator::new_with_extractor(
            pool.clone(),
            Arc::new(Mutex::new(HashSet::new())),
            extractor.clone(),
            Arc::new(|p| p.is_dir()),
            Arc::new(crate::library::volume::describe_volume),
        );
        let jm = Arc::new(JobManager::new(pool.clone()));
        jm.set_background_coordinator(Arc::clone(&bg));

        let bg_handle = tokio::spawn({
            let bg_run = Arc::clone(&bg);
            async move {
                bg_run.run_pending_until_idle().await;
            }
        });

        entered_rx.await.expect("first batch entered");

        // Starting a scan must signal cancellation to the running metadata job.
        let (scan_done_tx, scan_done_rx) = tokio::sync::oneshot::channel();
        let scan_done_tx = Arc::new(Mutex::new(Some(scan_done_tx)));
        jm.start_scan_impl(root_id.clone(), move |ev| {
            if matches!(ev, ScanEvent::Finished { .. } | ScanEvent::Failed { .. }) {
                if let Some(tx) = scan_done_tx
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner)
                    .take()
                {
                    let _ = tx.send(());
                }
            }
        })
        .await
        .expect("start_scan");

        release_notify.notify_waiters();
        bg_handle.await.expect("bg handle");
        scan_done_rx.await.expect("scan finished");

        // Only 1 batch (<= 50 files) ran before cancelling at the batch boundary.
        assert_eq!(extractor.calls.load(AtomicOrdering::SeqCst), 1);
    }

    #[tokio::test]
    async fn job_pruning_is_per_kind() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("prune_kind.db"))
            .await
            .expect("init_pool");
        let mut conn = pool.acquire().await.expect("acquire");

        let root_id = RootId::from("r_prune");
        insert_root(
            &mut conn,
            &RootRow {
                id: root_id.clone(),
                volume_id: None,
                label: "Root".into(),
                path_display: "/photos".into(),
                path_native: b"/photos".to_vec(),
                status: RootStatus::Active,
                follow_symlinks: false,
                include_hidden: false,
                created_at_ms: 1000,
                updated_at_ms: 1000,
                last_scan_at_ms: None,
                last_scan_generation: None,
            },
        )
        .await
        .expect("insert_root");

        // Insert 5 finished scan jobs.
        for i in 0..5 {
            let jid = format!("scan_{i:02}");
            insert_job(
                &mut conn,
                &NewJobParams {
                    id: &jid,
                    root_id: Some(root_id.as_str()),
                    job_type: "scan",
                    status: "completed",
                    priority: 50,
                    payload_json: "{}",
                    now_ms: 1000 + i,
                },
            )
            .await
            .expect("insert scan");
            database::finalize_job(
                &mut conn,
                &FinalizeJobParams {
                    id: &jid,
                    status: "completed",
                    progress_done: 1,
                    warning_count: 0,
                    error_count: 0,
                    error_code: None,
                    error_message: None,
                    finished_at_ms: 2000 + i,
                    updated_at_ms: 2000 + i,
                },
            )
            .await
            .expect("finalize scan");
        }

        // Insert 25 finished metadata jobs and prune metadata jobs to 20.
        for i in 0..25 {
            let jid = format!("meta_{i:02}");
            insert_job(
                &mut conn,
                &NewJobParams {
                    id: &jid,
                    root_id: Some(root_id.as_str()),
                    job_type: "metadata",
                    status: "completed",
                    priority: 20,
                    payload_json: "{}",
                    now_ms: 3000 + i,
                },
            )
            .await
            .expect("insert meta");
            database::finalize_job(
                &mut conn,
                &FinalizeJobParams {
                    id: &jid,
                    status: "completed",
                    progress_done: 1,
                    warning_count: 0,
                    error_count: 0,
                    error_code: None,
                    error_message: None,
                    finished_at_ms: 4000 + i,
                    updated_at_ms: 4000 + i,
                },
            )
            .await
            .expect("finalize meta");
        }
        database::prune_finished_jobs_for_kind(&mut conn, root_id.as_str(), "metadata", 20)
            .await
            .expect("prune metadata");

        let scan_count: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM jobs WHERE job_type = 'scan';")
                .fetch_one(&mut *conn)
                .await
                .expect("count scan");
        let meta_count: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM jobs WHERE job_type = 'metadata';")
                .fetch_one(&mut *conn)
                .await
                .expect("count meta");
        assert_eq!(
            scan_count.0, 5,
            "metadata pruning must not remove scan rows"
        );
        assert_eq!(meta_count.0, 20);

        // Now insert 25 more scan jobs (total 30) and prune scan jobs to 20: metadata stays 20.
        for i in 5..30 {
            let jid = format!("scan_{i:02}");
            insert_job(
                &mut conn,
                &NewJobParams {
                    id: &jid,
                    root_id: Some(root_id.as_str()),
                    job_type: "scan",
                    status: "completed",
                    priority: 50,
                    payload_json: "{}",
                    now_ms: 5000 + i,
                },
            )
            .await
            .expect("insert scan2");
            database::finalize_job(
                &mut conn,
                &FinalizeJobParams {
                    id: &jid,
                    status: "completed",
                    progress_done: 1,
                    warning_count: 0,
                    error_count: 0,
                    error_code: None,
                    error_message: None,
                    finished_at_ms: 6000 + i,
                    updated_at_ms: 6000 + i,
                },
            )
            .await
            .expect("finalize scan2");
        }
        prune_finished_jobs(&mut conn, root_id.as_str(), 20)
            .await
            .expect("prune scan");

        let scan_after: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM jobs WHERE job_type = 'scan';")
                .fetch_one(&mut *conn)
                .await
                .expect("count scan after");
        let meta_after: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM jobs WHERE job_type = 'metadata';")
                .fetch_one(&mut *conn)
                .await
                .expect("count meta after");
        assert_eq!(scan_after.0, 20);
        assert_eq!(
            meta_after.0, 20,
            "scan pruning must not remove metadata rows"
        );
        assert_eq!(count_total_jobs(&mut conn).await.expect("total"), 40);
    }

    #[tokio::test]
    async fn damaged_files_never_stop_scan_or_metadata_job() {
        let _ = ExifToolAdapter::new().expect("ExifTool must be available");
        let temp = tempdir().expect("tempdir");
        let db_path = temp.path().join("damaged.db");
        let pool = init_pool(&db_path).await.expect("init_pool");
        let root_path = temp.path().join("mixed_root");
        std::fs::create_dir_all(&root_path).expect("mkdir");

        let fixtures = fixtures_dir();
        let jpg6_bytes = std::fs::read(fixtures.join("image_orientation_6.jpg")).expect("jpg6");
        let jpg1_bytes = std::fs::read(fixtures.join("image_orientation_1.jpg")).expect("jpg1");
        let png_bytes = std::fs::read(fixtures.join("image_plain.png")).expect("png");

        // 6 good generated files
        std::fs::write(root_path.join("good_1.jpg"), &jpg1_bytes).expect("g1");
        std::fs::write(root_path.join("good_2.jpg"), &jpg6_bytes).expect("g2");
        std::fs::write(root_path.join("good_3.png"), &png_bytes).expect("g3");
        std::fs::write(root_path.join("good_4.jpg"), &jpg1_bytes).expect("g4");
        std::fs::write(root_path.join("good_5.jpg"), &jpg6_bytes).expect("g5");
        std::fs::write(root_path.join("good_6.png"), &png_bytes).expect("g6");

        // 6 damaged files per TASK-3A A6
        std::fs::write(root_path.join("bad_zero.jpg"), []).expect("zero");
        std::fs::write(root_path.join("bad_trunc100.jpg"), &jpg6_bytes[..100]).expect("t100");
        std::fs::write(root_path.join("bad_trunc_exif.jpg"), &jpg6_bytes[..50]).expect("texif");
        let rand_bytes: Vec<u8> = (0..256).map(|i| ((i * 73 + 19) % 256) as u8).collect();
        std::fs::write(root_path.join("bad_random.jpg"), &rand_bytes).expect("rand");
        std::fs::write(
            root_path.join("bad_text.png"),
            b"plain text pretending to be png\n",
        )
        .expect("text");
        let mut bad_app1 = vec![0xFFu8, 0xD8, 0xFF, 0xE1, 0xFF, 0xFF];
        bad_app1.extend_from_slice(b"Exif\x00\x00ABCD");
        std::fs::write(root_path.join("bad_app1.jpg"), &bad_app1).expect("app1");

        let ctx = test_protected_ctx();
        let dg = DialogGuard::default();
        let target = root_path.clone();
        let add_res = add_root_with_picker(&pool, &ctx, &dg, None, move || {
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

        let extractor = SystemBatchExtractor;
        let cancel = AtomicBool::new(false);
        let outcome = run_metadata_job_for_root(&pool, &root_id, &extractor, &cancel, |_| {}).await;
        assert_eq!(outcome, MetadataJobOutcome::Completed);

        let rows: Vec<(String, String, Option<String>)> = sqlx::query_as(
            "SELECT f.name, m.extraction_status, m.error_code
             FROM assets a
             JOIN files f ON a.primary_file_id = f.id
             JOIN asset_metadata m ON m.asset_id = a.id
             ORDER BY f.name;",
        )
        .fetch_all(&pool)
        .await
        .expect("query statuses");
        assert_eq!(rows.len(), 12, "all 12 assets must have metadata rows");

        let by_name: HashMap<String, (String, Option<String>)> =
            rows.into_iter().map(|(n, s, e)| (n, (s, e))).collect();

        // Pin exact real-ExifTool statuses for every single file.
        for g in [
            "good_1.jpg",
            "good_2.jpg",
            "good_3.png",
            "good_4.jpg",
            "good_5.jpg",
            "good_6.png",
        ] {
            assert_eq!(by_name[g], ("success".to_string(), None), "{g}");
        }
        assert_eq!(
            by_name["bad_zero.jpg"],
            ("failed".to_string(), Some("exiftool_error".to_string()))
        );
        assert_eq!(
            by_name["bad_random.jpg"],
            ("failed".to_string(), Some("exiftool_error".to_string()))
        );
        assert_eq!(by_name["bad_trunc100.jpg"], ("partial".to_string(), None));
        assert_eq!(by_name["bad_trunc_exif.jpg"], ("partial".to_string(), None));
        assert_eq!(by_name["bad_text.png"], ("partial".to_string(), None));
        assert_eq!(by_name["bad_app1.jpg"], ("partial".to_string(), None));
    }

    #[tokio::test]
    async fn metadata_job_failure_leaves_listing_and_thumbnails_working() {
        let (temp, pool, root_id, _root_path) =
            setup_scanned_root(&[("image_orientation_1.jpg", "ok.jpg")]).await;
        let cache_dir = temp.path().join("cache");
        std::fs::create_dir_all(&cache_dir).expect("cache");

        // Run a metadata job whose ExifTool crashes on every item.
        let extractor = StubBatchExtractor::new(|_| Err(BatchError::Crashed));
        let cancel = AtomicBool::new(false);
        let outcome = run_metadata_job_for_root(&pool, &root_id, &extractor, &cancel, |_| {}).await;
        assert_eq!(outcome, MetadataJobOutcome::Completed);

        // Listing still returns the asset, and thumbnail generation still works.
        let count = count_assets_impl(&pool, AssetFilterDto::default())
            .await
            .expect("count");
        assert_eq!(count, 1);
        let list = list_assets_impl(&pool, ListAssetsRequestDto::default())
            .await
            .expect("list");
        assert_eq!(list.items.len(), 1);
        let asset_id = AssetId::from(list.items[0].asset_id.clone());

        let proc = Arc::new(VipsImageProcessor::new().expect("vips"));
        let svc = DerivativeService::new(pool.clone(), cache_dir, proc);
        let thumb = svc
            .get_or_generate(&asset_id, DerivativeKind::ThumbGrid)
            .await
            .expect("thumb_grid must still generate after failed metadata");
        assert!(!thumb.is_empty());

        let det = get_asset_metadata_details(&mut *pool.acquire().await.expect("acq"), &asset_id)
            .await
            .expect("details")
            .expect("present");
        assert_eq!(det.extraction_status.as_deref(), Some("failed"));
        assert_eq!(det.error_code.as_deref(), Some("exiftool_crashed"));
    }

    /// Runs the real metadata batch path read-only over `sample_dir` into a temporary SQLite DB,
    /// returning an aggregates-only summary string (zero paths, zero file names, zero coordinates).
    pub async fn run_metadata_probe_on_dir(sample_dir: &Path) -> String {
        assert!(
            sample_dir.is_dir(),
            "metadata probe directory must exist and be a directory"
        );
        let temp = tempdir().expect("tempdir");
        let db_path = temp.path().join("probe.db");
        let pool = init_pool(&db_path).await.expect("init_pool");

        let root_id = RootId::from("probe_root");
        let root_folder_id = FolderId::from("probe_root_folder");
        let path_native = crate::filesystem::native_to_blob(sample_dir);
        {
            let mut conn = pool.acquire().await.expect("acquire");
            insert_root(
                &mut conn,
                &RootRow {
                    id: root_id.clone(),
                    volume_id: None,
                    label: "Probe".into(),
                    path_display: "probe".into(),
                    path_native,
                    status: RootStatus::Active,
                    follow_symlinks: false,
                    include_hidden: false,
                    created_at_ms: 1000,
                    updated_at_ms: 1000,
                    last_scan_at_ms: None,
                    last_scan_generation: None,
                },
            )
            .await
            .expect("insert probe root");
            insert_folder(
                &mut conn,
                &FolderRow {
                    id: root_folder_id.clone(),
                    root_id: root_id.clone(),
                    parent_id: None,
                    name: String::new(),
                    rel_path_display: String::new(),
                    rel_path_native: Vec::new(),
                    path_key: Vec::new(),
                    status: FolderStatus::Present,
                    modified_at_ms: Some(1000),
                    last_seen_generation: None,
                },
            )
            .await
            .expect("insert root folder");

            // Walk read-only without protected-folder restrictions so copies anywhere on disk work.
            let mut idx = 0usize;
            for entry in walkdir::WalkDir::new(sample_dir).follow_links(false) {
                let Ok(entry) = entry else { continue };
                if !entry.file_type().is_file() {
                    continue;
                }
                let Ok(rel) = entry.path().strip_prefix(sample_dir) else {
                    continue;
                };
                let name = entry.file_name().to_string_lossy().into_owned();
                let ext = entry
                    .path()
                    .extension()
                    .and_then(|s| s.to_str())
                    .map(|s| s.to_ascii_lowercase());
                let fmt = match crate::scanner::classify::classify(&name) {
                    crate::scanner::classify::Class::Image(f) => f,
                    crate::scanner::classify::Class::Raw(f) => f,
                    _ => continue,
                };
                let meta = entry.metadata().expect("metadata");
                let mtime_ms = meta
                    .modified()
                    .ok()
                    .and_then(crate::scanner::walk::system_time_to_unix_ms)
                    .unwrap_or(0);
                let rel_native = crate::filesystem::native_to_blob(rel);
                let file_id = FileId::from(format!("pf_{idx:06}"));
                let asset_id = AssetId::from(format!("pa_{idx:06}"));
                idx += 1;

                insert_file(
                    &mut conn,
                    &FileRow {
                        id: file_id.clone(),
                        root_id: root_id.clone(),
                        folder_id: root_folder_id.clone(),
                        name,
                        extension: ext,
                        rel_path_display: format!("item_{idx}"),
                        rel_path_native: rel_native.clone(),
                        path_key: rel_native,
                        size_bytes: meta.len() as i64,
                        modified_at_ms: mtime_ms,
                        created_at_ms: None,
                        file_identity: None,
                        status: FileStatus::Present,
                        scan_generation: None,
                        last_verified_at_ms: None,
                        created_in_catalog_at_ms: 1000,
                        updated_at_ms: 1000,
                    },
                )
                .await
                .expect("insert probe file");

                insert_asset_with_primary_file(
                    &mut conn,
                    &AssetRow {
                        id: asset_id,
                        kind: AssetKind::Image,
                        primary_file_id: file_id,
                        format: Some(fmt),
                        width: None,
                        height: None,
                        orientation: None,
                        date_taken_ms: None,
                        date_taken_source: None,
                        date_taken_raw: None,
                        tz_offset_min: None,
                        camera_make: None,
                        camera_model: None,
                        lens_model: None,
                        iso: None,
                        aperture: None,
                        shutter_speed: None,
                        focal_length: None,
                        latitude: None,
                        longitude: None,
                        is_favorite: false,
                        status: AssetStatus::Present,
                        created_in_catalog_at_ms: 1000,
                        updated_at_ms: 1000,
                    },
                    None,
                )
                .await
                .expect("insert probe asset");
            }
        }

        let counting_extractor = CountingBatchExtractor::new(SystemBatchExtractor);
        let cancel = AtomicBool::new(false);
        let started = Instant::now();
        let outcome =
            run_metadata_job_for_root(&pool, &root_id, &counting_extractor, &cancel, |_| {}).await;
        let elapsed_s = started.elapsed().as_secs_f64().max(0.0001);
        assert_eq!(outcome, MetadataJobOutcome::Completed);

        let mut conn = pool.acquire().await.expect("acquire");
        let total_files: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM asset_metadata;")
            .fetch_one(&mut *conn)
            .await
            .expect("count");

        let status_rows: Vec<(String, Option<String>, i64)> = sqlx::query_as(
            "SELECT extraction_status, error_code, COUNT(*)
             FROM asset_metadata
             GROUP BY extraction_status, error_code
             ORDER BY extraction_status, error_code;",
        )
        .fetch_all(&mut *conn)
        .await
        .expect("statuses");

        let source_rows: Vec<(String, i64)> = sqlx::query_as(
            "SELECT COALESCE(date_taken_source, 'none'), COUNT(*)
             FROM assets
             GROUP BY date_taken_source
             ORDER BY date_taken_source;",
        )
        .fetch_all(&mut *conn)
        .await
        .expect("sources");

        let gps_rows: Vec<(f64, f64)> = sqlx::query_as(
            "SELECT latitude, longitude FROM assets WHERE latitude IS NOT NULL AND longitude IS NOT NULL;",
        )
        .fetch_all(&mut *conn)
        .await
        .expect("gps");
        let mut ne = 0usize;
        let mut nw = 0usize;
        let mut se = 0usize;
        let mut sw = 0usize;
        for (lat, lon) in &gps_rows {
            match (*lat >= 0.0, *lon >= 0.0) {
                (true, true) => ne += 1,
                (true, false) => nw += 1,
                (false, true) => se += 1,
                (false, false) => sw += 1,
            }
        }

        let model_rows: Vec<(String, i64)> = sqlx::query_as(
            "SELECT camera_model, COUNT(*) AS c
             FROM assets
             WHERE camera_model IS NOT NULL
             GROUP BY camera_model
             ORDER BY c DESC, camera_model ASC
             LIMIT 5;",
        )
        .fetch_all(&mut *conn)
        .await
        .expect("models");

        let dump_stats: (f64, i64) = sqlx::query_as(
            "SELECT COALESCE(AVG(LENGTH(COALESCE(exif_json,'')) + LENGTH(COALESCE(iptc_json,'')) + LENGTH(COALESCE(xmp_json,''))), 0.0),
                    COALESCE(MAX(LENGTH(COALESCE(exif_json,'')) + LENGTH(COALESCE(iptc_json,'')) + LENGTH(COALESCE(xmp_json,''))), 0)
             FROM asset_metadata_dump;",
        )
        .fetch_one(&mut *conn)
        .await
        .expect("dump stats");

        let mut status_map: BTreeMap<String, i64> = BTreeMap::new();
        for (st, ec, cnt) in status_rows {
            let key = match ec {
                Some(code) => format!("{st}:{code}"),
                None => st,
            };
            status_map.insert(key, cnt);
        }
        let status_str = status_map
            .into_iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(",");
        let source_str = source_rows
            .into_iter()
            .map(|(k, v)| format!("{k}={v}"))
            .collect::<Vec<_>>()
            .join(",");
        let models_str = model_rows
            .into_iter()
            .map(|(m, c)| format!("{m}:{c}"))
            .collect::<Vec<_>>()
            .join(",");

        let fps = total_files.0 as f64 / elapsed_s;
        let runs = counting_extractor.calls.load(AtomicOrdering::SeqCst);

        format!(
            "PROBE files={} statuses=[{}] date_sources=[{}] gps_count={} gps_quadrants=NE:{},NW:{},SE:{},SW:{} top_models=[{}] avg_dump_bytes={:.1} max_dump_bytes={} files_per_sec={:.2} exiftool_runs={}",
            total_files.0,
            status_str,
            source_str,
            gps_rows.len(),
            ne,
            nw,
            se,
            sw,
            models_str,
            dump_stats.0,
            dump_stats.1,
            fps,
            runs
        )
    }

    #[tokio::test]
    async fn probe_output_contains_no_path_name_or_coordinate() {
        let _ = ExifToolAdapter::new().expect("ExifTool must be available");
        let temp = tempdir().expect("tempdir");
        let secret_dir = temp.path().join("SECRET_PROBE_DIR_TOKEN_9182");
        std::fs::create_dir_all(&secret_dir).expect("mkdir");
        let secret_file = secret_dir.join("SECRET_PROBE_FILENAME_4455.jpg");
        std::fs::copy(fixtures_dir().join("image_orientation_6.jpg"), &secret_file).expect("copy");

        // Stamp a distinct GPS coordinate using ExifTool so the probe aggregates it without printing it.
        let status =
            std::process::Command::new(crate::metadata::which_exiftool().expect("exiftool path"))
                .args([
                    "-overwrite_original",
                    "-GPSLatitude=28.61393",
                    "-GPSLatitudeRef=N",
                    "-GPSLongitude=77.20902",
                    "-GPSLongitudeRef=E",
                ])
                .arg(&secret_file)
                .status()
                .expect("run exiftool tagger");
        assert!(status.success(), "exiftool GPS write failed");

        let summary = run_metadata_probe_on_dir(&secret_dir).await;
        assert!(summary.contains("files=1"), "{summary}");
        assert!(summary.contains("gps_count=1"), "{summary}");
        assert!(
            summary.contains("gps_quadrants=NE:1,NW:0,SE:0,SW:0"),
            "{summary}"
        );
        assert!(
            !summary.contains("SECRET_PROBE_DIR_TOKEN_9182"),
            "{summary}"
        );
        assert!(!summary.contains("SECRET_PROBE_FILENAME_4455"), "{summary}");
        assert!(!summary.contains("28.6139"), "{summary}");
        assert!(!summary.contains("77.2090"), "{summary}");
    }

    #[tokio::test]
    #[ignore = "Manual real-photo metadata probe against PM_PHOTO_SAMPLE copy folder (TASK-3A A8)"]
    async fn metadata_sample_probe() {
        let sample_env = std::env::var("PM_PHOTO_SAMPLE")
            .expect("PM_PHOTO_SAMPLE must be set to a sample folder");
        assert!(
            !sample_env.trim().is_empty(),
            "PM_PHOTO_SAMPLE must not be empty"
        );
        let summary = run_metadata_probe_on_dir(Path::new(&sample_env)).await;
        println!("{summary}");
    }

    #[tokio::test]
    async fn fts_row_exists_for_every_asset_with_metadata() {
        let (_temp, pool, root_id, _dir) = setup_scanned_root(&[
            ("image_orientation_1.jpg", "alpine_sunrise.jpg"),
            ("image_orientation_1.jpg", "coastal_fog.jpg"),
        ])
        .await;

        let extractor = StubBatchExtractor::new(|batch| {
            Ok(batch
                .iter()
                .map(|_| {
                    let mut m = Map::new();
                    m.insert("File:ImageWidth".into(), Value::from(800));
                    m.insert("File:ImageHeight".into(), Value::from(600));
                    m.insert("IFD0:Make".into(), Value::from("Nikon"));
                    m.insert("IFD0:Model".into(), Value::from("Z6"));
                    m.insert("IFD0:ImageDescription".into(), Value::from("Morning mist"));
                    m
                })
                .collect())
        });
        let cancel = AtomicBool::new(false);
        run_metadata_job_for_root(&pool, &root_id, &extractor, &cancel, |_| {}).await;

        let meta_cnt: (i64,) = sqlx::query_as("SELECT COUNT(*) FROM asset_metadata;")
            .fetch_one(&pool)
            .await
            .unwrap();
        let fts_cnt: (i64,) = sqlx::query_as(
            "SELECT COUNT(*) FROM assets a JOIN asset_metadata m ON m.asset_id = a.id JOIN assets_fts fts ON fts.rowid = a.rowid;",
        )
        .fetch_one(&pool)
        .await
        .unwrap();
        assert_eq!(meta_cnt.0, 2);
        assert_eq!(fts_cnt.0, 2);

        let mut conn = pool.acquire().await.unwrap();
        let res = crate::database::list_assets_by_query(
            &mut conn,
            &crate::database::AssetQuery {
                text: Some("nikon morning alpine".into()),
                ..Default::default()
            },
            None,
            None,
            50,
        )
        .await
        .unwrap();
        assert_eq!(res.items.len(), 1);
        assert_eq!(res.items[0].name, "alpine_sunrise.jpg");
    }

    #[tokio::test]
    async fn failed_asset_still_has_a_search_row_with_its_file_name() {
        let (_temp, pool, root_id, _dir) =
            setup_scanned_root(&[("image_orientation_1.jpg", "unreadable_holiday.jpg")]).await;

        let extractor = StubBatchExtractor::new(|_| Err(BatchError::Crashed));
        let cancel = AtomicBool::new(false);
        run_metadata_job_for_root(&pool, &root_id, &extractor, &cancel, |_| {}).await;

        let status: (String,) = sqlx::query_as("SELECT extraction_status FROM asset_metadata;")
            .fetch_one(&pool)
            .await
            .unwrap();
        assert_eq!(status.0, "failed");

        let mut conn = pool.acquire().await.unwrap();
        let found = crate::database::count_assets_by_query(
            &mut conn,
            &crate::database::AssetQuery {
                text: Some("holiday".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(found, 1);
    }

    #[tokio::test]
    async fn rename_updates_the_search_row_after_the_next_run() {
        let (_temp, pool, root_id, root_path) =
            setup_scanned_root(&[("image_orientation_1.jpg", "before_rename_alpha.jpg")]).await;

        let extractor = StubBatchExtractor::new(|batch| {
            Ok(batch
                .iter()
                .map(|_| {
                    let mut m = Map::new();
                    m.insert("File:ImageWidth".into(), Value::from(640));
                    m.insert("File:ImageHeight".into(), Value::from(480));
                    m
                })
                .collect())
        });
        let cancel = AtomicBool::new(false);
        run_metadata_job_for_root(&pool, &root_id, &extractor, &cancel, |_| {}).await;

        std::fs::rename(
            root_path.join("before_rename_alpha.jpg"),
            root_path.join("after_rename_beta.jpg"),
        )
        .unwrap();
        scan_root(
            &pool,
            &root_id,
            ScanOptions::default(),
            ScanCancel::new(),
            |_| {},
        )
        .await
        .unwrap();

        run_metadata_job_for_root(&pool, &root_id, &extractor, &cancel, |_| {}).await;

        let mut conn = pool.acquire().await.unwrap();
        assert_eq!(
            crate::database::count_assets_by_query(
                &mut conn,
                &crate::database::AssetQuery {
                    text: Some("alpha".into()),
                    ..Default::default()
                }
            )
            .await
            .unwrap(),
            0
        );
        assert_eq!(
            crate::database::count_assets_by_query(
                &mut conn,
                &crate::database::AssetQuery {
                    text: Some("beta".into()),
                    ..Default::default()
                }
            )
            .await
            .unwrap(),
            1
        );
    }
}
