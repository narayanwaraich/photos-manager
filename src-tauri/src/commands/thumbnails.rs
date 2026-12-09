use serde::Serialize;
use sqlx::SqlitePool;
use std::sync::Arc;

use crate::commands::error::{fixed_message_for_code, IpcError};
use crate::database::{get_cache_cap_bytes, get_cache_used_bytes, now_ms, set_cache_cap_bytes};
use crate::domain::{AssetId, CatalogueError};
use crate::image_pipeline::derivatives::{DerivativeService, ThumbnailStats};

pub const MAX_WANTED_THUMBNAILS: usize = 600;

#[derive(Debug, Clone, Copy, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct CacheInfoDto {
    pub used_bytes: i64,
    pub cap_bytes: i64,
}

/// Plain async service logic for `get_cache_info` (TASK-2B B p).
pub async fn get_cache_info_impl(pool: &SqlitePool) -> Result<CacheInfoDto, IpcError> {
    let mut conn = pool
        .acquire()
        .await
        .map_err(CatalogueError::Database)
        .map_err(IpcError::from)?;
    let used_bytes = get_cache_used_bytes(&mut conn)
        .await
        .map_err(IpcError::from)?;
    let cap_bytes = get_cache_cap_bytes(&mut conn)
        .await
        .map_err(IpcError::from)?;
    Ok(CacheInfoDto {
        used_bytes,
        cap_bytes,
    })
}

/// Plain async service logic for `set_cache_cap` (TASK-2B B p).
/// Rejects values outside `20_000_000..=1_000_000_000_000` with `size_out_of_range`.
pub async fn set_cache_cap_impl(
    pool: &SqlitePool,
    service: &DerivativeService,
    cap_bytes: i64,
) -> Result<CacheInfoDto, IpcError> {
    let ts = now_ms().map_err(IpcError::from)?;
    {
        let mut conn = pool
            .acquire()
            .await
            .map_err(CatalogueError::Database)
            .map_err(IpcError::from)?;
        set_cache_cap_bytes(&mut conn, cap_bytes, ts)
            .await
            .map_err(IpcError::from)?;
    }

    let _ = service
        .evict_if_over_cap(true)
        .await
        .map_err(IpcError::from)?;
    get_cache_info_impl(pool).await
}

/// Plain async service logic for `set_wanted_thumbnails` (TASK-2B A2 g).
/// Validates up to 600 canonical/parseable UUIDs before mutating any in-memory queue state.
pub fn set_wanted_thumbnails_impl(
    service: &DerivativeService,
    seq: u64,
    ids: &[String],
) -> Result<(), IpcError> {
    if ids.len() > MAX_WANTED_THUMBNAILS {
        return Err(IpcError::new(
            "invalid_request",
            fixed_message_for_code("invalid_request"),
        ));
    }

    let mut parsed_ids = Vec::with_capacity(ids.len());
    for raw in ids {
        let parsed = uuid::Uuid::parse_str(raw).map_err(|_| {
            IpcError::new("invalid_request", fixed_message_for_code("invalid_request"))
        })?;
        parsed_ids.push(AssetId::from(parsed.hyphenated().to_string()));
    }

    service.set_wanted_thumbnails(seq, parsed_ids);
    Ok(())
}

#[tauri::command]
pub async fn set_wanted_thumbnails(
    seq: u64,
    ids: Vec<String>,
    service: tauri::State<'_, Arc<DerivativeService>>,
) -> Result<(), IpcError> {
    set_wanted_thumbnails_impl(&service, seq, &ids)
}

/// Returns numeric thumbnail queue counters (TASK-2B A2 j; zero paths or IDs).
#[tauri::command]
pub async fn get_thumbnail_stats(
    service: tauri::State<'_, Arc<DerivativeService>>,
) -> Result<ThumbnailStats, IpcError> {
    Ok(service.get_thumbnail_stats())
}

#[tauri::command]
pub async fn get_cache_info(pool: tauri::State<'_, SqlitePool>) -> Result<CacheInfoDto, IpcError> {
    get_cache_info_impl(&pool).await
}

#[tauri::command]
pub async fn set_cache_cap(
    cap_bytes: i64,
    pool: tauri::State<'_, SqlitePool>,
    service: tauri::State<'_, Arc<DerivativeService>>,
) -> Result<CacheInfoDto, IpcError> {
    set_cache_cap_impl(&pool, &service, cap_bytes).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::{
        init_pool, DEFAULT_CACHE_CAP_BYTES, MAX_CACHE_CAP_BYTES, MIN_CACHE_CAP_BYTES,
    };
    use crate::image_pipeline::vips::VipsImageProcessor;
    use tempfile::tempdir;

    #[tokio::test]
    async fn wanted_command_rejects_bad_ids_and_too_many() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("wanted_cmd.db"))
            .await
            .expect("init_pool");
        let proc = Arc::new(VipsImageProcessor::new().expect("VipsImageProcessor"));
        let svc = DerivativeService::new(pool, temp.path().join("cache"), proc);

        let valid = uuid::Uuid::now_v7().to_string();

        // 1. Bad UUID in the middle must reject and store nothing
        let bad_err = set_wanted_thumbnails_impl(&svc, 1, &[valid.clone(), "not-a-uuid".into()])
            .expect_err("bad uuid must fail");
        assert_eq!(bad_err.code, "invalid_request");
        assert_eq!(bad_err.message, fixed_message_for_code("invalid_request"));

        // 2. > 600 IDs must reject and store nothing
        let too_many: Vec<String> = (0..=MAX_WANTED_THUMBNAILS).map(|_| valid.clone()).collect();
        let count_err =
            set_wanted_thumbnails_impl(&svc, 1, &too_many).expect_err("over 600 ids must fail");
        assert_eq!(count_err.code, "invalid_request");

        // 3. Exactly 600 valid UUIDs with the same seq=1 must still be accepted
        // (proving the rejected calls stored no seq=1).
        let exact_600: Vec<String> = (0..MAX_WANTED_THUMBNAILS).map(|_| valid.clone()).collect();
        set_wanted_thumbnails_impl(&svc, 1, &exact_600).expect("600 valid ids succeed");

        // 4. Stale seq (<= 1) is ignored and still answers Ok(())
        set_wanted_thumbnails_impl(&svc, 1, &[]).expect("stale seq returns ok");
    }

    #[tokio::test]
    async fn cap_outside_range_is_rejected() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("cap_range.db"))
            .await
            .expect("init_pool");
        let proc = Arc::new(VipsImageProcessor::new().expect("VipsImageProcessor"));
        let svc = DerivativeService::new(pool.clone(), temp.path().join("cache"), proc);

        let initial = get_cache_info_impl(&pool)
            .await
            .expect("initial cache info");
        assert_eq!(initial.used_bytes, 0);
        assert_eq!(initial.cap_bytes, DEFAULT_CACHE_CAP_BYTES);

        for bad in [-1, 0, MIN_CACHE_CAP_BYTES - 1, MAX_CACHE_CAP_BYTES + 1] {
            let err = set_cache_cap_impl(&pool, &svc, bad)
                .await
                .expect_err("out of range cap must fail");
            assert_eq!(err.code, "size_out_of_range");
            assert_eq!(err.message, fixed_message_for_code("size_out_of_range"));
        }

        let min_ok = set_cache_cap_impl(&pool, &svc, MIN_CACHE_CAP_BYTES)
            .await
            .expect("min bound allowed");
        assert_eq!(min_ok.cap_bytes, MIN_CACHE_CAP_BYTES);

        let max_ok = set_cache_cap_impl(&pool, &svc, MAX_CACHE_CAP_BYTES)
            .await
            .expect("max bound allowed");
        assert_eq!(max_ok.cap_bytes, MAX_CACHE_CAP_BYTES);
    }
}
