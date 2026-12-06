use crate::commands::{
    count_assets_impl, encode_cursor, list_assets_impl, AssetFilterDto, ListAssetsRequestDto,
};
use crate::database::{
    count_assets_folder_query_sql, count_assets_query_sql, init_pool, list_assets_folder_query_sql,
    list_assets_query_sql, AssetListCursor, FolderQueryShape,
};
use crate::image_pipeline::vips::VipsImageProcessor;
use crate::image_pipeline::{ImageProcessor, ThumbnailGenOptions};
use sqlx::Row;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant, UNIX_EPOCH};
use tempfile::tempdir;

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

async fn run_list_pages_bench_for_size(total: usize) {
    let temp = tempdir().expect("tempdir");
    let db_path = temp.path().join(format!("bench_{total}.db"));
    let pool = init_pool(&db_path).await.expect("init_pool");

    sqlx::query(
        "INSERT INTO library_roots (
           id, label, path_display, path_native, status,
           follow_symlinks, include_hidden, created_at_ms, updated_at_ms
         ) VALUES ('r1', 'Bench Root', '/bench', X'2f62656e6368', 'active', 0, 0, 1000, 1000);",
    )
    .execute(&pool)
    .await
    .expect("insert root");

    sqlx::query(
        "INSERT INTO folders (
           id, root_id, parent_id, name, rel_path_display, rel_path_native, path_key, status
         ) VALUES ('froot1', 'r1', NULL, '', '', X'', X'', 'present');",
    )
    .execute(&pool)
    .await
    .expect("insert root folder");

    let mut tx = pool.begin().await.expect("begin insert");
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

    let mid = total / 2;
    let end = total - 200;
    let mid_mtime = ((total - mid) / 50) as i64 * 1000;
    let mid_fid = format!("f_{:06}", total - mid);
    let mid_cursor = encode_cursor(&AssetListCursor {
        modified_at_ms: mid_mtime,
        file_id: mid_fid.clone(),
    });

    // Print EXPLAIN QUERY PLAN for each shape once at 100k (or every size)
    let mut conn = pool.acquire().await.expect("acquire");
    for (label, sql, bind_kind) in [
        ("first_page", list_assets_query_sql(false, false, false), 1),
        ("keyset_deep", list_assets_query_sql(false, true, false), 2),
        (
            "offset_window",
            list_assets_query_sql(false, false, true),
            3,
        ),
        ("count_assets", count_assets_query_sql(false), 0),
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

    // Measure 50 calls each
    let mut first_ms = Vec::with_capacity(50);
    let mut keyset_ms = Vec::with_capacity(50);
    let mut off0_ms = Vec::with_capacity(50);
    let mut off_mid_ms = Vec::with_capacity(50);
    let mut off_end_ms = Vec::with_capacity(50);
    let mut count_ms = Vec::with_capacity(50);

    for _ in 0..50 {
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

        let t = Instant::now();
        let cnt = count_assets_impl(&pool, AssetFilterDto::default())
            .await
            .expect("count_assets");
        assert_eq!(cnt, total as i64);
        count_ms.push(t.elapsed().as_secs_f64() * 1000.0);
    }

    for (name, mut samples) in [
        ("first_page".to_string(), first_ms),
        (format!("keyset_{mid}"), keyset_ms),
        ("offset_0".to_string(), off0_ms),
        (format!("offset_{mid}"), off_mid_ms),
        (format!("offset_{end}"), off_end_ms),
        ("count_assets".to_string(), count_ms),
    ] {
        samples.sort_by(|a, b| a.total_cmp(b));
        println!(
            "BENCH list_pages total={total} op={name} calls=50 p50_ms={:.3} p95_ms={:.3}",
            percentile_ms(&samples, 0.50),
            percentile_ms(&samples, 0.95)
        );
    }
}

#[tokio::test]
#[ignore = "SQLite pagination & count benchmark (TASK-2B A1 b)"]
async fn bench_list_pages() {
    run_list_pages_bench_for_size(10_000).await;
    run_list_pages_bench_for_size(100_000).await;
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
#[ignore = "Folder filter G2 small folder and G3 huge folder benchmark (TASK-2B C t)"]
async fn bench_folder_pages() {
    let temp = tempdir().expect("tempdir");
    let pool = init_pool(&temp.path().join("bench_folders.db"))
        .await
        .expect("init_pool");

    sqlx::query(
        "INSERT INTO library_roots (
           id, label, path_display, path_native, status,
           follow_symlinks, include_hidden, created_at_ms, updated_at_ms
         ) VALUES ('r1', 'FolderBench', '/bench', X'2f62656e6368', 'active', 0, 0, 1000, 1000);",
    )
    .execute(&pool)
    .await
    .expect("insert root");

    sqlx::query(
        "INSERT INTO folders (
           id, root_id, parent_id, name, rel_path_display, rel_path_native, path_key, status
         ) VALUES ('f_huge', 'r1', NULL, '', '', X'', X'', 'present'),
                  ('f_small', 'r1', 'f_huge', 'small', 'small', X'73', X'73', 'present');",
    )
    .execute(&pool)
    .await
    .expect("insert folders");

    let total = 100_000usize;
    let small_count = 150usize;
    let mut tx = pool.begin().await.expect("begin");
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

    let mut conn = pool.acquire().await.expect("acquire");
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
        ("G3_count_folder", count_assets_folder_query_sql(), false),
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

    // Measure 50 calls each for G2 small folder and G3 huge folder (100k subtree)
    let mut g2_first_ms = Vec::with_capacity(50);
    let mut g3_first_ms = Vec::with_capacity(50);
    let mut g3_off50k_ms = Vec::with_capacity(50);
    let mut g3_count_ms = Vec::with_capacity(50);

    for _ in 0..50 {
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

        let t = Instant::now();
        let cnt = count_assets_impl(
            &pool,
            AssetFilterDto {
                root_id: None,
                folder_id: Some("f_huge".to_string()),
            },
        )
        .await
        .expect("g3 count");
        assert_eq!(cnt, total as i64);
        g3_count_ms.push(t.elapsed().as_secs_f64() * 1000.0);
    }

    for (op, mut samples) in [
        ("g2_small_first_page", g2_first_ms),
        ("g3_huge_first_page", g3_first_ms),
        ("g3_huge_offset_50000", g3_off50k_ms),
        ("g3_huge_count", g3_count_ms),
    ] {
        samples.sort_by(|a, b| a.total_cmp(b));
        println!(
            "BENCH folder_pages op={op} calls=50 p50_ms={:.3} p95_ms={:.3}",
            percentile_ms(&samples, 0.50),
            percentile_ms(&samples, 0.95)
        );
    }
}
