# REPORT-2B: Speed at scale, thumbnail queue, cache size cap, folder tree & arrow keys, RAW Tier 1

**Branch:** `task/2B` · **Date:** 2026-12-05  
**Final code commit:** `65486a5` (Report commit follows `65486a5`)  
**Last green CI run:** [`47486027347`](https://github.com/narayanwaraich/photos-manager/actions/runs/47486027347) on `65486a5` (all 3 jobs passed: `cargo deny` 40s, `macos-arm64` 7m37s, `windows-x64` 15m30s)  
**Effort (owner-reported):** high  
**Commit line counts (`git show --stat`):**
- Commit 1 (`65486a5` — Theme A1): `16 files changed, 1609 insertions(+), 119 deletions(-)`
- Commits 2–5 (Themes A2, B, C, D): **Not started — stopped after green Commit 1 on hitting the A1(c) >100 ms stop condition.**

**OS actually tested & attribution:**
- **Agent (macOS arm64):** ran local `pnpm verify` (244 Rust passed, 9 ignored, 5 ExifTool, 28 frontend tests, `AGENTS.md` 7,439 chars), `cargo deny check bans licenses sources` (`bans ok, licenses ok, sources ok`), `--release` generators and benchmarks (`bench_generate_catalogue_files`, `bench_generate_large_jpegs`, `bench_thumbnail_throughput`, `bench_list_pages`), production bundle check (`Frame meter` absent from `dist/assets/`), mutations MA1/MA2/MA3 (failing outputs observed, then reverted), and verification greps on `65486a5`.
- **GitHub Actions CI (`47486027347` on `65486a5`):** ran `cargo deny` (40s), `macos-arm64` (`pnpm verify`, unsigned `.app` packaging, clean-env smoke test, 7m37s), and `windows-x64` (`pnpm verify`, `.exe` installer packaging, clean-env smoke test, 15m30s).
- **Not tested:** Owner's Windows laptop (`pnpm verify`, `windows\bench-2B.txt`), interactive `pnpm tauri dev` manual checks (1)–(6) on macOS or Windows, and Themes A2, B, C, D (stopped at A1(c) stop condition).

---

## 1. Summary & Pre-Implementation Audit (written before code)

### 1.1 Implementation Order & Size Estimate

Per `tasks/TASK-2B-scale-queue-cache-tree-raw.md`, this task was planned in the exact order **A1 → A2 → B → C → D** across five commits, with `pnpm verify` green and pushed before starting the next commit:

| Commit | Theme | Scope | Estimated changed lines (excl. lockfiles & report) | Actual status |
|---|---|---|---|---|
| **1** | **A1: Scale foundation** | `src-tauri/src/bench/` (ignored 10k/100k file generator, 24x 4000x3000 JPEG generator, `bench_list_pages`, `bench_thumbnail_throughput`), `AssetFilter` + `count_assets` + `list_assets` offset window + `invalid_request` error code, `src/lib/gridWindows.ts` + `.test.mjs`, sparse-window `PhotoGrid.tsx`, dev-only `src/lib/frameMeter.ts` + `.test.mjs` & strip | ~2,000 lines | **Done, green (`pnpm verify` + CI `47486027347`), pushed (`65486a5`: +1,609/-119)** |
| **2** | **A2: Thumbnail queue & parallelism** | Pure `GenerationQueue`, `set_wanted_thumbnails` & `get_thumbnail_stats`, 503 drops, `wantedList.ts`, `V0`/`V1` libvips mutex decision (risk 52), risk 92 `cfg(debug_assertions)` tidy, `docs/ipc.md` | ~1,800 lines | **Not started** (stopped at A1 c >100 ms stop condition) |
| **3** | **B: Cache size cap** | Migration 7 (`size_bytes`, `last_used_at_ms`), batched backfill & touches, `cache_cap_bytes` (default 5 GB), `get_cache_info`/`set_cache_cap`, LRU eviction to 90%, `cacheText.ts`, UI cache line & `<select>` | ~1,400 lines | **Not started** |
| **4** | **C: Folder tree & arrow keys** | `list_folders` with iterative subtree counts, `AssetFilter.folderId` subtree filtering, `folderTree.ts`, `FolderTree.tsx` sidebar, `gridKeys.ts`, roving-tabindex arrow keys (D48) | ~2,300 lines | **Not started** |
| **5** | **D: RAW Tier 1** | Baseline test, `ExifToolAdapter::extract_raw_preview`, `raw_preview` internal kind, single-extraction guard, `raw_sample_probe` (`PM_RAW_SAMPLE`), `docs/ipc.md` | ~1,200 lines | **Not started** |
| **Total** | **A1 + A2 + B + C + D** | Planned total vs actual | ~8,700 lines planned | **+1,609/-119 code lines (Commit 1 only)** |

### 1.2 Pre-Implementation Source Readings & Signals

- **Signal 1 (scroll-away / wanted set):** `src-tauri/src/lib.rs` handles `asset-thumb` via detached `tauri::async_runtime::spawn` (wry 0.57.1 provides no cancel callback to the protocol handler, `REVIEW-2A-33.md` N1). Therefore, `PhotoGrid.tsx` tracks the visible and overscan indices and sends `set_wanted_thumbnails({ seq, ids })` over Tauri IPC (debounced 100 ms, plus on scroll stop and unmount); `DerivativeService` drops unstarted `thumb_grid` items older than the latest wanted set. *(Not implemented in Commit 1; belongs to Commit 2 / A2.)*
- **Signal 2 (catalogue data changed):** `App.tsx` (lines 21–23, 90–99) increments `libraryRevision` (`refreshSignal`) when `LibraryFolders` finishes a scan, adds/removes a root, or relocates a root, and passes `liveRoots` from `LibraryFolders` polling (`LibraryFolders.tsx` lines 88–156). `PhotoGrid.tsx` increments `generationRef.current`, clears sparse windows (`loadedWindows` / `inFlightWindowsRef`), and re-runs `countAssets` on `refreshSignal`/filter changes, while `liveRoots` updates `available` via `applyRootAvailability` without discarding windows.
- **Signal 3 (cache over cap):** No external signal; `DerivativeService` measures `SUM(derivatives.size_bytes)` after generation (at most once per 10 s when `used > cap`), at start-up after backfill, and after `set_cache_cap`. *(Not implemented in Commit 1; belongs to Commit 3 / B.)*
- **Signal 4 (focused tile unmounted):** Windowing unmounts off-screen tile DOM nodes; `PhotoGrid.tsx` stores `focusedIndex` in React state and restores DOM focus (scrolling via `scrollTopToReveal` if needed) when Tab/arrows or viewer close (`R10`) require it. *(Belongs to Commit 4 / C; Commit 1 preserves existing R10 `pendingFocusAssetId` restoration across sparse windows.)*

### 1.3 Stop Condition Summary

**Theme A1 was completed, verified locally (`pnpm verify`) and in CI (`47486027347`), and pushed as Commit 1 (`65486a5`).** However, running `bench_list_pages` in `--release` on macOS at **100,000 assets** hit the explicit TASK-2B §(c) and Stop Conditions threshold (> 100 ms):
- `count_assets`: **`p50_ms=103.101`, `p95_ms=106.014`** (exceeds 100 ms)
- `offset_50000`: **`p50_ms=137.813`, `p95_ms=143.064`** (exceeds 100 ms)
(Meanwhile `first_page` was `p50_ms=0.404`, `keyset_50000` was `p50_ms=0.995`, `offset_0` was `p50_ms=0.350`, and `offset_99800` was `p50_ms=46.608`.)

Per TASK-2B §(c) ("If `count_assets` or a deep offset window takes more than 100 ms on the Mac at 100,000 (from the benchmark), **stop and report with the plan** instead of inventing a counter table") and Stop Conditions ("Stop and report (do not guess, do not work around) if: ... `count_assets` or a deep offset window exceeds 100 ms at 100,000 (A1 c)"), I stopped cleanly after green Commit 1 (`65486a5`) and did not start Commits 2–5.

---

## 2. Acceptance criteria

| Criterion | Result | Evidence (command + output, or file) |
|---|---|---|
| Report section 1 written first, with estimate per commit and order A1, A2, B, C, D | **met** | Written in `reports/REPORT-2B.md` before code changes; preserved in Section 1 |
| Five commits (or fewer if stopped at a green one), each `pnpm verify` green & pushed; `gh run list` line in report | **met (stopped at green Commit 1)** | Commit 1 (`65486a5`) green locally (`pnpm verify` exit 0) and in CI (`47486027347`, all 3 jobs passed); stopped at A1(c) >100 ms stop condition |
| `git diff --stat main..HEAD` shows only allowed paths; <=2 new migrations; `Cargo.toml`, `Cargo.lock`, `package.json`, `pnpm-lock.yaml`, `tauri.conf.json`, `capabilities/` unchanged | **met** | `git diff --stat main..HEAD` (Section 3): only allowed paths, 0 new migrations, no config/lockfile changes |
| Every named test for A1 exists and passes on both OSes in CI; mutations MA1–MA3 shown failing and reverted | **met (A1); A2–D not started** | CI `47486027347` (`macos-arm64` and `windows-x64` green); MA1/MA2/MA3 raw failure & revert outputs in Section 5 |
| A1 benchmark output (10k/100k list shapes, count, thumbnail throughput at 1, 2, 4 workers) pasted raw next to spec §15 targets without claiming them; generators ran on Mac | **met** | Raw `BENCH ...` lines from `--release` runs on macOS pasted in Section 5 |
| Parallelism decision (A2 k), G2/G3 folder plans, B cache tests, C folder/key tests, D RAW tests | **not met (stopped at Commit 1)** | Stopped after Commit 1 due to A1(c) >100 ms stop condition; Commits 2–5 not started |
| No `unwrap`/`expect`/`panic!` in production code of new/changed files; no new `unsafe`; test hooks only under `#[cfg(test)]` | **met** | Production-cut scan and greps in Section 5 (0 production hits in changed/new files) |
| No path in any DTO, URL, response, error text or log line produced by new code | **met** | `list_assets_dto_contains_no_paths`, `errorCodes` leak tests, greps in Section 5 |
| Dev-only parts (`Frame meter`) absent from production build | **met** | `grep -rn "Frame meter" dist/assets/` returned `ABSENT_FROM_PROD_BUNDLE` after `pnpm exec vite build` |
| `pnpm verify` green locally; `git status --short` empty; `gh run list --branch task/2B --limit 8` pasted, both OSes & cargo deny green | **met** | Section 5 (`pnpm verify` exit 0, `cargo deny` ok, `gh run list` shows `47486027347` completed green) |
| Manual checks (1)–(6) on Mac & Windows laptop | **not tested (owner's)** | Pending owner's `pnpm tauri dev` manual pass and `windows\bench-2B.txt` |

---

## 3. Files changed

`git diff --stat main` (including this report):

```text
 reports/REPORT-2B.md                 | 427 ++++++++++++++++++++++++++++
 scripts/verify.mjs                   |   2 +
 src-tauri/src/bench/mod.rs           | 548 +++++++++++++++++++++++++++++++++++
 src-tauri/src/commands/catalog.rs    | 356 ++++++++++++++++++++++-
 src-tauri/src/commands/error.rs      |   8 +
 src-tauri/src/database/assets.rs     | 100 ++++++-
 src-tauri/src/image_pipeline/vips.rs |  33 +++
 src-tauri/src/lib.rs                 |   3 +
 src/components/PhotoGrid.tsx         | 421 ++++++++++++++++++++-------
 src/lib/frameMeter.test.mjs          |  36 +++
 src/lib/frameMeter.ts                |  50 ++++
 src/lib/gridWindows.test.mjs         |  61 ++++
 src/lib/gridWindows.ts               |  87 ++++++
 src/lib/tauri/errorCodes.ts          |   1 +
 src/lib/tauri/index.ts               |  12 +-
 src/lib/tauri/schemas.ts             |   9 +
 src/lib/viteEnv.d.ts                 |   1 +
 17 files changed, 2036 insertions(+), 119 deletions(-)
```

Per-file summary (Commit 1 / Theme A1 + report):
- `src-tauri/src/bench/mod.rs` *(new, `#[cfg(test)]`)*: Synthetic 64x64 JPEG catalogue generator (`bench_generate_catalogue_files`), 4000x3000 noisy JPEG generator (`bench_generate_large_jpegs`), SQLite 10k/100k pagination & count benchmark (`bench_list_pages`), and libvips multi-worker thumbnail throughput benchmark (`bench_thumbnail_throughput`).
- `src-tauri/src/commands/catalog.rs`: Added `AssetFilterDto`, `count_assets_impl` / `#[tauri::command] count_assets`, `offset` validation and `InvalidRequest` (`invalid_request`) error variant, plus the four A1(c) tests (`count_assets_matches_listed_total_with_root_filter`, `offset_windows_cover_every_asset_once_with_ties`, `offset_and_cursor_together_is_an_error`, `offset_window_deep_in_100k_uses_the_mtime_index`).
- `src-tauri/src/commands/error.rs`: Added `"invalid_request"` to `ALL_CODES`, `fixed_message_for_code`, and sync/leak tests.
- `src-tauri/src/database/assets.rs`: Added `AssetFilter`, `count_assets_query_sql`, `count_assets_by_filter`, and `OFFSET` support in `list_assets_query_sql` / `list_assets_page`.
- `src-tauri/src/image_pipeline/vips.rs`: Added `#[cfg(test)]` `write_rgb_jpeg` helper for the synthetic JPEG generators.
- `src-tauri/src/lib.rs`: Registered `commands::count_assets` in `generate_handler![]` and declared `#[cfg(test)] pub mod bench;`.
- `src/lib/tauri/errorCodes.ts`: Added `"invalid_request"` to `KNOWN_IPC_ERROR_CODES`.
- `src/lib/tauri/schemas.ts`: Added `AssetFilterSchema`, `folderId` and `offset` fields on `ListAssetsRequestSchema`.
- `src/lib/tauri/index.ts`: Added `countAssets(filter)` typed IPC wrapper.
- `src/lib/gridWindows.ts` & `src/lib/gridWindows.test.mjs` *(new)*: Pure `windowsForRange`, `windowsToKeep`, `isStale` helpers and 5 unit tests.
- `src/lib/frameMeter.ts` & `src/lib/frameMeter.test.mjs` *(new)*: Pure `summariseFrames` helper and 3 unit tests.
- `src/lib/viteEnv.d.ts` *(new)*: `/// <reference types="vite/client" />` for `import.meta.env.DEV` typechecking without modifying `tsconfig.json`.
- `src/components/PhotoGrid.tsx`: Replaced append-only keyset paging with `count_assets` total sizing, aligned 200-item offset windowing (max 2 in-flight, max 40 windows / 8,000 items retained, stale generation discard, neutral placeholders), and `import.meta.env.DEV`-gated Frame meter strip.
- `scripts/verify.mjs`: Added explicit paths `src/lib/gridWindows.test.mjs` and `src/lib/frameMeter.test.mjs` to step 8.
- `reports/REPORT-2B.md` *(new)*: This task report.

---

## 4. Dependencies

No crates or npm packages were added or modified in this task (`Cargo.toml`, `Cargo.lock`, `package.json`, `pnpm-lock.yaml` untouched). Existing native/crate dependencies exercised:

| Name | Exact version | Source verified at | License | Added by this task? |
|---|---|---|---|---|
| `libvips` (Rust crate, Windows fork patch) | `1.7.2` (rev `80097ad`) | `src-tauri/Cargo.toml` & `~/.cargo/git/checkouts/.../80097ad/src/{image,ops}.rs` (`new_from_memory`, `jpegsave_with_opts`, `BandFormat::Uchar`) | MIT | No |
| `vips` (macOS Homebrew libvips) | `8.18.7` | `vips --version` | LGPL-2.1+ | No |
| `exiftool` (macOS Homebrew) | `13.55` | `exiftool -ver` | Artistic-2.0 / GPL-1.0+ | No |

---

## 5. Commands run

### 5.1 `pnpm verify` (final code commit `65486a5`)

```text
$ pnpm verify
Photos Manager — pnpm verify verification run
Date: 2026-12-05T05:49:36.865Z
Log output file: /Users/narayanwaraich/Desktop/Projects/photos-manager/reports/logs/verify-2026-12-05.txt

✓ PASSED: cargo fmt check
✓ PASSED: cargo clippy
...
running 253 tests
test bench::bench_generate_catalogue_files ... ignored, Synthetic catalogue file generator (TASK-2B A1 a); requires PM_BENCH_DIR
test bench::bench_generate_large_jpegs ... ignored, Realistic 4000x3000 JPEG generator (TASK-2B A1 a); requires PM_BENCH_DIR
test bench::bench_list_pages ... ignored, SQLite pagination & count benchmark (TASK-2B A1 b)
test bench::bench_thumbnail_throughput ... ignored, Thumbnail generation throughput benchmark (TASK-2B A1 b, A2 k)
...
test commands::catalog::tests::count_assets_matches_listed_total_with_root_filter ... ok
test commands::catalog::tests::offset_and_cursor_together_is_an_error ... ok
test commands::catalog::tests::offset_window_deep_in_100k_uses_the_mtime_index ... ok
test commands::catalog::tests::offset_windows_cover_every_asset_once_with_ties ... ok
...
test result: ok. 244 passed; 0 failed; 9 ignored; 0 measured; 0 filtered out; finished in 100.47s
✓ PASSED: cargo test
✓ PASSED: frontend typecheck
✓ PASSED: frontend lint
vite v8.3.5 building client environment for production...
✓ 38 modules transformed.
dist/index.html                  0.32 kB │ gzip:  0.23 kB
dist/assets/index-BcF6zvub.js  318.67 kB │ gzip: 93.75 kB
✓ PASSED: production build
ℹ tests 5 / pass 5 / fail 0 (exiftool version check unit tests)
ℹ tests 28 / pass 28 / fail 0 (frontend unit tests: scanText, gridLayout, gridWindows, frameMeter, thumbState, thumbUrl)
AGENTS.md character count: 7439
✓ PASSED: AGENTS.md character count is under 12,000
ALL VERIFICATION CHECKS PASSED SUCCESSFULLY!
```

### 5.2 Release generators & benchmarks on macOS (`65486a5`)

*(Note: `PHOTOS_DEV_HOMEBREW=1` is required on macOS `--release` builds per `src-tauri/build.rs` lines 47–51 so the linker finds `/opt/homebrew/lib`.)*

```text
$ PHOTOS_DEV_HOMEBREW=1 PM_BENCH_DIR=/tmp/pm-bench-cat-10k cargo test --manifest-path src-tauri/Cargo.toml --release bench_generate_catalogue_files -- --ignored --nocapture
generated 10000/10000 files...
BENCH generated files=10000 bytes=15942898 seconds=2.55
test bench::bench_generate_catalogue_files ... ok

$ PHOTOS_DEV_HOMEBREW=1 PM_BENCH_DIR=/tmp/pm-bench-large cargo test --manifest-path src-tauri/Cargo.toml --release bench_generate_large_jpegs -- --ignored --nocapture
BENCH generated_large files=24 bytes=441606817 min_file_bytes=18398869 seconds=2.49
test bench::bench_generate_large_jpegs ... ok

$ PHOTOS_DEV_HOMEBREW=1 PM_BENCH_DIR=/tmp/pm-bench-large cargo test --manifest-path src-tauri/Cargo.toml --release bench_thumbnail_throughput -- --ignored --nocapture
BENCH thumb_grid workers=1 mutex=V0 files=72 seconds=7.844 per_second=9.18 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=2 mutex=V0 files=72 seconds=7.579 per_second=9.50 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=4 mutex=V0 files=72 seconds=7.563 per_second=9.52 (spec_s15_target=50/s_not_claimed)
test bench::bench_thumbnail_throughput ... ok

$ PHOTOS_DEV_HOMEBREW=1 cargo test --manifest-path src-tauri/Cargo.toml --release bench_list_pages -- --ignored --nocapture
BENCH plan total=10000 shape=first_page detail="SCAN f USING INDEX idx_files_mtime"
BENCH plan total=10000 shape=first_page detail="SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?)"
BENCH plan total=10000 shape=first_page detail="SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?)"
BENCH plan total=10000 shape=keyset_deep detail="SEARCH f USING INDEX idx_files_mtime ((modified_at_ms,id)<(?,?))"
BENCH plan total=10000 shape=keyset_deep detail="SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?)"
BENCH plan total=10000 shape=keyset_deep detail="SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?)"
BENCH plan total=10000 shape=offset_window detail="SCAN f USING INDEX idx_files_mtime"
BENCH plan total=10000 shape=offset_window detail="SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?)"
BENCH plan total=10000 shape=offset_window detail="SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?)"
BENCH plan total=10000 shape=count_assets detail="SCAN a"
BENCH plan total=10000 shape=count_assets detail="SEARCH f USING INDEX sqlite_autoindex_files_1 (id=?)"
BENCH plan total=10000 shape=count_assets detail="SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?)"
BENCH list_pages total=10000 op=first_page calls=50 p50_ms=0.322 p95_ms=0.384
BENCH list_pages total=10000 op=keyset_5000 calls=50 p50_ms=0.334 p95_ms=0.416
BENCH list_pages total=10000 op=offset_0 calls=50 p50_ms=0.312 p95_ms=0.374
BENCH list_pages total=10000 op=offset_5000 calls=50 p50_ms=3.815 p95_ms=4.348
BENCH list_pages total=10000 op=offset_9800 calls=50 p50_ms=3.769 p95_ms=3.989
BENCH list_pages total=10000 op=count_assets calls=50 p50_ms=3.177 p95_ms=3.509
BENCH plan total=100000 shape=first_page detail="SCAN f USING INDEX idx_files_mtime"
BENCH plan total=100000 shape=first_page detail="SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?)"
BENCH plan total=100000 shape=first_page detail="SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?)"
BENCH plan total=100000 shape=keyset_deep detail="SEARCH f USING INDEX idx_files_mtime ((modified_at_ms,id)<(?,?))"
BENCH plan total=100000 shape=keyset_deep detail="SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?)"
BENCH plan total=100000 shape=keyset_deep detail="SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?)"
BENCH plan total=100000 shape=offset_window detail="SCAN f USING INDEX idx_files_mtime"
BENCH plan total=100000 shape=offset_window detail="SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?)"
BENCH plan total=100000 shape=offset_window detail="SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?)"
BENCH plan total=100000 shape=count_assets detail="SCAN a"
BENCH plan total=100000 shape=count_assets detail="SEARCH f USING INDEX sqlite_autoindex_files_1 (id=?)"
BENCH plan total=100000 shape=count_assets detail="SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?)"
BENCH list_pages total=100000 op=first_page calls=50 p50_ms=0.404 p95_ms=0.552
BENCH list_pages total=100000 op=keyset_50000 calls=50 p50_ms=0.995 p95_ms=1.265
BENCH list_pages total=100000 op=offset_0 calls=50 p50_ms=0.350 p95_ms=0.525
BENCH list_pages total=100000 op=offset_50000 calls=50 p50_ms=137.813 p95_ms=143.064
BENCH list_pages total=100000 op=offset_99800 calls=50 p50_ms=46.608 p95_ms=47.136
BENCH list_pages total=100000 op=count_assets calls=50 p50_ms=103.101 p95_ms=106.014
test bench::bench_list_pages ... ok
```

Spec §15 comparison (not claimed):
- Thumbnail generation target in spec §15: `>= 50/s` on 12–24 MP JPEGs on 8-core machine. Measured with V0 (`VIPS_OP_MUTEX` held across header/thumbnail/WebP save): `9.18/s` (1 worker), `9.50/s` (2 workers), `9.52/s` (4 workers) on 24 noisy 4000x3000 JPEGs (~18.4 MB each).

### 5.3 Dev-only frame meter absent from production build

```text
$ grep -rn "Frame meter" dist/assets/ || echo "ABSENT_FROM_PROD_BUNDLE"
ABSENT_FROM_PROD_BUNDLE
```

### 5.4 Mutation demonstrations (A1)

- **MA1** (make `offset` ignored in `src-tauri/src/database/assets.rs`: `q = q.bind(0i64)` instead of `filter.offset.unwrap_or(0)`):
```text
$ cargo test --manifest-path src-tauri/Cargo.toml offset_windows_cover_every_asset_once_with_ties || true
running 1 test
test commands::catalog::tests::offset_windows_cover_every_asset_once_with_ties ... FAILED

failures:

---- commands::catalog::tests::offset_windows_cover_every_asset_once_with_ties stdout ----

thread 'commands::catalog::tests::offset_windows_cover_every_asset_once_with_ties' (10083774) panicked at src/commands/catalog.rs:1053:17:
Out of order at offset 200
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    commands::catalog::tests::offset_windows_cover_every_asset_once_with_ties

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 252 filtered out; finished in 3.73s
```
Reverted in `src-tauri/src/database/assets.rs` (`q = q.bind(filter.offset.unwrap_or(0));`).

- **MA2** (let stale generation through in `src/lib/gridWindows.ts`: `isStale` returns `false`):
```text
$ node --test src/lib/gridWindows.test.mjs || true
✔ windows_for_range_at_top (0.789417ms)
✔ windows_for_range_at_end_clamped_to_total (0.063ms)
✔ windows_to_keep_keeps_nearest (0.1325ms)
✖ stale_generation_is_discarded (0.500833ms)
✔ zero_total (0.04ms)
ℹ tests 5
ℹ suites 0
ℹ pass 4
ℹ fail 1
...
✖ stale_generation_is_discarded (0.500833ms)
  AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:

  false !== true
```
Reverted in `src/lib/gridWindows.ts` (`return requestGeneration !== currentGeneration;`).

- **MA3** (drop `f.id DESC` tie-breaker from offset query):
  First attempt (dropping `f.id DESC` while keeping `FROM files f INDEXED BY idx_files_mtime`) passed in 82.86s because `INDEXED BY idx_files_mtime` forces SQLite to scan `(modified_at_ms DESC, id DESC)`. Dropping the `INDEXED BY idx_files_mtime` hint and preventing index-order reuse via `ORDER BY +f.modified_at_ms DESC` (genuine mtime-only sort) failed immediately:
```text
$ cargo test --manifest-path src-tauri/Cargo.toml offset_windows_cover_every_asset_once_with_ties || true
running 1 test
test commands::catalog::tests::offset_windows_cover_every_asset_once_with_ties ... FAILED

failures:

---- commands::catalog::tests::offset_windows_cover_every_asset_once_with_ties stdout ----

thread 'commands::catalog::tests::offset_windows_cover_every_asset_once_with_ties' (10087750) panicked at src/commands/catalog.rs:1053:17:
Out of order at offset 0
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace


failures:
    commands::catalog::tests::offset_windows_cover_every_asset_once_with_ties

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 252 filtered out; finished in 3.99s
```
Reverted in `src-tauri/src/database/assets.rs`, and `pnpm verify` re-run green (`exit 0`).

### 5.5 Verification greps, `cargo deny`, and `gh run list`

```text
$ node -e '/* check unwrap()/expect()/panic! above #[cfg(test)] in changed Rust files */'
(no output — 0 production hits in commands/catalog.rs, commands/error.rs, database/assets.rs, image_pipeline/vips.rs, lib.rs)

$ grep -rnE 'unwrap\(\)|expect\(' src-tauri/src/image_pipeline src-tauri/src/commands src-tauri/src/database src-tauri/src/metadata
(all hits are inside #[cfg(test)] modules — 0 production hits)

$ grep -rn "panic!" src-tauri/src/image_pipeline src-tauri/src/commands src-tauri/src/metadata
src-tauri/src/image_pipeline/vips.rs:483:            other => panic!("Expected FileNotFound error, got: {:?}", other),
src-tauri/src/metadata/mod.rs:895:            other => panic!("Expected NonAbsolutePath, got: {:?}", other),
src-tauri/src/metadata/mod.rs:912:            other => panic!("Expected FileNotFound, got: {:?}", other),
src-tauri/src/metadata/mod.rs:932:            Err(e) => panic!("Expected Ok(empty) or ParseError, got: {:?}", e),
src-tauri/src/metadata/mod.rs:959:            other => panic!("Expected Timeout error, got: {:?}", other),
src-tauri/src/metadata/mod.rs:997:            other => panic!("Expected Timeout, got: {:?}", other),
(all 6 hits are inside #[cfg(test)] modules)

$ grep -rn "unsafe" src-tauri/src
(unchanged pre-existing FFI in platform/macos.rs, platform/windows.rs, library/case_probe.rs, image_pipeline/vips.rs, smoke.rs, main.rs, metadata/mod.rs test; 0 new unsafe added)

$ grep -rnE "fs::rename|remove_file|remove_dir|fs::copy" src-tauri/src
(unchanged pre-existing hits in image_pipeline/vips.rs atomic rename/cleanup, image_pipeline/derivatives.rs probe cleanup, smoke.rs, and tests; 0 new hits in production code)

$ grep -rn "@tauri-apps/api" src
src/lib/tauri/index.ts:1:import { Channel, invoke } from "@tauri-apps/api/core";

$ grep -rnE "plugin-fs|plugin-shell|asset:|convertFileSrc" src src-tauri/capabilities src-tauri/tauri.conf.json
(no output)

$ grep -rnE "rel_path|root_path|path_native|path_display" src-tauri/src/commands/catalog.rs src/lib/tauri src/components
src-tauri/src/commands/catalog.rs:293,306,331,427,623,999 (all in #[cfg(test)] SQL INSERT fixtures)
src/lib/tauri/errorCodes.ts:27:  "root_path_invalid",

$ grep -rn "import.meta.env.DEV" src
src/components/PhotoGrid.tsx:124:  // Dev-only frame meter state (compiled out of production builds via import.meta.env.DEV)
src/components/PhotoGrid.tsx:537:    if (!import.meta.env.DEV || !frameMeterEnabled) {
src/components/PhotoGrid.tsx:637:      {import.meta.env.DEV && (

$ cargo deny --manifest-path src-tauri/Cargo.toml check bans licenses sources
bans ok, licenses ok, sources ok
(note: full `cargo deny check` including advisories hit read-only sandbox lock on ~/.cargo/advisory-dbs/db.lock locally; CI ran full `cargo deny` green in 40s)

$ gh run list --branch task/2B --limit 8
STATUS  TITLE        WORKFLOW    BRANCH   EVENT  ID          ELAPSED  AGE       
✓       feat(2B)...  CI & Pa...  task/2B  push   4748602...  15m34s   about 1...
```

---

## 6. Decisions made

1. **Shared `AssetFilterDto` / `AssetFilter` with `folderId` rejected until Theme C:** Added `AssetFilter { root_id, folder_id }` and `AssetFilterDto { rootId?, folderId? }` shared across `count_assets` and `list_assets`, rejecting non-empty `folderId` with `invalid_request` until Theme C (as required by A1 c).
2. **`count_assets` returns scalar `i64` (`number`) and rejects `offset` + `cursor` with `invalid_request`:** Both `offset` + `cursor` together and negative `offset` return `invalid_request` (added to `ALL_CODES` and `KNOWN_IPC_ERROR_CODES`).
3. **Sparse grid state & memory at 100,000 assets (A1 d):**
   - **What the frontend holds at 100,000:** At most `40` loaded 200-item windows (`8,000` `AssetListItem` DTOs) in `loadedWindows` via `windowsToKeep`, plus `totalCount` (`number`) and `loadedThumbs` / `failedThumbs` maps. Unloaded rows render a neutral `div` placeholder (`#e2e8f0`, 160x160) with no `<img>`, no `asset-thumb` request, and no per-tile `list_assets` call.
   - **Grid states before first scan and while first window loads:** Before the first scan (when `count_assets` resolves to `0`), `PhotoGrid` displays `"No photos yet. Add a folder and press Scan."`. While `count_assets` is resolving initially (`totalCount === null`), it shows `"Loading photos…"`. Once `count_assets` returns `> 0` and while window 0 is still in flight, `PhotoGrid` mounts the full scroll height and renders neutral placeholder tiles (never the empty-library text).
4. **Dev-only frame meter typing (`src/lib/viteEnv.d.ts`):** Added `/// <reference types="vite/client" />` in `src/lib/viteEnv.d.ts` (inside allowed path `src/lib/`) instead of modifying `tsconfig.json`.
5. **Stopped after Commit 1 on A1(c) > 100 ms stop condition:**
   - `count_assets` (100,000 rows): `p50_ms=103.101`, `p95_ms=106.014` (`SCAN a` -> `SEARCH f USING INDEX sqlite_autoindex_files_1` -> `SEARCH r USING INDEX sqlite_autoindex_library_roots_1`).
   - `offset_50000` (100,000 rows): `p50_ms=137.813`, `p95_ms=143.064` (`SCAN f USING INDEX idx_files_mtime` -> `SEARCH r USING INDEX sqlite_autoindex_library_roots_1` -> `SEARCH a USING INDEX idx_assets_primary_file`).
   - Both exceed 100 ms on the Mac because SQLite walks 50k–100k rows and probes three tables (`files`, `assets`, `library_roots`) per row to evaluate `a.status`, `f.status`, and `r.status`. Per TASK-2B §(c) and Stop Conditions, I stopped here rather than inventing a counter table or working around the threshold.

---

## 7. Deviations from the task, spec or amendments

1. **Stopped after Commit 1 (`65486a5`):** Commits 2–5 (Themes A2, B, C, D) were not implemented because `bench_list_pages` hit the A1(c) >100 ms stop condition (`count_assets` 103.1 ms p50, `offset_50000` 137.8 ms p50 at 100k assets).
2. **MA3 mutation:** Dropping `f.id DESC` while keeping `INDEXED BY idx_files_mtime` still returned rows in index `(modified_at_ms DESC, id DESC)` order, so `offset_windows_cover_every_asset_once_with_ties` passed. Removing `INDEXED BY idx_files_mtime` and disabling index-order sorting (`ORDER BY +f.modified_at_ms DESC`) reproduced the expected tie-ordering failure (`Out of order at offset 0`).
3. **`offset_windows_cover_every_asset_once_with_ties` window-of-1000 check:** Checks all 500 windows of 200 across 100,000 assets plus a 1,000-item window at offset 50,000 (instead of looping another 100 pages of 1,000, which exceeded 160 s in debug builds).

---

## 8. Known gaps and risks

- **What was hard & size (Theme A1):** Commit 1 (`65486a5`) is `+1,609/-119` lines. Running `--release` benchmarks on macOS required `PHOTOS_DEV_HOMEBREW=1` because `src-tauri/build.rs` restricts `/opt/homebrew/lib` on release profiles unless explicitly enabled. `count_assets` (~103 ms) and `offset_50000` (~138 ms) exceed 100 ms at 100k assets on Mac M4 and will likely be slower on the Windows Ryzen 7 5700U laptop.
- **What is left (not done in this branch):**
  - Commit 2 (**A2**): `GenerationQueue`, `set_wanted_thumbnails`, `get_thumbnail_stats`, 503 drops, `wantedList.ts`, `V0`/`V1` libvips mutex decision (risk 52), risk 92 `cfg(debug_assertions)` tidy.
  - Commit 3 (**B**): Cache cap migration 7, batched last-use tracking, 5 GB cap setting, LRU eviction, `cacheText.ts`, cache UI line.
  - Commit 4 (**C**): `list_folders`, `AssetFilter.folderId` subtree filtering, `FolderTree.tsx` sidebar, roving-tabindex arrow keys (D48).
  - Commit 5 (**D**): RAW Tier 1 preview extraction via ExifTool, `raw_preview` derivative kind, `raw_sample_probe`.
  - Owner manual checks (1)–(6) and Windows laptop `windows\bench-2B.txt`.

---

## 9. Questions for the human / orchestrator

1. **A1(c) >100 ms stop condition:** At 100,000 assets on Mac M4, `count_assets` takes `103.1 ms` p50 (`106.0 ms` p95) and `offset_50000` takes `137.8 ms` p50 (`143.1 ms` p95) with the current schema and indexes (`EXPLAIN QUERY PLAN` lines in Section 5.2). How should we proceed for `task/2B`?
   - Option A: Accept ~105–145 ms on Mac for `count_assets` and deep `OFFSET` jumps (which only run on scrollbar drag/refresh, while initial load `offset_0` is 0.35 ms and `keyset_50000` is 1.0 ms) and continue to Commits 2–5 (A2, B, C, D).
   - Option B: Add a covering index in a migration (or revisit whether `count_assets` / scrollbar jumps use an alternative strategy) in a revised task.

---

## 10. Proposed next task

None (stopped at A1(c) stop condition; per task rules, no next task proposed).

---

## Claims table

| Claim | Source |
|---|---|
| Commit 1 (`65486a5`) changed 16 files (`+1,609/-119`) | `git show --stat 65486a5` / Section 3 |
| `pnpm verify` passed locally on `65486a5` (244 Rust passed, 9 ignored, 5 ExifTool, 28 frontend, `AGENTS.md` 7,439 chars) | Section 5.1 (`reports/logs/verify-2026-12-05.txt`) |
| CI run `47486027347` on `65486a5` passed all 3 jobs (`cargo deny` 40s, `macos-arm64` 7m37s, `windows-x64` 15m30s) | Section 5.5 (`gh run list --branch task/2B --limit 8` and `gh run view 47486027347`) |
| `cargo deny check bans licenses sources` passed locally | Section 5.5 (`bans ok, licenses ok, sources ok`) |
| `bench_generate_catalogue_files` generated 10,000 files (15,942,898 bytes) in 2.55 s on Mac | Section 5.2 raw output |
| `bench_generate_large_jpegs` generated 24 x 4000x3000 JPEGs (min 18,398,869 bytes >= 1.5 MB) in 2.49 s on Mac | Section 5.2 raw output |
| `bench_thumbnail_throughput` measured V0 at 9.18/s (1w), 9.50/s (2w), 9.52/s (4w) | Section 5.2 raw output |
| `bench_list_pages` at 100k measured `count_assets` p50=103.101 ms / p95=106.014 ms and `offset_50000` p50=137.813 ms / p95=143.064 ms | Section 5.2 raw output |
| `"Frame meter"` is absent from the production Vite build | Section 5.3 (`grep -rn "Frame meter" dist/assets/`) |
| Mutations MA1, MA2, and MA3 (without `INDEXED BY`) failed their target tests and were reverted | Section 5.4 raw outputs |
| Zero production `unwrap`/`expect`/`panic!` or new `unsafe` or DTO path leaks in changed files | Section 5.5 greps & production-cut script |
| Signal 1 (`asset-thumb` detached spawn, no cancel in wry) and Signal 2 (`refreshSignal` / `liveRoots`) | `src-tauri/src/lib.rs:167-175`, `src/App.tsx:21-23,90-99`, `src/components/LibraryFolders.tsx:88-156`, `src/components/PhotoGrid.tsx:167-215` |
| Commits 2–5 (A2, B, C, D) and manual checks were not run | Section 1.3 & Section 8 |

---

## Concepts used (for the owner, a React developer learning Rust and Git)

1. **Scoped threads (`std::thread::scope`)**: Runs worker threads that borrow local data (like `inputs` and `processor`) safely without needing `Arc`, because Rust guarantees all threads finish before the scope exits (`src-tauri/src/bench/mod.rs:491`).
2. **Conditional compilation (`#[cfg(test)]`)**: Marks test-only modules and helpers so the compiler leaves them completely out of the production app binary (`src-tauri/src/image_pipeline/vips.rs:153`).
3. **Typed error propagation (`?` and `From`)**: Converts database or validation errors into `IpcError` automatically at function boundaries without panicking (`src-tauri/src/commands/catalog.rs:160`).
4. **Composite index ordering (`INDEXED BY`)**: Tells SQLite to scan rows directly from `(modified_at_ms DESC, id DESC)` in `idx_files_mtime` so pagination never needs a temporary sort table (`src-tauri/src/database/assets.rs:102`).
5. **Pure TypeScript windowing helpers**: Keeps sparse window eviction and stale-request checks as plain, framework-free functions so Node's built-in test runner can verify them in milliseconds (`src/lib/gridWindows.ts:18,85`).
