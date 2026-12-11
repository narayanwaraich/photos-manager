use sqlx::SqlitePool;
use std::sync::Arc;

use crate::commands::error::IpcError;
use crate::jobs::{BackgroundCoordinator, BackgroundStatusDto};

/// Plain async service logic for `get_background_work` (TASK-3A A7).
pub async fn get_background_work_impl(bg: &BackgroundCoordinator) -> Result<bool, IpcError> {
    bg.get_enabled().await.map_err(IpcError::from)
}

/// Plain async service logic for `set_background_work` (TASK-3A A7).
pub async fn set_background_work_impl(
    bg: &Arc<BackgroundCoordinator>,
    enabled: bool,
) -> Result<bool, IpcError> {
    bg.set_enabled(enabled).await.map_err(IpcError::from)
}

/// Plain async service logic for `get_background_status` (TASK-3A A7).
/// Returns cached or in-memory counts without recounting the DB while a task runs.
pub async fn get_background_status_impl(
    bg: &BackgroundCoordinator,
) -> Result<BackgroundStatusDto, IpcError> {
    bg.get_background_status().await.map_err(IpcError::from)
}

/// Plain async service logic for `start_background_work` ("Try again" trigger, TASK-3A A7).
pub fn start_background_work_impl(bg: &Arc<BackgroundCoordinator>) -> Result<(), IpcError> {
    bg.trigger_manual();
    Ok(())
}

#[tauri::command]
pub async fn get_background_work(
    bg: tauri::State<'_, Arc<BackgroundCoordinator>>,
) -> Result<bool, IpcError> {
    get_background_work_impl(&bg).await
}

#[tauri::command]
pub async fn set_background_work(
    enabled: bool,
    bg: tauri::State<'_, Arc<BackgroundCoordinator>>,
) -> Result<bool, IpcError> {
    set_background_work_impl(&bg, enabled).await
}

#[tauri::command]
pub async fn get_background_status(
    bg: tauri::State<'_, Arc<BackgroundCoordinator>>,
) -> Result<BackgroundStatusDto, IpcError> {
    get_background_status_impl(&bg).await
}

#[tauri::command]
pub async fn start_background_work(
    _pool: tauri::State<'_, SqlitePool>,
    bg: tauri::State<'_, Arc<BackgroundCoordinator>>,
) -> Result<(), IpcError> {
    start_background_work_impl(&bg)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::init_pool;
    use std::collections::HashSet;
    use std::sync::Mutex;
    use tempfile::tempdir;

    #[tokio::test]
    async fn background_status_does_not_recount_while_running() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("bg_status.db"))
            .await
            .expect("init_pool");
        let bg = BackgroundCoordinator::new(pool.clone(), Arc::new(Mutex::new(HashSet::new())));

        // Prime running counts in memory, then close the pool completely:
        // if get_background_status tried to recount from SQLite while running, it would fail.
        bg.set_running_counts_for_test("metadata", 123, 456);
        pool.close().await;

        let status = get_background_status_impl(&bg)
            .await
            .expect("must return in-memory counts without querying DB");
        assert_eq!(status.running, "metadata");
        assert_eq!(status.metadata.done, 123);
        assert_eq!(status.metadata.total, 456);
    }
}
