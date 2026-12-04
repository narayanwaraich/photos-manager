use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqliteConnection};
use std::str::FromStr;

use crate::database::models::DerivativeRow;
use crate::domain::{AssetId, AssetStatus, CatalogueError, FileStatus, RootStatus};

/// Source metadata needed to check freshness and locate an asset's original file on disk.
/// Raw paths remain strictly inside Rust (`image_pipeline`) and never cross IPC.
#[derive(Debug, Clone, PartialEq)]
pub struct AssetDerivativeSource {
    pub asset_id: AssetId,
    pub asset_status: AssetStatus,
    pub file_status: FileStatus,
    pub file_size_bytes: i64,
    pub file_modified_at_ms: i64,
    pub file_identity: Option<String>,
    pub file_rel_path_native: Vec<u8>,
    pub root_status: RootStatus,
    pub root_path_native: Vec<u8>,
}

/// Fetches the derivative row for `(asset_id, kind)`.
pub async fn get_derivative(
    conn: &mut SqliteConnection,
    asset_id: &AssetId,
    kind: &str,
) -> Result<Option<DerivativeRow>, CatalogueError> {
    let row: Option<SqliteRow> = sqlx::query(
        "SELECT id, asset_id, kind, cache_relative_path, width, height,
                source_fingerprint, processor_version, generated_at_ms
         FROM derivatives
         WHERE asset_id = ? AND kind = ?
         LIMIT 1;",
    )
    .bind(asset_id.as_str())
    .bind(kind)
    .fetch_optional(&mut *conn)
    .await?;

    match row {
        Some(r) => {
            let asset_id_str: String = r.try_get("asset_id")?;
            Ok(Some(DerivativeRow {
                id: r.try_get("id")?,
                asset_id: AssetId::from(asset_id_str),
                kind: r.try_get("kind")?,
                cache_relative_path: r.try_get("cache_relative_path")?,
                width: r.try_get("width")?,
                height: r.try_get("height")?,
                source_fingerprint: r.try_get("source_fingerprint")?,
                processor_version: r.try_get("processor_version")?,
                generated_at_ms: r.try_get("generated_at_ms")?,
            }))
        }
        None => Ok(None),
    }
}

/// Inserts or updates a `derivatives` row after the final cache file is in place (spec §7.1).
pub async fn upsert_derivative(
    conn: &mut SqliteConnection,
    row: &DerivativeRow,
) -> Result<(), CatalogueError> {
    sqlx::query(
        "INSERT INTO derivatives (
           id, asset_id, kind, cache_relative_path, width, height,
           source_fingerprint, processor_version, generated_at_ms
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)
         ON CONFLICT(asset_id, kind) DO UPDATE SET
           cache_relative_path = excluded.cache_relative_path,
           width = excluded.width,
           height = excluded.height,
           source_fingerprint = excluded.source_fingerprint,
           processor_version = excluded.processor_version,
           generated_at_ms = excluded.generated_at_ms;",
    )
    .bind(&row.id)
    .bind(row.asset_id.as_str())
    .bind(&row.kind)
    .bind(&row.cache_relative_path)
    .bind(row.width)
    .bind(row.height)
    .bind(&row.source_fingerprint)
    .bind(row.processor_version)
    .bind(row.generated_at_ms)
    .execute(&mut *conn)
    .await?;

    Ok(())
}

/// Loads asset, primary file, and library root metadata needed by the derivative service.
pub async fn get_asset_for_derivative(
    conn: &mut SqliteConnection,
    asset_id: &AssetId,
) -> Result<Option<AssetDerivativeSource>, CatalogueError> {
    let row: Option<SqliteRow> = sqlx::query(
        "SELECT a.id AS asset_id, a.status AS asset_status,
                f.status AS file_status, f.size_bytes AS file_size_bytes,
                f.modified_at_ms AS file_modified_at_ms, f.file_identity AS file_identity,
                f.rel_path_native AS file_rel_path_native,
                r.status AS root_status, r.path_native AS root_path_native
         FROM assets a
         JOIN files f ON a.primary_file_id = f.id
         JOIN library_roots r ON f.root_id = r.id
         WHERE a.id = ?
         LIMIT 1;",
    )
    .bind(asset_id.as_str())
    .fetch_optional(&mut *conn)
    .await?;

    let Some(r) = row else {
        return Ok(None);
    };

    let asset_status_str: String = r.try_get("asset_status")?;
    let file_status_str: String = r.try_get("file_status")?;
    let root_status_str: String = r.try_get("root_status")?;

    let asset_status = AssetStatus::from_str(&asset_status_str)
        .map_err(|e| CatalogueError::InvalidEnum(e.to_string()))?;
    let file_status = FileStatus::from_str(&file_status_str)
        .map_err(|e| CatalogueError::InvalidEnum(e.to_string()))?;
    let root_status = RootStatus::from_str(&root_status_str)
        .map_err(|e| CatalogueError::InvalidEnum(e.to_string()))?;

    let asset_id_str: String = r.try_get("asset_id")?;

    Ok(Some(AssetDerivativeSource {
        asset_id: AssetId::from(asset_id_str),
        asset_status,
        file_status,
        file_size_bytes: r.try_get("file_size_bytes")?,
        file_modified_at_ms: r.try_get("file_modified_at_ms")?,
        file_identity: r.try_get("file_identity")?,
        file_rel_path_native: r.try_get("file_rel_path_native")?,
        root_status,
        root_path_native: r.try_get("root_path_native")?,
    }))
}

/// Marks an asset `error` after decoding a readable original failed (spec §7.1, TASK-2A j).
pub async fn mark_asset_error(
    conn: &mut SqliteConnection,
    asset_id: &AssetId,
    now_ms: i64,
) -> Result<(), CatalogueError> {
    sqlx::query("UPDATE assets SET status = 'error', updated_at_ms = ? WHERE id = ?;")
        .bind(now_ms)
        .bind(asset_id.as_str())
        .execute(&mut *conn)
        .await?;

    Ok(())
}
