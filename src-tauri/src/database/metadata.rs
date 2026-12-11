use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqliteConnection};
use std::str::FromStr;

use crate::domain::{AssetId, AssetStatus, CatalogueError, RootId, RootStatus};
use crate::metadata::NormalizedAssetMetadata;

/// Keyset cursor for walking the metadata queue in `(modified_at_ms DESC, file_id DESC)` order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataQueueCursor {
    pub modified_at_ms: i64,
    pub file_id: String,
}

/// Candidate image selected from the catalogue for metadata extraction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MetadataQueueItem {
    pub asset_id: AssetId,
    pub file_id: String,
    pub file_name: String,
    pub size_bytes: i64,
    pub modified_at_ms: i64,
    pub rel_path_native: Vec<u8>,
    pub root_path_native: Vec<u8>,
    pub format: Option<String>,
}

/// Per-root metadata work summary used by the background scheduler.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RootMetadataSummary {
    pub root_id: RootId,
    pub status: RootStatus,
    pub path_native: Vec<u8>,
    pub stored_fs_uuid: Option<String>,
    pub pending_count: u64,
}

/// Normalized metadata and extraction result ready to write in one batch transaction.
pub struct MetadataWriteItem<'a> {
    pub asset_id: &'a AssetId,
    pub source_size_bytes: i64,
    pub source_modified_at_ms: i64,
    pub source_name: &'a str,
    pub metadata_version: i64,
    pub extracted_at_ms: i64,
    pub normalized: &'a NormalizedAssetMetadata,
}

/// Full curated detail record for `get_asset` and `get_asset_details` (zero paths, zero dump).
#[derive(Debug, Clone, PartialEq)]
pub struct AssetMetadataDetailsRecord {
    pub asset_id: String,
    pub name: String,
    pub format: Option<String>,
    pub size_bytes: i64,
    pub modified_at_ms: i64,
    pub root_name: String,
    pub root_status: RootStatus,
    pub asset_status: AssetStatus,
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

/// Exact SQL for selecting the next metadata batch for a root (TASK-3A A3).
/// Uses `idx_files_mtime` for `ORDER BY` (no temporary B-tree) and probes `asset_metadata` by PK.
pub fn select_metadata_queue_batch_sql(has_cursor: bool) -> &'static str {
    if has_cursor {
        "SELECT a.id AS asset_id, f.id AS file_id, f.name AS file_name,
                f.size_bytes AS size_bytes, f.modified_at_ms AS modified_at_ms,
                f.rel_path_native AS rel_path_native, r.path_native AS root_path_native,
                a.format AS format
         FROM files f INDEXED BY idx_files_mtime
         CROSS JOIN assets a ON a.primary_file_id = f.id
         JOIN library_roots r ON r.id = f.root_id
         LEFT JOIN asset_metadata m ON m.asset_id = a.id
         WHERE f.root_id = ?
           AND f.status != 'missing'
           AND r.status = 'active'
           AND a.kind = 'image'
           AND a.status IN ('present', 'error')
           AND (f.modified_at_ms, f.id) < (?, ?)
           AND (
             m.asset_id IS NULL
             OR m.source_size_bytes != f.size_bytes
             OR m.source_modified_at_ms != f.modified_at_ms
             OR m.source_name != f.name
             OR m.metadata_version < ?
           )
         ORDER BY f.modified_at_ms DESC, f.id DESC
         LIMIT ?;"
    } else {
        "SELECT a.id AS asset_id, f.id AS file_id, f.name AS file_name,
                f.size_bytes AS size_bytes, f.modified_at_ms AS modified_at_ms,
                f.rel_path_native AS rel_path_native, r.path_native AS root_path_native,
                a.format AS format
         FROM files f INDEXED BY idx_files_mtime
         CROSS JOIN assets a ON a.primary_file_id = f.id
         JOIN library_roots r ON r.id = f.root_id
         LEFT JOIN asset_metadata m ON m.asset_id = a.id
         WHERE f.root_id = ?
           AND f.status != 'missing'
           AND r.status = 'active'
           AND a.kind = 'image'
           AND a.status IN ('present', 'error')
           AND (
             m.asset_id IS NULL
             OR m.source_size_bytes != f.size_bytes
             OR m.source_modified_at_ms != f.modified_at_ms
             OR m.source_name != f.name
             OR m.metadata_version < ?
           )
         ORDER BY f.modified_at_ms DESC, f.id DESC
         LIMIT ?;"
    }
}

/// Exact SQL for checking whether a root has any pending metadata work (TASK-3A A3).
pub fn has_pending_metadata_sql() -> &'static str {
    "SELECT 1
     FROM files f
     JOIN assets a ON a.primary_file_id = f.id
     LEFT JOIN asset_metadata m ON m.asset_id = a.id
     WHERE f.root_id = ?
       AND f.status != 'missing'
       AND a.kind = 'image'
       AND a.status IN ('present', 'error')
       AND (
         m.asset_id IS NULL
         OR m.source_size_bytes != f.size_bytes
         OR m.source_modified_at_ms != f.modified_at_ms
         OR m.source_name != f.name
         OR m.metadata_version < ?
       )
     LIMIT 1;"
}

/// Selects up to `limit` images needing metadata extraction for `root_id`, newest modified first.
pub async fn select_metadata_queue_batch(
    conn: &mut SqliteConnection,
    root_id: &RootId,
    metadata_version: i64,
    cursor: Option<&MetadataQueueCursor>,
    limit: i64,
) -> Result<Vec<MetadataQueueItem>, CatalogueError> {
    let sql = select_metadata_queue_batch_sql(cursor.is_some());
    let mut q = sqlx::query(sql).bind(root_id.as_str());
    if let Some(c) = cursor {
        q = q.bind(c.modified_at_ms).bind(&c.file_id);
    }
    q = q.bind(metadata_version).bind(limit.max(1));

    let rows: Vec<SqliteRow> = q.fetch_all(&mut *conn).await?;
    let mut items = Vec::with_capacity(rows.len());
    for r in rows {
        let asset_id_str: String = r.try_get("asset_id")?;
        items.push(MetadataQueueItem {
            asset_id: AssetId::from(asset_id_str),
            file_id: r.try_get("file_id")?,
            file_name: r.try_get("file_name")?,
            size_bytes: r.try_get("size_bytes")?,
            modified_at_ms: r.try_get("modified_at_ms")?,
            rel_path_native: r.try_get("rel_path_native")?,
            root_path_native: r.try_get("root_path_native")?,
            format: r.try_get("format")?,
        });
    }
    Ok(items)
}

/// Returns `true` when `root_id` has at least one image needing metadata extraction.
pub async fn has_pending_metadata_for_root(
    conn: &mut SqliteConnection,
    root_id: &RootId,
    metadata_version: i64,
) -> Result<bool, CatalogueError> {
    let row: Option<(i64,)> = sqlx::query_as(has_pending_metadata_sql())
        .bind(root_id.as_str())
        .bind(metadata_version)
        .fetch_optional(&mut *conn)
        .await?;
    Ok(row.is_some())
}

/// Counts `(done, total)` metadata-ready visible images across all non-removed roots.
pub async fn count_metadata_progress(
    conn: &mut SqliteConnection,
    metadata_version: i64,
) -> Result<(u64, u64), CatalogueError> {
    let row: (i64, i64) = sqlx::query_as(
        "SELECT COUNT(*) AS total,
                COALESCE(SUM(CASE WHEN m.asset_id IS NOT NULL
                                   AND m.source_size_bytes = f.size_bytes
                                   AND m.source_modified_at_ms = f.modified_at_ms
                                   AND m.source_name = f.name
                                   AND m.metadata_version >= ?
                             THEN 1 ELSE 0 END), 0) AS done
         FROM files f
         JOIN assets a ON a.primary_file_id = f.id
         JOIN library_roots r ON r.id = f.root_id
         LEFT JOIN asset_metadata m ON m.asset_id = a.id
         WHERE r.status != 'removed'
           AND f.status != 'missing'
           AND a.kind = 'image'
           AND a.status IN ('present', 'error');",
    )
    .bind(metadata_version)
    .fetch_one(&mut *conn)
    .await?;

    Ok((row.1.max(0) as u64, row.0.max(0) as u64))
}

/// Lists all non-removed roots in fixed `(created_at_ms ASC, id ASC)` order along with
/// their pending metadata counts.
pub async fn list_roots_pending_metadata(
    conn: &mut SqliteConnection,
    metadata_version: i64,
) -> Result<Vec<RootMetadataSummary>, CatalogueError> {
    let rows: Vec<SqliteRow> = sqlx::query(
        "SELECT r.id, r.status, r.path_native, v.fs_uuid AS stored_fs_uuid,
                COALESCE(p.pending_count, 0) AS pending_count
         FROM library_roots r
         LEFT JOIN volumes v ON r.volume_id = v.id
         LEFT JOIN (
           SELECT f.root_id, COUNT(*) AS pending_count
           FROM files f
           JOIN assets a ON a.primary_file_id = f.id
           LEFT JOIN asset_metadata m ON m.asset_id = a.id
           WHERE f.status != 'missing'
             AND a.kind = 'image'
             AND a.status IN ('present', 'error')
             AND (
               m.asset_id IS NULL
               OR m.source_size_bytes != f.size_bytes
               OR m.source_modified_at_ms != f.modified_at_ms
               OR m.source_name != f.name
               OR m.metadata_version < ?
             )
           GROUP BY f.root_id
         ) p ON p.root_id = r.id
         WHERE r.status != 'removed'
         ORDER BY r.created_at_ms ASC, r.id ASC;",
    )
    .bind(metadata_version)
    .fetch_all(&mut *conn)
    .await?;

    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        let id_str: String = r.try_get("id")?;
        let status_str: String = r.try_get("status")?;
        let status = RootStatus::from_str(&status_str)
            .map_err(|e| CatalogueError::InvalidEnum(e.to_string()))?;
        let pending_i64: i64 = r.try_get("pending_count")?;
        out.push(RootMetadataSummary {
            root_id: RootId::from(id_str),
            status,
            path_native: r.try_get("path_native")?,
            stored_fs_uuid: r.try_get("stored_fs_uuid")?,
            pending_count: pending_i64.max(0) as u64,
        });
    }
    Ok(out)
}

/// Writes a batch of normalized metadata rows into `assets`, `asset_metadata`, and `asset_metadata_dump`
/// inside the caller's transaction. Overwrites all normalized columns on `assets` (TASK-3A A4).
pub async fn write_metadata_batch(
    conn: &mut SqliteConnection,
    items: &[MetadataWriteItem<'_>],
) -> Result<(), CatalogueError> {
    for item in items {
        let n = item.normalized;
        sqlx::query(
            "UPDATE assets SET
               width = ?,
               height = ?,
               orientation = ?,
               date_taken_ms = ?,
               date_taken_source = ?,
               date_taken_raw = ?,
               tz_offset_min = ?,
               camera_make = ?,
               camera_model = ?,
               lens_model = ?,
               iso = ?,
               aperture = ?,
               shutter_speed = ?,
               focal_length = ?,
               latitude = ?,
               longitude = ?,
               updated_at_ms = ?
             WHERE id = ?;",
        )
        .bind(n.width)
        .bind(n.height)
        .bind(n.orientation)
        .bind(n.date_taken_ms)
        .bind(n.date_taken_source)
        .bind(&n.date_taken_raw)
        .bind(n.tz_offset_min)
        .bind(&n.camera_make)
        .bind(&n.camera_model)
        .bind(&n.lens_model)
        .bind(n.iso)
        .bind(n.aperture)
        .bind(&n.shutter_speed)
        .bind(n.focal_length)
        .bind(n.latitude)
        .bind(n.longitude)
        .bind(item.extracted_at_ms)
        .bind(item.asset_id.as_str())
        .execute(&mut *conn)
        .await?;

        sqlx::query(
            "INSERT INTO asset_metadata (
               asset_id, extraction_status, error_code, metadata_version, extracted_at_ms,
               source_size_bytes, source_modified_at_ms, source_name, caption, truncated
             ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?)
             ON CONFLICT(asset_id) DO UPDATE SET
               extraction_status = excluded.extraction_status,
               error_code = excluded.error_code,
               metadata_version = excluded.metadata_version,
               extracted_at_ms = excluded.extracted_at_ms,
               source_size_bytes = excluded.source_size_bytes,
               source_modified_at_ms = excluded.source_modified_at_ms,
               source_name = excluded.source_name,
               caption = excluded.caption,
               truncated = excluded.truncated;",
        )
        .bind(item.asset_id.as_str())
        .bind(n.extraction_status.as_str())
        .bind(n.error_code)
        .bind(item.metadata_version)
        .bind(item.extracted_at_ms)
        .bind(item.source_size_bytes)
        .bind(item.source_modified_at_ms)
        .bind(item.source_name)
        .bind(&n.caption)
        .bind(if n.truncated { 1i32 } else { 0i32 })
        .execute(&mut *conn)
        .await?;

        if n.exif_json.is_some() || n.iptc_json.is_some() || n.xmp_json.is_some() {
            sqlx::query(
                "INSERT INTO asset_metadata_dump (asset_id, exif_json, iptc_json, xmp_json)
                 VALUES (?, ?, ?, ?)
                 ON CONFLICT(asset_id) DO UPDATE SET
                   exif_json = excluded.exif_json,
                   iptc_json = excluded.iptc_json,
                   xmp_json = excluded.xmp_json;",
            )
            .bind(item.asset_id.as_str())
            .bind(&n.exif_json)
            .bind(&n.iptc_json)
            .bind(&n.xmp_json)
            .execute(&mut *conn)
            .await?;
        } else {
            sqlx::query("DELETE FROM asset_metadata_dump WHERE asset_id = ?;")
                .bind(item.asset_id.as_str())
                .execute(&mut *conn)
                .await?;
        }

        crate::database::search::refresh_search_row(&mut *conn, item.asset_id.as_str()).await?;
    }

    Ok(())
}

/// Fetches curated metadata details for one visible asset (no paths, no JSON dump).
pub async fn get_asset_metadata_details(
    conn: &mut SqliteConnection,
    asset_id: &AssetId,
) -> Result<Option<AssetMetadataDetailsRecord>, CatalogueError> {
    let row: Option<SqliteRow> = sqlx::query(
        "SELECT a.id AS asset_id, f.name AS name, a.format AS format,
                f.size_bytes AS size_bytes, f.modified_at_ms AS modified_at_ms,
                r.label AS root_name, r.status AS root_status, a.status AS asset_status,
                a.width AS width, a.height AS height, a.orientation AS orientation,
                a.date_taken_ms AS date_taken_ms, a.date_taken_source AS date_taken_source,
                a.tz_offset_min AS tz_offset_min,
                a.camera_make AS camera_make, a.camera_model AS camera_model, a.lens_model AS lens_model,
                a.iso AS iso, a.aperture AS aperture, a.shutter_speed AS shutter_speed,
                a.focal_length AS focal_length,
                a.latitude AS latitude, a.longitude AS longitude,
                a.is_favorite AS is_favorite,
                m.caption AS caption, m.extraction_status AS extraction_status, m.error_code AS error_code
         FROM assets a
         JOIN files f ON a.primary_file_id = f.id
         JOIN library_roots r ON f.root_id = r.id
         LEFT JOIN asset_metadata m ON m.asset_id = a.id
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
    let is_fav_int: i32 = r.try_get("is_favorite")?;

    Ok(Some(AssetMetadataDetailsRecord {
        asset_id: r.try_get("asset_id")?,
        name: r.try_get("name")?,
        format: r.try_get("format")?,
        size_bytes: r.try_get("size_bytes")?,
        modified_at_ms: r.try_get("modified_at_ms")?,
        root_name: r.try_get("root_name")?,
        root_status,
        asset_status,
        width: r.try_get("width")?,
        height: r.try_get("height")?,
        orientation: r.try_get("orientation")?,
        date_taken_ms: r.try_get("date_taken_ms")?,
        date_taken_source: r.try_get("date_taken_source")?,
        tz_offset_min: r.try_get("tz_offset_min")?,
        camera_make: r.try_get("camera_make")?,
        camera_model: r.try_get("camera_model")?,
        lens_model: r.try_get("lens_model")?,
        iso: r.try_get("iso")?,
        aperture: r.try_get("aperture")?,
        shutter_speed: r.try_get("shutter_speed")?,
        focal_length: r.try_get("focal_length")?,
        latitude: r.try_get("latitude")?,
        longitude: r.try_get("longitude")?,
        caption: r.try_get("caption")?,
        extraction_status: r.try_get("extraction_status")?,
        error_code: r.try_get("error_code")?,
        is_favorite: is_fav_int != 0,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::{
        init_pool, insert_asset_with_primary_file, insert_file, insert_folder, insert_root,
        AssetRow, FileRow, FolderRow, RootRow,
    };
    use crate::domain::{AssetKind, FileId, FileStatus, FolderId, FolderStatus};
    use crate::metadata::MetadataExtractionStatus;
    use tempfile::tempdir;

    #[tokio::test]
    async fn metadata_queue_queries_use_pk_anti_join_and_no_temp_btree() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("plan.db"))
            .await
            .expect("init_pool");
        let mut conn = pool.acquire().await.expect("acquire");

        let plan_batch: Vec<(i64, i64, i64, String)> = sqlx::query_as(&format!(
            "EXPLAIN QUERY PLAN {}",
            select_metadata_queue_batch_sql(false)
        ))
        .bind("r1")
        .bind(1i64)
        .bind(50i64)
        .fetch_all(&mut *conn)
        .await
        .expect("explain batch");
        let batch_text = plan_batch
            .iter()
            .map(|r| r.3.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            batch_text.contains("SEARCH m USING PRIMARY KEY"),
            "batch queue anti-join must search asset_metadata PK: {batch_text}"
        );
        assert!(
            !batch_text.contains("TEMP B-TREE"),
            "batch queue must not use a temporary B-tree: {batch_text}"
        );

        let plan_has: Vec<(i64, i64, i64, String)> = sqlx::query_as(&format!(
            "EXPLAIN QUERY PLAN {}",
            has_pending_metadata_sql()
        ))
        .bind("r1")
        .bind(1i64)
        .fetch_all(&mut *conn)
        .await
        .expect("explain has_pending");
        let has_text = plan_has
            .iter()
            .map(|r| r.3.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            has_text.contains("SEARCH m USING PRIMARY KEY"),
            "has_pending anti-join must search asset_metadata PK: {has_text}"
        );
        assert!(
            !has_text.contains("TEMP B-TREE"),
            "has_pending must not use a temporary B-tree: {has_text}"
        );
    }

    #[tokio::test]
    async fn write_metadata_batch_overwrites_cleared_fields() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("overwrite.db"))
            .await
            .expect("init_pool");
        let mut conn = pool.acquire().await.expect("acquire");

        let root_id = RootId::from("r1");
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
        .expect("root");
        let folder_id = FolderId::from("fld1");
        insert_folder(
            &mut conn,
            &FolderRow {
                id: folder_id.clone(),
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
        .expect("folder");
        let file_id = FileId::from("file1");
        insert_file(
            &mut conn,
            &FileRow {
                id: file_id.clone(),
                root_id: root_id.clone(),
                folder_id: folder_id.clone(),
                name: "pic.jpg".into(),
                extension: Some("jpg".into()),
                rel_path_display: "pic.jpg".into(),
                rel_path_native: b"pic.jpg".to_vec(),
                path_key: b"pic.jpg".to_vec(),
                size_bytes: 100,
                modified_at_ms: 2000,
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
        .expect("file");
        let asset_id = AssetId::from("asset1");
        insert_asset_with_primary_file(
            &mut conn,
            &AssetRow {
                id: asset_id.clone(),
                kind: AssetKind::Image,
                primary_file_id: file_id,
                format: Some("jpeg".into()),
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
        .expect("asset");

        let with_gps = NormalizedAssetMetadata {
            width: Some(640),
            height: Some(480),
            orientation: Some(1),
            date_taken_ms: Some(5000),
            date_taken_source: Some("exif_original"),
            date_taken_raw: Some("2024:01:01 00:00:00".into()),
            tz_offset_min: Some(60),
            camera_make: Some("Make".into()),
            camera_model: Some("Model".into()),
            lens_model: Some("Lens".into()),
            iso: Some(100),
            aperture: Some(2.8),
            shutter_speed: Some("1/100".into()),
            focal_length: Some(35.0),
            latitude: Some(28.6),
            longitude: Some(77.2),
            caption: Some("Cap".into()),
            extraction_status: MetadataExtractionStatus::Success,
            error_code: None,
            exif_json: Some("{\"a\":1}".into()),
            iptc_json: None,
            xmp_json: None,
            truncated: false,
        };
        write_metadata_batch(
            &mut conn,
            &[MetadataWriteItem {
                asset_id: &asset_id,
                source_size_bytes: 100,
                source_modified_at_ms: 2000,
                source_name: "pic.jpg",
                metadata_version: 1,
                extracted_at_ms: 3000,
                normalized: &with_gps,
            }],
        )
        .await
        .expect("write 1");

        let without_gps = NormalizedAssetMetadata {
            latitude: None,
            longitude: None,
            caption: None,
            camera_make: None,
            ..with_gps
        };
        write_metadata_batch(
            &mut conn,
            &[MetadataWriteItem {
                asset_id: &asset_id,
                source_size_bytes: 101,
                source_modified_at_ms: 2001,
                source_name: "pic.jpg",
                metadata_version: 1,
                extracted_at_ms: 4000,
                normalized: &without_gps,
            }],
        )
        .await
        .expect("write 2");

        let det = get_asset_metadata_details(&mut conn, &asset_id)
            .await
            .expect("details")
            .expect("present");
        assert_eq!(det.latitude, None);
        assert_eq!(det.longitude, None);
        assert_eq!(det.caption, None);
        assert_eq!(det.camera_make, None);
    }
}
