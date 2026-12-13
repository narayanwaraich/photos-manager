use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use std::collections::HashSet;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::database;
use crate::domain::{CatalogueError, RootError, RootId, RootStatus, VolumeInfo};
use crate::jobs::metadata::{run_metadata_job_for_root, MetadataJobOutcome};
use crate::library::{check_root_availability, DEFAULT_REACHABLE_TIMEOUT};
use crate::metadata::{BatchExtractor, SystemBatchExtractor, METADATA_VERSION};

/// Background task selected by `next_background_task` (TASK-3A A7).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BackgroundTask {
    Metadata { root_id: RootId },
}

/// Snapshot of one root passed into the pure background scheduler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BackgroundRootState {
    pub root_id: RootId,
    pub available: bool,
    pub pending_metadata: u64,
    pub metadata_failed_last_run: bool,
}

/// Full pure input state for `next_background_task`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BackgroundSchedulerState {
    pub enabled: bool,
    pub any_scan_active: bool,
    pub roots: Vec<BackgroundRootState>,
}

/// Pure scheduler deciding the next background task (TASK-3A A7).
///
/// Rules:
/// 1. Disabled setting blocks everything.
/// 2. Any active scan blocks background work.
/// 3. Roots are evaluated in fixed order (`created_at_ms ASC, id ASC`).
/// 4. Offline/unavailable roots and roots whose last run failed are skipped until the next trigger.
pub fn next_background_task(state: &BackgroundSchedulerState) -> Option<BackgroundTask> {
    if !state.enabled || state.any_scan_active {
        return None;
    }

    for root in &state.roots {
        if root.available && root.pending_metadata > 0 && !root.metadata_failed_last_run {
            return Some(BackgroundTask::Metadata {
                root_id: root.root_id.clone(),
            });
        }
    }

    None
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundCountDto {
    pub done: u64,
    pub total: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ThumbnailBackgroundCountDto {
    pub done: u64,
    pub total: u64,
    pub stopped_for_space: bool,
}

/// Numeric-only status payload returned by `get_background_status` (TASK-3A A7).
/// Contains zero paths, zero file names, and zero coordinates.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BackgroundStatusDto {
    pub enabled: bool,
    pub running: String,
    pub metadata: BackgroundCountDto,
    pub thumbnails: ThumbnailBackgroundCountDto,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub last_error_code: Option<String>,
}

#[derive(Debug, Default)]
struct RuntimeStatusState {
    enabled: bool,
    running: &'static str,
    running_root: Option<RootId>,
    metadata_done: u64,
    metadata_total: u64,
    idle_counts_valid: bool,
    last_error_code: Option<String>,
    active_scans: usize,
    failed_metadata_roots: HashSet<RootId>,
    current_run_cancel: Option<Arc<AtomicBool>>,
    last_emit_at: Option<Instant>,
    trailing_emit_scheduled: bool,
}

pub type StatusNoticeCallback = Arc<dyn Fn() + Send + Sync>;
type IsDirFn = Arc<dyn Fn(&Path) -> bool + Send + Sync>;
type VolumeDescriberFn = Arc<dyn Fn(&Path) -> Result<VolumeInfo, RootError> + Send + Sync>;

/// Coordinates background metadata (and later Theme D thumbnail) work across triggers,
/// scan cancellation, and status notices.
pub struct BackgroundCoordinator {
    pool: SqlitePool,
    in_flight_checks: Arc<Mutex<HashSet<RootId>>>,
    runtime: Mutex<RuntimeStatusState>,
    notify: tokio::sync::Notify,
    run_lock: tokio::sync::Mutex<()>,
    extractor: Arc<dyn BatchExtractor>,
    notice_cb: Mutex<Option<StatusNoticeCallback>>,
    is_dir_fn: IsDirFn,
    describer: VolumeDescriberFn,
}

impl BackgroundCoordinator {
    pub fn new(pool: SqlitePool, in_flight_checks: Arc<Mutex<HashSet<RootId>>>) -> Arc<Self> {
        Arc::new(Self {
            pool,
            in_flight_checks,
            runtime: Mutex::new(RuntimeStatusState {
                enabled: true,
                running: "none",
                ..Default::default()
            }),
            notify: tokio::sync::Notify::new(),
            run_lock: tokio::sync::Mutex::new(()),
            extractor: Arc::new(SystemBatchExtractor),
            notice_cb: Mutex::new(None),
            is_dir_fn: Arc::new(|p| p.is_dir()),
            describer: Arc::new(crate::library::volume::describe_volume),
        })
    }

    #[cfg(test)]
    pub fn new_with_extractor(
        pool: SqlitePool,
        in_flight_checks: Arc<Mutex<HashSet<RootId>>>,
        extractor: Arc<dyn BatchExtractor>,
        is_dir_fn: IsDirFn,
        describer: VolumeDescriberFn,
    ) -> Arc<Self> {
        Arc::new(Self {
            pool,
            in_flight_checks,
            runtime: Mutex::new(RuntimeStatusState {
                enabled: true,
                running: "none",
                ..Default::default()
            }),
            notify: tokio::sync::Notify::new(),
            run_lock: tokio::sync::Mutex::new(()),
            extractor,
            notice_cb: Mutex::new(None),
            is_dir_fn,
            describer,
        })
    }

    pub fn set_notice_callback(&self, cb: StatusNoticeCallback) {
        let mut guard = self
            .notice_cb
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        *guard = Some(cb);
    }

    /// Loads `background_work_enabled` from `app_settings` (default `true`).
    pub async fn sync_enabled_from_db(&self) -> Result<bool, CatalogueError> {
        let mut conn = self.pool.acquire().await?;
        let enabled = database::get_background_work_enabled(&mut conn).await?;
        let mut rt = self
            .runtime
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        rt.enabled = enabled;
        if !enabled {
            if let Some(ref c) = rt.current_run_cancel {
                c.store(true, Ordering::SeqCst);
            }
        }
        Ok(enabled)
    }

    pub async fn set_enabled(self: &Arc<Self>, enabled: bool) -> Result<bool, CatalogueError> {
        let now_ms = database::now_ms()?;
        {
            let mut conn = self.pool.acquire().await?;
            database::set_background_work_enabled(&mut conn, enabled, now_ms).await?;
        }
        {
            let mut rt = self
                .runtime
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            rt.enabled = enabled;
            if enabled {
                rt.last_error_code = None;
                rt.failed_metadata_roots.clear();
            } else if let Some(ref c) = rt.current_run_cancel {
                c.store(true, Ordering::SeqCst);
            }
        }
        if enabled {
            self.notify.notify_one();
        }
        self.emit_throttled_notice();
        Ok(enabled)
    }

    pub async fn get_enabled(&self) -> Result<bool, CatalogueError> {
        let mut conn = self.pool.acquire().await?;
        let enabled = database::get_background_work_enabled(&mut conn).await?;
        let mut rt = self
            .runtime
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        rt.enabled = enabled;
        Ok(enabled)
    }

    /// Returns cached or in-memory counts; never recounts the DB while a background task runs.
    pub async fn get_background_status(&self) -> Result<BackgroundStatusDto, CatalogueError> {
        {
            let rt = self
                .runtime
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if rt.running != "none" || rt.idle_counts_valid {
                return Ok(BackgroundStatusDto {
                    enabled: rt.enabled,
                    running: rt.running.to_string(),
                    metadata: BackgroundCountDto {
                        done: rt.metadata_done,
                        total: rt.metadata_total,
                    },
                    thumbnails: ThumbnailBackgroundCountDto {
                        done: 0,
                        total: 0,
                        stopped_for_space: false,
                    },
                    last_error_code: rt.last_error_code.clone(),
                });
            }
        }

        let mut conn = self.pool.acquire().await?;
        let enabled = database::get_background_work_enabled(&mut conn).await?;
        let (done, total) = database::count_metadata_progress(&mut conn, METADATA_VERSION).await?;

        let mut rt = self
            .runtime
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        rt.enabled = enabled;
        if rt.running == "none" {
            rt.metadata_done = done;
            rt.metadata_total = total;
            rt.idle_counts_valid = true;
        }

        Ok(BackgroundStatusDto {
            enabled: rt.enabled,
            running: rt.running.to_string(),
            metadata: BackgroundCountDto {
                done: rt.metadata_done,
                total: rt.metadata_total,
            },
            thumbnails: ThumbnailBackgroundCountDto {
                done: 0,
                total: 0,
                stopped_for_space: false,
            },
            last_error_code: rt.last_error_code.clone(),
        })
    }

    /// Explicit "Try again" / manual wake trigger (`start_background_work` command).
    pub fn trigger_manual(self: &Arc<Self>) {
        {
            let mut rt = self
                .runtime
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            rt.failed_metadata_roots.clear();
            rt.last_error_code = None;
            rt.idle_counts_valid = false;
        }
        self.notify.notify_one();
        self.emit_throttled_notice();
    }

    /// Called by `JobManager` when a scan starts on a root (Signal 1 / A7).
    /// Blocks new background tasks and permanently cancels the currently active run token at the next batch boundary.
    pub fn on_scan_started(self: &Arc<Self>, _root_id: &RootId) {
        {
            let mut rt = self
                .runtime
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            rt.active_scans = rt.active_scans.saturating_add(1);
            rt.idle_counts_valid = false;
            if let Some(ref c) = rt.current_run_cancel {
                c.store(true, Ordering::SeqCst);
            }
        }
        self.emit_throttled_notice();
    }

    /// Called by `JobManager` after a scan's `jobs` row is finalized and removed (Signal 1).
    /// Only completed scans trigger metadata work; cancelled/failed scans do not.
    pub fn on_scan_ended(self: &Arc<Self>, root_id: &RootId, completed: bool) {
        let should_notify = {
            let mut rt = self
                .runtime
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            rt.active_scans = rt.active_scans.saturating_sub(1);
            rt.idle_counts_valid = false;
            if completed {
                rt.failed_metadata_roots.remove(root_id);
                rt.last_error_code = None;
            }
            completed && rt.enabled && rt.active_scans == 0
        };
        if should_notify {
            self.notify.notify_one();
        }
        self.emit_throttled_notice();
    }

    /// Cancels any running background job for `root_id` (e.g. before `remove_root`).
    pub async fn cancel_and_wait_for_root(&self, root_id: &RootId) {
        let cancel_opt = {
            let rt = self
                .runtime
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if rt.running_root.as_ref() == Some(root_id) {
                rt.current_run_cancel.clone()
            } else {
                None
            }
        };
        if let Some(c) = cancel_opt {
            c.store(true, Ordering::SeqCst);
            let _guard = self.run_lock.lock().await;
            let mut rt = self
                .runtime
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            rt.idle_counts_valid = false;
        } else {
            let mut rt = self
                .runtime
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            rt.idle_counts_valid = false;
        }
    }

    #[cfg(test)]
    pub(crate) fn is_enabled_in_memory(&self) -> bool {
        self.runtime
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .enabled
    }

    #[cfg(test)]
    pub fn set_running_counts_for_test(&self, running: &'static str, done: u64, total: u64) {
        let mut rt = self
            .runtime
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        rt.running = running;
        rt.metadata_done = done;
        rt.metadata_total = total;
    }

    pub(crate) fn add_processed_count(self: &Arc<Self>, delta: u64) {
        {
            let mut rt = self
                .runtime
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            rt.metadata_done = rt
                .metadata_done
                .saturating_add(delta)
                .min(rt.metadata_total);
        }
        self.emit_throttled_notice();
    }

    fn emit_throttled_notice(self: &Arc<Self>) {
        let cb_opt = self
            .notice_cb
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .clone();
        let Some(cb) = cb_opt else {
            return;
        };

        let now = Instant::now();
        let mut rt = self
            .runtime
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        match rt.last_emit_at {
            Some(prev) if now.duration_since(prev) < Duration::from_secs(1) => {
                if !rt.trailing_emit_scheduled {
                    rt.trailing_emit_scheduled = true;
                    let wait = Duration::from_secs(1) - now.duration_since(prev);
                    let this = Arc::clone(self);
                    if let Ok(handle) = tokio::runtime::Handle::try_current() {
                        handle.spawn(async move {
                            tokio::time::sleep(wait).await;
                            let cb_inner = this
                                .notice_cb
                                .lock()
                                .unwrap_or_else(std::sync::PoisonError::into_inner)
                                .clone();
                            {
                                let mut rt_inner = this
                                    .runtime
                                    .lock()
                                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                                rt_inner.trailing_emit_scheduled = false;
                                rt_inner.last_emit_at = Some(Instant::now());
                            }
                            if let Some(f) = cb_inner {
                                f();
                            }
                        });
                    }
                }
            }
            _ => {
                rt.last_emit_at = Some(now);
                drop(rt);
                cb();
            }
        }
    }

    /// Runs one scheduling pass until no eligible background task remains, or stops on cancellation.
    pub async fn run_pending_until_idle(self: &Arc<Self>) {
        let _guard = self.run_lock.lock().await;
        let run_cancel = Arc::new(AtomicBool::new(false));
        {
            let mut rt = self
                .runtime
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            if !rt.enabled || rt.active_scans > 0 {
                return;
            }
            rt.current_run_cancel = Some(Arc::clone(&run_cancel));
        }

        loop {
            if run_cancel.load(Ordering::SeqCst) {
                break;
            }
            let task = match self.pick_next_task(&run_cancel).await {
                Ok(Some(t)) => t,
                Ok(None) | Err(_) => break,
            };

            match task {
                BackgroundTask::Metadata { root_id } => {
                    let (done, total) = {
                        let mut conn = match self.pool.acquire().await {
                            Ok(c) => c,
                            Err(_) => break,
                        };
                        database::count_metadata_progress(&mut conn, METADATA_VERSION)
                            .await
                            .unwrap_or((0, 0))
                    };
                    {
                        let mut rt = self
                            .runtime
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        if !rt.enabled || rt.active_scans > 0 || run_cancel.load(Ordering::SeqCst) {
                            break;
                        }
                        rt.running = "metadata";
                        rt.running_root = Some(root_id.clone());
                        rt.metadata_done = done;
                        rt.metadata_total = total;
                        rt.idle_counts_valid = false;
                    }
                    self.emit_throttled_notice();

                    let this = Arc::clone(self);
                    let outcome = run_metadata_job_for_root(
                        &self.pool,
                        &root_id,
                        self.extractor.as_ref(),
                        &run_cancel,
                        move |delta| {
                            this.add_processed_count(delta);
                        },
                    )
                    .await;

                    {
                        let mut rt = self
                            .runtime
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        rt.running = "none";
                        rt.running_root = None;
                        rt.idle_counts_valid = false;
                        match outcome {
                            MetadataJobOutcome::Completed => {}
                            MetadataJobOutcome::Cancelled => {
                                self.emit_throttled_notice();
                                break;
                            }
                            MetadataJobOutcome::Failed { error_code } => {
                                rt.failed_metadata_roots.insert(root_id.clone());
                                if error_code == "exiftool_unavailable" {
                                    rt.last_error_code = Some(error_code.to_string());
                                    self.emit_throttled_notice();
                                    break;
                                }
                            }
                        }
                    }
                    self.emit_throttled_notice();
                }
            }
        }

        let mut rt = self
            .runtime
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        rt.current_run_cancel = None;
    }

    async fn pick_next_task(
        &self,
        run_cancel: &AtomicBool,
    ) -> Result<Option<BackgroundTask>, CatalogueError> {
        let (enabled, any_scan_active, failed_roots) = {
            let rt = self
                .runtime
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner);
            (
                rt.enabled,
                rt.active_scans > 0,
                rt.failed_metadata_roots.clone(),
            )
        };
        if !enabled || any_scan_active || run_cancel.load(Ordering::SeqCst) {
            return Ok(None);
        }

        let summaries = {
            let mut conn = self.pool.acquire().await?;
            database::list_roots_pending_metadata(&mut conn, METADATA_VERSION).await?
        };

        let mut root_states = Vec::with_capacity(summaries.len());
        for s in summaries {
            let available = if s.status == RootStatus::Active && s.pending_count > 0 {
                let root_path = crate::filesystem::blob_to_native(&s.path_native);
                let is_dir_fn = Arc::clone(&self.is_dir_fn);
                let describer = Arc::clone(&self.describer);
                check_root_availability(
                    &s.root_id,
                    root_path,
                    s.stored_fs_uuid,
                    &self.in_flight_checks,
                    DEFAULT_REACHABLE_TIMEOUT,
                    move |p| is_dir_fn(p),
                    move |p| describer(p),
                )
                .await
                .is_available()
            } else {
                false
            };

            root_states.push(BackgroundRootState {
                metadata_failed_last_run: failed_roots.contains(&s.root_id),
                root_id: s.root_id,
                available,
                pending_metadata: s.pending_count,
            });
        }

        Ok(next_background_task(&BackgroundSchedulerState {
            enabled,
            any_scan_active,
            roots: root_states,
        }))
    }

    /// Spawns the background worker loop (called at startup after the main window is shown).
    pub fn spawn_loop(self: Arc<Self>) {
        tauri::async_runtime::spawn(async move {
            let _ = self.sync_enabled_from_db().await;
            self.run_pending_until_idle().await;
            loop {
                self.notify.notified().await;
                self.run_pending_until_idle().await;
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mk_root(id: &str, available: bool, pending: u64, failed: bool) -> BackgroundRootState {
        BackgroundRootState {
            root_id: RootId::from(id),
            available,
            pending_metadata: pending,
            metadata_failed_last_run: failed,
        }
    }

    #[test]
    fn scan_active_blocks_background_work() {
        let state = BackgroundSchedulerState {
            enabled: true,
            any_scan_active: true,
            roots: vec![mk_root("r1", true, 10, false)],
        };
        assert_eq!(next_background_task(&state), None);
    }

    #[test]
    fn setting_off_blocks_everything() {
        let state = BackgroundSchedulerState {
            enabled: false,
            any_scan_active: false,
            roots: vec![mk_root("r1", true, 10, false)],
        };
        assert_eq!(next_background_task(&state), None);
    }

    #[test]
    fn roots_are_served_in_a_fixed_order() {
        let state = BackgroundSchedulerState {
            enabled: true,
            any_scan_active: false,
            roots: vec![
                mk_root("r1", true, 0, false),
                mk_root("r2", true, 5, false),
                mk_root("r3", true, 10, false),
            ],
        };
        assert_eq!(
            next_background_task(&state),
            Some(BackgroundTask::Metadata {
                root_id: RootId::from("r2")
            })
        );
    }

    #[test]
    fn offline_root_is_skipped() {
        let state = BackgroundSchedulerState {
            enabled: true,
            any_scan_active: false,
            roots: vec![
                mk_root("r_offline", false, 100, false),
                mk_root("r_online", true, 3, false),
            ],
        };
        assert_eq!(
            next_background_task(&state),
            Some(BackgroundTask::Metadata {
                root_id: RootId::from("r_online")
            })
        );
    }

    #[test]
    fn failed_task_is_not_restarted_in_a_loop() {
        let state = BackgroundSchedulerState {
            enabled: true,
            any_scan_active: false,
            roots: vec![mk_root("r1", true, 50, true)],
        };
        assert_eq!(next_background_task(&state), None);
    }

    #[test]
    fn spawn_loop_runs_from_thread_without_tokio_runtime() {
        let dir = tempfile::tempdir().expect("tempdir");
        let db_path = dir.path().join("test.db");
        let pool = tauri::async_runtime::block_on(async {
            let pool = database::init_pool(&db_path).await.expect("init_pool");
            let mut conn = pool.acquire().await.expect("acquire");
            database::set_background_work_enabled(&mut conn, false, 1)
                .await
                .expect("disable background work in db");
            pool
        });

        let coord = BackgroundCoordinator::new(pool, Arc::new(Mutex::new(HashSet::new())));
        assert!(coord.is_enabled_in_memory());
        Arc::clone(&coord).spawn_loop();

        let deadline = Instant::now() + Duration::from_secs(5);
        while coord.is_enabled_in_memory() {
            assert!(
                Instant::now() < deadline,
                "spawn_loop did not start and sync enabled state within 5s"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(!coord.is_enabled_in_memory());
    }
}
