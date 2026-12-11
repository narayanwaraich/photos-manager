use crate::commands::{
    count_assets_impl, encode_cursor, list_assets_impl, AssetFilterDto, ListAssetsRequestDto,
};
use crate::database::{
    check_or_set_platform_guard, count_assets_folder_query_sql, count_assets_query_sql,
    list_assets_folder_query_sql, list_assets_query_sql, now_ms, AssetListCursor, FolderQueryShape,
};
use crate::image_pipeline::vips::VipsImageProcessor;
use crate::image_pipeline::{ImageProcessor, ThumbnailGenOptions};
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePool, SqlitePoolOptions};
use sqlx::Row;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, UNIX_EPOCH};
use tempfile::tempdir;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SqliteBenchVariant {
    Default,
    Cache64,
    Cache256,
    Mmap256,
    NoJoin,
}

impl SqliteBenchVariant {
    fn from_env() -> Self {
        match std::env::var("PM_BENCH_SQLITE")
            .unwrap_or_default()
            .trim()
            .to_ascii_lowercase()
            .as_str()
        {
            "" | "default" => Self::Default,
            "cache64" => Self::Cache64,
            "cache256" => Self::Cache256,
            "mmap256" => Self::Mmap256,
            "nojoin" => Self::NoJoin,
            other => panic!(
                "Unsupported PM_BENCH_SQLITE={other:?}; expected one of: default, cache64, cache256, mmap256, nojoin"
            ),
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Default => "default",
            Self::Cache64 => "cache64",
            Self::Cache256 => "cache256",
            Self::Mmap256 => "mmap256",
            Self::NoJoin => "nojoin",
        }
    }

    fn cache_size_pragma(self) -> Option<&'static str> {
        match self {
            Self::Cache64 => Some("-65536"),
            Self::Cache256 => Some("-262144"),
            Self::Default | Self::Mmap256 | Self::NoJoin => None,
        }
    }

    fn mmap_size_pragma(self) -> Option<&'static str> {
        match self {
            Self::Mmap256 => Some("268435456"),
            Self::Default | Self::Cache64 | Self::Cache256 | Self::NoJoin => None,
        }
    }
}

async fn init_bench_pool(db_path: &Path, variant: SqliteBenchVariant) -> SqlitePool {
    let mut options = SqliteConnectOptions::new()
        .filename(db_path)
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .foreign_keys(true)
        .busy_timeout(Duration::from_millis(5000));

    if let Some(cache_size) = variant.cache_size_pragma() {
        options = options.pragma("cache_size", cache_size);
    }
    if let Some(mmap_size) = variant.mmap_size_pragma() {
        options = options.pragma("mmap_size", mmap_size);
    }

    let pool = SqlitePoolOptions::new()
        .max_connections(5)
        .connect_with(options)
        .await
        .expect("connect bench sqlite pool");

    let ts = now_ms().expect("now_ms");
    let mut conn = pool.acquire().await.expect("acquire");
    let has_app_settings: Option<(String,)> = sqlx::query_as(
        "SELECT name FROM sqlite_master WHERE type = 'table' AND name = 'app_settings';",
    )
    .fetch_optional(&mut *conn)
    .await
    .expect("check app_settings");
    if has_app_settings.is_some() {
        check_or_set_platform_guard(&mut conn, ts)
            .await
            .expect("platform guard");
    }
    drop(conn);

    sqlx::migrate!("./migrations")
        .run(&pool)
        .await
        .expect("run migrations");

    if has_app_settings.is_none() {
        let mut conn = pool.acquire().await.expect("acquire");
        check_or_set_platform_guard(&mut conn, ts)
            .await
            .expect("platform guard");
    }

    pool
}

async fn print_sqlite_variant_header(pool: &SqlitePool, variant: SqliteBenchVariant) {
    let mut conn = pool.acquire().await.expect("acquire for pragma header");
    let (cache_size,): (i64,) = sqlx::query_as("PRAGMA cache_size;")
        .fetch_one(&mut *conn)
        .await
        .expect("PRAGMA cache_size");
    let (mmap_size,): (i64,) = sqlx::query_as("PRAGMA mmap_size;")
        .fetch_one(&mut *conn)
        .await
        .expect("PRAGMA mmap_size");
    println!(
        "BENCH sqlite_variant={} cache_size={} mmap_size={}",
        variant.name(),
        cache_size,
        mmap_size
    );
}

fn count_assets_nojoin_sql() -> &'static str {
    "SELECT COUNT(*) AS total
     FROM files f
     JOIN assets a ON a.primary_file_id = f.id
     WHERE a.status IN ('present', 'error')
       AND f.status != 'missing';"
}

fn count_assets_folder_nojoin_sql() -> &'static str {
    "WITH RECURSIVE subtree(id) AS (
       SELECT f0.id
       FROM folders f0
       WHERE f0.id = ?
         AND f0.status != 'missing'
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
     WHERE a.status IN ('present', 'error')
       AND f.status != 'missing';"
}

#[cfg(target_os = "macos")]
fn parse_size_token_to_bytes(token: &str) -> Option<u64> {
    let s = token.trim();
    if s.is_empty() {
        return None;
    }
    let (num_str, mult) = if let Some(v) = s.strip_suffix('G') {
        (v, 1024.0 * 1024.0 * 1024.0)
    } else if let Some(v) = s.strip_suffix('M') {
        (v, 1024.0 * 1024.0)
    } else if let Some(v) = s.strip_suffix('K') {
        (v, 1024.0)
    } else if let Some(v) = s.strip_suffix('B') {
        (v, 1.0)
    } else {
        (s, 1.0)
    };
    num_str
        .parse::<f64>()
        .ok()
        .map(|n| (n * mult).round() as u64)
}

fn print_process_rss(scope: &str, total: usize, variant: SqliteBenchVariant) {
    let pid = std::process::id();

    #[cfg(target_os = "macos")]
    {
        if let Ok(out) = std::process::Command::new("/bin/ps")
            .args(["-o", "rss=", "-p", &pid.to_string()])
            .output()
        {
            if out.status.success() {
                if let Ok(kb) = String::from_utf8_lossy(&out.stdout).trim().parse::<u64>() {
                    let bytes = kb * 1024;
                    println!(
                        "BENCH memory scope={scope} total={total} variant={} method=ps_rss rss_bytes={bytes} rss_mb={:.2}",
                        variant.name(),
                        bytes as f64 / (1024.0 * 1024.0)
                    );
                    return;
                }
            }
        }

        if let Ok(out) = std::process::Command::new("/usr/bin/vmmap")
            .args(["-summary", &pid.to_string()])
            .output()
        {
            if out.status.success() {
                let text = String::from_utf8_lossy(&out.stdout);
                let mut footprint_bytes = None;
                let mut peak_bytes = None;
                let mut writable_res_bytes = None;
                for line in text.lines() {
                    let trimmed = line.trim();
                    if let Some(rest) = trimmed.strip_prefix("Physical footprint:") {
                        footprint_bytes = parse_size_token_to_bytes(rest);
                    } else if let Some(rest) = trimmed.strip_prefix("Physical footprint (peak):") {
                        peak_bytes = parse_size_token_to_bytes(rest);
                    } else if trimmed.starts_with("Writable regions:") {
                        if let Some(res_part) = trimmed.split("resident=").nth(1) {
                            if let Some(tok) = res_part.split('(').next() {
                                writable_res_bytes = parse_size_token_to_bytes(tok);
                            }
                        }
                    }
                }
                if let Some(fp) = footprint_bytes {
                    println!(
                        "BENCH memory scope={scope} total={total} variant={} method=vmmap_summary phys_footprint_bytes={fp} phys_footprint_mb={:.2} peak_mb={:.2} writable_resident_mb={:.2}",
                        variant.name(),
                        fp as f64 / (1024.0 * 1024.0),
                        peak_bytes.unwrap_or(0) as f64 / (1024.0 * 1024.0),
                        writable_res_bytes.unwrap_or(0) as f64 / (1024.0 * 1024.0)
                    );
                    return;
                }
            }
        }
    }

    #[cfg(target_os = "windows")]
    {
        let ps_cmd = format!("(Get-Process -Id {pid}).WorkingSet64");
        if let Ok(out) = std::process::Command::new("powershell")
            .args(["-NoProfile", "-Command", &ps_cmd])
            .output()
        {
            if out.status.success() {
                if let Ok(bytes) = String::from_utf8_lossy(&out.stdout).trim().parse::<u64>() {
                    println!(
                        "BENCH memory scope={scope} total={total} variant={} method=powershell_workingset64 rss_bytes={bytes} rss_mb={:.2}",
                        variant.name(),
                        bytes as f64 / (1024.0 * 1024.0)
                    );
                    return;
                }
            }
        }
    }

    println!(
        "BENCH memory scope={scope} total={total} variant={} method=unavailable",
        variant.name()
    );
}

fn require_empty_bench_dir() -> PathBuf {
    let raw = std::env::var("PM_BENCH_DIR")
        .expect("PM_BENCH_DIR must be set for generator tests (refusing to run without it)");
    let trimmed = raw.trim();
    assert!(!trimmed.is_empty(), "PM_BENCH_DIR must not be empty");
    let dir = PathBuf::from(trimmed);
    if dir.exists() {
        assert!(
            dir.is_dir(),
            "PM_BENCH_DIR exists and is not a directory: {}",
            dir.display()
        );
        let mut entries = std::fs::read_dir(&dir).expect("read PM_BENCH_DIR");
        assert!(
            entries.next().is_none(),
            "PM_BENCH_DIR exists and is not empty ({}); refusing to overwrite",
            dir.display()
        );
    } else {
        std::fs::create_dir_all(&dir).expect("create PM_BENCH_DIR");
    }
    dir
}

/// Renders a 64x64 RGB image whose background hue and 8x8 binary bit-blocks
/// uniquely and visibly identify `index` (no text rendering needed).
fn render_distinct_64x64_rgb(index: usize) -> Vec<u8> {
    const W: usize = 64;
    const H: usize = 64;
    let mut rgb = vec![0u8; W * H * 3];

    let hash = (index as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15);
    let bg_r = ((hash >> 8) as u8 & 0x7F).saturating_add(40);
    let bg_g = ((hash >> 24) as u8 & 0x7F).saturating_add(40);
    let bg_b = ((hash >> 40) as u8 & 0x7F).saturating_add(40);

    // Contrasting foreground color for bit cells
    let fg_r = 255u8.saturating_sub(bg_r);
    let fg_g = 255u8.saturating_sub(bg_g);
    let fg_b = 255u8.saturating_sub(bg_b);

    for y in 0..H {
        for x in 0..W {
            let off = (y * W + x) * 3;
            let mut r = bg_r;
            let mut g = bg_g;
            let mut b = bg_b;

            // 6x6 grid of 8x8px cells inside a 8px border encoding 24 bits + parity
            if (8..56).contains(&x) && (8..56).contains(&y) {
                let cx = (x - 8) / 8;
                let cy = (y - 8) / 8;
                let lx = (x - 8) % 8;
                let ly = (y - 8) % 8;
                if (1..7).contains(&lx) && (1..7).contains(&ly) {
                    let bit_idx = cy * 6 + cx;
                    let is_set = if bit_idx < 32 {
                        ((index as u32) >> bit_idx) & 1 == 1
                    } else {
                        ((hash >> (bit_idx - 32)) & 1) == 1
                    };
                    if is_set {
                        r = fg_r;
                        g = fg_g;
                        b = fg_b;
                    }
                }
            }

            rgb[off] = r;
            rgb[off + 1] = g;
            rgb[off + 2] = b;
        }
    }

    rgb
}

/// Renders a 4000x3000 RGB image with smooth gradients and moderate pseudo-random
/// texture so JPEG compression at Q=85 yields a realistic 2–6 MB photo-like file.
fn render_large_photo_like_rgb(seed_index: usize) -> Vec<u8> {
    const W: usize = 4000;
    const H: usize = 3000;
    let mut rgb = vec![0u8; W * H * 3];
    let mut state = (seed_index as u64 + 1).wrapping_mul(0xD134_2543_DE82_EF95);
    let phase_x = ((seed_index % 7) as i32) * 3;
    let phase_y = ((seed_index % 5) as i32) * 5;

    for y in 0..H {
        let grad_y = ((y * 220) / H) as i32;
        let band_y = (((y / 24) + phase_y as usize) % 24) as i32;
        for x in 0..W {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;

            let grad_x = ((x * 220) / W) as i32;
            let soft_wave = ((((x / 16) as i32 + phase_x) * (y / 16) as i32) % 32) - 16;
            // Moderate noise (+/- 15) over smooth gradient + low-frequency structure
            let n0 = ((state & 0x1F) as i32) - 15;
            let n1 = (((state >> 6) & 0x1F) as i32) - 15;
            let n2 = (((state >> 12) & 0x1F) as i32) - 15;

            let off = (y * W + x) * 3;
            rgb[off] = (grad_x + soft_wave + n0).clamp(0, 255) as u8;
            rgb[off + 1] = (grad_y + band_y + n1).clamp(0, 255) as u8;
            rgb[off + 2] = (((grad_x + grad_y) / 2) + n2).clamp(0, 255) as u8;
        }
    }

    rgb
}

fn collect_large_jpegs_from_dir(dir: &Path) -> Vec<PathBuf> {
    let mut paths: Vec<PathBuf> = std::fs::read_dir(dir)
        .expect("read PM_BENCH_DIR")
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.extension().and_then(|e| e.to_str()).is_some_and(|e| {
                    e.eq_ignore_ascii_case("jpg") || e.eq_ignore_ascii_case("jpeg")
                })
        })
        .collect();
    paths.sort();
    paths
}

fn percentile_ms(sorted: &[f64], p: f64) -> f64 {
    if sorted.is_empty() {
        return 0.0;
    }
    let idx = ((sorted.len() as f64 - 1.0) * p).round() as usize;
    sorted[idx.min(sorted.len() - 1)]
}

#[test]
#[ignore = "Synthetic catalogue file generator (TASK-2B A1 a); requires PM_BENCH_DIR"]
fn bench_generate_catalogue_files() {
    let out_dir = require_empty_bench_dir();
    let count: usize = std::env::var("PM_BENCH_COUNT")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(10_000);
    assert!(count > 0, "PM_BENCH_COUNT must be > 0");

    let processor = VipsImageProcessor::new().expect("VipsImageProcessor::new");

    // Pre-create YYYY/MM directories across 10 years (2016..=2025)
    for year in 2016..=2025 {
        for month in 1..=12 {
            let sub = out_dir
                .join(format!("{year:04}"))
                .join(format!("{month:02}"));
            std::fs::create_dir_all(&sub).expect("create YYYY/MM dir");
        }
    }

    // 2016-01-01T00:00:00Z in seconds
    const BASE_EPOCH_SECS: u64 = 1_451_606_400;
    const TEN_YEARS_SECS: u64 = 10 * 365 * 24 * 3600;
    let total_groups = (count / 25).max(1);
    let step_secs = (TEN_YEARS_SECS / total_groups as u64).max(1);

    let started = Instant::now();
    let mut total_bytes: u64 = 0;

    for i in 0..count {
        let bucket = (i * 120) / count;
        let year = 2016 + (bucket / 12);
        let month = 1 + (bucket % 12);
        let file_path = out_dir
            .join(format!("{year:04}"))
            .join(format!("{month:02}"))
            .join(format!("IMG_{i:06}.jpg"));

        let rgb = render_distinct_64x64_rgb(i);
        processor
            .write_rgb_jpeg(&rgb, 64, 64, &file_path, 80)
            .expect("write synthetic jpeg");

        // Deliberate mtime ties: every 25 sequential files share the exact same modified time.
        let group = (i / 25) as u64;
        let mtime = UNIX_EPOCH + Duration::from_secs(BASE_EPOCH_SECS + group * step_secs);
        let f = std::fs::OpenOptions::new()
            .write(true)
            .open(&file_path)
            .expect("open for set_modified");
        f.set_modified(mtime).expect("set_modified");
        total_bytes += f.metadata().expect("metadata").len();

        if (i + 1) % 10_000 == 0 {
            println!("generated {}/{count} files...", i + 1);
        }
    }

    let elapsed = started.elapsed().as_secs_f64();
    println!("BENCH generated files={count} bytes={total_bytes} seconds={elapsed:.2}");
}

#[test]
#[ignore = "Realistic 4000x3000 JPEG generator (TASK-2B A1 a, amendment 35); requires PM_BENCH_DIR"]
fn bench_generate_large_jpegs() {
    let out_dir = require_empty_bench_dir();
    let processor = VipsImageProcessor::new().expect("VipsImageProcessor::new");
    let started = Instant::now();
    let mut total_bytes: u64 = 0;
    let mut min_bytes: u64 = u64::MAX;
    let mut max_bytes: u64 = 0;

    for i in 0..24usize {
        let file_path = out_dir.join(format!("large_{i:02}.jpg"));
        let rgb = render_large_photo_like_rgb(i);
        processor
            .write_rgb_jpeg(&rgb, 4000, 3000, &file_path, 85)
            .expect("write 4000x3000 jpeg");

        let size = std::fs::metadata(&file_path).expect("metadata").len();
        assert!(
            size >= 2_000_000,
            "large JPEG {} is too small ({size} bytes < 2 MB)",
            file_path.display()
        );
        assert!(
            size <= 6_000_000,
            "large JPEG {} is too large ({size} bytes > 6 MB)",
            file_path.display()
        );
        total_bytes += size;
        min_bytes = min_bytes.min(size);
        max_bytes = max_bytes.max(size);
    }

    let elapsed = started.elapsed().as_secs_f64();
    println!(
        "BENCH generated_large files=24 bytes={total_bytes} min_file_bytes={min_bytes} max_file_bytes={max_bytes} seconds={elapsed:.2}"
    );
}

async fn run_list_pages_bench_for_size(total: usize, variant: SqliteBenchVariant) {
    let temp = tempdir().expect("tempdir");
    let db_path = temp.path().join(format!("bench_{total}.db"));
    let setup_pool = init_bench_pool(&db_path, SqliteBenchVariant::Default).await;

    sqlx::query(
        "INSERT INTO library_roots (
           id, label, path_display, path_native, status,
           follow_symlinks, include_hidden, created_at_ms, updated_at_ms
         ) VALUES ('r1', 'Bench Root', '/bench', X'2f62656e6368', 'active', 0, 0, 1000, 1000);",
    )
    .execute(&setup_pool)
    .await
    .expect("insert root");

    sqlx::query(
        "INSERT INTO folders (
           id, root_id, parent_id, name, rel_path_display, rel_path_native, path_key, status
         ) VALUES ('froot1', 'r1', NULL, '', '', X'', X'', 'present');",
    )
    .execute(&setup_pool)
    .await
    .expect("insert root folder");

    let mut tx = setup_pool.begin().await.expect("begin insert");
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
    tx.commit().await.expect("commit rows");
    setup_pool.close().await;

    let mid = total / 2;
    let end = total - 200;
    let mid_mtime = ((total - mid) / 50) as i64 * 1000;
    let mid_fid = format!("f_{:06}", total - mid);
    let mid_cursor = encode_cursor(&AssetListCursor {
        modified_at_ms: mid_mtime,
        file_id: mid_fid.clone(),
    });

    // Print variant pragma header & EXPLAIN QUERY PLAN once per size
    let plan_pool = init_bench_pool(&db_path, variant).await;
    print_sqlite_variant_header(&plan_pool, variant).await;
    let mut conn = plan_pool.acquire().await.expect("acquire");
    let count_sql = if variant == SqliteBenchVariant::NoJoin {
        count_assets_nojoin_sql()
    } else {
        count_assets_query_sql(false)
    };
    let count_label = if variant == SqliteBenchVariant::NoJoin {
        "count_assets_nojoin"
    } else {
        "count_assets"
    };
    for (label, sql, bind_kind) in [
        ("first_page", list_assets_query_sql(false, false, false), 1),
        ("keyset_deep", list_assets_query_sql(false, true, false), 2),
        (
            "offset_window",
            list_assets_query_sql(false, false, true),
            3,
        ),
        (count_label, count_sql, 0),
    ] {
        let explain_sql = format!("EXPLAIN QUERY PLAN {sql}");
        let rows = match bind_kind {
            0 => sqlx::query(&explain_sql).fetch_all(&mut *conn).await,
            1 => {
                sqlx::query(&explain_sql)
                    .bind(200i64)
                    .fetch_all(&mut *conn)
                    .await
            }
            2 => {
                sqlx::query(&explain_sql)
                    .bind(mid_mtime)
                    .bind(&mid_fid)
                    .bind(200i64)
                    .fetch_all(&mut *conn)
                    .await
            }
            _ => {
                sqlx::query(&explain_sql)
                    .bind(200i64)
                    .bind(end as i64)
                    .fetch_all(&mut *conn)
                    .await
            }
        }
        .expect("explain");
        for r in rows {
            let detail: String = r.try_get("detail").unwrap_or_default();
            println!("BENCH plan total={total} shape={label} detail=\"{detail}\"");
        }
    }
    drop(conn);
    plan_pool.close().await;

    #[derive(Clone, Copy)]
    enum ListOp {
        FirstPage,
        KeysetMid,
        Offset0,
        OffsetMid,
        OffsetEnd,
        CountAssets,
    }

    let forward_ops = [
        ListOp::FirstPage,
        ListOp::KeysetMid,
        ListOp::Offset0,
        ListOp::OffsetMid,
        ListOp::OffsetEnd,
        ListOp::CountAssets,
    ];
    let reverse_ops = [
        ListOp::CountAssets,
        ListOp::OffsetEnd,
        ListOp::OffsetMid,
        ListOp::Offset0,
        ListOp::KeysetMid,
        ListOp::FirstPage,
    ];

    for (run_idx, reverse) in [(1usize, false), (2, false), (3, false), (4, true)] {
        let pool = init_bench_pool(&db_path, variant).await;
        let ops = if reverse { &reverse_ops } else { &forward_ops };
        let order_label = if reverse { "reverse" } else { "forward" };

        let mut first_ms = Vec::with_capacity(50);
        let mut keyset_ms = Vec::with_capacity(50);
        let mut off0_ms = Vec::with_capacity(50);
        let mut off_mid_ms = Vec::with_capacity(50);
        let mut off_end_ms = Vec::with_capacity(50);
        let mut count_ms = Vec::with_capacity(50);

        for _ in 0..50 {
            for op in ops {
                match op {
                    ListOp::FirstPage => {
                        let t = Instant::now();
                        let res = list_assets_impl(
                            &pool,
                            ListAssetsRequestDto {
                                limit: Some(200),
                                ..Default::default()
                            },
                        )
                        .await
                        .expect("first_page");
                        assert_eq!(res.items.len(), 200);
                        first_ms.push(t.elapsed().as_secs_f64() * 1000.0);
                    }
                    ListOp::KeysetMid => {
                        let t = Instant::now();
                        let res = list_assets_impl(
                            &pool,
                            ListAssetsRequestDto {
                                cursor: Some(mid_cursor.clone()),
                                limit: Some(200),
                                ..Default::default()
                            },
                        )
                        .await
                        .expect("keyset_mid");
                        assert_eq!(res.items.len(), 200);
                        keyset_ms.push(t.elapsed().as_secs_f64() * 1000.0);
                    }
                    ListOp::Offset0 => {
                        let t = Instant::now();
                        let res = list_assets_impl(
                            &pool,
                            ListAssetsRequestDto {
                                offset: Some(0),
                                limit: Some(200),
                                ..Default::default()
                            },
                        )
                        .await
                        .expect("offset_0");
                        assert_eq!(res.items.len(), 200);
                        off0_ms.push(t.elapsed().as_secs_f64() * 1000.0);
                    }
                    ListOp::OffsetMid => {
                        let t = Instant::now();
                        let res = list_assets_impl(
                            &pool,
                            ListAssetsRequestDto {
                                offset: Some(mid as i64),
                                limit: Some(200),
                                ..Default::default()
                            },
                        )
                        .await
                        .expect("offset_mid");
                        assert_eq!(res.items.len(), 200);
                        off_mid_ms.push(t.elapsed().as_secs_f64() * 1000.0);
                    }
                    ListOp::OffsetEnd => {
                        let t = Instant::now();
                        let res = list_assets_impl(
                            &pool,
                            ListAssetsRequestDto {
                                offset: Some(end as i64),
                                limit: Some(200),
                                ..Default::default()
                            },
                        )
                        .await
                        .expect("offset_end");
                        assert_eq!(res.items.len(), 200);
                        off_end_ms.push(t.elapsed().as_secs_f64() * 1000.0);
                    }
                    ListOp::CountAssets => {
                        let t = Instant::now();
                        let cnt = if variant == SqliteBenchVariant::NoJoin {
                            sqlx::query_scalar::<_, i64>(count_assets_nojoin_sql())
                                .fetch_one(&pool)
                                .await
                                .expect("count_assets_nojoin")
                        } else {
                            count_assets_impl(&pool, AssetFilterDto::default())
                                .await
                                .expect("count_assets")
                        };
                        assert_eq!(cnt, total as i64);
                        count_ms.push(t.elapsed().as_secs_f64() * 1000.0);
                    }
                }
            }
        }

        for (name, mut samples) in [
            ("first_page".to_string(), first_ms),
            (format!("keyset_{mid}"), keyset_ms),
            ("offset_0".to_string(), off0_ms),
            (format!("offset_{mid}"), off_mid_ms),
            (format!("offset_{end}"), off_end_ms),
            (count_label.to_string(), count_ms),
        ] {
            samples.sort_by(|a, b| a.total_cmp(b));
            println!(
                "BENCH list_pages variant={} total={total} run={run_idx} order={order_label} op={name} calls=50 p50_ms={:.3} p95_ms={:.3}",
                variant.name(),
                percentile_ms(&samples, 0.50),
                percentile_ms(&samples, 0.95)
            );
        }

        if run_idx == 4 {
            print_process_rss("list_pages", total, variant);
        }
        pool.close().await;
    }
}

#[tokio::test]
#[ignore = "SQLite pagination & count benchmark (TASK-2B A1 b, amendment 36 A)"]
async fn bench_list_pages() {
    let variant = SqliteBenchVariant::from_env();
    run_list_pages_bench_for_size(10_000, variant).await;
    run_list_pages_bench_for_size(100_000, variant).await;
}

pub fn run_thumbnail_throughput_with_workers(
    processor: &dyn ImageProcessor,
    inputs: &[PathBuf],
    workers: usize,
    mutex_mode: &str,
) {
    let out_dir = tempdir().expect("tempdir for outputs");
    let mut jobs = Vec::with_capacity(inputs.len() * 3);
    for rep in 0..3 {
        for (idx, path) in inputs.iter().enumerate() {
            jobs.push((
                path.clone(),
                out_dir.path().join(format!("out_r{rep}_{idx}.webp")),
            ));
        }
    }
    let total_files = jobs.len();
    let next_idx = AtomicUsize::new(0);
    let opts = ThumbnailGenOptions {
        max_edge: 256,
        quality: 80,
    };

    let started = Instant::now();
    std::thread::scope(|s| {
        for _ in 0..workers {
            s.spawn(|| loop {
                let i = next_idx.fetch_add(1, Ordering::Relaxed);
                if i >= jobs.len() {
                    break;
                }
                let (ref src, ref dst) = jobs[i];
                processor
                    .generate_derivative_atomic(src, dst, opts)
                    .expect("generate benchmark thumb");
            });
        }
    });
    let elapsed = started.elapsed().as_secs_f64();
    let per_sec = if elapsed > 0.0 {
        total_files as f64 / elapsed
    } else {
        0.0
    };
    println!(
        "BENCH thumb_grid workers={workers} mutex={mutex_mode} files={total_files} seconds={elapsed:.3} per_second={per_sec:.2} (spec_s15_target=50/s_not_claimed)"
    );
}

#[test]
#[ignore = "Thumbnail generation throughput benchmark (TASK-2B A1 b, A2 k)"]
fn bench_thumbnail_throughput() {
    let processor = VipsImageProcessor::new().expect("VipsImageProcessor::new");
    let _temp_holder;
    let inputs = if let Ok(dir) = std::env::var("PM_BENCH_DIR") {
        let p = PathBuf::from(dir);
        let found = collect_large_jpegs_from_dir(&p);
        assert!(
            found.len() >= 24,
            "PM_BENCH_DIR must contain at least 24 JPEGs (found {})",
            found.len()
        );
        found.into_iter().take(24).collect::<Vec<_>>()
    } else {
        let dir = tempdir().expect("tempdir for large jpegs");
        let mut generated = Vec::with_capacity(24);
        for i in 0..24usize {
            let p = dir.path().join(format!("large_{i:02}.jpg"));
            let rgb = render_large_photo_like_rgb(i);
            processor
                .write_rgb_jpeg(&rgb, 4000, 3000, &p, 85)
                .expect("write 4000x3000 jpeg");
            generated.push(p);
        }
        _temp_holder = dir;
        generated
    };

    let v0_processor = VipsImageProcessor::with_mutex_mode(false).expect("VipsImageProcessor V0");
    for workers in [1usize, 2, 4] {
        run_thumbnail_throughput_with_workers(&v0_processor, &inputs, workers, "V0");
    }
    let v1_processor = VipsImageProcessor::with_mutex_mode(true).expect("VipsImageProcessor V1");
    for workers in [1usize, 2, 4] {
        run_thumbnail_throughput_with_workers(&v1_processor, &inputs, workers, "V1");
    }
}

#[tokio::test]
#[ignore = "Folder filter G2 small folder and G3 huge folder benchmark (TASK-2B C t, amendment 36 A)"]
async fn bench_folder_pages() {
    let variant = SqliteBenchVariant::from_env();
    let temp = tempdir().expect("tempdir");
    let db_path = temp.path().join("bench_folders.db");
    let setup_pool = init_bench_pool(&db_path, SqliteBenchVariant::Default).await;

    sqlx::query(
        "INSERT INTO library_roots (
           id, label, path_display, path_native, status,
           follow_symlinks, include_hidden, created_at_ms, updated_at_ms
         ) VALUES ('r1', 'FolderBench', '/bench', X'2f62656e6368', 'active', 0, 0, 1000, 1000);",
    )
    .execute(&setup_pool)
    .await
    .expect("insert root");

    sqlx::query(
        "INSERT INTO folders (
           id, root_id, parent_id, name, rel_path_display, rel_path_native, path_key, status
         ) VALUES ('f_huge', 'r1', NULL, '', '', X'', X'', 'present'),
                  ('f_small', 'r1', 'f_huge', 'small', 'small', X'73', X'73', 'present');",
    )
    .execute(&setup_pool)
    .await
    .expect("insert folders");

    let total = 100_000usize;
    let small_count = 150usize;
    let mut tx = setup_pool.begin().await.expect("begin");
    for i in 0..total {
        let fid = format!("f_{i:06}");
        let aid = format!("a_{i:06}");
        let name = format!("img_{i:06}.jpg");
        let key = i.to_be_bytes();
        let mtime = (i / 50) as i64 * 1000;
        let folder_id = if i < small_count { "f_small" } else { "f_huge" };
        sqlx::query(
            "INSERT INTO files (
               id, root_id, folder_id, name, extension, rel_path_display, rel_path_native, path_key,
               size_bytes, modified_at_ms, status, created_in_catalog_at_ms, updated_at_ms
             ) VALUES (?, 'r1', ?, ?, 'jpg', ?, ?, ?, 1024, ?, 'present', 1000, 1000);",
        )
        .bind(&fid)
        .bind(folder_id)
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
    tx.commit().await.expect("commit");
    setup_pool.close().await;

    let plan_pool = init_bench_pool(&db_path, variant).await;
    print_sqlite_variant_header(&plan_pool, variant).await;
    let mut conn = plan_pool.acquire().await.expect("acquire");
    let folder_count_sql = if variant == SqliteBenchVariant::NoJoin {
        count_assets_folder_nojoin_sql()
    } else {
        count_assets_folder_query_sql()
    };
    let folder_count_plan_label = if variant == SqliteBenchVariant::NoJoin {
        "G3_count_folder_nojoin"
    } else {
        "G3_count_folder"
    };
    let folder_count_op_label = if variant == SqliteBenchVariant::NoJoin {
        "g3_huge_count_nojoin"
    } else {
        "g3_huge_count"
    };
    for (label, sql, has_offset) in [
        (
            "G2_small_direct",
            list_assets_folder_query_sql(FolderQueryShape::DirectFolder, false, true),
            true,
        ),
        (
            "G2_small_subtree",
            list_assets_folder_query_sql(FolderQueryShape::SmallSubtree, false, true),
            true,
        ),
        (
            "G3_huge_subtree",
            list_assets_folder_query_sql(FolderQueryShape::HugeSubtree, false, true),
            true,
        ),
        (folder_count_plan_label, folder_count_sql, false),
    ] {
        let plan_sql = format!("EXPLAIN QUERY PLAN {sql}");
        let mut q = sqlx::query(&plan_sql).bind("f_small");
        if has_offset {
            q = q.bind(200i64).bind(0i64);
        }
        let rows = q.fetch_all(&mut *conn).await.expect("explain");
        for r in rows {
            let detail: String = r.try_get("detail").unwrap_or_default();
            println!("BENCH folder_plan shape={label} detail=\"{detail}\"");
        }
    }
    drop(conn);
    plan_pool.close().await;

    #[derive(Clone, Copy)]
    enum FolderOp {
        G2SmallFirst,
        G3HugeFirst,
        G3HugeOff50k,
        G3HugeCount,
    }

    let forward_ops = [
        FolderOp::G2SmallFirst,
        FolderOp::G3HugeFirst,
        FolderOp::G3HugeOff50k,
        FolderOp::G3HugeCount,
    ];
    let reverse_ops = [
        FolderOp::G3HugeCount,
        FolderOp::G3HugeOff50k,
        FolderOp::G3HugeFirst,
        FolderOp::G2SmallFirst,
    ];

    for (run_idx, reverse) in [(1usize, false), (2, false), (3, false), (4, true)] {
        let pool = init_bench_pool(&db_path, variant).await;
        let ops = if reverse { &reverse_ops } else { &forward_ops };
        let order_label = if reverse { "reverse" } else { "forward" };

        let mut g2_first_ms = Vec::with_capacity(50);
        let mut g3_first_ms = Vec::with_capacity(50);
        let mut g3_off50k_ms = Vec::with_capacity(50);
        let mut g3_count_ms = Vec::with_capacity(50);

        for _ in 0..50 {
            for op in ops {
                match op {
                    FolderOp::G2SmallFirst => {
                        let t = Instant::now();
                        let res = list_assets_impl(
                            &pool,
                            ListAssetsRequestDto {
                                folder_id: Some("f_small".to_string()),
                                offset: Some(0),
                                limit: Some(200),
                                ..Default::default()
                            },
                        )
                        .await
                        .expect("g2 first");
                        assert_eq!(res.items.len(), small_count);
                        g2_first_ms.push(t.elapsed().as_secs_f64() * 1000.0);
                    }
                    FolderOp::G3HugeFirst => {
                        let t = Instant::now();
                        let res = list_assets_impl(
                            &pool,
                            ListAssetsRequestDto {
                                folder_id: Some("f_huge".to_string()),
                                offset: Some(0),
                                limit: Some(200),
                                ..Default::default()
                            },
                        )
                        .await
                        .expect("g3 first");
                        assert_eq!(res.items.len(), 200);
                        g3_first_ms.push(t.elapsed().as_secs_f64() * 1000.0);
                    }
                    FolderOp::G3HugeOff50k => {
                        let t = Instant::now();
                        let res = list_assets_impl(
                            &pool,
                            ListAssetsRequestDto {
                                folder_id: Some("f_huge".to_string()),
                                offset: Some(50_000),
                                limit: Some(200),
                                ..Default::default()
                            },
                        )
                        .await
                        .expect("g3 off50k");
                        assert_eq!(res.items.len(), 200);
                        g3_off50k_ms.push(t.elapsed().as_secs_f64() * 1000.0);
                    }
                    FolderOp::G3HugeCount => {
                        let t = Instant::now();
                        let cnt = if variant == SqliteBenchVariant::NoJoin {
                            sqlx::query_scalar::<_, i64>(count_assets_folder_nojoin_sql())
                                .bind("f_huge")
                                .fetch_one(&pool)
                                .await
                                .expect("g3 count nojoin")
                        } else {
                            count_assets_impl(
                                &pool,
                                AssetFilterDto {
                                    root_id: None,
                                    folder_id: Some("f_huge".to_string()),
                                    ..Default::default()
                                },
                            )
                            .await
                            .expect("g3 count")
                        };
                        assert_eq!(cnt, total as i64);
                        g3_count_ms.push(t.elapsed().as_secs_f64() * 1000.0);
                    }
                }
            }
        }

        for (op, mut samples) in [
            ("g2_small_first_page", g2_first_ms),
            ("g3_huge_first_page", g3_first_ms),
            ("g3_huge_offset_50000", g3_off50k_ms),
            (folder_count_op_label, g3_count_ms),
        ] {
            samples.sort_by(|a, b| a.total_cmp(b));
            println!(
                "BENCH folder_pages variant={} run={run_idx} order={order_label} op={op} calls=50 p50_ms={:.3} p95_ms={:.3}",
                variant.name(),
                percentile_ms(&samples, 0.50),
                percentile_ms(&samples, 0.95)
            );
        }

        if run_idx == 4 {
            print_process_rss("folder_pages", total, variant);
        }
        pool.close().await;
    }
}

#[tokio::test]
async fn bench_sqlite_variant_pragmas_apply_to_pool_connections() {
    let temp = tempdir().expect("tempdir");
    for (variant, expected_cache) in [
        (SqliteBenchVariant::Cache64, -65536i64),
        (SqliteBenchVariant::Cache256, -262144i64),
    ] {
        let db_path = temp.path().join(format!("{}.db", variant.name()));
        let pool = init_bench_pool(&db_path, variant).await;
        // Acquire 5 connections concurrently to confirm pragmas hold for every pool connection.
        let mut conns = Vec::with_capacity(5);
        for _ in 0..5 {
            conns.push(pool.acquire().await.expect("acquire"));
        }
        for mut c in conns {
            let (cache_size,): (i64,) = sqlx::query_as("PRAGMA cache_size;")
                .fetch_one(&mut *c)
                .await
                .expect("PRAGMA cache_size");
            assert_eq!(cache_size, expected_cache);
        }
        pool.close().await;
    }

    let mmap_db = temp.path().join("mmap256.db");
    let mmap_pool = init_bench_pool(&mmap_db, SqliteBenchVariant::Mmap256).await;
    let mut conn = mmap_pool.acquire().await.expect("acquire");
    let (mmap_size,): (i64,) = sqlx::query_as("PRAGMA mmap_size;")
        .fetch_one(&mut *conn)
        .await
        .expect("PRAGMA mmap_size");
    assert_eq!(mmap_size, 268_435_456);
    drop(conn);
    mmap_pool.close().await;
}

#[tokio::test]
#[ignore = "ExifTool batch size throughput benchmark (TASK-3A A2); optional PM_BENCH_DIR"]
async fn bench_exiftool_batch_sizes() {
    let adapter = crate::metadata::ExifToolAdapter::new().expect("ExifTool must be available");
    let _temp_holder;
    let mut files: Vec<PathBuf> = if let Ok(dir) = std::env::var("PM_BENCH_DIR") {
        let mut found = Vec::new();
        for entry in walkdir::WalkDir::new(&dir).into_iter().flatten() {
            if entry.file_type().is_file() {
                if let Some(ext) = entry.path().extension().and_then(|e| e.to_str()) {
                    if ext.eq_ignore_ascii_case("jpg") || ext.eq_ignore_ascii_case("jpeg") {
                        found.push(entry.path().to_path_buf());
                    }
                }
            }
        }
        found.sort();
        assert!(
            found.len() >= 100,
            "PM_BENCH_DIR must contain at least 100 JPEGs (found {})",
            found.len()
        );
        found.into_iter().take(200).collect()
    } else {
        let dir = tempdir().expect("tempdir");
        let processor = VipsImageProcessor::new().expect("VipsImageProcessor");
        let mut generated = Vec::with_capacity(200);
        for i in 0..200usize {
            let p = dir.path().join(format!("IMG_{i:06}.jpg"));
            let rgb = render_distinct_64x64_rgb(i);
            processor
                .write_rgb_jpeg(&rgb, 64, 64, &p, 80)
                .expect("write jpeg");
            generated.push(p);
        }
        _temp_holder = dir;
        generated
    };

    if files.len() > 200 {
        files.truncate(200);
    }
    let total_files = files.len();

    for size in [1usize, 10, 25, 50, 100] {
        let started = Instant::now();
        let mut processed = 0usize;
        for chunk in files.chunks(size) {
            let items = adapter
                .extract_metadata_batch(chunk, None, None)
                .await
                .expect("batch extraction");
            assert_eq!(items.len(), chunk.len());
            processed += items.len();
        }
        let secs = started.elapsed().as_secs_f64();
        let per_sec = processed as f64 / secs.max(0.0001);
        println!(
            "BENCH exiftool_batch size={size} files={total_files} seconds={secs:.3} per_second={per_sec:.2}"
        );
    }
}

#[tokio::test]
#[ignore = "Metadata queue query plan & 100k timing benchmark (TASK-3A A3, A7)"]
async fn bench_metadata_queue_query() {
    let temp = tempdir().expect("tempdir");
    let db_path = temp.path().join("bench_meta_queue.db");
    let setup_pool = init_bench_pool(&db_path, SqliteBenchVariant::Mmap256).await;

    sqlx::query(
        "INSERT INTO library_roots (
           id, label, path_display, path_native, status,
           follow_symlinks, include_hidden, created_at_ms, updated_at_ms
         ) VALUES ('r1', 'Bench', '/bench', X'2f62656e6368', 'active', 0, 0, 1000, 1000);",
    )
    .execute(&setup_pool)
    .await
    .expect("insert root");

    sqlx::query(
        "INSERT INTO folders (
           id, root_id, parent_id, name, rel_path_display, rel_path_native, path_key, status
         ) VALUES ('f_root', 'r1', NULL, '', '', X'', X'', 'present');",
    )
    .execute(&setup_pool)
    .await
    .expect("insert root folder");

    let total: i64 = 100_000;
    sqlx::query(
        "WITH RECURSIVE cnt(x) AS (
           SELECT 0
           UNION ALL
           SELECT x + 1 FROM cnt WHERE x + 1 < ?
         )
         INSERT INTO files (
           id, root_id, folder_id, name, extension, rel_path_display, rel_path_native, path_key,
           size_bytes, modified_at_ms, status, created_in_catalog_at_ms, updated_at_ms
         )
         SELECT printf('f_%06d', x), 'r1', 'f_root', printf('IMG_%06d.jpg', x), 'jpg',
                printf('IMG_%06d.jpg', x), CAST(printf('IMG_%06d.jpg', x) AS BLOB),
                CAST(printf('IMG_%06d.jpg', x) AS BLOB), 1024, 1700000000000 + (x / 25) * 1000,
                'present', 1000, 1000
         FROM cnt;",
    )
    .bind(total)
    .execute(&setup_pool)
    .await
    .expect("insert 100k files");

    sqlx::query(
        "WITH RECURSIVE cnt(x) AS (
           SELECT 0
           UNION ALL
           SELECT x + 1 FROM cnt WHERE x + 1 < ?
         )
         INSERT INTO assets (
           id, kind, primary_file_id, format, is_favorite, status,
           created_in_catalog_at_ms, updated_at_ms
         )
         SELECT printf('a_%06d', x), 'image', printf('f_%06d', x), 'jpeg', 0, 'present', 1000, 1000
         FROM cnt;",
    )
    .bind(total)
    .execute(&setup_pool)
    .await
    .expect("insert 100k assets");

    // 1. Mark all 100k assets done in asset_metadata
    sqlx::query(
        "INSERT INTO asset_metadata (
           asset_id, extraction_status, error_code, metadata_version, extracted_at_ms,
           source_size_bytes, source_modified_at_ms, source_name, caption, truncated
         )
         SELECT a.id, 'success', NULL, ?, 2000, f.size_bytes, f.modified_at_ms, f.name, NULL, 0
         FROM assets a
         JOIN files f ON a.primary_file_id = f.id;",
    )
    .bind(crate::metadata::METADATA_VERSION)
    .execute(&setup_pool)
    .await
    .expect("mark all 100k done");
    setup_pool.close().await;

    let pool = init_bench_pool(&db_path, SqliteBenchVariant::Mmap256).await;
    let root_id = crate::domain::RootId::from("r1");

    // Print EXPLAIN QUERY PLAN for both queries
    {
        let mut conn = pool.acquire().await.expect("acquire");
        let batch_plan: Vec<(i64, i64, i64, String)> = sqlx::query_as(&format!(
            "EXPLAIN QUERY PLAN {}",
            crate::database::select_metadata_queue_batch_sql(false)
        ))
        .bind("r1")
        .bind(crate::metadata::METADATA_VERSION)
        .bind(crate::metadata::METADATA_BATCH_SIZE as i64)
        .fetch_all(&mut *conn)
        .await
        .expect("plan batch");
        println!("PLAN select_metadata_queue_batch:");
        for (_, _, _, line) in &batch_plan {
            println!("  {line}");
        }

        let has_plan: Vec<(i64, i64, i64, String)> = sqlx::query_as(&format!(
            "EXPLAIN QUERY PLAN {}",
            crate::database::has_pending_metadata_sql()
        ))
        .bind("r1")
        .bind(crate::metadata::METADATA_VERSION)
        .fetch_all(&mut *conn)
        .await
        .expect("plan has");
        println!("PLAN has_pending_metadata_for_root:");
        for (_, _, _, line) in &has_plan {
            println!("  {line}");
        }
    }

    // Measure "nothing to do" (100k done)
    let mut nothing_ms = Vec::with_capacity(30);
    for _ in 0..30 {
        let t0 = Instant::now();
        let mut conn = pool.acquire().await.expect("acquire");
        let has_work = crate::database::has_pending_metadata_for_root(
            &mut conn,
            &root_id,
            crate::metadata::METADATA_VERSION,
        )
        .await
        .expect("has_pending");
        assert!(!has_work);
        nothing_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    nothing_ms.sort_by(|a, b| a.total_cmp(b));

    // Delete asset_metadata so 0 are done -> measure "first batch"
    sqlx::query("DELETE FROM asset_metadata;")
        .execute(&pool)
        .await
        .expect("clear asset_metadata");
    pool.close().await;

    let pool2 = init_bench_pool(&db_path, SqliteBenchVariant::Mmap256).await;
    let mut first_batch_ms = Vec::with_capacity(30);
    for _ in 0..30 {
        let t0 = Instant::now();
        let mut conn = pool2.acquire().await.expect("acquire");
        let batch = crate::database::select_metadata_queue_batch(
            &mut conn,
            &root_id,
            crate::metadata::METADATA_VERSION,
            None,
            crate::metadata::METADATA_BATCH_SIZE as i64,
        )
        .await
        .expect("first batch");
        assert_eq!(batch.len(), crate::metadata::METADATA_BATCH_SIZE);
        first_batch_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    first_batch_ms.sort_by(|a, b| a.total_cmp(b));

    // Measure get_background_status p50 at 100k while a fake task runs (no recount).
    let bg = crate::jobs::BackgroundCoordinator::new(
        pool2.clone(),
        std::sync::Arc::new(std::sync::Mutex::new(std::collections::HashSet::new())),
    );
    bg.set_running_counts_for_test("metadata", 12_300, 100_000);
    let mut status_ms = Vec::with_capacity(30);
    for _ in 0..30 {
        let t0 = Instant::now();
        let st = crate::commands::get_background_status_impl(&bg)
            .await
            .expect("status");
        assert_eq!(st.metadata.done, 12_300);
        status_ms.push(t0.elapsed().as_secs_f64() * 1000.0);
    }
    status_ms.sort_by(|a, b| a.total_cmp(b));

    println!(
        "BENCH metadata_queue_100k nothing_to_do_p50_ms={:.3} nothing_to_do_p95_ms={:.3} first_batch_p50_ms={:.3} first_batch_p95_ms={:.3} background_status_running_p50_ms={:.4}",
        nothing_ms[14],
        nothing_ms[28],
        first_batch_ms[14],
        first_batch_ms[28],
        status_ms[14],
    );
}

#[tokio::test]
#[ignore = "Diagnostic search shapes S1..S10 at 100k assets (3 repeats, 20s timeout per shape)"]
async fn diag_search_shapes() {
    run_search_shapes_impl(3, Some(20)).await;
}

#[tokio::test]
#[ignore = "Search & filter shapes S1..S10 at 100k assets benchmark (TASK-3A B6)"]
async fn bench_search_shapes() {
    run_search_shapes_impl(30, Some(20)).await;
}

async fn run_search_shapes_impl(repeats: usize, per_shape_timeout_secs: Option<u64>) {
    use crate::commands::{count_assets_impl, list_assets_impl, AssetQueryDto};
    use crate::database::search::{
        explain_list_query_plan, AssetQuery, BULK_INSERT_ASSETS_FTS_SELECT_SQL,
    };
    use std::io::Write;

    let temp = tempdir().expect("tempdir");
    let db_path = temp.path().join("bench_search_100k.db");
    let pool = init_bench_pool(&db_path, SqliteBenchVariant::Mmap256).await;

    sqlx::query(
        "INSERT INTO library_roots (
           id, label, path_display, path_native, status,
           follow_symlinks, include_hidden, created_at_ms, updated_at_ms
         ) VALUES ('r1', 'Bench', '/bench', X'2f62656e6368', 'active', 0, 0, 1000, 1000);",
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO folders (
           id, root_id, parent_id, name, rel_path_display, rel_path_native, path_key, status
         ) VALUES ('f_root', 'r1', NULL, '', '', X'', X'', 'present'),
                  ('f_huge', 'r1', 'f_root', 'Huge', 'Huge', X'48756765', X'48756765', 'present'),
                  ('f_sub', 'r1', 'f_huge', 'Sub', 'Huge/Sub', X'487567652f537562', X'487567652f537562', 'present');",
    )
    .execute(&pool)
    .await
    .unwrap();

    let total: i64 = 100_000;
    let base_date: i64 = 1_400_000_000_000;
    let one_year_ms: i64 = 31_536_000_000;

    sqlx::query(
        "WITH RECURSIVE cnt(x) AS (
           SELECT 0 UNION ALL SELECT x + 1 FROM cnt WHERE x + 1 < ?
         )
         INSERT INTO files (
           id, root_id, folder_id, name, extension, rel_path_display, rel_path_native, path_key,
           size_bytes, modified_at_ms, status, created_in_catalog_at_ms, updated_at_ms
         )
         SELECT printf('f_%06d', x), 'r1',
                CASE WHEN x % 10 < 8 THEN (CASE WHEN x % 2 = 0 THEN 'f_huge' ELSE 'f_sub' END) ELSE 'f_root' END,
                printf('IMG_%06d.jpg', x), 'jpg',
                printf('IMG_%06d.jpg', x), CAST(printf('IMG_%06d.jpg', x) AS BLOB),
                CAST(printf('IMG_%06d.jpg', x) AS BLOB),
                500_000 + (x % 50) * 100_000,
                1700000000000 + (x / 25) * 1000,
                'present', 1000, 1000
         FROM cnt;",
    )
    .bind(total)
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "WITH RECURSIVE cnt(x) AS (
           SELECT 0 UNION ALL SELECT x + 1 FROM cnt WHERE x + 1 < ?
         )
         INSERT INTO assets (
           id, kind, primary_file_id, format, width, height, orientation,
           date_taken_ms, camera_make, camera_model, lens_model,
           latitude, longitude, is_favorite, status,
           created_in_catalog_at_ms, updated_at_ms
         )
         SELECT printf('a_%06d', x), 'image', printf('f_%06d', x), 'jpeg',
                CASE WHEN x % 2 = 0 THEN 4000 ELSE 3000 END,
                CASE WHEN x % 2 = 0 THEN 3000 ELSE 4000 END,
                CASE WHEN x % 4 = 0 THEN 6 ELSE 1 END,
                ? + (x % 10) * ?,
                'Brand',
                CASE
                  WHEN x % 20 = 0 THEN 'CamRare5Pct'
                  ELSE printf('CamCommon_%d', (x % 7))
                END,
                printf('Lens_%d', x % 5),
                CASE WHEN x % 10 = 0 THEN 28.6139 ELSE NULL END,
                CASE WHEN x % 10 = 0 THEN 77.2090 ELSE NULL END,
                CASE WHEN x < 1000 THEN 1 ELSE 0 END,
                'present', 1000, 1000
         FROM cnt;",
    )
    .bind(total)
    .bind(base_date)
    .bind(one_year_ms)
    .execute(&pool)
    .await
    .unwrap();

    // Put rare keyword in caption for ~50 assets evenly spread across the timeline (2,000 apart).
    sqlx::query(
        "INSERT INTO asset_metadata (
           asset_id, extraction_status, error_code, metadata_version, extracted_at_ms,
           source_size_bytes, source_modified_at_ms, source_name, caption, truncated
         )
         SELECT a.id, 'success', NULL, 1, 2000, f.size_bytes, f.modified_at_ms, f.name,
                CASE WHEN (CAST(substr(a.id, 3) AS INTEGER) % 2000) = 0 THEN 'rarebeacon sunset' ELSE NULL END,
                0
         FROM assets a JOIN files f ON a.primary_file_id = f.id;",
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(BULK_INSERT_ASSETS_FTS_SELECT_SQL)
        .execute(&pool)
        .await
        .unwrap();

    let shapes: [(&str, AssetQueryDto); 10] = [
        (
            "S1_text_nearly_all",
            AssetQueryDto {
                text: Some("img".into()),
                ..Default::default()
            },
        ),
        (
            "S2_text_50",
            AssetQueryDto {
                text: Some("rarebeacon".into()),
                ..Default::default()
            },
        ),
        (
            "S3_one_year",
            AssetQueryDto {
                date_from: Some(base_date),
                date_to: Some(base_date + one_year_ms - 1),
                ..Default::default()
            },
        ),
        (
            "S4_camera_5pct",
            AssetQueryDto {
                camera: Some("CamRare5Pct".into()),
                ..Default::default()
            },
        ),
        (
            "S5_favourites_1000",
            AssetQueryDto {
                favourite_only: Some(true),
                ..Default::default()
            },
        ),
        (
            "S6_has_location",
            AssetQueryDto {
                has_location: Some(true),
                ..Default::default()
            },
        ),
        (
            "S7_portrait",
            AssetQueryDto {
                orientation: Some("portrait".into()),
                ..Default::default()
            },
        ),
        (
            "S8_rare_text_year",
            AssetQueryDto {
                text: Some("rarebeacon".into()),
                date_from: Some(base_date),
                date_to: Some(base_date + 2 * one_year_ms),
                ..Default::default()
            },
        ),
        (
            "S9_year_camera_huge_folder",
            AssetQueryDto {
                folder_id: Some("f_huge".into()),
                date_from: Some(base_date),
                date_to: Some(base_date + one_year_ms - 1),
                camera: Some("CamRare5Pct".into()),
                ..Default::default()
            },
        ),
        (
            "S10_size_range",
            AssetQueryDto {
                size_min: Some(1_000_000),
                size_max: Some(2_000_000),
                ..Default::default()
            },
        ),
    ];

    let only_shape = std::env::var("PM_BENCH_SHAPE").ok();
    for (name, dto) in shapes {
        if let Some(ref target) = only_shape {
            if name != target {
                continue;
            }
        }
        let validated = crate::commands::validate_asset_query(None, None, Some(dto.clone()))
            .expect("validate bench query");
        let mut conn = pool.acquire().await.unwrap();
        let (family, plan_details) = explain_list_query_plan(&mut conn, &validated)
            .await
            .expect("explain");
        drop(conn);

        let total_future = async {
            let total_matches = count_assets_impl(
                &pool,
                AssetFilterDto {
                    filters: Some(dto.clone()),
                    ..Default::default()
                },
            )
            .await
            .expect("count");
            let mid_offset = (total_matches / 2 - 100).max(0);

            let mut page1_ms = Vec::with_capacity(repeats);
            let mut mid_ms = Vec::with_capacity(repeats);
            let mut cnt_ms = Vec::with_capacity(repeats);

            for _ in 0..repeats {
                let t0 = Instant::now();
                let p1 = list_assets_impl(
                    &pool,
                    ListAssetsRequestDto {
                        filters: Some(dto.clone()),
                        offset: Some(0),
                        limit: Some(200),
                        ..Default::default()
                    },
                )
                .await
                .expect("p1");
                assert!(!p1.items.is_empty() || total_matches == 0);
                page1_ms.push(t0.elapsed().as_secs_f64() * 1000.0);

                let t1 = Instant::now();
                let _pm = list_assets_impl(
                    &pool,
                    ListAssetsRequestDto {
                        filters: Some(dto.clone()),
                        offset: Some(mid_offset),
                        limit: Some(200),
                        ..Default::default()
                    },
                )
                .await
                .expect("mid");
                mid_ms.push(t1.elapsed().as_secs_f64() * 1000.0);

                let t2 = Instant::now();
                let c = count_assets_impl(
                    &pool,
                    AssetFilterDto {
                        filters: Some(dto.clone()),
                        ..Default::default()
                    },
                )
                .await
                .expect("count");
                assert_eq!(c, total_matches);
                cnt_ms.push(t2.elapsed().as_secs_f64() * 1000.0);
            }

            page1_ms.sort_by(|a, b| a.total_cmp(b));
            mid_ms.sort_by(|a, b| a.total_cmp(b));
            cnt_ms.sort_by(|a, b| a.total_cmp(b));

            let p50_idx = (repeats - 1) / 2;
            let p95_idx = ((repeats as f64) * 0.95).floor() as usize;
            let p95_idx = p95_idx.min(repeats - 1);

            println!(
                "BENCH search shape={name} family={family:?} total={total_matches} page1_p50_ms={:.3} page1_p95_ms={:.3} mid_p50_ms={:.3} mid_p95_ms={:.3} count_p50_ms={:.3} count_p95_ms={:.3} plan=\"{}\"",
                page1_ms[p50_idx],
                page1_ms[p95_idx],
                mid_ms[p50_idx],
                mid_ms[p95_idx],
                cnt_ms[p50_idx],
                cnt_ms[p95_idx],
                plan_details.join(" | "),
            );
        };

        if let Some(secs) = per_shape_timeout_secs {
            if tokio::time::timeout(std::time::Duration::from_secs(secs), total_future)
                .await
                .is_err()
            {
                println!(
                    "BENCH search shape={name} family={family:?} TIMED_OUT_AFTER={secs}s plan=\"{}\"",
                    plan_details.join(" | "),
                );
            }
        } else {
            total_future.await;
        }
        let _ = std::io::stdout().flush();
        let _ = std::mem::size_of::<AssetQuery>();
    }
}

#[tokio::test]
async fn remove_root_with_search_rows_at_62k() {
    use crate::database::search::BULK_INSERT_ASSETS_FTS_SELECT_SQL;
    use crate::domain::RootId;
    use crate::library::roots::remove_root;

    let temp = tempdir().expect("tempdir");
    let db_path = temp.path().join("remove_62k_fts.db");
    let pool = init_bench_pool(&db_path, SqliteBenchVariant::Mmap256).await;

    let root_id = RootId::from("r_62k");
    sqlx::query(
        "INSERT INTO library_roots (
           id, label, path_display, path_native, status,
           follow_symlinks, include_hidden, created_at_ms, updated_at_ms
         ) VALUES (?, 'Remove62k', '/remove62k', X'2f7236326b', 'active', 0, 0, 1000, 1000);",
    )
    .bind(root_id.as_str())
    .execute(&pool)
    .await
    .unwrap();
    sqlx::query(
        "INSERT INTO folders (
           id, root_id, parent_id, name, rel_path_display, rel_path_native, path_key, status
         ) VALUES ('f_root_62k', ?, NULL, '', '', X'', X'', 'present');",
    )
    .bind(root_id.as_str())
    .execute(&pool)
    .await
    .unwrap();

    let total: i64 = 62_000;
    sqlx::query(
        "WITH RECURSIVE cnt(x) AS (SELECT 0 UNION ALL SELECT x + 1 FROM cnt WHERE x + 1 < ?)
         INSERT INTO files (
           id, root_id, folder_id, name, extension, rel_path_display, rel_path_native, path_key,
           size_bytes, modified_at_ms, status, created_in_catalog_at_ms, updated_at_ms
         )
         SELECT printf('f_%05d', x), ?, 'f_root_62k', printf('IMG_%05d.jpg', x), 'jpg',
                printf('IMG_%05d.jpg', x), CAST(printf('IMG_%05d.jpg', x) AS BLOB),
                CAST(printf('IMG_%05d.jpg', x) AS BLOB), 2048, 1700000000000 + x, 'present', 1000, 1000
         FROM cnt;",
    )
    .bind(total)
    .bind(root_id.as_str())
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "WITH RECURSIVE cnt(x) AS (SELECT 0 UNION ALL SELECT x + 1 FROM cnt WHERE x + 1 < ?)
         INSERT INTO assets (
           id, kind, primary_file_id, format, is_favorite, status, created_in_catalog_at_ms, updated_at_ms
         )
         SELECT printf('a_%05d', x), 'image', printf('f_%05d', x), 'jpeg', 0, 'present', 1000, 1000
         FROM cnt;",
    )
    .bind(total)
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "WITH RECURSIVE cnt(x) AS (SELECT 0 UNION ALL SELECT x + 1 FROM cnt WHERE x + 1 < ?)
         INSERT INTO asset_files (asset_id, file_id, role)
         SELECT printf('a_%05d', x), printf('f_%05d', x), 'primary'
         FROM cnt;",
    )
    .bind(total)
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO asset_metadata (
           asset_id, extraction_status, error_code, metadata_version, extracted_at_ms,
           source_size_bytes, source_modified_at_ms, source_name, caption, truncated
         )
         SELECT a.id, 'success', NULL, 1, 2000, f.size_bytes, f.modified_at_ms, f.name, 'Vacation shot', 0
         FROM assets a JOIN files f ON a.primary_file_id = f.id;",
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(
        "INSERT INTO asset_metadata_dump (asset_id, exif_json, iptc_json, xmp_json)
         SELECT id, '{\"EXIF:Make\":\"Canon\"}', NULL, NULL FROM assets;",
    )
    .execute(&pool)
    .await
    .unwrap();

    sqlx::query(BULK_INSERT_ASSETS_FTS_SELECT_SQL)
        .execute(&pool)
        .await
        .unwrap();

    let t0 = Instant::now();
    remove_root(&pool, &root_id, total)
        .await
        .expect("remove_root 62k");
    let elapsed = t0.elapsed();

    for (tbl, expected) in [
        ("files", 0i64),
        ("assets", 0),
        ("asset_metadata", 0),
        ("asset_metadata_dump", 0),
        ("assets_fts", 0),
    ] {
        let sql = format!("SELECT COUNT(*) FROM {tbl};");
        let cnt: (i64,) = sqlx::query_as(&sql).fetch_one(&pool).await.unwrap();
        assert_eq!(cnt.0, expected, "{tbl} must be empty after remove_root");
    }

    println!(
        "BENCH remove_root_62k_with_fts elapsed_ms={} elapsed_s={:.3}",
        elapsed.as_millis(),
        elapsed.as_secs_f64()
    );
}
