use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqliteConnection};
use std::str::FromStr;

use crate::database::models::AssetRow;
use crate::domain::{AssetId, AssetKind, AssetStatus, CatalogueError, FileId, RootStatus};

/// Keyset pagination cursor parts `(files.modified_at_ms, files.id)` (TASK-2A m, n).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetListCursor {
    pub modified_at_ms: i64,
    pub file_id: String,
}

/// Shared filter for `count_assets` and `list_assets` (TASK-2B A1 c, C t).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssetFilter {
    pub root_id: Option<String>,
    pub folder_id: Option<String>,
}

/// Filter parameters for `list_assets_page`.
#[derive(Debug, Clone, Default)]
pub struct ListAssetsFilter {
    pub filter: AssetFilter,
    pub cursor: Option<AssetListCursor>,
    pub offset: Option<i64>,
    pub limit: i64,
}

/// Single asset row projected for the paginated grid list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetListItemRecord {
    pub asset_id: String,
    pub root_id: String,
    pub name: String,
    pub format: Option<String>,
    pub root_status: RootStatus,
    pub asset_status: AssetStatus,
    pub file_id: String,
    pub modified_at_ms: i64,
}

/// Page result returned by `list_assets_page`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetListPageRecord {
    pub items: Vec<AssetListItemRecord>,
    pub next_cursor: Option<AssetListCursor>,
}

/// Detailed metadata projected for `get_asset` (viewer info line, zero paths).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AssetDetailRecord {
    pub asset_id: String,
    pub name: String,
    pub format: Option<String>,
    pub size_bytes: i64,
    pub modified_at_ms: i64,
    pub root_name: String,
    pub root_status: RootStatus,
    pub asset_status: AssetStatus,
}

/// Returns the exact SQL query used by `count_assets_by_filter`.
pub fn count_assets_query_sql(has_root: bool) -> &'static str {
    if has_root {
        "SELECT COUNT(*) AS total
         FROM files f
         JOIN assets a ON a.primary_file_id = f.id
         JOIN library_roots r ON r.id = f.root_id
         WHERE f.root_id = ?
           AND a.status IN ('present', 'error')
           AND f.status != 'missing'
           AND r.status != 'removed';"
    } else {
        "SELECT COUNT(*) AS total
         FROM files f
         JOIN assets a ON a.primary_file_id = f.id
         JOIN library_roots r ON r.id = f.root_id
         WHERE a.status IN ('present', 'error')
           AND f.status != 'missing'
           AND r.status != 'removed';"
    }
}

/// Returns the exact SQL query used by `count_assets_by_filter` when filtering by `folder_id` (subtree).
pub fn count_assets_folder_query_sql() -> &'static str {
    "WITH RECURSIVE subtree(id) AS (
       SELECT f0.id
       FROM folders f0
       JOIN library_roots r0 ON r0.id = f0.root_id
       WHERE f0.id = ?
         AND f0.status != 'missing'
         AND r0.status != 'removed'
       UNION ALL
       SELECT c.id
       FROM folders c
       JOIN subtree p ON c.parent_id = p.id
       WHERE c.status != 'missing'
     )
     SELECT COUNT(*) AS total
     FROM subtree s
     CROSS JOIN files f INDEXED BY idx_files_folder_mtime ON f.folder_id = s.id
     JOIN assets a ON a.primary_file_id = f.id
     JOIN library_roots r ON r.id = f.root_id
     WHERE a.status IN ('present', 'error')
       AND f.status != 'missing'
       AND r.status != 'removed';"
}

/// Counts visible assets matching `filter` using the exact same visibility rules as `list_assets_page`.
/// `folder_id` wins over `root_id` if both are present (TASK-2B C t).
pub async fn count_assets_by_filter(
    conn: &mut SqliteConnection,
    filter: &AssetFilter,
) -> Result<i64, CatalogueError> {
    if let Some(ref folder_id) = filter.folder_id {
        let total = sqlx::query_scalar::<_, i64>(count_assets_folder_query_sql())
            .bind(folder_id)
            .fetch_one(&mut *conn)
            .await?;
        return Ok(total);
    }

    let sql = count_assets_query_sql(filter.root_id.is_some());
    let mut q = sqlx::query_scalar::<_, i64>(sql);
    if let Some(ref root_id) = filter.root_id {
        q = q.bind(root_id);
    }
    let total = q.fetch_one(&mut *conn).await?;
    Ok(total)
}

/// Returns the exact SQL query used by `list_assets_page` so `EXPLAIN QUERY PLAN` tests
/// validate the real production SQL.
pub fn list_assets_query_sql(has_root: bool, has_cursor: bool, has_offset: bool) -> &'static str {
    match (has_root, has_cursor, has_offset) {
        (false, false, false) => {
            "SELECT a.id AS asset_id, f.root_id AS root_id, f.name AS name, a.format AS format,
                    r.status AS root_status, a.status AS asset_status,
                    f.id AS file_id, f.modified_at_ms AS modified_at_ms
             FROM files f INDEXED BY idx_files_mtime
             CROSS JOIN assets a ON a.primary_file_id = f.id
             JOIN library_roots r ON r.id = f.root_id
             WHERE a.status IN ('present', 'error')
               AND f.status != 'missing'
               AND r.status != 'removed'
             ORDER BY f.modified_at_ms DESC, f.id DESC
             LIMIT ?;"
        }
        (false, false, true) => {
            "SELECT a.id AS asset_id, f.root_id AS root_id, f.name AS name, a.format AS format,
                    r.status AS root_status, a.status AS asset_status,
                    f.id AS file_id, f.modified_at_ms AS modified_at_ms
             FROM files f INDEXED BY idx_files_mtime
             CROSS JOIN assets a ON a.primary_file_id = f.id
             JOIN library_roots r ON r.id = f.root_id
             WHERE a.status IN ('present', 'error')
               AND f.status != 'missing'
               AND r.status != 'removed'
             ORDER BY f.modified_at_ms DESC, f.id DESC
             LIMIT ? OFFSET ?;"
        }
        (false, true, _) => {
            "SELECT a.id AS asset_id, f.root_id AS root_id, f.name AS name, a.format AS format,
                    r.status AS root_status, a.status AS asset_status,
                    f.id AS file_id, f.modified_at_ms AS modified_at_ms
             FROM files f INDEXED BY idx_files_mtime
             CROSS JOIN assets a ON a.primary_file_id = f.id
             JOIN library_roots r ON r.id = f.root_id
             WHERE a.status IN ('present', 'error')
               AND f.status != 'missing'
               AND r.status != 'removed'
               AND (f.modified_at_ms, f.id) < (?, ?)
             ORDER BY f.modified_at_ms DESC, f.id DESC
             LIMIT ?;"
        }
        (true, false, false) => {
            "SELECT a.id AS asset_id, f.root_id AS root_id, f.name AS name, a.format AS format,
                    r.status AS root_status, a.status AS asset_status,
                    f.id AS file_id, f.modified_at_ms AS modified_at_ms
             FROM files f INDEXED BY idx_files_mtime
             CROSS JOIN assets a ON a.primary_file_id = f.id
             JOIN library_roots r ON r.id = f.root_id
             WHERE f.root_id = ?
               AND a.status IN ('present', 'error')
               AND f.status != 'missing'
               AND r.status != 'removed'
             ORDER BY f.modified_at_ms DESC, f.id DESC
             LIMIT ?;"
        }
        (true, false, true) => {
            "SELECT a.id AS asset_id, f.root_id AS root_id, f.name AS name, a.format AS format,
                    r.status AS root_status, a.status AS asset_status,
                    f.id AS file_id, f.modified_at_ms AS modified_at_ms
             FROM files f INDEXED BY idx_files_mtime
             CROSS JOIN assets a ON a.primary_file_id = f.id
             JOIN library_roots r ON r.id = f.root_id
             WHERE f.root_id = ?
               AND a.status IN ('present', 'error')
               AND f.status != 'missing'
               AND r.status != 'removed'
             ORDER BY f.modified_at_ms DESC, f.id DESC
             LIMIT ? OFFSET ?;"
        }
        (true, true, _) => {
            "SELECT a.id AS asset_id, f.root_id AS root_id, f.name AS name, a.format AS format,
                    r.status AS root_status, a.status AS asset_status,
                    f.id AS file_id, f.modified_at_ms AS modified_at_ms
             FROM files f INDEXED BY idx_files_mtime
             CROSS JOIN assets a ON a.primary_file_id = f.id
             JOIN library_roots r ON r.id = f.root_id
             WHERE f.root_id = ?
               AND a.status IN ('present', 'error')
               AND f.status != 'missing'
               AND r.status != 'removed'
               AND (f.modified_at_ms, f.id) < (?, ?)
             ORDER BY f.modified_at_ms DESC, f.id DESC
             LIMIT ?;"
        }
    }
}

/// Folder-filter query strategy selected by a cheap subtree-size rule (TASK-2B C t G2/G3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FolderQueryShape {
    /// Leaf folder (`has_children == false`): direct `SEARCH f USING INDEX idx_files_folder_mtime`.
    DirectFolder,
    /// Small subtree (`<= 2000` files across subfolders): `subtree` drives `idx_files_folder_mtime`.
    SmallSubtree,
    /// Huge subtree (`> 2000` files across subfolders): `idx_files_mtime` drives and checks `f.folder_id IN subtree`.
    HugeSubtree,
}

const SMALL_SUBTREE_FILE_THRESHOLD: i64 = 2000;

/// Returns the exact SQL query used by `list_assets_page` for `folder_id` filtering.
pub fn list_assets_folder_query_sql(
    shape: FolderQueryShape,
    has_cursor: bool,
    has_offset: bool,
) -> &'static str {
    match (shape, has_cursor, has_offset) {
        (FolderQueryShape::DirectFolder, false, false) => {
            "SELECT a.id AS asset_id, f.root_id AS root_id, f.name AS name, a.format AS format,
                    r.status AS root_status, a.status AS asset_status,
                    f.id AS file_id, f.modified_at_ms AS modified_at_ms
             FROM files f INDEXED BY idx_files_folder_mtime
             CROSS JOIN assets a ON a.primary_file_id = f.id
             JOIN library_roots r ON r.id = f.root_id
             JOIN folders fld ON fld.id = f.folder_id
             WHERE f.folder_id = ?
               AND fld.status != 'missing'
               AND a.status IN ('present', 'error')
               AND f.status != 'missing'
               AND r.status != 'removed'
             ORDER BY f.modified_at_ms DESC, f.id DESC
             LIMIT ?;"
        }
        (FolderQueryShape::DirectFolder, false, true) => {
            "SELECT a.id AS asset_id, f.root_id AS root_id, f.name AS name, a.format AS format,
                    r.status AS root_status, a.status AS asset_status,
                    f.id AS file_id, f.modified_at_ms AS modified_at_ms
             FROM files f INDEXED BY idx_files_folder_mtime
             CROSS JOIN assets a ON a.primary_file_id = f.id
             JOIN library_roots r ON r.id = f.root_id
             JOIN folders fld ON fld.id = f.folder_id
             WHERE f.folder_id = ?
               AND fld.status != 'missing'
               AND a.status IN ('present', 'error')
               AND f.status != 'missing'
               AND r.status != 'removed'
             ORDER BY f.modified_at_ms DESC, f.id DESC
             LIMIT ? OFFSET ?;"
        }
        (FolderQueryShape::DirectFolder, true, _) => {
            "SELECT a.id AS asset_id, f.root_id AS root_id, f.name AS name, a.format AS format,
                    r.status AS root_status, a.status AS asset_status,
                    f.id AS file_id, f.modified_at_ms AS modified_at_ms
             FROM files f INDEXED BY idx_files_folder_mtime
             CROSS JOIN assets a ON a.primary_file_id = f.id
             JOIN library_roots r ON r.id = f.root_id
             JOIN folders fld ON fld.id = f.folder_id
             WHERE f.folder_id = ?
               AND fld.status != 'missing'
               AND a.status IN ('present', 'error')
               AND f.status != 'missing'
               AND r.status != 'removed'
               AND (f.modified_at_ms, f.id) < (?, ?)
             ORDER BY f.modified_at_ms DESC, f.id DESC
             LIMIT ?;"
        }
        (FolderQueryShape::SmallSubtree, false, false) => {
            "WITH RECURSIVE subtree(id) AS (
               SELECT f0.id FROM folders f0
               JOIN library_roots r0 ON r0.id = f0.root_id
               WHERE f0.id = ? AND f0.status != 'missing' AND r0.status != 'removed'
               UNION ALL
               SELECT c.id FROM folders c
               JOIN subtree p ON c.parent_id = p.id
               WHERE c.status != 'missing'
             )
             SELECT a.id AS asset_id, f.root_id AS root_id, f.name AS name, a.format AS format,
                    r.status AS root_status, a.status AS asset_status,
                    f.id AS file_id, f.modified_at_ms AS modified_at_ms
             FROM subtree s
             CROSS JOIN files f INDEXED BY idx_files_folder_mtime ON f.folder_id = s.id
             CROSS JOIN assets a ON a.primary_file_id = f.id
             JOIN library_roots r ON r.id = f.root_id
             WHERE a.status IN ('present', 'error')
               AND f.status != 'missing'
               AND r.status != 'removed'
             ORDER BY f.modified_at_ms DESC, f.id DESC
             LIMIT ?;"
        }
        (FolderQueryShape::SmallSubtree, false, true) => {
            "WITH RECURSIVE subtree(id) AS (
               SELECT f0.id FROM folders f0
               JOIN library_roots r0 ON r0.id = f0.root_id
               WHERE f0.id = ? AND f0.status != 'missing' AND r0.status != 'removed'
               UNION ALL
               SELECT c.id FROM folders c
               JOIN subtree p ON c.parent_id = p.id
               WHERE c.status != 'missing'
             )
             SELECT a.id AS asset_id, f.root_id AS root_id, f.name AS name, a.format AS format,
                    r.status AS root_status, a.status AS asset_status,
                    f.id AS file_id, f.modified_at_ms AS modified_at_ms
             FROM subtree s
             CROSS JOIN files f INDEXED BY idx_files_folder_mtime ON f.folder_id = s.id
             CROSS JOIN assets a ON a.primary_file_id = f.id
             JOIN library_roots r ON r.id = f.root_id
             WHERE a.status IN ('present', 'error')
               AND f.status != 'missing'
               AND r.status != 'removed'
             ORDER BY f.modified_at_ms DESC, f.id DESC
             LIMIT ? OFFSET ?;"
        }
        (FolderQueryShape::SmallSubtree, true, _) => {
            "WITH RECURSIVE subtree(id) AS (
               SELECT f0.id FROM folders f0
               JOIN library_roots r0 ON r0.id = f0.root_id
               WHERE f0.id = ? AND f0.status != 'missing' AND r0.status != 'removed'
               UNION ALL
               SELECT c.id FROM folders c
               JOIN subtree p ON c.parent_id = p.id
               WHERE c.status != 'missing'
             )
             SELECT a.id AS asset_id, f.root_id AS root_id, f.name AS name, a.format AS format,
                    r.status AS root_status, a.status AS asset_status,
                    f.id AS file_id, f.modified_at_ms AS modified_at_ms
             FROM subtree s
             CROSS JOIN files f INDEXED BY idx_files_folder_mtime ON f.folder_id = s.id
             CROSS JOIN assets a ON a.primary_file_id = f.id
             JOIN library_roots r ON r.id = f.root_id
             WHERE a.status IN ('present', 'error')
               AND f.status != 'missing'
               AND r.status != 'removed'
               AND (f.modified_at_ms, f.id) < (?, ?)
             ORDER BY f.modified_at_ms DESC, f.id DESC
             LIMIT ?;"
        }
        (FolderQueryShape::HugeSubtree, false, false) => {
            "WITH RECURSIVE subtree(id) AS (
               SELECT f0.id FROM folders f0
               JOIN library_roots r0 ON r0.id = f0.root_id
               WHERE f0.id = ? AND f0.status != 'missing' AND r0.status != 'removed'
               UNION ALL
               SELECT c.id FROM folders c
               JOIN subtree p ON c.parent_id = p.id
               WHERE c.status != 'missing'
             )
             SELECT a.id AS asset_id, f.root_id AS root_id, f.name AS name, a.format AS format,
                    r.status AS root_status, a.status AS asset_status,
                    f.id AS file_id, f.modified_at_ms AS modified_at_ms
             FROM files f INDEXED BY idx_files_mtime
             CROSS JOIN assets a ON a.primary_file_id = f.id
             JOIN library_roots r ON r.id = f.root_id
             WHERE f.folder_id IN (SELECT id FROM subtree)
               AND a.status IN ('present', 'error')
               AND f.status != 'missing'
               AND r.status != 'removed'
             ORDER BY f.modified_at_ms DESC, f.id DESC
             LIMIT ?;"
        }
        (FolderQueryShape::HugeSubtree, false, true) => {
            "WITH RECURSIVE subtree(id) AS (
               SELECT f0.id FROM folders f0
               JOIN library_roots r0 ON r0.id = f0.root_id
               WHERE f0.id = ? AND f0.status != 'missing' AND r0.status != 'removed'
               UNION ALL
               SELECT c.id FROM folders c
               JOIN subtree p ON c.parent_id = p.id
               WHERE c.status != 'missing'
             )
             SELECT a.id AS asset_id, f.root_id AS root_id, f.name AS name, a.format AS format,
                    r.status AS root_status, a.status AS asset_status,
                    f.id AS file_id, f.modified_at_ms AS modified_at_ms
             FROM files f INDEXED BY idx_files_mtime
             CROSS JOIN assets a ON a.primary_file_id = f.id
             JOIN library_roots r ON r.id = f.root_id
             WHERE f.folder_id IN (SELECT id FROM subtree)
               AND a.status IN ('present', 'error')
               AND f.status != 'missing'
               AND r.status != 'removed'
             ORDER BY f.modified_at_ms DESC, f.id DESC
             LIMIT ? OFFSET ?;"
        }
        (FolderQueryShape::HugeSubtree, true, _) => {
            "WITH RECURSIVE subtree(id) AS (
               SELECT f0.id FROM folders f0
               JOIN library_roots r0 ON r0.id = f0.root_id
               WHERE f0.id = ? AND f0.status != 'missing' AND r0.status != 'removed'
               UNION ALL
               SELECT c.id FROM folders c
               JOIN subtree p ON c.parent_id = p.id
               WHERE c.status != 'missing'
             )
             SELECT a.id AS asset_id, f.root_id AS root_id, f.name AS name, a.format AS format,
                    r.status AS root_status, a.status AS asset_status,
                    f.id AS file_id, f.modified_at_ms AS modified_at_ms
             FROM files f INDEXED BY idx_files_mtime
             CROSS JOIN assets a ON a.primary_file_id = f.id
             JOIN library_roots r ON r.id = f.root_id
             WHERE f.folder_id IN (SELECT id FROM subtree)
               AND a.status IN ('present', 'error')
               AND f.status != 'missing'
               AND r.status != 'removed'
               AND (f.modified_at_ms, f.id) < (?, ?)
             ORDER BY f.modified_at_ms DESC, f.id DESC
             LIMIT ?;"
        }
    }
}

pub async fn choose_folder_query_shape(
    conn: &mut SqliteConnection,
    folder_id: &str,
) -> Result<FolderQueryShape, CatalogueError> {
    let has_children: i64 = sqlx::query_scalar(
        "SELECT EXISTS(SELECT 1 FROM folders WHERE parent_id = ? AND status != 'missing');",
    )
    .bind(folder_id)
    .fetch_one(&mut *conn)
    .await?;

    if has_children == 0 {
        return Ok(FolderQueryShape::DirectFolder);
    }

    let capped_count: i64 = sqlx::query_scalar(
        "WITH RECURSIVE subtree(id) AS (
           SELECT id FROM folders WHERE id = ? AND status != 'missing'
           UNION ALL
           SELECT c.id FROM folders c JOIN subtree p ON c.parent_id = p.id
           WHERE c.status != 'missing'
         )
         SELECT COUNT(*) FROM (
           SELECT 1
           FROM subtree s
           CROSS JOIN files f INDEXED BY idx_files_folder_mtime ON f.folder_id = s.id
           LIMIT ?
         );",
    )
    .bind(folder_id)
    .bind(SMALL_SUBTREE_FILE_THRESHOLD + 1)
    .fetch_one(&mut *conn)
    .await?;

    if capped_count <= SMALL_SUBTREE_FILE_THRESHOLD {
        Ok(FolderQueryShape::SmallSubtree)
    } else {
        Ok(FolderQueryShape::HugeSubtree)
    }
}

/// Fetches a keyset-paginated or offset-windowed page of assets ordered by
/// `(files.modified_at_ms DESC, files.id DESC)`.
pub async fn list_assets_page(
    conn: &mut SqliteConnection,
    filter: &ListAssetsFilter,
) -> Result<AssetListPageRecord, CatalogueError> {
    let limit = filter.limit.clamp(1, 1000);
    let fetch_limit = limit + 1;
    let has_offset = filter.cursor.is_none() && filter.offset.is_some();

    let rows = if let Some(ref folder_id) = filter.filter.folder_id {
        let shape = choose_folder_query_shape(conn, folder_id).await?;
        let sql = list_assets_folder_query_sql(shape, filter.cursor.is_some(), has_offset);
        let mut q = sqlx::query(sql).bind(folder_id);
        if let Some(ref cursor) = filter.cursor {
            q = q.bind(cursor.modified_at_ms).bind(&cursor.file_id);
        }
        q = q.bind(fetch_limit);
        if has_offset {
            q = q.bind(filter.offset.unwrap_or(0));
        }
        q.fetch_all(&mut *conn).await?
    } else {
        let sql = list_assets_query_sql(
            filter.filter.root_id.is_some(),
            filter.cursor.is_some(),
            has_offset,
        );

        let mut q = sqlx::query(sql);
        if let Some(ref root_id) = filter.filter.root_id {
            q = q.bind(root_id);
        }
        if let Some(ref cursor) = filter.cursor {
            q = q.bind(cursor.modified_at_ms).bind(&cursor.file_id);
        }
        q = q.bind(fetch_limit);
        if has_offset {
            q = q.bind(filter.offset.unwrap_or(0));
        }
        q.fetch_all(&mut *conn).await?
    };
    let has_more = rows.len() > limit as usize;

    let mut items = Vec::with_capacity(limit.min(rows.len() as i64) as usize);
    for row in rows.into_iter().take(limit as usize) {
        let root_status_str: String = row.try_get("root_status")?;
        let asset_status_str: String = row.try_get("asset_status")?;
        let root_status = RootStatus::from_str(&root_status_str)
            .map_err(|e| CatalogueError::InvalidEnum(e.to_string()))?;
        let asset_status = AssetStatus::from_str(&asset_status_str)
            .map_err(|e| CatalogueError::InvalidEnum(e.to_string()))?;

        items.push(AssetListItemRecord {
            asset_id: row.try_get("asset_id")?,
            root_id: row.try_get("root_id")?,
            name: row.try_get("name")?,
            format: row.try_get("format")?,
            root_status,
            asset_status,
            file_id: row.try_get("file_id")?,
            modified_at_ms: row.try_get("modified_at_ms")?,
        });
    }

    let next_cursor = if has_more {
        items.last().map(|last| AssetListCursor {
            modified_at_ms: last.modified_at_ms,
            file_id: last.file_id.clone(),
        })
    } else {
        None
    };

    Ok(AssetListPageRecord { items, next_cursor })
}

/// Fetches non-path metadata for a single visible asset (used by the viewer info line).
pub async fn get_asset_detail(
    conn: &mut SqliteConnection,
    asset_id: &AssetId,
) -> Result<Option<AssetDetailRecord>, CatalogueError> {
    let row: Option<SqliteRow> = sqlx::query(
        "SELECT a.id AS asset_id, f.name AS name, a.format AS format,
                f.size_bytes AS size_bytes, f.modified_at_ms AS modified_at_ms,
                r.label AS root_name, r.status AS root_status, a.status AS asset_status
         FROM assets a
         JOIN files f ON a.primary_file_id = f.id
         JOIN library_roots r ON f.root_id = r.id
         WHERE a.id = ?
           AND a.status IN ('present', 'error')
           AND f.status != 'missing'
           AND r.status != 'removed'
         LIMIT 1;",
    )
    .bind(asset_id.as_str())
    .fetch_optional(&mut *conn)
    .await?;

    let Some(r) = row else {
        return Ok(None);
    };

    let root_status_str: String = r.try_get("root_status")?;
    let asset_status_str: String = r.try_get("asset_status")?;
    let root_status = RootStatus::from_str(&root_status_str)
        .map_err(|e| CatalogueError::InvalidEnum(e.to_string()))?;
    let asset_status = AssetStatus::from_str(&asset_status_str)
        .map_err(|e| CatalogueError::InvalidEnum(e.to_string()))?;

    Ok(Some(AssetDetailRecord {
        asset_id: r.try_get("asset_id")?,
        name: r.try_get("name")?,
        format: r.try_get("format")?,
        size_bytes: r.try_get("size_bytes")?,
        modified_at_ms: r.try_get("modified_at_ms")?,
        root_name: r.try_get("root_name")?,
        root_status,
        asset_status,
    }))
}

/// Inserts an asset row along with its primary entry in `asset_files` (spec §5.2, D27).
///
/// Runs in the caller's transaction/connection.
pub async fn insert_asset_with_primary_file(
    conn: &mut SqliteConnection,
    asset: &AssetRow,
    role: Option<&str>,
) -> Result<(), CatalogueError> {
    sqlx::query(
        "INSERT INTO assets (
           id, kind, primary_file_id, format, width, height, orientation,
           date_taken_ms, date_taken_source, date_taken_raw, tz_offset_min,
           camera_make, camera_model, lens_model, iso, aperture, shutter_speed,
           focal_length, latitude, longitude, is_favorite, status,
           created_in_catalog_at_ms, updated_at_ms
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?);",
    )
    .bind(asset.id.as_str())
    .bind(asset.kind.as_str())
    .bind(asset.primary_file_id.as_str())
    .bind(&asset.format)
    .bind(asset.width)
    .bind(asset.height)
    .bind(asset.orientation)
    .bind(asset.date_taken_ms)
    .bind(&asset.date_taken_source)
    .bind(&asset.date_taken_raw)
    .bind(asset.tz_offset_min)
    .bind(&asset.camera_make)
    .bind(&asset.camera_model)
    .bind(&asset.lens_model)
    .bind(asset.iso)
    .bind(asset.aperture)
    .bind(&asset.shutter_speed)
    .bind(asset.focal_length)
    .bind(asset.latitude)
    .bind(asset.longitude)
    .bind(if asset.is_favorite { 1i32 } else { 0i32 })
    .bind(asset.status.as_str())
    .bind(asset.created_in_catalog_at_ms)
    .bind(asset.updated_at_ms)
    .execute(&mut *conn)
    .await?;

    let role_str = role.unwrap_or("primary");
    sqlx::query("INSERT INTO asset_files (asset_id, file_id, role) VALUES (?, ?, ?);")
        .bind(asset.id.as_str())
        .bind(asset.primary_file_id.as_str())
        .bind(role_str)
        .execute(&mut *conn)
        .await?;

    Ok(())
}

/// Fetches an asset by its identifier.
pub async fn get_asset(
    conn: &mut SqliteConnection,
    id: &AssetId,
) -> Result<Option<AssetRow>, CatalogueError> {
    let row: Option<SqliteRow> = sqlx::query(
        "SELECT id, kind, primary_file_id, format, width, height, orientation,
           date_taken_ms, date_taken_source, date_taken_raw, tz_offset_min,
           camera_make, camera_model, lens_model, iso, aperture, shutter_speed,
           focal_length, latitude, longitude, is_favorite, status,
           created_in_catalog_at_ms, updated_at_ms
         FROM assets WHERE id = ?;",
    )
    .bind(id.as_str())
    .fetch_optional(&mut *conn)
    .await?;

    match row {
        Some(r) => Ok(Some(row_to_asset(&r)?)),
        None => Ok(None),
    }
}

fn row_to_asset(row: &SqliteRow) -> Result<AssetRow, CatalogueError> {
    let id_str: String = row.try_get("id")?;
    let kind_str: String = row.try_get("kind")?;
    let primary_file_id_str: String = row.try_get("primary_file_id")?;
    let format: Option<String> = row.try_get("format")?;
    let width: Option<i64> = row.try_get("width")?;
    let height: Option<i64> = row.try_get("height")?;
    let orientation: Option<i64> = row.try_get("orientation")?;
    let date_taken_ms: Option<i64> = row.try_get("date_taken_ms")?;
    let date_taken_source: Option<String> = row.try_get("date_taken_source")?;
    let date_taken_raw: Option<String> = row.try_get("date_taken_raw")?;
    let tz_offset_min: Option<i64> = row.try_get("tz_offset_min")?;
    let camera_make: Option<String> = row.try_get("camera_make")?;
    let camera_model: Option<String> = row.try_get("camera_model")?;
    let lens_model: Option<String> = row.try_get("lens_model")?;
    let iso: Option<i64> = row.try_get("iso")?;
    let aperture: Option<f64> = row.try_get("aperture")?;
    let shutter_speed: Option<String> = row.try_get("shutter_speed")?;
    let focal_length: Option<f64> = row.try_get("focal_length")?;
    let latitude: Option<f64> = row.try_get("latitude")?;
    let longitude: Option<f64> = row.try_get("longitude")?;
    let is_fav_int: i32 = row.try_get("is_favorite")?;
    let status_str: String = row.try_get("status")?;
    let created_in_catalog_at_ms: i64 = row.try_get("created_in_catalog_at_ms")?;
    let updated_at_ms: i64 = row.try_get("updated_at_ms")?;

    let kind =
        AssetKind::from_str(&kind_str).map_err(|e| CatalogueError::InvalidEnum(e.to_string()))?;
    let status = AssetStatus::from_str(&status_str)
        .map_err(|e| CatalogueError::InvalidEnum(e.to_string()))?;

    Ok(AssetRow {
        id: AssetId::from(id_str),
        kind,
        primary_file_id: FileId::from(primary_file_id_str),
        format,
        width,
        height,
        orientation,
        date_taken_ms,
        date_taken_source,
        date_taken_raw,
        tz_offset_min,
        camera_make,
        camera_model,
        lens_model,
        iso,
        aperture,
        shutter_speed,
        focal_length,
        latitude,
        longitude,
        is_favorite: is_fav_int != 0,
        status,
        created_in_catalog_at_ms,
        updated_at_ms,
    })
}
