use sqlx::sqlite::SqliteRow;
use sqlx::{Row, SqliteConnection};
use std::collections::HashMap;
use std::str::FromStr;

use crate::database::models::FolderRow;
use crate::domain::{CatalogueError, FolderId, FolderStatus, RootId};

/// Flat folder node with direct and subtree visible asset counts (TASK-2B C s).
/// Contains only IDs and folder display name — zero paths.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderTreeNodeRecord {
    pub folder_id: String,
    pub parent_id: Option<String>,
    pub name: String,
    pub asset_count: i64,
    pub subtree_count: i64,
}

/// Returns the grouped direct-count SQL used by `list_folders_for_root` so EXPLAIN tests
/// verify it reads through `idx_files_folder`.
pub fn list_folders_grouped_counts_sql() -> &'static str {
    "SELECT fld.id AS folder_id, COUNT(*) AS cnt
     FROM folders fld
     JOIN files f INDEXED BY idx_files_folder ON f.folder_id = fld.id
     JOIN assets a ON a.primary_file_id = f.id
     JOIN library_roots r ON r.id = f.root_id
     WHERE fld.root_id = ?
       AND fld.status IN ('present', 'inaccessible')
       AND a.status IN ('present', 'error')
       AND f.status != 'missing'
       AND r.status != 'removed'
     GROUP BY fld.id;"
}

/// Computes `subtree_count` bottom-up for every node using an iterative traversal
/// (never recurses, so chains 10,000+ folders deep cannot overflow the stack).
pub fn compute_subtree_counts(nodes: &mut [FolderTreeNodeRecord]) {
    if nodes.is_empty() {
        return;
    }

    let mut id_to_idx: HashMap<String, usize> = HashMap::with_capacity(nodes.len());
    for (idx, node) in nodes.iter().enumerate() {
        id_to_idx.insert(node.folder_id.clone(), idx);
    }

    let mut children: Vec<Vec<usize>> = vec![Vec::new(); nodes.len()];
    let mut roots: Vec<usize> = Vec::new();
    for (idx, node) in nodes.iter().enumerate() {
        node_parent_link(idx, node, &id_to_idx, &mut children, &mut roots);
    }

    // Iterative DFS to produce a parent-before-child topological order.
    let mut visited = vec![false; nodes.len()];
    let mut order = Vec::with_capacity(nodes.len());
    let mut stack = roots;
    // Also visit any disconnected cycle safely if malformed data existed.
    for start in 0..nodes.len() {
        if !visited[start] && stack.is_empty() {
            stack.push(start);
        }
        while let Some(idx) = stack.pop() {
            if visited[idx] {
                continue;
            }
            visited[idx] = true;
            order.push(idx);
            for &child in &children[idx] {
                if !visited[child] {
                    stack.push(child);
                }
            }
        }
    }

    for node in nodes.iter_mut() {
        node.subtree_count = node.asset_count;
    }

    // Accumulate child subtree counts into parents in reverse topological order.
    for &idx in order.iter().rev() {
        let mut sum = nodes[idx].asset_count;
        for &child in &children[idx] {
            sum += nodes[child].subtree_count;
        }
        nodes[idx].subtree_count = sum;
    }
}

fn node_parent_link(
    idx: usize,
    node: &FolderTreeNodeRecord,
    id_to_idx: &HashMap<String, usize>,
    children: &mut [Vec<usize>],
    roots: &mut Vec<usize>,
) {
    if let Some(ref pid) = node.parent_id {
        if let Some(&pidx) = id_to_idx.get(pid) {
            if pidx != idx {
                children[pidx].push(idx);
                return;
            }
        }
    }
    roots.push(idx);
}

/// Lists all `present` or `inaccessible` folders for `root_id` (excluding the synthetic
/// root-level container row) with direct asset counts and iterative subtree counts.
pub async fn list_folders_for_root(
    conn: &mut SqliteConnection,
    root_id: &RootId,
) -> Result<Vec<FolderTreeNodeRecord>, CatalogueError> {
    let synthetic_root_folder_id: Option<String> = sqlx::query_scalar(
        "SELECT id FROM folders WHERE root_id = ? AND parent_id IS NULL AND name = '' LIMIT 1;",
    )
    .bind(root_id.as_str())
    .fetch_optional(&mut *conn)
    .await?;

    let folder_rows: Vec<SqliteRow> = sqlx::query(
        "SELECT f.id AS id, f.parent_id AS parent_id, f.name AS name
         FROM folders f
         JOIN library_roots r ON r.id = f.root_id
         WHERE f.root_id = ?
           AND f.status IN ('present', 'inaccessible')
           AND r.status != 'removed'
           AND NOT (f.parent_id IS NULL AND f.name = '')
         ORDER BY f.name ASC, f.id ASC;",
    )
    .bind(root_id.as_str())
    .fetch_all(&mut *conn)
    .await?;

    let count_rows: Vec<SqliteRow> = sqlx::query(list_folders_grouped_counts_sql())
        .bind(root_id.as_str())
        .fetch_all(&mut *conn)
        .await?;

    let mut counts_by_folder: HashMap<String, i64> = HashMap::with_capacity(count_rows.len());
    for r in count_rows {
        let fid: String = r.try_get("folder_id")?;
        let cnt: i64 = r.try_get("cnt")?;
        counts_by_folder.insert(fid, cnt);
    }

    let mut nodes = Vec::with_capacity(folder_rows.len());
    for r in folder_rows {
        let folder_id: String = r.try_get("id")?;
        let raw_parent: Option<String> = r.try_get("parent_id")?;
        let parent_id = match raw_parent {
            Some(ref p) if synthetic_root_folder_id.as_deref() == Some(p.as_str()) => None,
            other => other,
        };
        let direct = counts_by_folder.get(&folder_id).copied().unwrap_or(0);
        nodes.push(FolderTreeNodeRecord {
            folder_id,
            parent_id,
            name: r.try_get("name")?,
            asset_count: direct,
            subtree_count: direct,
        });
    }

    compute_subtree_counts(&mut nodes);
    Ok(nodes)
}

/// Inserts a new folder record (spec §5.2, D27).
///
/// If a folder with the same `(root_id, path_key)` already exists,
/// returns `CatalogueError::PathKeyCollision`.
pub async fn insert_folder(
    conn: &mut SqliteConnection,
    folder: &FolderRow,
) -> Result<(), CatalogueError> {
    let result = sqlx::query(
        "INSERT INTO folders (
           id, root_id, parent_id, name, rel_path_display, rel_path_native, path_key,
           status, modified_at_ms, last_seen_generation
         ) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?);",
    )
    .bind(folder.id.as_str())
    .bind(folder.root_id.as_str())
    .bind(folder.parent_id.as_ref().map(|p| p.as_str()))
    .bind(&folder.name)
    .bind(&folder.rel_path_display)
    .bind(&folder.rel_path_native)
    .bind(&folder.path_key)
    .bind(folder.status.as_str())
    .bind(folder.modified_at_ms)
    .bind(&folder.last_seen_generation)
    .execute(&mut *conn)
    .await;

    match result {
        Ok(_) => Ok(()),
        Err(err) => {
            if err.as_database_error().map(|e| e.kind())
                == Some(sqlx::error::ErrorKind::UniqueViolation)
            {
                if let Ok(Some(existing)) =
                    find_folder_by_key(conn, &folder.root_id, &folder.path_key).await
                {
                    return Err(CatalogueError::PathKeyCollision {
                        root_id: folder.root_id.to_string(),
                        path_key: folder.path_key.clone(),
                        existing_id: Some(existing.id.to_string()),
                    });
                }
            }
            Err(CatalogueError::Database(err))
        }
    }
}

/// Finds a folder by library root and path_key.
pub async fn find_folder_by_key(
    conn: &mut SqliteConnection,
    root_id: &RootId,
    path_key: &[u8],
) -> Result<Option<FolderRow>, CatalogueError> {
    let row: Option<SqliteRow> = sqlx::query(
        "SELECT id, root_id, parent_id, name, rel_path_display, rel_path_native, path_key,
           status, modified_at_ms, last_seen_generation
         FROM folders WHERE root_id = ? AND path_key = ?;",
    )
    .bind(root_id.as_str())
    .bind(path_key)
    .fetch_optional(&mut *conn)
    .await?;

    match row {
        Some(r) => Ok(Some(row_to_folder(&r)?)),
        None => Ok(None),
    }
}

/// Lists direct children of a folder (or top-level folders if parent_id is None).
pub async fn list_children(
    conn: &mut SqliteConnection,
    root_id: &RootId,
    parent_id: Option<&FolderId>,
) -> Result<Vec<FolderRow>, CatalogueError> {
    let rows: Vec<SqliteRow> =
        match parent_id {
            Some(pid) => sqlx::query(
                "SELECT id, root_id, parent_id, name, rel_path_display, rel_path_native, path_key,
                   status, modified_at_ms, last_seen_generation
                 FROM folders WHERE root_id = ? AND parent_id = ? ORDER BY name;",
            )
            .bind(root_id.as_str())
            .bind(pid.as_str())
            .fetch_all(&mut *conn)
            .await?,
            None => sqlx::query(
                "SELECT id, root_id, parent_id, name, rel_path_display, rel_path_native, path_key,
                   status, modified_at_ms, last_seen_generation
                 FROM folders WHERE root_id = ? AND parent_id IS NULL ORDER BY name;",
            )
            .bind(root_id.as_str())
            .fetch_all(&mut *conn)
            .await?,
        };

    let mut folders = Vec::with_capacity(rows.len());
    for r in rows {
        folders.push(row_to_folder(&r)?);
    }
    Ok(folders)
}

fn row_to_folder(row: &SqliteRow) -> Result<FolderRow, CatalogueError> {
    let id_str: String = row.try_get("id")?;
    let root_id_str: String = row.try_get("root_id")?;
    let parent_id_str: Option<String> = row.try_get("parent_id")?;
    let name: String = row.try_get("name")?;
    let rel_path_display: String = row.try_get("rel_path_display")?;
    let rel_path_native: Vec<u8> = row.try_get("rel_path_native")?;
    let path_key: Vec<u8> = row.try_get("path_key")?;
    let status_str: String = row.try_get("status")?;
    let modified_at_ms: Option<i64> = row.try_get("modified_at_ms")?;
    let last_seen_generation: Option<String> = row.try_get("last_seen_generation")?;

    let status = FolderStatus::from_str(&status_str)
        .map_err(|e| CatalogueError::InvalidEnum(e.to_string()))?;

    Ok(FolderRow {
        id: FolderId::from(id_str),
        root_id: RootId::from(root_id_str),
        parent_id: parent_id_str.map(FolderId::from),
        name,
        rel_path_display,
        rel_path_native,
        path_key,
        status,
        modified_at_ms,
        last_seen_generation,
    })
}
