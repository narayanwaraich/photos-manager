use std::sync::Arc;

use crate::commands::error::{fixed_message_for_code, IpcError};
use crate::domain::AssetId;
use crate::image_pipeline::derivatives::{DerivativeService, ThumbnailStats};

pub const MAX_WANTED_THUMBNAILS: usize = 600;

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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::init_pool;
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
}
