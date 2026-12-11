use sqlx::sqlite::SqliteRow;
use sqlx::{QueryBuilder, Row, Sqlite, SqliteConnection, SqlitePool};
use std::str::FromStr;

use crate::database::assets::{
    choose_folder_query_shape, count_assets_by_filter, list_assets_page, AssetFilter,
    AssetListCursor, AssetListItemRecord, AssetListPageRecord, FolderQueryShape, ListAssetsFilter,
};
use crate::domain::{AssetStatus, CatalogueError, RootStatus};

pub const MAX_TEXT_FILTER_CHARS: usize = 100;
pub const MAX_FTS_WORDS: usize = 8;
pub const MAX_FTS_WORD_CHARS: usize = 64;
pub const INDEX_DRIVEN_FTS_PROBE_LIMIT: i64 = 2000;
pub const MAX_FILTER_OPTION_VALUES: i64 = 200;

/// Orientation filter variants evaluated against post-EXIF-rotation dimensions (TASK-3A B3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OrientationFilter {
    Landscape,
    Portrait,
    Square,
}

impl OrientationFilter {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "landscape" => Some(Self::Landscape),
            "portrait" => Some(Self::Portrait),
            "square" => Some(Self::Square),
            _ => None,
        }
    }
}

/// Complete validated catalogue query filter (TASK-3A B3).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AssetQuery {
    pub root_id: Option<String>,
    pub folder_id: Option<String>,
    pub text: Option<String>,
    pub date_from: Option<i64>,
    pub date_to: Option<i64>,
    pub size_min: Option<i64>,
    pub size_max: Option<i64>,
    pub min_width: Option<i64>,
    pub min_height: Option<i64>,
    pub orientation: Option<OrientationFilter>,
    pub camera: Option<String>,
    pub lens: Option<String>,
    pub has_location: bool,
    pub favourite_only: bool,
}

impl AssetQuery {
    /// Returns true when no search or metadata/flag filter is set (only optional root/folder scope).
    pub fn is_scope_only(&self) -> bool {
        self.text.is_none()
            && self.date_from.is_none()
            && self.date_to.is_none()
            && self.size_min.is_none()
            && self.size_max.is_none()
            && self.min_width.is_none()
            && self.min_height.is_none()
            && self.orientation.is_none()
            && self.camera.is_none()
            && self.lens.is_none()
            && !self.has_location
            && !self.favourite_only
    }
}

/// Result of converting raw user search text into an FTS5 `MATCH` expression.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FtsBuildOutcome {
    /// No effective search words (empty or only words shorter than 2 characters).
    Ignored,
    /// Quoted prefix terms joined by explicit `AND`.
    Query(String),
    /// Words had length >= 2 but contained no indexable alphanumeric token characters.
    MatchNothing,
}

/// Tokenizes user text into safe FTS5 quoted prefix terms joined by `AND` (TASK-3A B3).
/// User words shorter than 2 characters are ignored; at most 8 words of up to 64 chars are kept.
pub fn build_fts_match_query(raw: &str) -> FtsBuildOutcome {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return FtsBuildOutcome::Ignored;
    }

    let mut terms = Vec::new();
    let mut saw_two_char_word = false;
    let mut saw_unmatchable_word = false;

    for word in trimmed.split_whitespace() {
        if word.chars().count() < 2 {
            continue;
        }
        saw_two_char_word = true;
        if terms.len() >= MAX_FTS_WORDS {
            break;
        }
        let capped: String = word.chars().take(MAX_FTS_WORD_CHARS).collect();
        if !capped.chars().any(char::is_alphanumeric) {
            saw_unmatchable_word = true;
            continue;
        }
        // Double internal quotes so user punctuation stays literal inside FTS5 `"..."*`.
        let escaped = capped.replace('"', "\"\"");
        terms.push(format!("\"{escaped}\"*"));
    }

    if !saw_two_char_word {
        return FtsBuildOutcome::Ignored;
    }
    if saw_unmatchable_word && terms.is_empty() {
        return FtsBuildOutcome::MatchNothing;
    }
    if terms.is_empty() {
        FtsBuildOutcome::Ignored
    } else {
        FtsBuildOutcome::Query(terms.join(" AND "))
    }
}

/// Formats `camera_make`, `camera_model`, `lens_model` identically to the bulk FTS SQL builder.
pub fn format_camera_search_field(
    make: Option<&str>,
    model: Option<&str>,
    lens: Option<&str>,
) -> String {
    let mut parts = Vec::with_capacity(3);
    for val in [make, model, lens].into_iter().flatten() {
        if !val.is_empty() {
            parts.push(val);
        }
    }
    parts.join(" ").trim().to_string()
}

/// SQL SELECT/INSERT body used by both start-up reconcile and the 100k benchmark,
/// guaranteed to match `refresh_search_row` byte-for-byte.
pub const BULK_INSERT_ASSETS_FTS_SELECT_SQL: &str = "
INSERT INTO assets_fts (rowid, filename, caption, camera, tags)
SELECT a.rowid,
       f.name,
       COALESCE(m.caption, ''),
       TRIM(
         CASE WHEN COALESCE(a.camera_make, '') != '' THEN a.camera_make ELSE '' END ||
         CASE WHEN COALESCE(a.camera_model, '') != '' THEN
           CASE WHEN COALESCE(a.camera_make, '') != '' THEN ' ' ELSE '' END || a.camera_model
         ELSE '' END ||
         CASE WHEN COALESCE(a.lens_model, '') != '' THEN
           CASE WHEN COALESCE(a.camera_make, '') != '' OR COALESCE(a.camera_model, '') != '' THEN ' ' ELSE '' END || a.lens_model
         ELSE '' END
       ),
       ''
FROM assets a
JOIN files f ON a.primary_file_id = f.id
JOIN asset_metadata m ON m.asset_id = a.id
";

/// Rebuilds the single `assets_fts` row for `asset_id` inside the caller's transaction (TASK-3A B2).
pub async fn refresh_search_row(
    conn: &mut SqliteConnection,
    asset_id: &str,
) -> Result<(), CatalogueError> {
    let row: Option<SqliteRow> = sqlx::query(
        "SELECT a.rowid AS asset_rowid, f.name AS file_name,
                COALESCE(m.caption, '') AS caption,
                a.camera_make AS camera_make, a.camera_model AS camera_model,
                a.lens_model AS lens_model
         FROM assets a
         JOIN files f ON a.primary_file_id = f.id
         LEFT JOIN asset_metadata m ON m.asset_id = a.id
         WHERE a.id = ?
         LIMIT 1;",
    )
    .bind(asset_id)
    .fetch_optional(&mut *conn)
    .await?;

    let Some(r) = row else {
        return Ok(());
    };

    let rowid: i64 = r.try_get("asset_rowid")?;
    let file_name: String = r.try_get("file_name")?;
    let caption: String = r.try_get("caption")?;
    let make: Option<String> = r.try_get("camera_make")?;
    let model: Option<String> = r.try_get("camera_model")?;
    let lens: Option<String> = r.try_get("lens_model")?;
    let camera = format_camera_search_field(make.as_deref(), model.as_deref(), lens.as_deref());

    sqlx::query("DELETE FROM assets_fts WHERE rowid = ?;")
        .bind(rowid)
        .execute(&mut *conn)
        .await?;

    sqlx::query(
        "INSERT INTO assets_fts (rowid, filename, caption, camera, tags)
         VALUES (?, ?, ?, ?, '');",
    )
    .bind(rowid)
    .bind(file_name)
    .bind(caption)
    .bind(camera)
    .execute(&mut *conn)
    .await?;

    Ok(())
}

/// Statistics for one bounded FTS5 reconciliation batch.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct SearchReconcileBatchStats {
    pub deleted_orphans: u64,
    pub inserted_missing: u64,
}

/// Reconciles up to `batch_limit` orphan and missing FTS rows in a single bounded transaction.
pub async fn reconcile_search_index_batch(
    conn: &mut SqliteConnection,
    batch_limit: i64,
) -> Result<SearchReconcileBatchStats, CatalogueError> {
    let limit = batch_limit.clamp(1, 5000);

    let deleted = sqlx::query(
        "DELETE FROM assets_fts
         WHERE rowid IN (
           SELECT fts.rowid
           FROM assets_fts fts
           WHERE NOT EXISTS (
             SELECT 1
             FROM assets a
             JOIN asset_metadata m ON m.asset_id = a.id
             WHERE a.rowid = fts.rowid
           )
           LIMIT ?
         );",
    )
    .bind(limit)
    .execute(&mut *conn)
    .await?
    .rows_affected();

    let insert_sql = format!(
        "{BULK_INSERT_ASSETS_FTS_SELECT_SQL}
         WHERE NOT EXISTS (SELECT 1 FROM assets_fts fts WHERE fts.rowid = a.rowid)
         LIMIT ?;"
    );
    let inserted = sqlx::query(&insert_sql)
        .bind(limit)
        .execute(&mut *conn)
        .await?
        .rows_affected();

    Ok(SearchReconcileBatchStats {
        deleted_orphans: deleted,
        inserted_missing: inserted,
    })
}

/// Runs bounded FTS5 startup reconciliation in the background without blocking startup.
pub fn spawn_search_reconcile(pool: SqlitePool) {
    tauri::async_runtime::spawn(async move {
        loop {
            let stats = {
                let mut tx = match pool.begin().await {
                    Ok(t) => t,
                    Err(_) => break,
                };
                let res = match reconcile_search_index_batch(&mut tx, 500).await {
                    Ok(s) => s,
                    Err(_) => break,
                };
                if tx.commit().await.is_err() {
                    break;
                }
                res
            };
            if stats.deleted_orphans == 0 && stats.inserted_missing == 0 {
                break;
            }
            tokio::task::yield_now().await;
        }
    });
}

/// Execution strategy family for `AssetQuery` (TASK-3A B3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QueryPlanFamily {
    OrderWalk,
    IndexDrivenFts,
}

/// Probes FTS5 cheaply (`LIMIT 2001`) to decide between OrderWalk and IndexDrivenFts.
pub async fn choose_query_plan_family(
    conn: &mut SqliteConnection,
    fts: &FtsBuildOutcome,
) -> Result<QueryPlanFamily, CatalogueError> {
    let FtsBuildOutcome::Query(ref match_expr) = fts else {
        return Ok(QueryPlanFamily::OrderWalk);
    };

    let probe_count: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM (SELECT 1 FROM assets_fts WHERE assets_fts MATCH ? LIMIT ?);",
    )
    .bind(match_expr)
    .bind(INDEX_DRIVEN_FTS_PROBE_LIMIT + 1)
    .fetch_one(&mut *conn)
    .await?;

    if probe_count <= INDEX_DRIVEN_FTS_PROBE_LIMIT {
        Ok(QueryPlanFamily::IndexDrivenFts)
    } else {
        Ok(QueryPlanFamily::OrderWalk)
    }
}

/// Appends fixed `&'static str` predicates and bound values onto `qb`.
/// `include_fts_predicate` adds the `EXISTS (... assets_fts ...)` predicate for `OrderWalk`.
fn append_query_predicates<'a>(
    qb: &mut QueryBuilder<'a, Sqlite>,
    query: &'a AssetQuery,
    fts: &'a FtsBuildOutcome,
    include_root_predicate: bool,
    include_folder_subquery_predicate: bool,
    include_fts_exists_predicate: bool,
) {
    if include_root_predicate {
        if let Some(ref root_id) = query.root_id {
            qb.push(" AND f.root_id = ").push_bind(root_id);
        }
    }
    if include_folder_subquery_predicate {
        qb.push(" AND f.folder_id IN (SELECT id FROM subtree)");
    }

    if include_fts_exists_predicate {
        match fts {
            FtsBuildOutcome::Ignored => {}
            FtsBuildOutcome::MatchNothing => {
                qb.push(" AND 1 = 0");
            }
            FtsBuildOutcome::Query(ref match_expr) => {
                // Unary `+a.rowid` suppresses using `rowid` as a trailing seek key on
                // `idx_assets_primary_file (primary_file_id=? AND rowid=?)`, so SQLite builds the
                // FTS match list once and tests membership per walked row.
                qb.push(" AND +a.rowid IN (SELECT rowid FROM assets_fts WHERE assets_fts MATCH ")
                    .push_bind(match_expr)
                    .push(")");
            }
        }
    } else if matches!(fts, FtsBuildOutcome::MatchNothing) {
        qb.push(" AND 1 = 0");
    }

    if query.date_from.is_some() || query.date_to.is_some() {
        qb.push(" AND a.date_taken_ms IS NOT NULL");
    }
    if let Some(date_from) = query.date_from {
        qb.push(" AND a.date_taken_ms >= ").push_bind(date_from);
    }
    if let Some(date_to) = query.date_to {
        qb.push(" AND a.date_taken_ms <= ").push_bind(date_to);
    }
    if let Some(size_min) = query.size_min {
        qb.push(" AND f.size_bytes >= ").push_bind(size_min);
    }
    if let Some(size_max) = query.size_max {
        qb.push(" AND f.size_bytes <= ").push_bind(size_max);
    }
    if let Some(min_width) = query.min_width {
        qb.push(
            " AND a.width IS NOT NULL AND a.height IS NOT NULL AND (CASE WHEN COALESCE(a.orientation, 1) IN (5, 6, 7, 8) THEN a.height ELSE a.width END) >= ",
        )
        .push_bind(min_width);
    }
    if let Some(min_height) = query.min_height {
        qb.push(
            " AND a.width IS NOT NULL AND a.height IS NOT NULL AND (CASE WHEN COALESCE(a.orientation, 1) IN (5, 6, 7, 8) THEN a.width ELSE a.height END) >= ",
        )
        .push_bind(min_height);
    }
    if let Some(orientation) = query.orientation {
        match orientation {
            OrientationFilter::Landscape => {
                qb.push(
                    " AND a.width IS NOT NULL AND a.height IS NOT NULL AND a.width > 0 AND a.height > 0 AND ((COALESCE(a.orientation, 1) IN (5, 6, 7, 8) AND a.height > a.width) OR (COALESCE(a.orientation, 1) NOT IN (5, 6, 7, 8) AND a.width > a.height))",
                );
            }
            OrientationFilter::Portrait => {
                qb.push(
                    " AND a.width IS NOT NULL AND a.height IS NOT NULL AND a.width > 0 AND a.height > 0 AND ((COALESCE(a.orientation, 1) IN (5, 6, 7, 8) AND a.width > a.height) OR (COALESCE(a.orientation, 1) NOT IN (5, 6, 7, 8) AND a.height > a.width))",
                );
            }
            OrientationFilter::Square => {
                qb.push(
                    " AND a.width IS NOT NULL AND a.height IS NOT NULL AND a.width > 0 AND a.height > 0 AND a.width = a.height",
                );
            }
        }
    }
    if let Some(ref camera) = query.camera {
        qb.push(" AND a.camera_model = ").push_bind(camera);
    }
    if let Some(ref lens) = query.lens {
        qb.push(" AND a.lens_model = ").push_bind(lens);
    }
    if query.has_location {
        qb.push(" AND a.latitude IS NOT NULL AND a.longitude IS NOT NULL");
    }
    if query.favourite_only {
        qb.push(" AND a.is_favorite = 1");
    }
}

fn push_subtree_cte<'a>(qb: &mut QueryBuilder<'a, Sqlite>, folder_id: &'a str) {
    qb.push(
        "WITH RECURSIVE subtree(id) AS (
           SELECT f0.id FROM folders f0
           JOIN library_roots r0 ON r0.id = f0.root_id
           WHERE f0.id = ",
    )
    .push_bind(folder_id)
    .push(
        " AND f0.status != 'missing' AND r0.status != 'removed'
           UNION ALL
           SELECT c.id FROM folders c
           JOIN subtree p ON c.parent_id = p.id
           WHERE c.status != 'missing'
         ) ",
    );
}

/// Builds the parameterized `COUNT(*)` query using `QueryBuilder` with fixed SQL fragments.
pub fn build_count_query_builder<'a>(
    query: &'a AssetQuery,
    fts: &'a FtsBuildOutcome,
    plan_family: QueryPlanFamily,
    folder_shape: Option<FolderQueryShape>,
) -> QueryBuilder<'a, Sqlite> {
    let mut qb = QueryBuilder::new("");

    if let Some(ref folder_id) = query.folder_id {
        if folder_shape != Some(FolderQueryShape::DirectFolder)
            || plan_family == QueryPlanFamily::IndexDrivenFts
        {
            push_subtree_cte(&mut qb, folder_id);
        }
    }

    match (plan_family, query.folder_id.as_ref(), folder_shape) {
        (QueryPlanFamily::IndexDrivenFts, Some(_), _) => {
            let match_expr = match fts {
                FtsBuildOutcome::Query(s) => s.as_str(),
                _ => "",
            };
            qb.push(
                "SELECT COUNT(*) AS total
                 FROM assets_fts
                 JOIN assets a ON a.rowid = assets_fts.rowid
                 JOIN files f ON f.id = a.primary_file_id
                 JOIN library_roots r ON r.id = f.root_id
                 WHERE assets_fts MATCH ",
            )
            .push_bind(match_expr)
            .push(
                " AND a.status IN ('present', 'error')
                  AND f.status != 'missing'
                  AND r.status != 'removed'",
            );
            append_query_predicates(&mut qb, query, fts, false, true, false);
        }
        (QueryPlanFamily::IndexDrivenFts, None, _) => {
            let match_expr = match fts {
                FtsBuildOutcome::Query(s) => s.as_str(),
                _ => "",
            };
            qb.push(
                "SELECT COUNT(*) AS total
                 FROM assets_fts
                 JOIN assets a ON a.rowid = assets_fts.rowid
                 JOIN files f ON f.id = a.primary_file_id
                 JOIN library_roots r ON r.id = f.root_id
                 WHERE assets_fts MATCH ",
            )
            .push_bind(match_expr)
            .push(
                " AND a.status IN ('present', 'error')
                  AND f.status != 'missing'
                  AND r.status != 'removed'",
            );
            append_query_predicates(&mut qb, query, fts, true, false, false);
        }
        (QueryPlanFamily::OrderWalk, Some(folder_id), Some(FolderQueryShape::DirectFolder)) => {
            qb.push(
                "SELECT COUNT(*) AS total
                 FROM files f INDEXED BY idx_files_folder_mtime
                 CROSS JOIN assets a ON a.primary_file_id = f.id
                 JOIN library_roots r ON r.id = f.root_id
                 JOIN folders fld ON fld.id = f.folder_id
                 WHERE f.folder_id = ",
            )
            .push_bind(folder_id)
            .push(
                " AND fld.status != 'missing'
                  AND a.status IN ('present', 'error')
                  AND f.status != 'missing'
                  AND r.status != 'removed'",
            );
            append_query_predicates(&mut qb, query, fts, false, false, true);
        }
        (QueryPlanFamily::OrderWalk, Some(_), Some(FolderQueryShape::SmallSubtree)) => {
            qb.push(
                "SELECT COUNT(*) AS total
                 FROM subtree s
                 CROSS JOIN files f INDEXED BY idx_files_folder_mtime ON f.folder_id = s.id
                 CROSS JOIN assets a ON a.primary_file_id = f.id
                 JOIN library_roots r ON r.id = f.root_id
                 WHERE a.status IN ('present', 'error')
                   AND f.status != 'missing'
                   AND r.status != 'removed'",
            );
            append_query_predicates(&mut qb, query, fts, false, false, true);
        }
        (QueryPlanFamily::OrderWalk, Some(_), _) => {
            qb.push(
                "SELECT COUNT(*) AS total
                 FROM files f
                 CROSS JOIN assets a ON a.primary_file_id = f.id
                 JOIN library_roots r ON r.id = f.root_id
                 WHERE a.status IN ('present', 'error')
                   AND f.status != 'missing'
                   AND r.status != 'removed'",
            );
            append_query_predicates(&mut qb, query, fts, false, true, true);
        }
        (QueryPlanFamily::OrderWalk, None, _) => {
            if let FtsBuildOutcome::Query(ref match_expr) = fts {
                // In COUNT(*), joining FTS5 directly avoids per-row FTS existence checks across 100k rows.
                qb.push(
                    "SELECT COUNT(*) AS total
                     FROM assets_fts
                     JOIN assets a ON a.rowid = assets_fts.rowid
                     JOIN files f ON f.id = a.primary_file_id
                     JOIN library_roots r ON r.id = f.root_id
                     WHERE assets_fts MATCH ",
                )
                .push_bind(match_expr)
                .push(
                    " AND a.status IN ('present', 'error')
                      AND f.status != 'missing'
                      AND r.status != 'removed'",
                );
                append_query_predicates(&mut qb, query, fts, true, false, false);
            } else {
                qb.push(
                    "SELECT COUNT(*) AS total
                     FROM files f
                     JOIN assets a ON a.primary_file_id = f.id
                     JOIN library_roots r ON r.id = f.root_id
                     WHERE a.status IN ('present', 'error')
                       AND f.status != 'missing'
                       AND r.status != 'removed'",
                );
                append_query_predicates(&mut qb, query, fts, true, false, false);
            }
        }
    }

    qb.push(";");
    qb
}

/// Builds the parameterized `list_assets` query using `QueryBuilder` with fixed SQL fragments.
pub fn build_list_query_builder<'a>(
    query: &'a AssetQuery,
    fts: &'a FtsBuildOutcome,
    plan_family: QueryPlanFamily,
    folder_shape: Option<FolderQueryShape>,
    cursor: Option<&'a AssetListCursor>,
    offset: Option<i64>,
    fetch_limit: i64,
) -> QueryBuilder<'a, Sqlite> {
    build_list_query_builder_with_prefix(
        "",
        query,
        fts,
        plan_family,
        folder_shape,
        cursor,
        offset,
        fetch_limit,
    )
}

/// Runs `EXPLAIN QUERY PLAN` on the exact parameterized list query for diagnostics and plan assertions.
pub async fn explain_list_query_plan(
    conn: &mut SqliteConnection,
    query: &AssetQuery,
) -> Result<(QueryPlanFamily, Vec<String>), CatalogueError> {
    let fts = query
        .text
        .as_deref()
        .map(build_fts_match_query)
        .unwrap_or(FtsBuildOutcome::Ignored);
    let plan_family = choose_query_plan_family(conn, &fts).await?;
    let folder_shape = match query.folder_id.as_deref() {
        Some(fid) if plan_family == QueryPlanFamily::OrderWalk => {
            Some(choose_folder_query_shape(conn, fid).await?)
        }
        _ => None,
    };
    let mut qb = build_list_query_builder_with_prefix(
        "EXPLAIN QUERY PLAN ",
        query,
        &fts,
        plan_family,
        folder_shape,
        None,
        None,
        201,
    );
    let rows = qb.build().fetch_all(&mut *conn).await?;
    let mut details = Vec::with_capacity(rows.len());
    for row in rows {
        let d: String = row.try_get("detail")?;
        details.push(d);
    }
    Ok((plan_family, details))
}

#[allow(clippy::too_many_arguments)]
pub fn build_list_query_builder_with_prefix<'a>(
    prefix: &'static str,
    query: &'a AssetQuery,
    fts: &'a FtsBuildOutcome,
    plan_family: QueryPlanFamily,
    folder_shape: Option<FolderQueryShape>,
    cursor: Option<&'a AssetListCursor>,
    offset: Option<i64>,
    fetch_limit: i64,
) -> QueryBuilder<'a, Sqlite> {
    let mut qb = QueryBuilder::new(prefix);
    let has_offset = cursor.is_none() && offset.is_some();

    if let Some(ref folder_id) = query.folder_id {
        if folder_shape != Some(FolderQueryShape::DirectFolder)
            || plan_family == QueryPlanFamily::IndexDrivenFts
        {
            push_subtree_cte(&mut qb, folder_id);
        }
    }

    match (plan_family, query.folder_id.as_ref(), folder_shape) {
        (QueryPlanFamily::IndexDrivenFts, Some(_), _) => {
            let match_expr = match fts {
                FtsBuildOutcome::Query(s) => s.as_str(),
                _ => "",
            };
            qb.push(
                "SELECT a.id AS asset_id, f.root_id AS root_id, f.name AS name, a.format AS format,
                        r.status AS root_status, a.status AS asset_status,
                        f.id AS file_id, f.modified_at_ms AS modified_at_ms
                 FROM assets_fts
                 JOIN assets a ON a.rowid = assets_fts.rowid
                 JOIN files f ON f.id = a.primary_file_id
                 JOIN library_roots r ON r.id = f.root_id
                 WHERE assets_fts MATCH ",
            )
            .push_bind(match_expr)
            .push(
                " AND a.status IN ('present', 'error')
                  AND f.status != 'missing'
                  AND r.status != 'removed'",
            );
            append_query_predicates(&mut qb, query, fts, false, true, false);
        }
        (QueryPlanFamily::IndexDrivenFts, None, _) => {
            let match_expr = match fts {
                FtsBuildOutcome::Query(s) => s.as_str(),
                _ => "",
            };
            qb.push(
                "SELECT a.id AS asset_id, f.root_id AS root_id, f.name AS name, a.format AS format,
                        r.status AS root_status, a.status AS asset_status,
                        f.id AS file_id, f.modified_at_ms AS modified_at_ms
                 FROM assets_fts
                 JOIN assets a ON a.rowid = assets_fts.rowid
                 JOIN files f ON f.id = a.primary_file_id
                 JOIN library_roots r ON r.id = f.root_id
                 WHERE assets_fts MATCH ",
            )
            .push_bind(match_expr)
            .push(
                " AND a.status IN ('present', 'error')
                  AND f.status != 'missing'
                  AND r.status != 'removed'",
            );
            append_query_predicates(&mut qb, query, fts, true, false, false);
        }
        (QueryPlanFamily::OrderWalk, Some(folder_id), Some(FolderQueryShape::DirectFolder)) => {
            qb.push(
                "SELECT a.id AS asset_id, f.root_id AS root_id, f.name AS name, a.format AS format,
                        r.status AS root_status, a.status AS asset_status,
                        f.id AS file_id, f.modified_at_ms AS modified_at_ms
                 FROM files f INDEXED BY idx_files_folder_mtime
                 CROSS JOIN assets a ON a.primary_file_id = f.id
                 JOIN library_roots r ON r.id = f.root_id
                 JOIN folders fld ON fld.id = f.folder_id
                 WHERE f.folder_id = ",
            )
            .push_bind(folder_id)
            .push(
                " AND fld.status != 'missing'
                  AND a.status IN ('present', 'error')
                  AND f.status != 'missing'
                  AND r.status != 'removed'",
            );
            append_query_predicates(&mut qb, query, fts, false, false, true);
        }
        (QueryPlanFamily::OrderWalk, Some(_), Some(FolderQueryShape::SmallSubtree)) => {
            qb.push(
                "SELECT a.id AS asset_id, f.root_id AS root_id, f.name AS name, a.format AS format,
                        r.status AS root_status, a.status AS asset_status,
                        f.id AS file_id, f.modified_at_ms AS modified_at_ms
                 FROM subtree s
                 CROSS JOIN files f INDEXED BY idx_files_folder_mtime ON f.folder_id = s.id
                 CROSS JOIN assets a ON a.primary_file_id = f.id
                 JOIN library_roots r ON r.id = f.root_id
                 WHERE a.status IN ('present', 'error')
                   AND f.status != 'missing'
                   AND r.status != 'removed'",
            );
            append_query_predicates(&mut qb, query, fts, false, false, true);
        }
        (QueryPlanFamily::OrderWalk, Some(_), _) => {
            qb.push(
                "SELECT a.id AS asset_id, f.root_id AS root_id, f.name AS name, a.format AS format,
                        r.status AS root_status, a.status AS asset_status,
                        f.id AS file_id, f.modified_at_ms AS modified_at_ms
                 FROM files f INDEXED BY idx_files_mtime
                 CROSS JOIN assets a ON a.primary_file_id = f.id
                 JOIN library_roots r ON r.id = f.root_id
                 WHERE a.status IN ('present', 'error')
                   AND f.status != 'missing'
                   AND r.status != 'removed'",
            );
            append_query_predicates(&mut qb, query, fts, false, true, true);
        }
        (QueryPlanFamily::OrderWalk, None, _) => {
            qb.push(
                "SELECT a.id AS asset_id, f.root_id AS root_id, f.name AS name, a.format AS format,
                        r.status AS root_status, a.status AS asset_status,
                        f.id AS file_id, f.modified_at_ms AS modified_at_ms
                 FROM files f INDEXED BY idx_files_mtime
                 CROSS JOIN assets a ON a.primary_file_id = f.id
                 JOIN library_roots r ON r.id = f.root_id
                 WHERE a.status IN ('present', 'error')
                   AND f.status != 'missing'
                   AND r.status != 'removed'",
            );
            append_query_predicates(&mut qb, query, fts, true, false, true);
        }
    }

    if let Some(c) = cursor {
        qb.push(" AND (f.modified_at_ms, f.id) < (")
            .push_bind(c.modified_at_ms)
            .push(", ")
            .push_bind(&c.file_id)
            .push(")");
    }

    qb.push(" ORDER BY f.modified_at_ms DESC, f.id DESC LIMIT ")
        .push_bind(fetch_limit);

    if has_offset {
        qb.push(" OFFSET ").push_bind(offset.unwrap_or(0));
    }
    qb.push(";");
    qb
}

/// Counts visible assets matching `query` with identical visibility rules to `list_assets_by_query`.
pub async fn count_assets_by_query(
    conn: &mut SqliteConnection,
    query: &AssetQuery,
) -> Result<i64, CatalogueError> {
    if query.is_scope_only() {
        let simple = AssetFilter {
            root_id: query.root_id.clone(),
            folder_id: query.folder_id.clone(),
        };
        return count_assets_by_filter(conn, &simple).await;
    }

    let fts = query
        .text
        .as_deref()
        .map(build_fts_match_query)
        .unwrap_or(FtsBuildOutcome::Ignored);
    if matches!(fts, FtsBuildOutcome::MatchNothing) {
        return Ok(0);
    }

    let plan_family = choose_query_plan_family(conn, &fts).await?;
    let folder_shape = match query.folder_id.as_deref() {
        Some(fid) if plan_family == QueryPlanFamily::OrderWalk => {
            Some(choose_folder_query_shape(conn, fid).await?)
        }
        _ => None,
    };

    let mut qb = build_count_query_builder(query, &fts, plan_family, folder_shape);
    let total: i64 = qb.build_query_scalar::<i64>().fetch_one(&mut *conn).await?;
    Ok(total)
}

/// Fetches a keyset-paginated or offset-windowed page of assets matching `query`.
pub async fn list_assets_by_query(
    conn: &mut SqliteConnection,
    query: &AssetQuery,
    cursor: Option<AssetListCursor>,
    offset: Option<i64>,
    limit: i64,
) -> Result<AssetListPageRecord, CatalogueError> {
    if query.is_scope_only() {
        let simple = ListAssetsFilter {
            filter: AssetFilter {
                root_id: query.root_id.clone(),
                folder_id: query.folder_id.clone(),
            },
            cursor,
            offset,
            limit,
        };
        return list_assets_page(conn, &simple).await;
    }

    let clamped_limit = limit.clamp(1, 1000);
    let fetch_limit = clamped_limit + 1;
    let fts = query
        .text
        .as_deref()
        .map(build_fts_match_query)
        .unwrap_or(FtsBuildOutcome::Ignored);
    if matches!(fts, FtsBuildOutcome::MatchNothing) {
        return Ok(AssetListPageRecord {
            items: Vec::new(),
            next_cursor: None,
        });
    }

    let plan_family = choose_query_plan_family(conn, &fts).await?;
    let folder_shape = match query.folder_id.as_deref() {
        Some(fid) if plan_family == QueryPlanFamily::OrderWalk => {
            Some(choose_folder_query_shape(conn, fid).await?)
        }
        _ => None,
    };

    let mut qb = build_list_query_builder(
        query,
        &fts,
        plan_family,
        folder_shape,
        cursor.as_ref(),
        offset,
        fetch_limit,
    );
    let rows: Vec<SqliteRow> = qb.build().fetch_all(&mut *conn).await?;

    let has_more = rows.len() > clamped_limit as usize;
    let mut items = Vec::with_capacity(clamped_limit.min(rows.len() as i64) as usize);
    for row in rows.into_iter().take(clamped_limit as usize) {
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterOptionCountRecord {
    pub value: String,
    pub count: i64,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FilterOptionsRecord {
    pub cameras: Vec<FilterOptionCountRecord>,
    pub lenses: Vec<FilterOptionCountRecord>,
}

/// Returns up to `MAX_FILTER_OPTION_VALUES` distinct camera and lens models sorted by count DESC.
pub async fn list_filter_options(
    conn: &mut SqliteConnection,
) -> Result<FilterOptionsRecord, CatalogueError> {
    let camera_rows: Vec<SqliteRow> = sqlx::query(
        "SELECT a.camera_model AS val, COUNT(*) AS cnt
         FROM assets a
         JOIN files f ON a.primary_file_id = f.id
         JOIN library_roots r ON r.id = f.root_id
         WHERE a.camera_model IS NOT NULL
           AND a.camera_model != ''
           AND a.status IN ('present', 'error')
           AND f.status != 'missing'
           AND r.status != 'removed'
         GROUP BY a.camera_model
         ORDER BY cnt DESC, a.camera_model ASC
         LIMIT ?;",
    )
    .bind(MAX_FILTER_OPTION_VALUES)
    .fetch_all(&mut *conn)
    .await?;

    let lens_rows: Vec<SqliteRow> = sqlx::query(
        "SELECT a.lens_model AS val, COUNT(*) AS cnt
         FROM assets a
         JOIN files f ON a.primary_file_id = f.id
         JOIN library_roots r ON r.id = f.root_id
         WHERE a.lens_model IS NOT NULL
           AND a.lens_model != ''
           AND a.status IN ('present', 'error')
           AND f.status != 'missing'
           AND r.status != 'removed'
         GROUP BY a.lens_model
         ORDER BY cnt DESC, a.lens_model ASC
         LIMIT ?;",
    )
    .bind(MAX_FILTER_OPTION_VALUES)
    .fetch_all(&mut *conn)
    .await?;

    let mut cameras = Vec::with_capacity(camera_rows.len());
    for row in camera_rows {
        cameras.push(FilterOptionCountRecord {
            value: row.try_get("val")?,
            count: row.try_get("cnt")?,
        });
    }

    let mut lenses = Vec::with_capacity(lens_rows.len());
    for row in lens_rows {
        lenses.push(FilterOptionCountRecord {
            value: row.try_get("val")?,
            count: row.try_get("cnt")?,
        });
    }

    Ok(FilterOptionsRecord { cameras, lenses })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::init_pool;
    use tempfile::tempdir;

    #[test]
    fn search_text_is_quoted_prefix_and_terms_anded() {
        assert_eq!(
            build_fts_match_query("canon beach"),
            FtsBuildOutcome::Query("\"canon\"* AND \"beach\"*".to_string())
        );
        assert_eq!(
            build_fts_match_query("  canon   eos   r5  "),
            FtsBuildOutcome::Query("\"canon\"* AND \"eos\"* AND \"r5\"*".to_string())
        );
    }

    #[test]
    fn search_text_shorter_than_two_characters_is_ignored() {
        assert_eq!(build_fts_match_query(""), FtsBuildOutcome::Ignored);
        assert_eq!(build_fts_match_query("   "), FtsBuildOutcome::Ignored);
        assert_eq!(build_fts_match_query("a"), FtsBuildOutcome::Ignored);
        assert_eq!(build_fts_match_query("a b c"), FtsBuildOutcome::Ignored);
        assert_eq!(
            build_fts_match_query("a canon b"),
            FtsBuildOutcome::Query("\"canon\"*".to_string())
        );
    }

    #[tokio::test]
    async fn search_text_with_fts_operators_is_literal() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .expect("sqlite::memory");
        sqlx::query(
            "CREATE VIRTUAL TABLE assets_fts USING fts5(filename, caption, camera, tags, tokenize = 'unicode61 remove_diacritics 2');",
        )
        .execute(&pool)
        .await
        .expect("create fts5");
        sqlx::query(
            "INSERT INTO assets_fts (rowid, filename, caption, camera, tags)
             VALUES (1, 'and_or_near_photo.jpg', 'foo bar baz', 'Canon:EOS-R5', '');",
        )
        .execute(&pool)
        .await
        .expect("insert row");

        let hostile_inputs = [
            "AND",
            "OR",
            "NEAR",
            "\"",
            "\"\"",
            "*",
            "foo*",
            "-",
            "foo-bar",
            ":",
            "foo:bar",
            "^",
            "foo^bar",
            "(foo)",
            "foo \"bar",
            "AND OR NEAR \" * - : ^ (foo)",
            "'; DROP TABLE assets; --",
        ];

        for raw in hostile_inputs {
            match build_fts_match_query(raw) {
                FtsBuildOutcome::Ignored | FtsBuildOutcome::MatchNothing => {}
                FtsBuildOutcome::Query(expr) => {
                    let count: (i64,) =
                        sqlx::query_as("SELECT COUNT(*) FROM assets_fts WHERE assets_fts MATCH ?;")
                            .bind(&expr)
                            .fetch_one(&pool)
                            .await
                            .unwrap_or_else(|e| {
                                panic!("FTS5 syntax error for input {raw:?} -> {expr:?}: {e}")
                            });
                    let _ = count.0;
                }
            }
        }

        // Literal "AND" matches the file whose name token contains "and".
        let FtsBuildOutcome::Query(expr) = build_fts_match_query("AND") else {
            panic!("expected FTS query for literal AND");
        };
        let count: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM assets_fts WHERE assets_fts MATCH ?;")
                .bind(expr)
                .fetch_one(&pool)
                .await
                .expect("query literal AND");
        assert_eq!(count.0, 1);
    }

    #[tokio::test]
    async fn search_matches_without_diacritics() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("fts_diacritics.db"))
            .await
            .expect("init_pool");
        sqlx::query(
            "INSERT INTO assets_fts (rowid, filename, caption, camera, tags)
             VALUES (1, 'photo.jpg', 'Café soirée', 'Canon', '');",
        )
        .execute(&pool)
        .await
        .expect("insert");

        let FtsBuildOutcome::Query(expr) = build_fts_match_query("cafe") else {
            panic!("expected query");
        };
        let count: (i64,) =
            sqlx::query_as("SELECT COUNT(*) FROM assets_fts WHERE assets_fts MATCH ?;")
                .bind(expr)
                .fetch_one(&pool)
                .await
                .expect("match");
        assert_eq!(count.0, 1);
    }

    #[test]
    fn sql_text_depends_only_on_the_filter_shape() {
        let benign = AssetQuery {
            root_id: Some("r1".into()),
            folder_id: Some("fld1".into()),
            text: Some("canon beach".into()),
            date_from: Some(1_700_000_000_000),
            date_to: Some(1_710_000_000_000),
            size_min: Some(100),
            size_max: Some(10_000),
            min_width: Some(1920),
            min_height: Some(1080),
            orientation: Some(OrientationFilter::Landscape),
            camera: Some("Canon EOS R5".into()),
            lens: Some("RF 50mm".into()),
            has_location: true,
            favourite_only: true,
        };
        let hostile = AssetQuery {
            root_id: Some("r1'; DROP TABLE assets; --".into()),
            folder_id: Some("fld1' OR 1=1 --".into()),
            text: Some("'; DROP TABLE assets; --".into()),
            date_from: Some(1_700_000_000_000),
            date_to: Some(1_710_000_000_000),
            size_min: Some(100),
            size_max: Some(10_000),
            min_width: Some(1920),
            min_height: Some(1080),
            orientation: Some(OrientationFilter::Landscape),
            camera: Some("'; DELETE FROM files; --".into()),
            lens: Some("RF' OR '1'='1".into()),
            has_location: true,
            favourite_only: true,
        };

        let fts_benign = build_fts_match_query(benign.text.as_deref().unwrap());
        let fts_hostile = build_fts_match_query(hostile.text.as_deref().unwrap());

        for family in [QueryPlanFamily::OrderWalk, QueryPlanFamily::IndexDrivenFts] {
            let list_benign = build_list_query_builder(
                &benign,
                &fts_benign,
                family,
                Some(FolderQueryShape::SmallSubtree),
                None,
                None,
                201,
            );
            let list_hostile = build_list_query_builder(
                &hostile,
                &fts_hostile,
                family,
                Some(FolderQueryShape::SmallSubtree),
                None,
                None,
                201,
            );
            assert_eq!(list_benign.sql(), list_hostile.sql());

            let cnt_benign = build_count_query_builder(
                &benign,
                &fts_benign,
                family,
                Some(FolderQueryShape::SmallSubtree),
            );
            let cnt_hostile = build_count_query_builder(
                &hostile,
                &fts_hostile,
                family,
                Some(FolderQueryShape::SmallSubtree),
            );
            assert_eq!(cnt_benign.sql(), cnt_hostile.sql());
        }
    }

    async fn setup_search_root_and_asset(
        pool: &SqlitePool,
        root_id: &str,
        folder_id: &str,
        file_id: &str,
        asset_id: &str,
        name: &str,
        make: Option<&str>,
        model: Option<&str>,
        lens: Option<&str>,
        caption: Option<&str>,
        extraction_status: &str,
    ) {
        sqlx::query(
            "INSERT OR IGNORE INTO library_roots (
               id, label, path_display, path_native, status,
               follow_symlinks, include_hidden, created_at_ms, updated_at_ms
             ) VALUES (?, 'Root', '/r', X'2f72', 'active', 0, 0, 1000, 1000);",
        )
        .bind(root_id)
        .execute(pool)
        .await
        .expect("insert root");

        sqlx::query(
            "INSERT OR IGNORE INTO folders (
               id, root_id, parent_id, name, rel_path_display, rel_path_native, path_key, status
             ) VALUES (?, ?, NULL, '', '', X'', X'', 'present');",
        )
        .bind(folder_id)
        .bind(root_id)
        .execute(pool)
        .await
        .expect("insert folder");

        sqlx::query(
            "INSERT INTO files (
               id, root_id, folder_id, name, extension, rel_path_display, rel_path_native, path_key,
               size_bytes, modified_at_ms, status, created_in_catalog_at_ms, updated_at_ms
             ) VALUES (?, ?, ?, ?, 'jpg', ?, CAST(? AS BLOB), CAST(? AS BLOB),
                       2048, 5000, 'present', 1000, 1000);",
        )
        .bind(file_id)
        .bind(root_id)
        .bind(folder_id)
        .bind(name)
        .bind(name)
        .bind(name)
        .bind(name)
        .execute(pool)
        .await
        .expect("insert file");

        sqlx::query(
            "INSERT INTO assets (
               id, kind, primary_file_id, format, camera_make, camera_model, lens_model,
               is_favorite, status, created_in_catalog_at_ms, updated_at_ms
             ) VALUES (?, 'image', ?, 'jpeg', ?, ?, ?, 0, 'present', 1000, 1000);",
        )
        .bind(asset_id)
        .bind(file_id)
        .bind(make)
        .bind(model)
        .bind(lens)
        .execute(pool)
        .await
        .expect("insert asset");

        sqlx::query(
            "INSERT INTO asset_metadata (
               asset_id, extraction_status, error_code, metadata_version, extracted_at_ms,
               source_size_bytes, source_modified_at_ms, source_name, caption, truncated
             ) VALUES (?, ?, NULL, 1, 2000, 2048, 5000, ?, ?, 0);",
        )
        .bind(asset_id)
        .bind(extraction_status)
        .bind(name)
        .bind(caption)
        .execute(pool)
        .await
        .expect("insert metadata");
    }

    #[tokio::test]
    async fn fts_bulk_build_equals_refresh_search_row_on_1000_assets() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("bulk_vs_fn.db"))
            .await
            .expect("init_pool");

        let mut tx = pool.begin().await.unwrap();
        sqlx::query(
            "INSERT INTO library_roots (
               id, label, path_display, path_native, status,
               follow_symlinks, include_hidden, created_at_ms, updated_at_ms
             ) VALUES ('r1', 'R', '/r', X'2f72', 'active', 0, 0, 1000, 1000);",
        )
        .execute(&mut *tx)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO folders (
               id, root_id, parent_id, name, rel_path_display, rel_path_native, path_key, status
             ) VALUES ('f0', 'r1', NULL, '', '', X'', X'', 'present');",
        )
        .execute(&mut *tx)
        .await
        .unwrap();

        for i in 0..1000usize {
            let fid = format!("f_{i:04}");
            let aid = format!("a_{i:04}");
            let fname = format!("shot_{i:04}.jpg");
            let make = if i % 3 == 0 { None } else { Some("Canon") };
            let model = if i % 5 == 0 { None } else { Some("EOS R5") };
            let lens = if i % 2 == 0 { None } else { Some("RF 35mm") };
            let caption = if i % 4 == 0 {
                None
            } else {
                Some("Sunset caption")
            };
            sqlx::query(
                "INSERT INTO files (
                   id, root_id, folder_id, name, extension, rel_path_display, rel_path_native, path_key,
                   size_bytes, modified_at_ms, status, created_in_catalog_at_ms, updated_at_ms
                 ) VALUES (?, 'r1', 'f0', ?, 'jpg', ?, CAST(? AS BLOB), CAST(? AS BLOB),
                           1000, ?, 'present', 1000, 1000);",
            )
            .bind(&fid)
            .bind(&fname)
            .bind(&fname)
            .bind(&fname)
            .bind(&fname)
            .bind(10_000i64 + i as i64)
            .execute(&mut *tx)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO assets (
                   id, kind, primary_file_id, format, camera_make, camera_model, lens_model,
                   is_favorite, status, created_in_catalog_at_ms, updated_at_ms
                 ) VALUES (?, 'image', ?, 'jpeg', ?, ?, ?, 0, 'present', 1000, 1000);",
            )
            .bind(&aid)
            .bind(&fid)
            .bind(make)
            .bind(model)
            .bind(lens)
            .execute(&mut *tx)
            .await
            .unwrap();
            sqlx::query(
                "INSERT INTO asset_metadata (
                   asset_id, extraction_status, error_code, metadata_version, extracted_at_ms,
                   source_size_bytes, source_modified_at_ms, source_name, caption, truncated
                 ) VALUES (?, 'success', NULL, 1, 2000, 1000, ?, ?, ?, 0);",
            )
            .bind(&aid)
            .bind(10_000i64 + i as i64)
            .bind(&fname)
            .bind(caption)
            .execute(&mut *tx)
            .await
            .unwrap();
        }
        tx.commit().await.unwrap();

        // 1. Build via refresh_search_row
        let mut conn = pool.acquire().await.unwrap();
        for i in 0..1000usize {
            refresh_search_row(&mut conn, &format!("a_{i:04}"))
                .await
                .unwrap();
        }
        let fn_rows: Vec<(i64, String, String, String, String)> = sqlx::query_as(
            "SELECT rowid, filename, caption, camera, tags FROM assets_fts ORDER BY rowid;",
        )
        .fetch_all(&mut *conn)
        .await
        .unwrap();

        // 2. Wipe and rebuild via BULK_INSERT_ASSETS_FTS_SELECT_SQL
        sqlx::query("DELETE FROM assets_fts;")
            .execute(&mut *conn)
            .await
            .unwrap();
        sqlx::query(BULK_INSERT_ASSETS_FTS_SELECT_SQL)
            .execute(&mut *conn)
            .await
            .unwrap();
        let bulk_rows: Vec<(i64, String, String, String, String)> = sqlx::query_as(
            "SELECT rowid, filename, caption, camera, tags FROM assets_fts ORDER BY rowid;",
        )
        .fetch_all(&mut *conn)
        .await
        .unwrap();

        assert_eq!(fn_rows.len(), 1000);
        assert_eq!(fn_rows, bulk_rows);
    }

    #[tokio::test]
    async fn reconcile_adds_missing_and_removes_orphan_rows() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("reconcile_fts.db"))
            .await
            .expect("init_pool");

        setup_search_root_and_asset(
            &pool,
            "r1",
            "f0",
            "f1",
            "a1",
            "reconcile_me.jpg",
            Some("Fuji"),
            Some("X-T5"),
            None,
            Some("Harbour"),
            "success",
        )
        .await;

        // Insert an orphan FTS row without a matching asset rowid.
        sqlx::query(
            "INSERT INTO assets_fts (rowid, filename, caption, camera, tags)
             VALUES (999999, 'ghost.jpg', 'orphan', 'GhostCam', '');",
        )
        .execute(&pool)
        .await
        .unwrap();

        let mut conn = pool.acquire().await.unwrap();
        let stats = reconcile_search_index_batch(&mut conn, 500).await.unwrap();
        assert_eq!(stats.deleted_orphans, 1);
        assert_eq!(stats.inserted_missing, 1);

        let stats2 = reconcile_search_index_batch(&mut conn, 500).await.unwrap();
        assert_eq!(stats2.deleted_orphans, 0);
        assert_eq!(stats2.inserted_missing, 0);

        let cnt = count_assets_by_query(
            &mut conn,
            &AssetQuery {
                text: Some("reconcile_me".into()),
                ..Default::default()
            },
        )
        .await
        .unwrap();
        assert_eq!(cnt, 1);
    }

    #[tokio::test]
    async fn filters_plans_s1_to_s10_use_an_index_for_the_order() {
        let temp = tempdir().expect("tempdir");
        let pool = init_pool(&temp.path().join("plans_s1_s10.db"))
            .await
            .expect("init_pool");

        // Populate 2,500 synthetic rows so >2,000 FTS match for "img" chooses OrderWalk
        // while rare match <=2,000 chooses IndexDrivenFts.
        sqlx::query(
            "INSERT INTO library_roots (
               id, label, path_display, path_native, status,
               follow_symlinks, include_hidden, created_at_ms, updated_at_ms
             ) VALUES ('r1', 'R', '/r', X'2f72', 'active', 0, 0, 1000, 1000);",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO folders (id, root_id, parent_id, name, rel_path_display, rel_path_native, path_key, status)
             VALUES ('f_root', 'r1', NULL, '', '', X'', X'', 'present'),
                    ('f_huge', 'r1', 'f_root', 'Huge', 'Huge', X'48756765', X'48756765', 'present'),
                    ('f_sub', 'r1', 'f_huge', 'Sub', 'Huge/Sub', X'487567652f537562', X'487567652f537562', 'present');",
        )
        .execute(&pool)
        .await
        .unwrap();

        sqlx::query(
            "WITH RECURSIVE cnt(x) AS (SELECT 0 UNION ALL SELECT x + 1 FROM cnt WHERE x + 1 < 2500)
             INSERT INTO files (
               id, root_id, folder_id, name, extension, rel_path_display, rel_path_native, path_key,
               size_bytes, modified_at_ms, status, created_in_catalog_at_ms, updated_at_ms
             )
             SELECT printf('f_%04d', x), 'r1',
                    CASE WHEN x % 2 = 0 THEN 'f_huge' ELSE 'f_sub' END,
                    CASE WHEN x < 5 THEN printf('rare_%04d.jpg', x) ELSE printf('IMG_%04d.jpg', x) END,
                    'jpg', printf('p_%04d.jpg', x), CAST(printf('p_%04d.jpg', x) AS BLOB),
                    CAST(printf('p_%04d.jpg', x) AS BLOB), 1000 + x * 100, 1700000000000 + x, 'present', 1000, 1000
             FROM cnt;",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "WITH RECURSIVE cnt(x) AS (SELECT 0 UNION ALL SELECT x + 1 FROM cnt WHERE x + 1 < 2500)
             INSERT INTO assets (
               id, kind, primary_file_id, format, width, height, orientation,
               date_taken_ms, camera_model, latitude, longitude, is_favorite, status,
               created_in_catalog_at_ms, updated_at_ms
             )
             SELECT printf('a_%04d', x), 'image', printf('f_%04d', x), 'jpeg', 1200, 1600, 1,
                    1600000000000 + x * 1000000, 'Canon EOS R5',
                    CASE WHEN x % 10 = 0 THEN 28.6 ELSE NULL END,
                    CASE WHEN x % 10 = 0 THEN 77.2 ELSE NULL END,
                    CASE WHEN x < 20 THEN 1 ELSE 0 END,
                    'present', 1000, 1000
             FROM cnt;",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(
            "INSERT INTO asset_metadata (
               asset_id, extraction_status, error_code, metadata_version, extracted_at_ms,
               source_size_bytes, source_modified_at_ms, source_name, caption, truncated
             )
             SELECT a.id, 'success', NULL, 1, 2000, f.size_bytes, f.modified_at_ms, f.name, NULL, 0
             FROM assets a JOIN files f ON a.primary_file_id = f.id;",
        )
        .execute(&pool)
        .await
        .unwrap();
        sqlx::query(BULK_INSERT_ASSETS_FTS_SELECT_SQL)
            .execute(&pool)
            .await
            .unwrap();

        let mut conn = pool.acquire().await.unwrap();
        let shapes: [(&str, AssetQuery, QueryPlanFamily); 10] = [
            (
                "S1_broad_text",
                AssetQuery {
                    text: Some("img".into()),
                    ..Default::default()
                },
                QueryPlanFamily::OrderWalk,
            ),
            (
                "S2_rare_text",
                AssetQuery {
                    text: Some("rare".into()),
                    ..Default::default()
                },
                QueryPlanFamily::IndexDrivenFts,
            ),
            (
                "S3_one_year",
                AssetQuery {
                    date_from: Some(1_600_000_000_000),
                    date_to: Some(1_602_000_000_000),
                    ..Default::default()
                },
                QueryPlanFamily::OrderWalk,
            ),
            (
                "S4_camera",
                AssetQuery {
                    camera: Some("Canon EOS R5".into()),
                    ..Default::default()
                },
                QueryPlanFamily::OrderWalk,
            ),
            (
                "S5_favourites",
                AssetQuery {
                    favourite_only: true,
                    ..Default::default()
                },
                QueryPlanFamily::OrderWalk,
            ),
            (
                "S6_location",
                AssetQuery {
                    has_location: true,
                    ..Default::default()
                },
                QueryPlanFamily::OrderWalk,
            ),
            (
                "S7_portrait",
                AssetQuery {
                    orientation: Some(OrientationFilter::Portrait),
                    ..Default::default()
                },
                QueryPlanFamily::OrderWalk,
            ),
            (
                "S8_rare_text_year",
                AssetQuery {
                    text: Some("rare".into()),
                    date_from: Some(1_600_000_000_000),
                    date_to: Some(1_602_000_000_000),
                    ..Default::default()
                },
                QueryPlanFamily::IndexDrivenFts,
            ),
            (
                "S9_year_camera_folder",
                AssetQuery {
                    folder_id: Some("f_huge".into()),
                    date_from: Some(1_600_000_000_000),
                    date_to: Some(1_602_000_000_000),
                    camera: Some("Canon EOS R5".into()),
                    ..Default::default()
                },
                QueryPlanFamily::OrderWalk,
            ),
            (
                "S10_size_range",
                AssetQuery {
                    size_min: Some(1000),
                    size_max: Some(100_000),
                    ..Default::default()
                },
                QueryPlanFamily::OrderWalk,
            ),
        ];

        for (label, query, expected_family) in shapes {
            let (actual_family, details) =
                explain_list_query_plan(&mut conn, &query).await.unwrap();
            assert_eq!(
                actual_family, expected_family,
                "wrong plan family for {label}"
            );
            let joined = details.join(" | ");
            match expected_family {
                QueryPlanFamily::OrderWalk => {
                    assert!(
                        joined.contains("idx_files_mtime")
                            || joined.contains("idx_files_folder_mtime"),
                        "{label}: expected mtime index walk, got {joined}"
                    );
                    assert!(
                        !joined.contains("USE TEMP B-TREE FOR ORDER BY"),
                        "{label}: walk order must not use temp B-tree: {joined}"
                    );
                }
                QueryPlanFamily::IndexDrivenFts => {
                    assert!(
                        joined.contains("assets_fts VIRTUAL TABLE INDEX"),
                        "{label}: expected FTS5 index drive, got {joined}"
                    );
                }
            }
        }
    }
}
