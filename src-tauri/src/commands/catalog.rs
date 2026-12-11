use serde::{Deserialize, Serialize};
use sqlx::SqlitePool;
use thiserror::Error;

use crate::commands::error::{fixed_message_for_code, IpcError};
use crate::database::{
    count_assets_by_filter, get_asset_detail, get_asset_metadata_details, list_assets_page,
    list_folders_for_root, AssetFilter, AssetListCursor, ListAssetsFilter,
};
use crate::domain::{AssetId, AssetStatus, CatalogueError, RootId, RootStatus};

pub const DEFAULT_LIST_ASSETS_LIMIT: i64 = 200;
pub const MAX_LIST_ASSETS_LIMIT: i64 = 1000;

/// Errors emitted by catalogue listing and detail IPC commands (spec §12.1, D28).
#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("The pagination cursor is invalid")]
    InvalidCursor,

    #[error("The request parameters are invalid")]
    InvalidRequest,

    #[error("The requested asset was not found")]
    NotFound,

    #[error("Catalogue error: {0}")]
    Catalogue(#[from] CatalogueError),
}

impl CatalogError {
    pub fn code(&self) -> &'static str {
        match self {
            Self::InvalidCursor => "invalid_cursor",
            Self::InvalidRequest => "invalid_request",
            Self::NotFound => "not_found",
            Self::Catalogue(err) => err.code(),
        }
    }
}

impl From<CatalogError> for IpcError {
    fn from(err: CatalogError) -> Self {
        let code = err.code().to_string();
        let message = fixed_message_for_code(&code).to_string();
        Self { code, message }
    }
}

/// Shared filter DTO across `count_assets` and `list_assets` (TASK-2B A1 c, C t).
#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct AssetFilterDto {
    pub root_id: Option<String>,
    pub folder_id: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct ListAssetsRequestDto {
    pub root_id: Option<String>,
    pub folder_id: Option<String>,
    pub cursor: Option<String>,
    pub offset: Option<i64>,
    pub limit: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AssetListItemDto {
    pub asset_id: String,
    pub root_id: String,
    pub name: String,
    pub format: Option<String>,
    pub available: bool,
    pub has_error: bool,
    pub version: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ListAssetsResponseDto {
    pub items: Vec<AssetListItemDto>,
    pub next_cursor: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AssetCuratedDetailsDto {
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub orientation: Option<i64>,
    pub date_taken_ms: Option<i64>,
    pub date_taken_source: Option<String>,
    pub tz_offset_min: Option<i64>,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub lens_model: Option<String>,
    pub iso: Option<i64>,
    pub aperture: Option<f64>,
    pub shutter_speed: Option<String>,
    pub focal_length: Option<f64>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub caption: Option<String>,
    pub extraction_status: Option<String>,
    pub error_code: Option<String>,
    pub is_favorite: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AssetDetailDto {
    pub asset_id: String,
    pub name: String,
    pub format: Option<String>,
    pub size_bytes: i64,
    pub modified_at_ms: i64,
    pub root_name: String,
    pub available: bool,
    pub has_error: bool,
    pub version: i64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub details: Option<AssetCuratedDetailsDto>,
}

/// Curated details DTO returned by `get_asset_details` (TASK-3A A7).
/// Contains normalized metadata, exposure, coordinates, and fixed extraction status code only;
/// zero filesystem paths and zero JSON dumps.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AssetDetailsDto {
    pub asset_id: String,
    pub name: String,
    pub format: Option<String>,
    pub size_bytes: i64,
    pub modified_at_ms: i64,
    pub root_name: String,
    pub available: bool,
    pub has_error: bool,
    pub version: i64,
    pub width: Option<i64>,
    pub height: Option<i64>,
    pub orientation: Option<i64>,
    pub date_taken_ms: Option<i64>,
    pub date_taken_source: Option<String>,
    pub tz_offset_min: Option<i64>,
    pub camera_make: Option<String>,
    pub camera_model: Option<String>,
    pub lens_model: Option<String>,
    pub iso: Option<i64>,
    pub aperture: Option<f64>,
    pub shutter_speed: Option<String>,
    pub focal_length: Option<f64>,
    pub latitude: Option<f64>,
    pub longitude: Option<f64>,
    pub caption: Option<String>,
    pub extraction_status: Option<String>,
    pub error_code: Option<String>,
    pub is_favorite: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct FolderTreeNodeDto {
    pub folder_id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub asset_count: i64,
    pub subtree_count: i64,
}

pub fn encode_cursor(cursor: &AssetListCursor) -> String {
    let raw = format!("{}:{}", cursor.modified_at_ms, cursor.file_id);
    let mut out = String::with_capacity(3 + raw.len() * 2);
    out.push_str("c1_");
    for byte in raw.as_bytes() {
        use std::fmt::Write;
        let _ = write!(out, "{byte:02x}");
    }
    out
}

pub fn decode_cursor(encoded: &str) -> Result<AssetListCursor, CatalogError> {
    let hex_part = encoded
        .strip_prefix("c1_")
        .ok_or(CatalogError::InvalidCursor)?;
    if hex_part.is_empty() || hex_part.len() > 300 || !hex_part.len().is_multiple_of(2) {
        return Err(CatalogError::InvalidCursor);
    }

    let mut bytes = Vec::with_capacity(hex_part.len() / 2);
    let (pairs, _) = hex_part.as_bytes().as_chunks::<2>();
    for pair in pairs {
        let hex_str = std::str::from_utf8(pair).map_err(|_| CatalogError::InvalidCursor)?;
        let val = u8::from_str_radix(hex_str, 16).map_err(|_| CatalogError::InvalidCursor)?;
        bytes.push(val);
    }

    let raw = String::from_utf8(bytes).map_err(|_| CatalogError::InvalidCursor)?;
    let (ts_str, file_id) = raw.split_once(':').ok_or(CatalogError::InvalidCursor)?;
    let modified_at_ms = ts_str
        .parse::<i64>()
        .map_err(|_| CatalogError::InvalidCursor)?;
    if file_id.is_empty() || file_id.len() > 128 || !file_id.bytes().all(|b| b.is_ascii_graphic()) {
        return Err(CatalogError::InvalidCursor);
    }

    Ok(AssetListCursor {
        modified_at_ms,
        file_id: file_id.to_string(),
    })
}

fn validate_asset_filter(root_id: Option<String>, folder_id: Option<String>) -> AssetFilter {
    let clean_root = root_id.filter(|id| !id.trim().is_empty());
    let clean_folder = folder_id.filter(|id| !id.trim().is_empty());
    // `folderId` wins over `rootId` when both are provided (TASK-2B C t).
    if clean_folder.is_some() {
        AssetFilter {
            root_id: None,
            folder_id: clean_folder,
        }
    } else {
        AssetFilter {
            root_id: clean_root,
            folder_id: None,
        }
    }
}

/// Plain async service logic for `count_assets` (testable without Tauri runtime).
pub async fn count_assets_impl(pool: &SqlitePool, filter: AssetFilterDto) -> Result<i64, IpcError> {
    let db_filter = validate_asset_filter(filter.root_id, filter.folder_id);
    let mut conn = pool.acquire().await.map_err(CatalogueError::Database)?;
    let total = count_assets_by_filter(&mut conn, &db_filter)
        .await
        .map_err(IpcError::from)?;
    Ok(total)
}

/// Plain async service logic for `list_assets` (testable without Tauri runtime).
pub async fn list_assets_impl(
    pool: &SqlitePool,
    request: ListAssetsRequestDto,
) -> Result<ListAssetsResponseDto, IpcError> {
    if request.offset.is_some() && request.cursor.is_some() {
        return Err(CatalogError::InvalidRequest.into());
    }
    if let Some(offset) = request.offset {
        if offset < 0 {
            return Err(CatalogError::InvalidRequest.into());
        }
    }

    let cursor = match request.cursor {
        Some(ref c) => Some(decode_cursor(c).map_err(IpcError::from)?),
        None => None,
    };

    let limit = request
        .limit
        .unwrap_or(DEFAULT_LIST_ASSETS_LIMIT)
        .clamp(1, MAX_LIST_ASSETS_LIMIT);

    let asset_filter = validate_asset_filter(request.root_id, request.folder_id);
    let filter = ListAssetsFilter {
        filter: asset_filter,
        cursor,
        offset: request.offset,
        limit,
    };

    let mut conn = pool.acquire().await.map_err(CatalogueError::Database)?;
    let page = list_assets_page(&mut conn, &filter)
        .await
        .map_err(IpcError::from)?;

    let items = page
        .items
        .into_iter()
        .map(|row| AssetListItemDto {
            asset_id: row.asset_id,
            root_id: row.root_id,
            name: row.name,
            format: row.format,
            available: row.root_status == RootStatus::Active,
            has_error: row.asset_status == AssetStatus::Error,
            version: row.modified_at_ms,
        })
        .collect();

    let next_cursor = page.next_cursor.as_ref().map(encode_cursor);
    Ok(ListAssetsResponseDto { items, next_cursor })
}

/// Plain async service logic for `get_asset` (testable without Tauri runtime).
pub async fn get_asset_impl(
    pool: &SqlitePool,
    asset_id_str: &str,
) -> Result<AssetDetailDto, IpcError> {
    if asset_id_str.trim().is_empty() {
        return Err(CatalogError::NotFound.into());
    }

    let mut conn = pool.acquire().await.map_err(CatalogueError::Database)?;
    let detail = get_asset_metadata_details(&mut conn, &AssetId::from(asset_id_str))
        .await
        .map_err(IpcError::from)?;
    if let Some(d) = detail {
        return Ok(AssetDetailDto {
            asset_id: d.asset_id,
            name: d.name,
            format: d.format,
            size_bytes: d.size_bytes,
            modified_at_ms: d.modified_at_ms,
            root_name: d.root_name,
            available: d.root_status == RootStatus::Active,
            has_error: d.asset_status == AssetStatus::Error,
            version: d.modified_at_ms,
            details: Some(AssetCuratedDetailsDto {
                width: d.width,
                height: d.height,
                orientation: d.orientation,
                date_taken_ms: d.date_taken_ms,
                date_taken_source: d.date_taken_source,
                tz_offset_min: d.tz_offset_min,
                camera_make: d.camera_make,
                camera_model: d.camera_model,
                lens_model: d.lens_model,
                iso: d.iso,
                aperture: d.aperture,
                shutter_speed: d.shutter_speed,
                focal_length: d.focal_length,
                latitude: d.latitude,
                longitude: d.longitude,
                caption: d.caption,
                extraction_status: d.extraction_status,
                error_code: d.error_code,
                is_favorite: d.is_favorite,
            }),
        });
    }

    let base = get_asset_detail(&mut conn, &AssetId::from(asset_id_str))
        .await
        .map_err(IpcError::from)?
        .ok_or(CatalogError::NotFound)?;

    Ok(AssetDetailDto {
        asset_id: base.asset_id,
        name: base.name,
        format: base.format,
        size_bytes: base.size_bytes,
        modified_at_ms: base.modified_at_ms,
        root_name: base.root_name,
        available: base.root_status == RootStatus::Active,
        has_error: base.asset_status == AssetStatus::Error,
        version: base.modified_at_ms,
        details: None,
    })
}

/// Plain async service logic for `get_asset_details` (TASK-3A A7).
pub async fn get_asset_details_impl(
    pool: &SqlitePool,
    asset_id_str: &str,
) -> Result<AssetDetailsDto, IpcError> {
    if asset_id_str.trim().is_empty() {
        return Err(CatalogError::NotFound.into());
    }

    let mut conn = pool.acquire().await.map_err(CatalogueError::Database)?;
    let d = get_asset_metadata_details(&mut conn, &AssetId::from(asset_id_str))
        .await
        .map_err(IpcError::from)?
        .ok_or(CatalogError::NotFound)?;

    Ok(AssetDetailsDto {
        asset_id: d.asset_id,
        name: d.name,
        format: d.format,
        size_bytes: d.size_bytes,
        modified_at_ms: d.modified_at_ms,
        root_name: d.root_name,
        available: d.root_status == RootStatus::Active,
        has_error: d.asset_status == AssetStatus::Error,
        version: d.modified_at_ms,
        width: d.width,
        height: d.height,
        orientation: d.orientation,
        date_taken_ms: d.date_taken_ms,
        date_taken_source: d.date_taken_source,
        tz_offset_min: d.tz_offset_min,
        camera_make: d.camera_make,
        camera_model: d.camera_model,
        lens_model: d.lens_model,
        iso: d.iso,
        aperture: d.aperture,
        shutter_speed: d.shutter_speed,
        focal_length: d.focal_length,
        latitude: d.latitude,
        longitude: d.longitude,
        caption: d.caption,
        extraction_status: d.extraction_status,
        error_code: d.error_code,
        is_favorite: d.is_favorite,
    })
}

/// Plain async service logic for `list_folders` (testable without Tauri runtime).
pub async fn list_folders_impl(
    pool: &SqlitePool,
    root_id_str: &str,
) -> Result<Vec<FolderTreeNodeDto>, IpcError> {
    if root_id_str.trim().is_empty() {
        return Err(CatalogError::InvalidRequest.into());
    }
    let mut conn = pool.acquire().await.map_err(CatalogueError::Database)?;
    let records = list_folders_for_root(&mut conn, &RootId::from(root_id_str))
        .await
        .map_err(IpcError::from)?;

    Ok(records
        .into_iter()
        .map(|r| FolderTreeNodeDto {
            folder_id: r.folder_id,
            parent_id: r.parent_id,
            name: r.name,
            asset_count: r.asset_count,
            subtree_count: r.subtree_count,
        })
        .collect())
}

#[tauri::command]
pub async fn list_folders(
    root_id: String,
    pool: tauri::State<'_, SqlitePool>,
) -> Result<Vec<FolderTreeNodeDto>, IpcError> {
    list_folders_impl(&pool, &root_id).await
}

#[tauri::command]
pub async fn count_assets(
    filter: Option<AssetFilterDto>,
    pool: tauri::State<'_, SqlitePool>,
) -> Result<i64, IpcError> {
    count_assets_impl(&pool, filter.unwrap_or_default()).await
}

#[tauri::command]
pub async fn list_assets(
    request: ListAssetsRequestDto,
    pool: tauri::State<'_, SqlitePool>,
) -> Result<ListAssetsResponseDto, IpcError> {
    list_assets_impl(&pool, request).await
}

#[tauri::command]
pub async fn get_asset(
    asset_id: String,
    pool: tauri::State<'_, SqlitePool>,
) -> Result<AssetDetailDto, IpcError> {
    get_asset_impl(&pool, &asset_id).await
}

#[tauri::command]
pub async fn get_asset_details(
    asset_id: String,
    pool: tauri::State<'_, SqlitePool>,
) -> Result<AssetDetailsDto, IpcError> {
    get_asset_details_impl(&pool, &asset_id).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::{init_pool, list_assets_query_sql};
    use sqlx::Row;
    use std::collections::HashSet;
    use tempfile::tempdir;

    async fn create_test_root_and_folder(
        pool: &SqlitePool,
        root_id: &str,
        folder_id: &str,
        label: &str,
        root_status: &str,
    ) {
        sqlx::query(
            "INSERT INTO library_roots (
               id, label, path_display, path_native, status,
               follow_symlinks, include_hidden, created_at_ms, updated_at_ms
             ) VALUES (?, ?, '/secret/root/path', X'2f736563726574', ?, 0, 0, 1000, 1000);",
        )
        .bind(root_id)
        .bind(label)
        .bind(root_status)
        .execute(pool)
        .await
        .expect("insert root");

        sqlx::query(
            "INSERT INTO folders (
               id, root_id, parent_id, name, rel_path_display, rel_path_native, path_key, status
             ) VALUES (?, ?, NULL, '', '', X'', X'', 'present');",
        )
        .bind(folder_id)
        .bind(root_id)
        .execute(pool)
        .await
        .expect("insert root folder");
    }

    async fn insert_test_asset(
        pool: &SqlitePool,
        root_id: &str,
        folder_id: &str,
        file_id: &str,
        asset_id: &str,
        name: &str,
        mtime_ms: i64,
        file_status: &str,
        asset_status: &str,
    ) {
        let rel = format!("sub/{name}");
        let key = format!("sub/{name}");
        sqlx::query(
            "INSERT INTO files (
               id, root_id, folder_id, name, extension, rel_path_display, rel_path_native, path_key,
               size_bytes, modified_at_ms, status, created_in_catalog_at_ms, updated_at_ms
             ) VALUES (?, ?, ?, ?, 'jpg', ?, ?, ?, 1234, ?, ?, 1000, 1000);",
        )
        .bind(file_id)
        .bind(root_id)
        .bind(folder_id)
        .bind(name)
        .bind(&rel)
        .bind(rel.as_bytes())
        .bind(key.as_bytes())
        .bind(mtime_ms)
        .bind(file_status)
        .execute(pool)
        .await
        .expect("insert file");

        sqlx::query(
            "INSERT INTO assets (
               id, kind, primary_file_id, format, is_favorite, status,
               created_in_catalog_at_ms, updated_at_ms
             ) VALUES (?, 'image', ?, 'jpeg', 0, ?, 1000, 1000);",
        )
        .bind(asset_id)
        .bind(file_id)
        .bind(asset_status)
        .execute(pool)
        .await
        .expect("insert asset");
    }

    #[tokio::test]
    async fn list_assets_keyset_paging_has_no_gaps_or_repeats_with_equal_mtime() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("cat.db")).await.expect("init");
        create_test_root_and_folder(&pool, "r1", "froot1", "Photos", "active").await;

        // 15 assets across 3 distinct mtime groups (5 ties per mtime)
        for i in 0..15 {
            let fid = format!("file_{i:04}");
            let aid = format!("asset_{i:04}");
            let name = format!("img_{i:04}.jpg");
            let mtime = 10_000 + (i / 5) * 1000;
            insert_test_asset(
                &pool, "r1", "froot1", &fid, &aid, &name, mtime, "present", "present",
            )
            .await;
        }

        let mut collected = Vec::new();
        let mut cursor = None;
        loop {
            let page = list_assets_impl(
                &pool,
                ListAssetsRequestDto {
                    root_id: None,
                    cursor: cursor.clone(),
                    limit: Some(4),
                    ..Default::default()
                },
            )
            .await
            .expect("page");
            for item in &page.items {
                collected.push(item.asset_id.clone());
            }
            if page.next_cursor.is_none() {
                break;
            }
            cursor = page.next_cursor;
        }

        assert_eq!(collected.len(), 15);
        let unique: HashSet<_> = collected.iter().collect();
        assert_eq!(unique.len(), 15);
        // Verify descending mtime then descending file_id (matching asset_XXXX order)
        let expected: Vec<String> = vec![14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0]
            .into_iter()
            .map(|i| format!("asset_{i:04}"))
            .collect();
        assert_eq!(collected, expected);
    }

    #[tokio::test]
    async fn list_assets_limit_is_clamped_to_1000() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("cat.db")).await.expect("init");
        create_test_root_and_folder(&pool, "r1", "froot1", "Photos", "active").await;

        let mut tx = pool.begin().await.expect("begin");
        for i in 0..1050 {
            let fid = format!("file_{i:04}");
            let aid = format!("asset_{i:04}");
            let rel = format!("p_{i:04}.jpg");
            sqlx::query(
                "INSERT INTO files (
                   id, root_id, folder_id, name, extension, rel_path_display, rel_path_native, path_key,
                   size_bytes, modified_at_ms, status, created_in_catalog_at_ms, updated_at_ms
                 ) VALUES (?, 'r1', 'froot1', ?, 'jpg', ?, ?, ?, 100, ?, 'present', 1000, 1000);",
            )
            .bind(&fid)
            .bind(&rel)
            .bind(&rel)
            .bind(rel.as_bytes())
            .bind(rel.as_bytes())
            .bind(1000 + i as i64)
            .execute(&mut *tx)
            .await
            .expect("insert file");

            sqlx::query(
                "INSERT INTO assets (
                   id, kind, primary_file_id, format, is_favorite, status,
                   created_in_catalog_at_ms, updated_at_ms
                 ) VALUES (?, 'image', ?, 'jpeg', 0, 'present', 1000, 1000);",
            )
            .bind(&aid)
            .bind(&fid)
            .execute(&mut *tx)
            .await
            .expect("insert asset");
        }
        tx.commit().await.expect("commit");

        let page = list_assets_impl(
            &pool,
            ListAssetsRequestDto {
                root_id: None,
                cursor: None,
                limit: Some(5000),
                ..Default::default()
            },
        )
        .await
        .expect("clamped list_assets");
        assert_eq!(page.items.len(), 1000);
        assert!(page.next_cursor.is_some());
    }

    #[tokio::test]
    async fn list_assets_includes_offline_root_assets_and_flags_them() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("cat.db")).await.expect("init");
        create_test_root_and_folder(&pool, "r_active", "f_act", "Internal", "active").await;
        create_test_root_and_folder(&pool, "r_offline", "f_off", "USB Drive", "offline").await;
        create_test_root_and_folder(&pool, "r_removed", "f_rem", "Old", "removed").await;

        insert_test_asset(
            &pool,
            "r_active",
            "f_act",
            "f1",
            "a1",
            "active.jpg",
            3000,
            "present",
            "present",
        )
        .await;
        insert_test_asset(
            &pool,
            "r_offline",
            "f_off",
            "f2",
            "a2",
            "offline.jpg",
            2000,
            "present",
            "present",
        )
        .await;
        insert_test_asset(
            &pool,
            "r_active",
            "f_act",
            "f3",
            "a3",
            "broken.jpg",
            1500,
            "present",
            "error",
        )
        .await;
        // Missing and removed must be excluded
        insert_test_asset(
            &pool, "r_active", "f_act", "f4", "a4", "gone.jpg", 1200, "missing", "present",
        )
        .await;
        insert_test_asset(
            &pool,
            "r_removed",
            "f_rem",
            "f5",
            "a5",
            "removed.jpg",
            1100,
            "present",
            "present",
        )
        .await;

        let res = list_assets_impl(&pool, ListAssetsRequestDto::default())
            .await
            .expect("list_assets");
        assert_eq!(res.items.len(), 3);
        assert_eq!(res.items[0].asset_id, "a1");
        assert_eq!(res.items[0].root_id, "r_active");
        assert!(res.items[0].available);
        assert!(!res.items[0].has_error);

        assert_eq!(res.items[1].asset_id, "a2");
        assert_eq!(res.items[1].root_id, "r_offline");
        assert!(!res.items[1].available);
        assert!(!res.items[1].has_error);

        assert_eq!(res.items[2].asset_id, "a3");
        assert_eq!(res.items[2].root_id, "r_active");
        assert!(res.items[2].available);
        assert!(res.items[2].has_error);
    }

    #[tokio::test]
    async fn list_assets_dto_contains_no_paths() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("cat.db")).await.expect("init");
        create_test_root_and_folder(&pool, "r1", "froot1", "Family", "active").await;
        insert_test_asset(
            &pool,
            "r1",
            "froot1",
            "f1",
            "a1",
            "vacation.jpg",
            5000,
            "present",
            "present",
        )
        .await;

        let list = list_assets_impl(&pool, ListAssetsRequestDto::default())
            .await
            .expect("list");
        let list_json = serde_json::to_string(&list).expect("serialize list");
        for forbidden in [
            "relPath",
            "rootPath",
            "pathNative",
            "pathDisplay",
            "/secret/root/path",
            "sub/vacation.jpg",
        ] {
            assert!(
                !list_json.contains(forbidden),
                "list DTO leaked forbidden field/value '{forbidden}': {list_json}"
            );
        }

        let detail = get_asset_impl(&pool, "a1").await.expect("get_asset");
        let detail_json = serde_json::to_string(&detail).expect("serialize detail");
        for forbidden in [
            "relPath",
            "rootPath",
            "pathNative",
            "pathDisplay",
            "/secret/root/path",
            "sub/vacation.jpg",
        ] {
            assert!(
                !detail_json.contains(forbidden),
                "detail DTO leaked forbidden field/value '{forbidden}': {detail_json}"
            );
        }
    }

    #[tokio::test]
    async fn list_assets_scale_100k_uses_index_and_pages_correctly() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("scale_100k.db"))
            .await
            .expect("init");
        create_test_root_and_folder(&pool, "r1", "froot1", "Big Root", "active").await;

        let total = 100_000usize;
        let mut tx = pool.begin().await.expect("begin 100k insert");
        for i in 0..total {
            let fid = format!("f_{i:06}");
            let aid = format!("a_{i:06}");
            let name = format!("img_{i:06}.jpg");
            let key = i.to_be_bytes();
            let mtime = (i / 50) as i64 * 1000; // 50 ties per timestamp
            sqlx::query(
                "INSERT INTO files (
                   id, root_id, folder_id, name, extension, rel_path_display, rel_path_native, path_key,
                   size_bytes, modified_at_ms, status, created_in_catalog_at_ms, updated_at_ms
                 ) VALUES (?, 'r1', 'froot1', ?, 'jpg', ?, ?, ?, 1024, ?, 'present', 1000, 1000);",
            )
            .bind(&fid)
            .bind(&name)
            .bind(&name)
            .bind(&key[..])
            .bind(&key[..])
            .bind(mtime)
            .execute(&mut *tx)
            .await
            .expect("insert file");

            sqlx::query(
                "INSERT INTO assets (
                   id, kind, primary_file_id, format, is_favorite, status,
                   created_in_catalog_at_ms, updated_at_ms
                 ) VALUES (?, 'image', ?, 'jpeg', 0, 'present', 1000, 1000);",
            )
            .bind(&aid)
            .bind(&fid)
            .execute(&mut *tx)
            .await
            .expect("insert asset");
        }
        tx.commit().await.expect("commit 100k");

        let mut conn = pool.acquire().await.expect("acquire");

        // 1. Assert EXPLAIN QUERY PLAN for page 1 and deep page (90,000 rows deep)
        let first_plan_sql = format!(
            "EXPLAIN QUERY PLAN {}",
            list_assets_query_sql(false, false, false)
        );
        let first_plan_rows = sqlx::query(&first_plan_sql)
            .bind(200i64)
            .fetch_all(&mut *conn)
            .await
            .expect("explain first page");
        let first_details: Vec<String> = first_plan_rows
            .iter()
            .map(|r| r.try_get::<String, _>("detail").unwrap_or_default())
            .collect();
        println!("EXPLAIN_FIRST_PAGE: {:?}", first_details);
        assert!(
            first_details.iter().any(|d| d.contains("idx_files_mtime")),
            "First page must use idx_files_mtime, got: {first_details:?}"
        );
        assert!(
            !first_details.iter().any(|d| d.contains("TEMP B-TREE")),
            "First page must not use TEMP B-TREE for ORDER BY, got: {first_details:?}"
        );

        let deep_plan_sql = format!(
            "EXPLAIN QUERY PLAN {}",
            list_assets_query_sql(false, true, false)
        );
        let deep_mtime = ((total - 90_000) / 50) as i64 * 1000;
        let deep_fid = format!("f_{:06}", total - 90_000);
        let deep_plan_rows = sqlx::query(&deep_plan_sql)
            .bind(deep_mtime)
            .bind(&deep_fid)
            .bind(200i64)
            .fetch_all(&mut *conn)
            .await
            .expect("explain deep page");
        let deep_details: Vec<String> = deep_plan_rows
            .iter()
            .map(|r| r.try_get::<String, _>("detail").unwrap_or_default())
            .collect();
        println!("EXPLAIN_DEEP_PAGE_90K: {:?}", deep_details);
        assert!(
            deep_details.iter().any(|d| d.contains("idx_files_mtime")),
            "Deep page must use idx_files_mtime, got: {deep_details:?}"
        );
        assert!(
            !deep_details.iter().any(|d| d.contains("TEMP B-TREE")),
            "Deep page must not use TEMP B-TREE for ORDER BY, got: {deep_details:?}"
        );

        // Verify deep page returns exact limit
        let deep_cursor = encode_cursor(&AssetListCursor {
            modified_at_ms: deep_mtime,
            file_id: deep_fid,
        });
        let deep_page = list_assets_impl(
            &pool,
            ListAssetsRequestDto {
                root_id: None,
                cursor: Some(deep_cursor),
                limit: Some(200),
                ..Default::default()
            },
        )
        .await
        .expect("deep page query");
        assert_eq!(deep_page.items.len(), 200);
        drop(conn);

        // 2. Page through all 100,000 rows in chunks of 1000 and verify completeness & order
        let mut seen = HashSet::with_capacity(total);
        let mut cursor = None;
        let mut pages = 0usize;
        let mut prev_version = i64::MAX;
        let mut prev_id = String::from("\u{10ffff}");

        loop {
            let page = list_assets_impl(
                &pool,
                ListAssetsRequestDto {
                    root_id: None,
                    cursor: cursor.clone(),
                    limit: Some(1000),
                    ..Default::default()
                },
            )
            .await
            .expect("100k page");
            pages += 1;
            assert_eq!(
                page.items.len(),
                1000,
                "each of 100 pages must return 1000 items"
            );

            for item in &page.items {
                assert!(
                    item.version < prev_version
                        || (item.version == prev_version && item.asset_id < prev_id),
                    "Items out of keyset order: prev=({prev_version}, {prev_id}) cur=({}, {})",
                    item.version,
                    item.asset_id
                );
                prev_version = item.version;
                prev_id = item.asset_id.clone();
                assert!(
                    seen.insert(item.asset_id.clone()),
                    "Duplicate asset {}",
                    item.asset_id
                );
            }

            if page.next_cursor.is_none() {
                break;
            }
            cursor = page.next_cursor;
        }

        assert_eq!(pages, 100);
        assert_eq!(seen.len(), total);
    }

    #[tokio::test]
    async fn list_assets_rejects_invalid_cursor() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("cat.db")).await.expect("init");
        for bad in ["", "not_a_cursor", "c1_zz", "c1_00", "c1_616263"] {
            let err = list_assets_impl(
                &pool,
                ListAssetsRequestDto {
                    root_id: None,
                    cursor: Some(bad.to_string()),
                    limit: None,
                    ..Default::default()
                },
            )
            .await
            .expect_err("invalid cursor must error");
            assert_eq!(err.code, "invalid_cursor");
            assert_eq!(err.message, fixed_message_for_code("invalid_cursor"));
        }
    }

    #[tokio::test]
    async fn get_asset_returns_detail_without_paths_and_not_found() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("cat.db")).await.expect("init");
        create_test_root_and_folder(&pool, "r1", "froot1", "Holidays", "active").await;
        insert_test_asset(
            &pool,
            "r1",
            "froot1",
            "f1",
            "a1",
            "beach.jpg",
            987654,
            "present",
            "present",
        )
        .await;

        let detail = get_asset_impl(&pool, "a1").await.expect("get_asset");
        assert_eq!(detail.asset_id, "a1");
        assert_eq!(detail.name, "beach.jpg");
        assert_eq!(detail.format.as_deref(), Some("jpeg"));
        assert_eq!(detail.size_bytes, 1234);
        assert_eq!(detail.modified_at_ms, 987654);
        assert_eq!(detail.root_name, "Holidays");
        assert!(detail.available);
        assert!(!detail.has_error);

        let nf = get_asset_impl(&pool, "missing-id")
            .await
            .expect_err("missing asset must error");
        assert_eq!(nf.code, "not_found");
    }

    #[test]
    fn wire_format_catalog_dtos_match_camel_case_json() {
        let req_json = r#"{"rootId":"r1","cursor":"c1_313a66","limit":200}"#;
        let req: ListAssetsRequestDto = serde_json::from_str(req_json).expect("parse req");
        assert_eq!(req.root_id.as_deref(), Some("r1"));
        assert_eq!(req.limit, Some(200));

        let resp = ListAssetsResponseDto {
            items: vec![AssetListItemDto {
                asset_id: "a1".to_string(),
                root_id: "r1".to_string(),
                name: "photo.jpg".to_string(),
                format: Some("jpeg".to_string()),
                available: true,
                has_error: false,
                version: 12345,
            }],
            next_cursor: Some("c1_abc".to_string()),
        };
        let resp_val = serde_json::to_value(&resp).expect("serialize resp");
        assert_eq!(
            resp_val,
            serde_json::json!({
                "items": [{
                    "assetId": "a1",
                    "rootId": "r1",
                    "name": "photo.jpg",
                    "format": "jpeg",
                    "available": true,
                    "hasError": false,
                    "version": 12345
                }],
                "nextCursor": "c1_abc"
            })
        );

        let detail = AssetDetailDto {
            asset_id: "a1".to_string(),
            name: "photo.jpg".to_string(),
            format: Some("jpeg".to_string()),
            size_bytes: 4096,
            modified_at_ms: 12345,
            root_name: "Photos".to_string(),
            available: true,
            has_error: false,
            version: 12345,
            details: None,
        };
        let detail_val = serde_json::to_value(&detail).expect("serialize detail");
        assert_eq!(
            detail_val,
            serde_json::json!({
                "assetId": "a1",
                "name": "photo.jpg",
                "format": "jpeg",
                "sizeBytes": 4096,
                "modifiedAtMs": 12345,
                "rootName": "Photos",
                "available": true,
                "hasError": false,
                "version": 12345
            })
        );
    }

    #[tokio::test]
    async fn count_assets_matches_listed_total_with_root_filter() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("cat.db")).await.expect("init");
        create_test_root_and_folder(&pool, "r1", "f1_root", "Root 1", "active").await;
        create_test_root_and_folder(&pool, "r2", "f2_root", "Root 2", "offline").await;
        create_test_root_and_folder(&pool, "r3", "f3_root", "Root 3", "removed").await;

        insert_test_asset(
            &pool, "r1", "f1_root", "f1", "a1", "1.jpg", 5000, "present", "present",
        )
        .await;
        insert_test_asset(
            &pool, "r1", "f1_root", "f2", "a2", "2.jpg", 4000, "present", "error",
        )
        .await;
        insert_test_asset(
            &pool, "r1", "f1_root", "f3", "a3", "3.jpg", 3000, "missing", "present",
        )
        .await;
        insert_test_asset(
            &pool, "r1", "f1_root", "f4", "a4", "4.jpg", 2000, "present", "missing",
        )
        .await;
        insert_test_asset(
            &pool, "r2", "f2_root", "f5", "a5", "5.jpg", 1500, "present", "present",
        )
        .await;
        insert_test_asset(
            &pool, "r3", "f3_root", "f6", "a6", "6.jpg", 1000, "present", "present",
        )
        .await;

        let all_count = count_assets_impl(&pool, AssetFilterDto::default())
            .await
            .expect("count all");
        let all_listed = list_assets_impl(&pool, ListAssetsRequestDto::default())
            .await
            .expect("list all");
        assert_eq!(all_count, all_listed.items.len() as i64);
        assert_eq!(all_count, 3);

        let r1_count = count_assets_impl(
            &pool,
            AssetFilterDto {
                root_id: Some("r1".to_string()),
                folder_id: None,
            },
        )
        .await
        .expect("count r1");
        let r1_listed = list_assets_impl(
            &pool,
            ListAssetsRequestDto {
                root_id: Some("r1".to_string()),
                ..Default::default()
            },
        )
        .await
        .expect("list r1");
        assert_eq!(r1_count, r1_listed.items.len() as i64);
        assert_eq!(r1_count, 2);

        let r2_count = count_assets_impl(
            &pool,
            AssetFilterDto {
                root_id: Some("r2".to_string()),
                folder_id: None,
            },
        )
        .await
        .expect("count r2");
        assert_eq!(r2_count, 1);

        let r3_count = count_assets_impl(
            &pool,
            AssetFilterDto {
                root_id: Some("r3".to_string()),
                folder_id: None,
            },
        )
        .await
        .expect("count r3 (removed)");
        assert_eq!(r3_count, 0);
    }

    #[tokio::test]
    async fn offset_windows_cover_every_asset_once_with_ties() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("offset_20k.db"))
            .await
            .expect("init");
        create_test_root_and_folder(&pool, "r1", "froot1", "Big Root", "active").await;

        let total = 20_000usize;
        let mut tx = pool.begin().await.expect("begin 20k");
        for i in 0..total {
            let fid = format!("f_{i:06}");
            let aid = format!("a_{i:06}");
            let name = format!("img_{i:06}.jpg");
            let key = i.to_be_bytes();
            let mtime = (i / 50) as i64 * 1000;
            sqlx::query(
                "INSERT INTO files (
                   id, root_id, folder_id, name, extension, rel_path_display, rel_path_native, path_key,
                   size_bytes, modified_at_ms, status, created_in_catalog_at_ms, updated_at_ms
                 ) VALUES (?, 'r1', 'froot1', ?, 'jpg', ?, ?, ?, 1024, ?, 'present', 1000, 1000);",
            )
            .bind(&fid)
            .bind(&name)
            .bind(&name)
            .bind(&key[..])
            .bind(&key[..])
            .bind(mtime)
            .execute(&mut *tx)
            .await
            .expect("insert file");

            sqlx::query(
                "INSERT INTO assets (
                   id, kind, primary_file_id, format, is_favorite, status,
                   created_in_catalog_at_ms, updated_at_ms
                 ) VALUES (?, 'image', ?, 'jpeg', 0, 'present', 1000, 1000);",
            )
            .bind(&aid)
            .bind(&fid)
            .execute(&mut *tx)
            .await
            .expect("insert asset");
        }
        tx.commit().await.expect("commit 20k");

        assert_eq!(
            count_assets_impl(&pool, AssetFilterDto::default())
                .await
                .expect("count"),
            total as i64
        );

        // Windows of 200 cover all 20,000 items once in deterministic descending order
        let mut seen_200 = HashSet::with_capacity(total);
        let mut slice_at_10k = Vec::with_capacity(1000);
        let mut prev_version = i64::MAX;
        let mut prev_id = String::from("\u{10ffff}");
        for page_idx in 0..(total / 200) {
            let offset = (page_idx * 200) as i64;
            let page = list_assets_impl(
                &pool,
                ListAssetsRequestDto {
                    offset: Some(offset),
                    limit: Some(200),
                    ..Default::default()
                },
            )
            .await
            .expect("window 200");
            assert_eq!(page.items.len(), 200);
            for item in page.items {
                assert!(
                    item.version < prev_version
                        || (item.version == prev_version && item.asset_id < prev_id),
                    "Out of order at offset {offset}"
                );
                prev_version = item.version;
                prev_id = item.asset_id.clone();
                if (10_000..11_000).contains(&(offset as usize)) {
                    slice_at_10k.push(item.asset_id.clone());
                }
                assert!(seen_200.insert(item.asset_id));
            }
        }
        assert_eq!(seen_200.len(), total);

        // Window of 1000 at deep offset 10,000 matches the 5 contiguous 200-item windows
        let page_1000 = list_assets_impl(
            &pool,
            ListAssetsRequestDto {
                offset: Some(10_000),
                limit: Some(1000),
                ..Default::default()
            },
        )
        .await
        .expect("window 1000");
        assert_eq!(page_1000.items.len(), 1000);
        let ids_1000: Vec<String> = page_1000.items.into_iter().map(|i| i.asset_id).collect();
        assert_eq!(ids_1000, slice_at_10k);
    }

    #[tokio::test]
    async fn offset_and_cursor_together_is_an_error() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("cat.db")).await.expect("init");
        let cursor = encode_cursor(&AssetListCursor {
            modified_at_ms: 1000,
            file_id: "f1".to_string(),
        });

        let err = list_assets_impl(
            &pool,
            ListAssetsRequestDto {
                cursor: Some(cursor),
                offset: Some(0),
                limit: Some(200),
                ..Default::default()
            },
        )
        .await
        .expect_err("offset + cursor must fail");
        assert_eq!(err.code, "invalid_request");
        assert_eq!(err.message, fixed_message_for_code("invalid_request"));

        let neg_err = list_assets_impl(
            &pool,
            ListAssetsRequestDto {
                offset: Some(-1),
                limit: Some(200),
                ..Default::default()
            },
        )
        .await
        .expect_err("negative offset must fail");
        assert_eq!(neg_err.code, "invalid_request");
    }

    #[tokio::test]
    async fn offset_window_deep_in_100k_uses_the_mtime_index() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("plan_offset.db"))
            .await
            .expect("init");
        let mut conn = pool.acquire().await.expect("acquire");

        for has_root in [false, true] {
            let plan_sql = format!(
                "EXPLAIN QUERY PLAN {}",
                list_assets_query_sql(has_root, false, true)
            );
            let mut q = sqlx::query(&plan_sql);
            if has_root {
                q = q.bind("r1");
            }
            let rows = q
                .bind(200i64)
                .bind(99_800i64)
                .fetch_all(&mut *conn)
                .await
                .expect("explain offset");
            let details: Vec<String> = rows
                .iter()
                .map(|r| r.try_get::<String, _>("detail").unwrap_or_default())
                .collect();
            println!("EXPLAIN_OFFSET_DEEP (has_root={has_root}): {details:?}");
            assert!(
                details.iter().any(|d| d.contains("idx_files_mtime")),
                "Offset window must use idx_files_mtime, got: {details:?}"
            );
            assert!(
                !details.iter().any(|d| d.contains("TEMP B-TREE")),
                "Offset window must not use TEMP B-TREE for ORDER BY, got: {details:?}"
            );
        }
    }

    async fn insert_folder_row(
        pool: &SqlitePool,
        folder_id: &str,
        root_id: &str,
        parent_id: Option<&str>,
        name: &str,
        status: &str,
        key: &[u8],
    ) {
        sqlx::query(
            "INSERT INTO folders (
               id, root_id, parent_id, name, rel_path_display, rel_path_native, path_key, status
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?);",
        )
        .bind(folder_id)
        .bind(root_id)
        .bind(parent_id)
        .bind(name)
        .bind("/secret/rel/path")
        .bind(key)
        .bind(key)
        .bind(status)
        .execute(pool)
        .await
        .expect("insert folder");
    }

    #[tokio::test]
    async fn list_folders_excludes_missing_folders_and_counts_assets() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("folders_list.db"))
            .await
            .expect("init");
        create_test_root_and_folder(&pool, "r1", "froot", "Root", "active").await;
        // Synthetic root folder has name '' and parent_id NULL; mark it cleanly
        sqlx::query("UPDATE folders SET name = '' WHERE id = 'froot';")
            .execute(&pool)
            .await
            .expect("clear root folder name");

        insert_folder_row(&pool, "fa", "r1", Some("froot"), "Trips", "present", b"fa").await;
        insert_folder_row(&pool, "fb", "r1", Some("fa"), "2024", "present", b"fb").await;
        insert_folder_row(
            &pool,
            "fc",
            "r1",
            Some("froot"),
            "OfflineSub",
            "inaccessible",
            b"fc",
        )
        .await;
        insert_folder_row(
            &pool,
            "fmiss",
            "r1",
            Some("fa"),
            "Gone",
            "missing",
            b"fmiss",
        )
        .await;

        insert_test_asset(
            &pool, "r1", "fa", "f1", "a1", "p1.jpg", 100, "present", "present",
        )
        .await;
        insert_test_asset(
            &pool, "r1", "fb", "f2", "a2", "p2.jpg", 200, "present", "error",
        )
        .await;
        insert_test_asset(
            &pool, "r1", "fb", "f3", "a3", "p3.jpg", 300, "missing", "present",
        )
        .await;
        insert_test_asset(
            &pool, "r1", "fc", "f4", "a4", "p4.jpg", 400, "present", "present",
        )
        .await;
        insert_test_asset(
            &pool, "r1", "fmiss", "f5", "a5", "p5.jpg", 500, "present", "present",
        )
        .await;

        let listed = list_folders_impl(&pool, "r1").await.expect("list_folders");
        let ids: Vec<&str> = listed.iter().map(|n| n.folder_id.as_str()).collect();
        assert!(!ids.contains(&"froot"));
        assert!(!ids.contains(&"fmiss"));
        assert_eq!(listed.len(), 3);

        let fa = listed.iter().find(|n| n.folder_id == "fa").expect("fa");
        assert_eq!(fa.parent_id, None);
        assert_eq!(fa.asset_count, 1);
        assert_eq!(fa.subtree_count, 2);

        let fb = listed.iter().find(|n| n.folder_id == "fb").expect("fb");
        assert_eq!(fb.parent_id.as_deref(), Some("fa"));
        assert_eq!(fb.asset_count, 1);
        assert_eq!(fb.subtree_count, 1);

        let fc = listed.iter().find(|n| n.folder_id == "fc").expect("fc");
        assert_eq!(fc.asset_count, 1);
        assert_eq!(fc.subtree_count, 1);

        // Verify EXPLAIN of grouped counts query uses idx_files_folder
        let mut conn = pool.acquire().await.expect("acquire");
        let explain_sql = format!(
            "EXPLAIN QUERY PLAN {}",
            crate::database::list_folders_grouped_counts_sql()
        );
        let plan_rows = sqlx::query(&explain_sql)
            .bind("r1")
            .fetch_all(&mut *conn)
            .await
            .expect("explain grouped counts");
        let details: Vec<String> = plan_rows
            .iter()
            .map(|r| r.try_get::<String, _>("detail").unwrap_or_default())
            .collect();
        assert!(
            details.iter().any(|d| d.contains("idx_files_folder")),
            "Grouped counts must use idx_files_folder, got: {details:?}"
        );
    }

    #[test]
    fn subtree_counts_handle_a_10000_deep_chain() {
        let depth = 10_000usize;
        let mut nodes = Vec::with_capacity(depth);
        for i in 0..depth {
            nodes.push(crate::database::FolderTreeNodeRecord {
                folder_id: format!("fld_{i}"),
                parent_id: if i == 0 {
                    None
                } else {
                    Some(format!("fld_{}", i - 1))
                },
                name: format!("dir_{i}"),
                asset_count: 1,
                subtree_count: 0,
            });
        }
        crate::database::compute_subtree_counts(&mut nodes);
        assert_eq!(nodes[0].subtree_count, 10_000);
        assert_eq!(nodes[depth - 1].subtree_count, 1);
    }

    #[tokio::test]
    async fn list_folders_dto_contains_no_paths() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("folders_nopaths.db"))
            .await
            .expect("init");
        create_test_root_and_folder(&pool, "r1", "froot", "Root", "active").await;
        sqlx::query("UPDATE folders SET name = '' WHERE id = 'froot';")
            .execute(&pool)
            .await
            .expect("clear root");
        insert_folder_row(
            &pool,
            "fa",
            "r1",
            Some("froot"),
            "Vacation",
            "present",
            b"fa",
        )
        .await;

        let listed = list_folders_impl(&pool, "r1").await.expect("list_folders");
        let json = serde_json::to_string(&listed).expect("serialize");
        assert!(!json.contains("rel_path"));
        assert!(!json.contains("relPath"));
        assert!(!json.contains("path_native"));
        assert!(!json.contains("secret"));
        assert!(!json.contains('/'));
        assert!(!json.contains('\\'));
    }

    #[test]
    fn folder_filter_equals_brute_force_subtree() {
        use proptest::prelude::*;
        let rt = tokio::runtime::Runtime::new().expect("tokio runtime");

        let mut runner =
            proptest::test_runner::TestRunner::new(proptest::test_runner::Config::with_cases(12));
        let strategy = (
            prop::collection::vec(0usize..24, 15..25),
            prop::collection::vec((0usize..25, 1i64..6), 400..1100),
            0usize..25,
        );

        runner
            .run(&strategy, |(parent_choices, file_specs, target_idx)| {
                rt.block_on(async {
                    let temp = tempdir().expect("tempdir");
                    let pool = init_pool(&temp.path().join("prop_tree.db"))
                        .await
                        .expect("init");
                    create_test_root_and_folder(&pool, "r1", "froot", "Root", "active").await;
                    sqlx::query("UPDATE folders SET name = '' WHERE id = 'froot';")
                        .execute(&pool)
                        .await
                        .expect("clear root");

                    // Build random tree of 3 to 5 levels with 25 folders
                    let folder_count = parent_choices.len().max(5);
                    let mut parents: Vec<Option<usize>> = vec![None; folder_count];
                    let mut fids = Vec::with_capacity(folder_count);
                    for i in 0..folder_count {
                        let fid = format!("fld_{i:02}");
                        fids.push(fid.clone());
                        let pid = if i == 0 {
                            None
                        } else {
                            // Ensure levels up to ~4-5 while staying acyclic (`parent < i`)
                            let p = parent_choices[i] % i;
                            parents[i] = Some(p);
                            Some(fids[p].as_str())
                        };
                        let parent_bind = pid.unwrap_or("froot");
                        insert_folder_row(
                            &pool,
                            &fid,
                            "r1",
                            Some(parent_bind),
                            &format!("dir_{i}"),
                            "present",
                            fid.as_bytes(),
                        )
                        .await;
                    }

                    let target_folder_idx = target_idx % folder_count;
                    // Brute-force set of all descendant folder indices of target_folder_idx
                    let mut subtree_set = std::collections::HashSet::new();
                    subtree_set.insert(target_folder_idx);
                    let mut changed = true;
                    while changed {
                        changed = false;
                        for (idx, p_opt) in parents.iter().enumerate() {
                            if let Some(p) = p_opt {
                                if subtree_set.contains(p) && subtree_set.insert(idx) {
                                    changed = true;
                                }
                            }
                        }
                    }

                    let mut expected_items: Vec<(i64, String, String)> = Vec::new();
                    let mut tx = pool.begin().await.expect("begin");
                    for (i, (f_pick, mtime_bucket)) in file_specs.iter().enumerate() {
                        let f_idx = f_pick % folder_count;
                        let fid = format!("file_{i:04}");
                        let aid = format!("asset_{i:04}");
                        let name = format!("img_{i:04}.jpg");
                        let key = i.to_be_bytes();
                        let mtime = *mtime_bucket * 1000;
                        sqlx::query(
                            "INSERT INTO files (
                               id, root_id, folder_id, name, extension, rel_path_display, rel_path_native, path_key,
                               size_bytes, modified_at_ms, status, created_in_catalog_at_ms, updated_at_ms
                             ) VALUES (?, 'r1', ?, ?, 'jpg', ?, ?, ?, 1024, ?, 'present', 1000, 1000);",
                        )
                        .bind(&fid)
                        .bind(&fids[f_idx])
                        .bind(&name)
                        .bind(&name)
                        .bind(&key[..])
                        .bind(&key[..])
                        .bind(mtime)
                        .execute(&mut *tx)
                        .await
                        .expect("insert file");

                        sqlx::query(
                            "INSERT INTO assets (
                               id, kind, primary_file_id, format, is_favorite, status,
                               created_in_catalog_at_ms, updated_at_ms
                             ) VALUES (?, 'image', ?, 'jpeg', 0, 'present', 1000, 1000);",
                        )
                        .bind(&aid)
                        .bind(&fid)
                        .execute(&mut *tx)
                        .await
                        .expect("insert asset");

                        if subtree_set.contains(&f_idx) {
                            expected_items.push((mtime, fid, aid));
                        }
                    }
                    tx.commit().await.expect("commit");

                    expected_items.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| b.1.cmp(&a.1)));
                    let expected_ids: Vec<String> =
                        expected_items.into_iter().map(|(_, _, aid)| aid).collect();

                    let target_fid = &fids[target_folder_idx];
                    let got_count = count_assets_impl(
                        &pool,
                        AssetFilterDto {
                            root_id: None,
                            folder_id: Some(target_fid.clone()),
                        },
                    )
                    .await
                    .expect("count");
                    prop_assert_eq!(got_count, expected_ids.len() as i64);

                    // Windows of 7 by offset cover every result exactly once in order
                    let mut collected_7 = Vec::new();
                    let mut off = 0i64;
                    loop {
                        let page = list_assets_impl(
                            &pool,
                            ListAssetsRequestDto {
                                folder_id: Some(target_fid.clone()),
                                offset: Some(off),
                                limit: Some(7),
                                ..Default::default()
                            },
                        )
                        .await
                        .expect("page 7");
                        if page.items.is_empty() {
                            break;
                        }
                        off += page.items.len() as i64;
                        collected_7.extend(page.items.into_iter().map(|it| it.asset_id));
                    }
                    prop_assert_eq!(&collected_7, &expected_ids);

                    // Windows of 1000 by offset also cover every result once
                    let mut collected_1000 = Vec::new();
                    let mut off_big = 0i64;
                    loop {
                        let page = list_assets_impl(
                            &pool,
                            ListAssetsRequestDto {
                                folder_id: Some(target_fid.clone()),
                                offset: Some(off_big),
                                limit: Some(1000),
                                ..Default::default()
                            },
                        )
                        .await
                        .expect("page 1000");
                        if page.items.is_empty() {
                            break;
                        }
                        off_big += page.items.len() as i64;
                        collected_1000.extend(page.items.into_iter().map(|it| it.asset_id));
                    }
                    prop_assert_eq!(&collected_1000, &expected_ids);
                    Ok(())
                })?;
                Ok(())
            })
            .expect("proptest folder_filter_equals_brute_force_subtree");
    }

    #[tokio::test]
    async fn folder_filter_unknown_folder_is_empty_not_error() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("unknown_folder.db"))
            .await
            .expect("init");
        create_test_root_and_folder(&pool, "r1", "froot", "Root", "active").await;
        insert_folder_row(
            &pool,
            "fmiss",
            "r1",
            Some("froot"),
            "Gone",
            "missing",
            b"fm",
        )
        .await;
        insert_test_asset(
            &pool, "r1", "fmiss", "f1", "a1", "p.jpg", 100, "present", "present",
        )
        .await;

        for fid in ["nonexistent_folder", "fmiss"] {
            let cnt = count_assets_impl(
                &pool,
                AssetFilterDto {
                    root_id: None,
                    folder_id: Some(fid.to_string()),
                },
            )
            .await
            .expect("unknown folder count must succeed with 0");
            assert_eq!(cnt, 0);

            let page = list_assets_impl(
                &pool,
                ListAssetsRequestDto {
                    folder_id: Some(fid.to_string()),
                    offset: Some(0),
                    limit: Some(200),
                    ..Default::default()
                },
            )
            .await
            .expect("unknown folder list must succeed empty");
            assert!(page.items.is_empty());
        }
    }

    #[tokio::test]
    async fn folder_filter_small_folder_in_100k_uses_a_folder_index() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("small_in_100k.db"))
            .await
            .expect("init");
        let mut conn = pool.acquire().await.expect("acquire");

        for shape in [
            crate::database::FolderQueryShape::DirectFolder,
            crate::database::FolderQueryShape::SmallSubtree,
        ] {
            let plan_sql = format!(
                "EXPLAIN QUERY PLAN {}",
                crate::database::list_assets_folder_query_sql(shape, false, true)
            );
            let rows = sqlx::query(&plan_sql)
                .bind("f_small")
                .bind(200i64)
                .bind(0i64)
                .fetch_all(&mut *conn)
                .await
                .expect("explain");
            let details: Vec<String> = rows
                .iter()
                .map(|r| r.try_get::<String, _>("detail").unwrap_or_default())
                .collect();
            assert!(
                details
                    .iter()
                    .any(|d| d.contains("SEARCH f USING INDEX idx_files_folder")),
                "Small folder shape {shape:?} must SEARCH f through folder index, got: {details:?}"
            );
            assert!(
                !details.iter().any(|d| d.contains("SCAN f")),
                "Small folder shape {shape:?} must never SCAN files, got: {details:?}"
            );
        }
    }

    #[tokio::test]
    async fn folder_filter_wins_over_root_filter() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("folder_wins.db"))
            .await
            .expect("init");
        create_test_root_and_folder(&pool, "r1", "froot1", "R1", "active").await;
        create_test_root_and_folder(&pool, "r2", "froot2", "R2", "active").await;
        insert_folder_row(&pool, "f1a", "r1", Some("froot1"), "Sub", "present", b"f1a").await;
        insert_test_asset(
            &pool, "r1", "f1a", "f1", "a1", "1.jpg", 100, "present", "present",
        )
        .await;
        insert_test_asset(
            &pool, "r2", "froot2", "f2", "a2", "2.jpg", 200, "present", "present",
        )
        .await;

        // Pass rootId="r2" AND folderId="f1a": folderId must win.
        let cnt = count_assets_impl(
            &pool,
            AssetFilterDto {
                root_id: Some("r2".to_string()),
                folder_id: Some("f1a".to_string()),
            },
        )
        .await
        .expect("count");
        assert_eq!(cnt, 1);

        let page = list_assets_impl(
            &pool,
            ListAssetsRequestDto {
                root_id: Some("r2".to_string()),
                folder_id: Some("f1a".to_string()),
                offset: Some(0),
                limit: Some(200),
                ..Default::default()
            },
        )
        .await
        .expect("list");
        assert_eq!(page.items.len(), 1);
        assert_eq!(page.items[0].asset_id, "a1");
    }

    #[tokio::test]
    async fn count_assets_with_folder_matches_listed_total() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("count_folder.db"))
            .await
            .expect("init");
        create_test_root_and_folder(&pool, "r1", "froot", "R1", "active").await;
        insert_folder_row(&pool, "fa", "r1", Some("froot"), "A", "present", b"fa").await;
        insert_folder_row(&pool, "fb", "r1", Some("fa"), "B", "present", b"fb").await;
        insert_folder_row(&pool, "fc", "r1", Some("froot"), "C", "present", b"fc").await;

        insert_test_asset(
            &pool, "r1", "fa", "f1", "a1", "1.jpg", 100, "present", "present",
        )
        .await;
        insert_test_asset(
            &pool, "r1", "fb", "f2", "a2", "2.jpg", 200, "present", "error",
        )
        .await;
        insert_test_asset(
            &pool,
            "r1",
            "fb",
            "f3",
            "a3",
            "3.jpg",
            300,
            "inaccessible",
            "present",
        )
        .await;
        insert_test_asset(
            &pool, "r1", "fb", "f4", "a4", "4.jpg", 400, "missing", "present",
        )
        .await;
        insert_test_asset(
            &pool, "r1", "fc", "f5", "a5", "5.jpg", 500, "present", "present",
        )
        .await;

        let cnt = count_assets_impl(
            &pool,
            AssetFilterDto {
                root_id: None,
                folder_id: Some("fa".to_string()),
            },
        )
        .await
        .expect("count");
        let listed = list_assets_impl(
            &pool,
            ListAssetsRequestDto {
                folder_id: Some("fa".to_string()),
                offset: Some(0),
                limit: Some(200),
                ..Default::default()
            },
        )
        .await
        .expect("list");
        assert_eq!(cnt, 3);
        assert_eq!(cnt, listed.items.len() as i64);
    }

    #[tokio::test]
    async fn get_asset_details_dto_contains_no_path_and_no_dump() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("det_dto.db"))
            .await
            .expect("init");
        create_test_root_and_folder(&pool, "r1", "froot", "My Photos", "active").await;
        insert_test_asset(
            &pool,
            "r1",
            "froot",
            "f1",
            "a1",
            "sunset.jpg",
            5000,
            "present",
            "present",
        )
        .await;

        sqlx::query(
            "UPDATE assets SET latitude = 28.6139, longitude = 77.2090, camera_model = 'CameraPro 1' WHERE id = 'a1';",
        )
        .execute(&pool)
        .await
        .expect("update asset");

        sqlx::query(
            "INSERT INTO asset_metadata (
               asset_id, extraction_status, error_code, metadata_version, extracted_at_ms,
               source_size_bytes, source_modified_at_ms, source_name, caption, truncated
             ) VALUES ('a1', 'success', NULL, 1, 6000, 1024, 5000, 'sunset.jpg', 'Golden hour', 0);",
        )
        .execute(&pool)
        .await
        .expect("insert asset_metadata");

        sqlx::query(
            "INSERT INTO asset_metadata_dump (asset_id, exif_json, iptc_json, xmp_json)
             VALUES ('a1', '{\"DUMP_SECRET_KEY\":\"SECRET_DUMP_VALUE\"}', NULL, NULL);",
        )
        .execute(&pool)
        .await
        .expect("insert dump");

        let details = get_asset_details_impl(&pool, "a1")
            .await
            .expect("get_asset_details");
        let json_str = serde_json::to_string(&details).expect("serialize");
        assert!(!json_str.contains("/secret/root/path"));
        assert!(!json_str.contains("DUMP_SECRET_KEY"));
        assert!(!json_str.contains("SECRET_DUMP_VALUE"));
        assert!(!json_str.contains("exifJson"));
        assert_eq!(details.latitude, Some(28.6139));
        assert_eq!(details.longitude, Some(77.2090));
        assert_eq!(details.caption.as_deref(), Some("Golden hour"));
        assert_eq!(details.extraction_status.as_deref(), Some("success"));

        let asset_dto = get_asset_impl(&pool, "a1").await.expect("get_asset");
        let asset_json = serde_json::to_string(&asset_dto).expect("serialize get_asset");
        assert!(!asset_json.contains("/secret/root/path"));
        assert!(!asset_json.contains("DUMP_SECRET_KEY"));
        assert!(!asset_json.contains("SECRET_DUMP_VALUE"));
    }

    #[tokio::test]
    async fn list_assets_dto_has_no_coordinates() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("list_no_gps.db"))
            .await
            .expect("init");
        create_test_root_and_folder(&pool, "r1", "froot", "My Photos", "active").await;
        insert_test_asset(
            &pool, "r1", "froot", "f1", "a1", "gps.jpg", 5000, "present", "present",
        )
        .await;
        sqlx::query("UPDATE assets SET latitude = 28.6139, longitude = 77.2090 WHERE id = 'a1';")
            .execute(&pool)
            .await
            .expect("set coords");

        let listed = list_assets_impl(&pool, ListAssetsRequestDto::default())
            .await
            .expect("list_assets");
        let json_str = serde_json::to_string(&listed).expect("serialize");
        assert!(!json_str.contains("latitude"));
        assert!(!json_str.contains("longitude"));
        assert!(!json_str.contains("28.6139"));
        assert!(!json_str.contains("77.2090"));
    }
}
