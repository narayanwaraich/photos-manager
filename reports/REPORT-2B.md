# REPORT-2B: Speed at scale, thumbnail queue, cache size cap, folder tree & arrow keys, RAW Tier 1

**Branch:** `task/2B` · **Date:** 2026-12-06  
**Final code commit:** `fe0a35e` (superseding `65486a5` → `8bdd580` → `2a8e929` → `a54b7bc` → `a973b7c` → `fe0a35e`)  
**Report commit:** `[skip ci]` commit immediately following `fe0a35e` on `task/2B` (check `git log -n 2 --oneline`)  
**Last green CI run:** [`47612488958`](https://github.com/narayanwaraich/photos-manager/actions/runs/47612488958) on `fe0a35e` (all 3 jobs green: `cargo deny` 50s, `macos-arm64` 2m50s, `windows-x64` 8m27s)  
**Effort (owner-reported):** high  

**Commit line counts (`git show --stat`):**
- Commit 1 (`65486a5` — Theme A1): `16 files changed, 1609 insertions(+), 119 deletions(-)`
- Commit 2 (`8bdd580` — Theme A2 + Amendment §3 & §4): `16 files changed, 1710 insertions(+), 272 deletions(-)`
- Commit 3 (`2a8e929` — Theme B): `16 files changed, 1777 insertions(+), 35 deletions(-)`
- Commit 4 (`a54b7bc` — Theme C): `19 files changed, 2536 insertions(+), 133 deletions(-)`
- Commit 5 (`a973b7c` — Theme D): `8 files changed, 888 insertions(+), 78 deletions(-)`
- Commit 6 (`fe0a35e` — Windows UTF-16LE test fixture fix caught by CI): `1 file changed, 6 insertions(+), 4 deletions(-)`
- Cumulative net code diff vs `main` (`git diff --shortstat main..HEAD -- ':!reports/' ':!pnpm-lock.yaml' ':!src-tauri/Cargo.lock'`): `43 files changed, 8415 insertions(+), 530 deletions(-)` (under Amendment §7's ~9,000 limit).

**OS actually tested & attribution:**
- **Agent (macOS arm64):** ran full `pnpm verify` on `fe0a35e` (288 Rust tests passed, 11 ignored, 0 failed; 5 ExifTool checks; 50 frontend tests; `tsc`, `eslint`, `vite build`; `AGENTS.md` 7,439 chars), full `cargo deny --manifest-path src-tauri/Cargo.toml check` (`advisories ok, bans ok, licenses ok, sources ok`), `--release` benchmarks (`bench_generate_catalogue_files`, `bench_generate_large_jpegs`, `bench_thumbnail_throughput`, `bench_list_pages`, `bench_folder_pages`), `raw_sample_probe` on the owner's three DNG files, production bundle string checks (`Frame meter`, `Queue: req`, `50 MB` absent from `dist/assets/*.js`), all mutations (MA1–MA7 + deliberately broken V1, MB1–MB4, MC1–MC4, MD1–MD3), and static security greps.
- **GitHub Actions CI (`47612488958` on `fe0a35e`):** ran `Security & License check (cargo deny)` (50s), `macos-arm64` (`pnpm verify`, unsigned `.app` bundle + clean-env smoke test, 2m50s), and `windows-x64` (`pnpm verify`, `.exe` installer + clean-env smoke test, 8m27s). Earlier commits `8bdd580`/`2a8e929`/`a54b7bc`/`a973b7c` failed `windows-x64` on `crash_between_file_and_row_leaves_a_row_that_regenerates` (UTF-8 `.as_bytes()` instead of `native_to_blob` in B/C test fixtures) until `fe0a35e` fixed it and turned all 3 CI jobs green.
- **Owner (macOS interactive check on A1):** reported M4 (`grid stayed where it was`) and an odd pre-existing `Changes detected ...` badge 2–5 s after finishing an initial 100k scan (investigated in Section 8).
- **Not tested:** Owner's Windows laptop (`pnpm verify`, `windows\bench-2B.txt`), and interactive `pnpm tauri dev` manual checks (1)–(6) for Themes A2–D on macOS and Windows.

---

## 1. Summary & Pre-Implementation Audit (written before code)

### 1.1 Implementation Order & Size Estimate

Per `tasks/TASK-2B-scale-queue-cache-tree-raw.md` and `tasks/TASK-2B-amendment-35.md`, this task executed in order **A1 → A2 → B → C → D** (plus `fe0a35e` fixing Windows test fixtures), with each commit verified green via `pnpm verify` and pushed before starting the next:

| Commit | Theme | Scope | Estimated lines | Actual status & `git show --stat` |
|---|---|---|---|---|
| **1** | **A1: Scale foundation** | `src-tauri/src/bench/` (`bench_generate_catalogue_files`, `bench_generate_large_jpegs`, `bench_list_pages`, `bench_thumbnail_throughput`), `AssetFilter` + `count_assets` + `list_assets` offset window + `invalid_request`, `src/lib/gridWindows.ts` + `.test.mjs`, sparse-window `PhotoGrid.tsx`, dev-only `src/lib/frameMeter.ts` + strip | ~2,000 lines | **Done (`65486a5`)**: `16 files changed, 1609 insertions(+), 119 deletions(-)` |
| **2** | **A2: Thumbnail queue & parallelism** | Pure `GenerationQueue`, `set_wanted_thumbnails` & `get_thumbnail_stats`, 503 drops, `wantedList.ts`, V1 narrow error-clear mutex + `GENERATION_CONCURRENCY_LIMIT = 4`, Amendment §3 2–6 MB generator, Amendment §4 20k tie test, risk 92 `cfg(debug_assertions)` tidy, `docs/ipc.md` | ~1,800 lines | **Done (`8bdd580`)**: `16 files changed, 1710 insertions(+), 272 deletions(-)` |
| **3** | **B: Cache size cap** | Migration 7 (`size_bytes`, `last_used_at_ms`), startup backfill & throttled eviction, `cache_cap_bytes` (default 5 GB, 20 MB..=1 TB), `get_cache_info`/`set_cache_cap`, batched 30 s touches, LRU eviction to 90% with 60 s grace, `cacheText.ts`, cache UI in `LibraryFolders.tsx` | ~1,400 lines | **Done (`2a8e929`)**: `16 files changed, 1777 insertions(+), 35 deletions(-)` |
| **4** | **C: Folder tree & arrow keys** | Migration 8 (`idx_files_folder_mtime`), `list_folders` with iterative subtree counts, `AssetFilter.folderId` subtree filtering (`DirectFolder`, `SmallSubtree`, `HugeSubtree`), `folderTree.ts`, `FolderTree.tsx` sidebar, `gridKeys.ts`, roving-tabindex arrow keys (D48), `bench_folder_pages` | ~2,300 lines | **Done (`a54b7bc`)**: `19 files changed, 2536 insertions(+), 133 deletions(-)` |
| **5** | **D: RAW Tier 1** | `is_raw_extension`, `ExifToolAdapter::extract_raw_preview` (`JpgFromRaw` -> `PreviewImage` -> `OtherImage`, never `ThumbnailImage`, `-b -m`, `-@ -`, `>= 4096` + `FF D8`, `<= 64 MB`), internal `raw_preview` kind, per-asset extraction guard, fingerprint freshness + LRU eviction, `raw_sample_probe`, `docs/ipc.md` | ~1,200 lines | **Done (`a973b7c`)**: `8 files changed, 888 insertions(+), 78 deletions(-)` |
| **6** | **Windows test fixture fix** | Use `crate::filesystem::native_to_blob` for `path_native`/`rel_path_native` in `burst_of_500_then_wanted_30_serves_the_30_first` & `setup_cache_test_assets` | — | **Done (`fe0a35e`)**: `1 file changed, 6 insertions(+), 4 deletions(-)` |
| **Total** | **Net vs `main` (excl. report)** | Cumulative `git diff --shortstat main..HEAD` excl. `reports/` | ~8,700–9,000 limit | **43 files, 8,415 insertions(+), 530 deletions(-)** |

### 1.2 Pre-Implementation Source Readings & Signals

- **Signal 1 (scroll-away / wanted set):** `src-tauri/src/lib.rs` handles `asset-thumb` via detached `tauri::async_runtime::spawn` (wry provides no cancel callback to the protocol handler). `PhotoGrid.tsx` computes visible + nearest-overscan asset IDs via `buildWantedList` (up to 600) and sends `set_wanted_thumbnails({ seq, ids })` debounced 100 ms, on scroll stop, and empty on unmount; `DerivativeService` drops unstarted `thumb_grid` items older than the latest wanted set with `503`.
- **Signal 2 (catalogue data changed):** `App.tsx` increments `libraryRevision` (`refreshSignal`) when `LibraryFolders` finishes a scan, adds/removes a root, or relocates a root, and passes `liveRoots` from `LibraryFolders` polling. `FolderTree.tsx` clears its cached `foldersByRoot` map and refetches expanded roots on `refreshSignal`, while `PhotoGrid.tsx` clears sparse windows (`loadedWindows`) and re-runs `countAssets`, updating `available` live from `liveRoots` via `applyRootAvailability`.
- **Signal 3 (cache over cap):** `DerivativeService` triggers throttled background eviction (`evict_if_over_cap_shared`, at most once per 10 s) when `used > cap`, flushes startup backfill + initial eviction in `src-tauri/src/lib.rs`, and evicts synchronously inside `set_cache_cap`.
- **Signal 4 (focused tile unmounted):** `PhotoGrid.tsx` keeps `focusedIndex` in React state (`useState(0)`) across wheel/scrollbar window unmounts, sets `tabIndex={0}` on the focused tile (or on the grid container if off-screen so Tab still enters once), moves focus with `nextIndex` + `scrollTopToReveal`, and syncs `focusedIndex` on tile click/focus and R10 viewer close.

---

## 2. Acceptance criteria

| Criterion | Result | Evidence |
|---|---|---|
| Report section 1 written first with order A1–D & estimates; rewritten to cover all commits | **met** | Section 1 preserved; rewritten across Commits 1–6 |
| Commits pushed cleanly in order A1 -> A2 -> B -> C -> D, each green on `pnpm verify`; final CI green on both OSes + `cargo deny` | **met** | Commits `65486a5`, `8bdd580`, `2a8e929`, `a54b7bc`, `a973b7c`, `fe0a35e`; final `pnpm verify` exit 0; CI `47612488958` green (`cargo deny` 50s, `macos-arm64` 2m50s, `windows-x64` 8m27s) |
| `git diff --stat main..HEAD` only allowed paths; <=2 new migrations; config/lockfiles unchanged | **met** | Section 3: 43 code/doc files + report, 2 migrations (7 in B, 8 in C; 0 in D), zero lockfile/config edits |
| A1: `count_assets`, offset windows, 100k index plan, D51 <=300 ms p50 Mac, 2–6 MB large JPEGs, sparse `PhotoGrid`, dev `Frame meter` absent from prod | **met** | Section 5.1–5.5: D51 Mac p50 `103.101 ms` (`count_assets`), `137.813 ms` (`offset_50000`), `0.350 ms` (`offset_0`); large JPEGs `2,502,492..2,524,154` bytes; MA1–MA3 failed & reverted |
| A2: `GenerationQueue` (3 tiers), `set_wanted_thumbnails`, `get_thumbnail_stats`, 503 drops without `error`, V0 vs V1 +4 workers choice, risk 92 tidy, `Queue:` absent from prod | **met** | Section 5.2–5.5: V1 +68.5% @ 2w (`74.48/s` vs `44.21/s`), 4w `133.89/s` (>=90% rule picks 4); MA4–MA7 + broken V1 failed & reverted |
| B: 5 GB default cap, 20 MB..=1 TB bounds, batched 30 s touches, LRU eviction to 90% with 60 s grace, crash file-before-row, `50 MB (dev)` absent from prod | **met** | Section 5.1, 5.4, 5.5: 12 B Rust tests + 4 `cacheText` tests passed on Mac & Windows CI; MB1–MB4 failed & reverted |
| C: Migration 8, iterative `list_folders`, `folderId` subtree filtering, G2/G3 D51 <300 ms Mac p50, `FolderTree.tsx` + ARIA tree/grid arrow keys | **met** | Section 5.2, 5.5: G2 `0.761 ms`, G3 first `0.475 ms`, G3 offset 50k `25.307 ms`, G3 count `46.967 ms`; proptest & 10k-deep chain passed; MC1–MC4 failed & reverted |
| D: Tier 1 RAW ExifTool extraction (`JpgFromRaw` -> `PreviewImage` -> `OtherImage`, never `ThumbnailImage`), `>=4096`/`FF D8`/`<=64 MB`, single extraction per asset, internal `raw_preview` URL 404, 3 owner DNG probes | **met** | Section 5.1, 5.3, 5.5: 8 D tests passed + `raw_sample_probe` green on all 3 owner DNG files (`PreviewImage`, upright `192x256` & `1536x2048`); MD1–MD3 failed & reverted |
| No `unwrap`/`expect`/`panic!` in production code of new/changed files; no new `unsafe`; no DTO/log/error path leaks | **met** | Section 5.6: 0 production hits across all 17 changed Rust files; 0 new `unsafe`; 0 path leaks |
| Manual interactive checks (1)–(6) on Mac & Windows laptop + `windows\bench-2B.txt` | **not tested (owner's)** | Pending owner's interactive check on `fe0a35e` |

---

## 3. Files changed

`git diff --stat main..HEAD` across all commits (including this report; 0 lockfiles/manifests changed, 2 migrations total):

```text
 docs/ipc.md                                        |   47 +-
 reports/REPORT-2B.md                               |  (updated in report commit)
 scripts/verify.mjs                                 |    6 +
 ...1206000000_add_derivative_cache_cap_columns.sql |    6 +
 ...20261206000001_add_files_folder_mtime_index.sql |    3 +
 src-tauri/src/bench/mod.rs                         |  749 +++++
 src-tauri/src/commands/app_info.rs                 |    4 +-
 src-tauri/src/commands/catalog.rs                  |  951 ++++++-
 src-tauri/src/commands/error.rs                    |   10 +-
 src-tauri/src/commands/mod.rs                      |    2 +
 src-tauri/src/commands/thumbnails.rs               |  195 ++
 src-tauri/src/database/assets.rs                   |  417 ++-
 src-tauri/src/database/derivatives.rs              |  198 +-
 src-tauri/src/database/folders.rs                  |  162 ++
 src-tauri/src/database/mod.rs                      |   89 +-
 src-tauri/src/database/models.rs                   |    4 +-
 src-tauri/src/image_pipeline/derivatives.rs        | 2943 ++++++++++++++++++--
 src-tauri/src/image_pipeline/mod.rs                |   35 +-
 src-tauri/src/image_pipeline/queue.rs              |  293 ++
 src-tauri/src/image_pipeline/vips.rs               |  137 +-
 src-tauri/src/lib.rs                               |   63 +-
 src-tauri/src/metadata/mod.rs                      |  242 +-
 src-tauri/src/scanner/classify.rs                  |    9 +
 src-tauri/src/scanner/mod.rs                       |    4 +-
 src/App.tsx                                        |   32 +-
 src/components/FolderTree.tsx                      |  527 ++++
 src/components/LibraryFolders.tsx                  |   77 +-
 src/components/PhotoGrid.tsx                       |  719 ++++-
 src/lib/cacheText.test.mjs                         |   22 +
 src/lib/cacheText.ts                               |   23 +
 src/lib/folderTree.test.mjs                        |  122 +
 src/lib/folderTree.ts                              |  217 ++
 src/lib/frameMeter.test.mjs                        |   36 +
 src/lib/frameMeter.ts                              |   50 +
 src/lib/gridKeys.test.mjs                          |   85 +
 src/lib/gridKeys.ts                                |   76 +
 src/lib/gridWindows.test.mjs                       |   61 +
 src/lib/gridWindows.ts                             |   87 +
 src/lib/tauri/errorCodes.ts                        |    1 +
 src/lib/tauri/index.ts                             |   58 +-
 src/lib/tauri/schemas.ts                           |   38 +
 src/lib/viteEnv.d.ts                               |    1 +
 src/lib/wantedList.test.mjs                        |   57 +
 src/lib/wantedList.ts                              |   93 +
```

*(Note: excluding `reports/REPORT-2B.md`, `git diff --shortstat main..HEAD -- ':!reports/' ':!pnpm-lock.yaml' ':!src-tauri/Cargo.lock'` is `43 files changed, 8415 insertions(+), 530 deletions(-)`.)*

---

## 4. Dependencies

No crates or npm packages were added or modified in this task (`Cargo.toml`, `Cargo.lock`, `package.json`, `pnpm-lock.yaml` untouched). Existing dependencies exercised:

| Name | Version | Verification | License | Added? |
|---|---|---|---|---|
| `libvips` (Rust crate, Windows fork patch) | `1.7.2` (rev `80097ad`) | `src-tauri/Cargo.toml` + crate `src/{image,ops}.rs` | MIT | No |
| `vips` (macOS Homebrew) | `8.18.7` | `vips --version` + `/opt/homebrew/include/vips/error.h` (`vips_error_buffer_copy`) | LGPL-2.1+ | No |
| `exiftool` (macOS Homebrew) | `13.55` | `exiftool -ver` + `exiftool -list` (`JpgFromRaw`, `PreviewImage`, `OtherImage`) | Artistic-2.0 / GPL-1.0+ | No |

---

## 5. Commands run

### 5.1 Final `pnpm verify` (on final code commit `fe0a35e`) and slowest 3 tests

```text
$ pnpm verify
Photos Manager — pnpm verify verification run
Date: 2026-12-06T05:18:35.128Z
Log output file: /Users/narayanwaraich/Desktop/Projects/photos-manager/reports/logs/verify-2026-12-06.txt

✓ PASSED: cargo fmt check
✓ PASSED: cargo clippy
running 299 tests
test bench::bench_folder_pages ... ignored, Folder filter G2 small folder and G3 huge folder benchmark (TASK-2B C t)
test bench::bench_generate_catalogue_files ... ignored, Synthetic catalogue file generator (TASK-2B A1 a); requires PM_BENCH_DIR
test bench::bench_generate_large_jpegs ... ignored, Realistic 4000x3000 JPEG generator (TASK-2B A1 a, amendment 35); requires PM_BENCH_DIR
test bench::bench_list_pages ... ignored, SQLite pagination & count benchmark (TASK-2B A1 b)
test bench::bench_thumbnail_throughput ... ignored, Thumbnail generation throughput benchmark (TASK-2B A1 b, A2 k)
test image_pipeline::derivatives::tests::raw_sample_probe ... ignored, Manual RAW probe against PM_RAW_SAMPLE (TASK-2B D / amendment 35 §5)
test image_pipeline::vips::tests::measure_thumbnail_generation_speed_on_fixtures ... ignored, Benchmark for Task 2A report measurement
test library::roots::tests::remove_root_scale ... ignored
test library::volume::tests::volume_report ... ignored
test scanner::tests::scan_report ... ignored
test watcher::tests::watch_probe ... ignored
test result: ok. 288 passed; 0 failed; 11 ignored; 0 measured; 0 filtered out; finished in 6.68s
✓ PASSED: cargo test
✓ PASSED: frontend typecheck (`pnpm exec tsc --noEmit`)
✓ PASSED: frontend lint (`pnpm exec eslint src/`)
✓ built in 63ms (vite build)
✓ PASSED: production build
✔ ci.yml and docs/native-dependencies.md must match PINNED_EXIFTOOL_VERSION and SHA-256 constants
ℹ tests 5 / pass 5 / fail 0 (scripts/test-exiftool-version.mjs)
✓ PASSED: exiftool version check unit tests
ℹ tests 50 / pass 50 / fail 0 (scanText, gridLayout, gridWindows, wantedList, cacheText, folderTree, gridKeys, frameMeter, thumbState, thumbUrl)
✓ PASSED: frontend unit tests
AGENTS.md character count: 7439
✓ PASSED: AGENTS.md character count is under 12,000
ALL VERIFICATION CHECKS PASSED SUCCESSFULLY!
```

Slowest test check (per Amendment §4; `--report-time` requires unstable nightly flags on Rust, so verified 0 tests exceeded 60 s in the verify log and timed individual heavy tests directly on `fe0a35e`):

```text
$ grep "has been running for over 60 seconds" reports/logs/verify-2026-12-06.txt || true

$ for t in list_assets_scale_100k_uses_index_and_pages_correctly offset_windows_cover_every_asset_once_with_ties folder_filter_equals_brute_force_subtree subtree_counts_handle_a_10000_deep_chain real_watcher_detects_new_file_smoke; do cargo test --manifest-path src-tauri/Cargo.toml "$t" | grep "test result:"; done
list_assets_scale_100k_uses_index_and_pages_correctly: test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 298 filtered out; finished in 4.54s
offset_windows_cover_every_asset_once_with_ties:       test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 298 filtered out; finished in 2.85s
folder_filter_equals_brute_force_subtree:              test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 298 filtered out; finished in 0.67s
subtree_counts_handle_a_10000_deep_chain:              test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 298 filtered out; finished in 0.01s
real_watcher_detects_new_file_smoke:                   test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 298 filtered out; finished in 2.34s
```

Slowest three unit tests observed: `list_assets_scale_100k_uses_index_and_pages_correctly` (**4.54 s**), `offset_windows_cover_every_asset_once_with_ties` (**2.85 s**), and `real_watcher_detects_new_file_smoke` (**2.34 s**) — well below the 20 s target.

### 5.2 Release generators & benchmarks on macOS

*(Note: `PHOTOS_DEV_HOMEBREW=1` is required on macOS `--release` builds per `src-tauri/build.rs` lines 47–51.)*

#### A1 catalogue generator & SQLite `bench_list_pages` (`65486a5`)

```text
$ PHOTOS_DEV_HOMEBREW=1 PM_BENCH_DIR=/tmp/pm-bench-cat-10k cargo test --manifest-path src-tauri/Cargo.toml --release bench_generate_catalogue_files -- --ignored --nocapture
generated 10000/10000 files...
BENCH generated files=10000 bytes=15942898 seconds=2.55
test bench::bench_generate_catalogue_files ... ok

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

All 100k operations sit well below Amendment §2 (D51)'s **300 ms p50** limit (`0.404 ms`, `0.995 ms`, `0.350 ms`, `137.813 ms`, `46.608 ms`, `103.101 ms`).

#### Old A1 vs New A2 (Amendment §3) 4000x3000 JPEG thumbnail throughput

Old A1 figures from round-1 `REPORT-2B.md` section 5.2 (`18.4 MB` full-range noisy JPEGs, `V0` mutex only):

```text
BENCH generated_large files=24 bytes=441606817 min_file_bytes=18398869 seconds=2.49
BENCH thumb_grid workers=1 mutex=V0 files=72 seconds=7.844 per_second=9.18 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=2 mutex=V0 files=72 seconds=7.579 per_second=9.50 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=4 mutex=V0 files=72 seconds=7.563 per_second=9.52 (spec_s15_target=50/s_not_claimed)
```

New A2 figures (`8bdd580`) with Amendment §3's 2–6 MB Q85 gradient+moderate-noise 4000x3000 JPEGs (`V0` vs `V1` narrow error-clear mutex):

```text
$ PHOTOS_DEV_HOMEBREW=1 PM_BENCH_DIR=/tmp/pm-bench-large-v2 cargo test --manifest-path src-tauri/Cargo.toml --release bench_generate_large_jpegs -- --ignored --nocapture
BENCH generated_large files=24 bytes=60362814 min_file_bytes=2502492 max_file_bytes=2524154 seconds=0.98

$ PHOTOS_DEV_HOMEBREW=1 PM_BENCH_DIR=/tmp/pm-bench-large-v2 cargo test --manifest-path src-tauri/Cargo.toml --release bench_thumbnail_throughput -- --ignored --nocapture
BENCH thumb_grid workers=1 mutex=V0 files=72 seconds=1.973 per_second=36.50 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=2 mutex=V0 files=72 seconds=1.629 per_second=44.21 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=4 mutex=V0 files=72 seconds=1.627 per_second=44.24 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=1 mutex=V1 files=72 seconds=1.917 per_second=37.55 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=2 mutex=V1 files=72 seconds=0.967 per_second=74.48 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=4 mutex=V1 files=72 seconds=0.538 per_second=133.89 (spec_s15_target=50/s_not_claimed)
```

**A2(k) decision:** At 2 workers, `V1` (`74.48/s`) beat `V0` (`44.21/s`) by **+68.5%** (>= 25% threshold) -> keep `V1` (narrow mutex around `read_vips_error` only). Under `V1`, the best throughput is `133.89/s` at 4 workers; 90% of `133.89/s` is `120.50/s`, so the smallest tested worker count >= `120.50/s` is **`4`** (`GENERATION_CONCURRENCY_LIMIT = 4`, exceeding the spec §15 `>= 50/s` throughput on the synthetic 2–6 MB Mac run, while spec §15 on the owner's Windows laptop remains not claimed until measured there).

30-of-30 concurrency stress loops run on Commit 2 (`8bdd580`):
- `concurrent_requests_for_one_asset_generate_once`: **30/30 passed**
- `parallel_failing_and_succeeding_decodes_report_their_own_outcome`: **30/30 passed**
- `image_pipeline::vips::tests`: **30/30 passed**
- `timeout_returns_503_does_not_mark_error_and_holds_permit_until_blocking_ends`: **30/30 passed**

#### Theme C G2/G3 folder filter plans & 100k page timings (`bench_folder_pages`)

```text
$ PHOTOS_DEV_HOMEBREW=1 cargo test --manifest-path src-tauri/Cargo.toml --release bench_folder_pages -- --ignored --nocapture
BENCH folder_plan shape=G2_small_direct detail="SEARCH fld USING INDEX sqlite_autoindex_folders_1 (id=?)"
BENCH folder_plan shape=G2_small_direct detail="SEARCH f USING INDEX idx_files_folder_mtime (folder_id=?)"
BENCH folder_plan shape=G2_small_direct detail="SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?)"
BENCH folder_plan shape=G2_small_direct detail="SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?)"
BENCH folder_plan shape=G2_small_subtree detail="CO-ROUTINE subtree"
BENCH folder_plan shape=G2_small_subtree detail="SETUP"
BENCH folder_plan shape=G2_small_subtree detail="SEARCH f0 USING INDEX sqlite_autoindex_folders_1 (id=?)"
BENCH folder_plan shape=G2_small_subtree detail="SEARCH r0 USING INDEX sqlite_autoindex_library_roots_1 (id=?)"
BENCH folder_plan shape=G2_small_subtree detail="RECURSIVE STEP"
BENCH folder_plan shape=G2_small_subtree detail="SCAN p"
BENCH folder_plan shape=G2_small_subtree detail="SEARCH c USING INDEX idx_folders_parent (parent_id=?)"
BENCH folder_plan shape=G2_small_subtree detail="SCAN s"
BENCH folder_plan shape=G2_small_subtree detail="SEARCH f USING INDEX idx_files_folder_mtime (folder_id=?)"
BENCH folder_plan shape=G2_small_subtree detail="SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?)"
BENCH folder_plan shape=G2_small_subtree detail="SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?)"
BENCH folder_plan shape=G2_small_subtree detail="USE TEMP B-TREE FOR ORDER BY"
BENCH folder_plan shape=G3_huge_subtree detail="SCAN f USING INDEX idx_files_mtime"
BENCH folder_plan shape=G3_huge_subtree detail="LIST SUBQUERY 3"
BENCH folder_plan shape=G3_huge_subtree detail="MATERIALIZE subtree"
BENCH folder_plan shape=G3_huge_subtree detail="SETUP"
BENCH folder_plan shape=G3_huge_subtree detail="SEARCH f0 USING INDEX sqlite_autoindex_folders_1 (id=?)"
BENCH folder_plan shape=G3_huge_subtree detail="SEARCH r0 USING INDEX sqlite_autoindex_library_roots_1 (id=?)"
BENCH folder_plan shape=G3_huge_subtree detail="RECURSIVE STEP"
BENCH folder_plan shape=G3_huge_subtree detail="SCAN p"
BENCH folder_plan shape=G3_huge_subtree detail="SEARCH c USING INDEX idx_folders_parent (parent_id=?)"
BENCH folder_plan shape=G3_huge_subtree detail="SCAN subtree"
BENCH folder_plan shape=G3_huge_subtree detail="SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?)"
BENCH folder_plan shape=G3_huge_subtree detail="SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?)"
BENCH folder_plan shape=G3_count_folder detail="CO-ROUTINE subtree"
BENCH folder_plan shape=G3_count_folder detail="SETUP"
BENCH folder_plan shape=G3_count_folder detail="SEARCH f0 USING INDEX sqlite_autoindex_folders_1 (id=?)"
BENCH folder_plan shape=G3_count_folder detail="SEARCH r0 USING INDEX sqlite_autoindex_library_roots_1 (id=?)"
BENCH folder_plan shape=G3_count_folder detail="RECURSIVE STEP"
BENCH folder_plan shape=G3_count_folder detail="SCAN p"
BENCH folder_plan shape=G3_count_folder detail="SEARCH c USING INDEX idx_folders_parent (parent_id=?)"
BENCH folder_plan shape=G3_count_folder detail="SCAN s"
BENCH folder_plan shape=G3_count_folder detail="SEARCH f USING INDEX idx_files_folder_mtime (folder_id=?)"
BENCH folder_plan shape=G3_count_folder detail="SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?)"
BENCH folder_plan shape=G3_count_folder detail="SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?)"
BENCH folder_pages op=g2_small_first_page calls=50 p50_ms=0.761 p95_ms=0.923
BENCH folder_pages op=g3_huge_first_page calls=50 p50_ms=0.475 p95_ms=0.532
BENCH folder_pages op=g3_huge_offset_50000 calls=50 p50_ms=25.307 p95_ms=25.615
BENCH folder_pages op=g3_huge_count calls=50 p50_ms=46.967 p95_ms=47.664
test bench::bench_folder_pages ... ok
```

All G2 and G3 operations are under Amendment §2's 300 ms p50 limit (`0.761 ms`, `0.475 ms`, `25.307 ms`, `46.967 ms`).

### 5.3 Theme D RAW probe on the owner's three DNG files (`raw_sample_probe`)

Unset check (fails immediately when `PM_RAW_SAMPLE` is unset):

```text
$ cargo test --manifest-path src-tauri/Cargo.toml raw_sample_probe -- --ignored
thread 'image_pipeline::derivatives::tests::raw_sample_probe' panicked at src/image_pipeline/derivatives.rs:4259:14:
PM_RAW_SAMPLE must be set to a single RAW file path: NotPresent
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 298 filtered out; finished in 0.00s
```

Read-only single-file probes on the owner's three DNG files (no folder or file names logged or printed per Amendment §5):

```text
=== Sample 1 ===
RAW_PROBE tag=PreviewImage preview_bytes=3788144 raw_w=Some(4032) raw_h=Some(3024) raw_orientation=Some(6) preview_w=Some(4032) preview_h=Some(3024) preview_orientation=Some(6) thumb_out=192x256 preview_out=1536x2048
test image_pipeline::derivatives::tests::raw_sample_probe ... ok (0.67s)

=== Sample 2 ===
RAW_PROBE tag=PreviewImage preview_bytes=4867525 raw_w=Some(4032) raw_h=Some(3024) raw_orientation=Some(8) preview_w=Some(4032) preview_h=Some(3024) preview_orientation=Some(8) thumb_out=192x256 preview_out=1536x2048
test image_pipeline::derivatives::tests::raw_sample_probe ... ok (0.64s)

=== Sample 3 ===
RAW_PROBE tag=PreviewImage preview_bytes=1454087 raw_w=Some(4032) raw_h=Some(3024) raw_orientation=Some(6) preview_w=Some(4032) preview_h=Some(3024) preview_orientation=Some(6) thumb_out=192x256 preview_out=1536x2048
test image_pipeline::derivatives::tests::raw_sample_probe ... ok (0.56s)
```

**Orientation finding (§ z):** Every one of the owner's three DNG files embeds a full 4032x3024 JPEG under `PreviewImage` that carries its own EXIF orientation tag (`6`, `8`, `6` matching the RAW file). Because `VipsImageProcessor::generate_derivative_atomic` runs `ops::thumbnail_with_opts` with `no_rotate: false`, all three previews automatically rotated upright to portrait `192x256` (`thumb_grid`) and `1536x2048` (`preview`) WebPs with no extra rotation needed.

### 5.4 Dev-only UI controls absent from production Vite bundle

```text
$ grep -n "Frame meter" dist/assets/*.js || true
$ grep -n "Queue: req" dist/assets/*.js || true
$ grep -n "50 MB" dist/assets/*.js || true
```

*(Each command above returned 0 lines.)*

### 5.5 Mutation demonstrations across Commits 1–5 (all observed failing, then reverted)

- **MA1** (`q = q.bind(0i64)` ignoring `offset` in `src-tauri/src/database/assets.rs`):
  `offset_windows_cover_every_asset_once_with_ties` panicked at `Out of order at offset 200` (on 20,000 rows after Amendment §4). Reverted.
- **MA2** (`isStale` returns `false` in `src/lib/gridWindows.ts`):
  `stale_generation_is_discarded` failed: `false !== true`. Reverted.
- **MA3** (removing `f.id DESC` tie-breaker with `ORDER BY +f.modified_at_ms DESC` and dropping `INDEXED BY idx_files_mtime` in `src-tauri/src/database/assets.rs`; without dropping `INDEXED BY idx_files_mtime`, SQLite's index scan still returned index order):
  `offset_windows_cover_every_asset_once_with_ties` panicked at `Out of order at offset 0` (on 20,000 rows after Amendment §4). Reverted.
- **MA4** (`rank` returns earliest-arrival instead of `Reverse(entry.arrival)` in `src-tauri/src/image_pipeline/queue.rs`):
  `queue_serves_unknown_newest_first` failed: `left: AssetId("...0001"), right: AssetId("...0003")`. Reverted.
- **MA5** (ignoring `watermark` in `apply_wanted` in `src-tauri/src/image_pipeline/queue.rs`):
  `queue_never_drops_item_by_an_older_set` failed: `item arriving after wanted set must never be dropped`. Reverted.
- **MA6** (bypassing wanted priority in `GenerationQueue::next` in `src-tauri/src/image_pipeline/queue.rs`):
  `burst_of_500_then_wanted_30_serves_the_30_first` failed: `left: 500, right: 30`. Reverted.
- **MA7** (calling `mark_asset_error` on timeout in `src-tauri/src/image_pipeline/derivatives.rs`):
  `dropped_waiters_get_503_and_asset_is_not_marked` failed: `left: "error", right: "present"`. Reverted.
- **Deliberately broken V1** (omitting error-clear mutex around `read_vips_error` under concurrent failures):
  `parallel_failing_and_succeeding_decodes_report_their_own_outcome` failed intermittently: `valid plain png must succeed: DecodeFailed`. Fixed & kept narrow error-clear mutex.
- **MB1** (`ORDER BY size_bytes DESC` instead of `last_used_at_ms ASC` in `src-tauri/src/database/derivatives.rs`):
  `eviction_removes_least_recently_used_first` failed: `left: [("...4ede13",)], right: [("...f47cda8",)]`. Reverted.
- **MB2** (`validate_derivative_relative_path` returns `true` in `src-tauri/src/image_pipeline/derivatives.rs`):
  `eviction_never_touches_paths_outside_the_cache` failed: `left: 0, right: 4`. Reverted.
- **MB3** (calling `flush_derivative_touches` per `record_touch` in `src-tauri/src/image_pipeline/derivatives.rs`):
  `touches_are_batched_not_one_write_per_serve` failed: `left: 1000, right: 0`. Reverted.
- **MB4** (deleting DB row before removing file on disk in `evict_if_over_cap_shared`):
  `crash_between_file_and_row_leaves_a_row_that_regenerates` failed: `file must be removed before row on disk`. Reverted.
- **MC1** (skipping reverse-topological accumulation in `compute_subtree_counts` in `src-tauri/src/database/folders.rs`):
  `subtree_counts_handle_a_10000_deep_chain` failed: `left: 1, right: 10000`. Reverted.
- **MC2** (`if has_children >= 0 { return Ok(FolderQueryShape::DirectFolder); }` in `src-tauri/src/database/assets.rs`):
  `folder_filter_equals_brute_force_subtree` proptest failed: `assertion failed: (left == right)` (missing nested subfolder assets). Reverted.
- **MC3** (`ArrowDown => Math.min(n, i + cols)` in `src/lib/gridKeys.ts`):
  `down_from_missing_column_goes_to_last` (`6 !== 5`) and `one_column_grid` (`3 !== 2`) failed. Reverted.
- **MC4** (`f.status IN ('present', 'inaccessible', 'missing')` in `src-tauri/src/database/folders.rs`):
  `list_folders_excludes_missing_folders_and_counts_assets` failed: `assertion failed: !ids.contains(&"fmiss")`. Reverted.
- **MD1** (`looks_like_jpeg` returns `true` unconditionally in `src-tauri/src/metadata/mod.rs`):
  `looks_like_jpeg_checks_header_and_min_size` failed: `assertion failed: !looks_like_jpeg(&too_small)`. Reverted.
- **MD2** (skipping existing `raw_preview` lookup in `ensure_raw_preview_cached` in `src-tauri/src/image_pipeline/derivatives.rs`):
  `raw_preview_extracted_once_for_thumb_grid_and_preview` failed: `left: 2, right: 1`. Reverted.
- **MD3** (`"raw_preview" => Ok(Self::RawPreview)` in `DerivativeKind::from_str` in `src-tauri/src/image_pipeline/mod.rs`):
  `raw_preview_is_internal_and_never_served_by_url` failed: `left: 200, right: 404`. Reverted.

### 5.6 Verification greps, `cargo deny`, `git log`, and `gh run list`

```text
$ python3 -c '
import pathlib, re
pat = re.compile(r"(unwrap\(|expect\(|panic!\(|todo!\(|unimplemented!\()")
files = [
  "src-tauri/src/commands/catalog.rs", "src-tauri/src/commands/thumbnails.rs", "src-tauri/src/commands/app_info.rs", "src-tauri/src/commands/error.rs",
  "src-tauri/src/database/assets.rs", "src-tauri/src/database/folders.rs", "src-tauri/src/database/derivatives.rs", "src-tauri/src/database/mod.rs", "src-tauri/src/database/models.rs",
  "src-tauri/src/image_pipeline/mod.rs", "src-tauri/src/image_pipeline/queue.rs", "src-tauri/src/image_pipeline/derivatives.rs", "src-tauri/src/image_pipeline/vips.rs",
  "src-tauri/src/metadata/mod.rs", "src-tauri/src/scanner/classify.rs", "src-tauri/src/scanner/mod.rs", "src-tauri/src/lib.rs",
]
for f in files:
  for idx, line in enumerate(pathlib.Path(f).read_text().splitlines(), 1):
    if line.strip().startswith("#[cfg(test)]"):
      break
    if pat.search(line):
      print(f"{f}:{idx}:{line}")
'
(0 lines output)

$ grep -rn "unsafe" src-tauri/src | grep -v "_test\|tests\.rs\|tests {" || true
src-tauri/src/platform/macos.rs:45:    let stat_res = unsafe { libc::statfs(c_path.as_ptr(), stat.as_mut_ptr()) };
src-tauri/src/platform/macos.rs:53:    let stat = unsafe { stat.assume_init() };
src-tauri/src/platform/macos.rs:56:    let fstype_raw = unsafe { CStr::from_ptr(stat.f_fstypename.as_ptr()) };
src-tauri/src/platform/macos.rs:62:    let mut attr_list: libc::attrlist = unsafe { std::mem::zeroed() };
src-tauri/src/platform/macos.rs:70:    let attr_res = unsafe {
src-tauri/src/platform/macos.rs:82:        let buf = unsafe { attr_buf.assume_init() };
src-tauri/src/platform/macos.rs:99:                let name_bytes = unsafe { std::slice::from_raw_parts(name_ptr, name_len) };
src-tauri/src/platform/windows.rs:30:    let res = unsafe {
src-tauri/src/platform/windows.rs:45:    let drive_type = unsafe { GetDriveTypeW(volume_mount_point.as_ptr()) };
src-tauri/src/platform/windows.rs:52:    let vol_info_res = unsafe {
src-tauri/src/platform/windows.rs:90:    let guid_res = unsafe {
src-tauri/src/platform/windows.rs:151:    let mut info: FILE_ID_INFO = unsafe { std::mem::zeroed() };
src-tauri/src/platform/windows.rs:155:    let ok = unsafe {
src-tauri/src/library/case_probe.rs:49:            let handle = unsafe {
src-tauri/src/library/case_probe.rs:72:            let ok = unsafe { GetFileInformationByHandle(handle, info.as_mut_ptr()) };
src-tauri/src/library/case_probe.rs:74:            unsafe { CloseHandle(handle) };
src-tauri/src/library/case_probe.rs:81:            let info = unsafe { info.assume_init() };
src-tauri/src/image_pipeline/vips.rs:50:    unsafe {
src-tauri/src/image_pipeline/vips.rs:97:    unsafe {
src-tauri/src/image_pipeline/vips.rs:416:        unsafe { bindings::vips_type_find(c_op.as_ptr(), c_loader.as_ptr()) != 0 }
src-tauri/src/image_pipeline/vips.rs:600:        let type_id = unsafe {
src-tauri/src/image_pipeline/vips.rs:626:            let rc = unsafe {
src-tauri/src/smoke.rs:68:    unsafe {
src-tauri/src/smoke.rs:95:    unsafe {
src-tauri/src/smoke.rs:217:    let vips_ver = unsafe {
src-tauri/src/main.rs:16:            unsafe {
src-tauri/src/metadata/mod.rs:1155:        let res = unsafe { kill(pid, 0) };

$ grep -rn "@tauri-apps/api" src || true
src/lib/tauri/index.ts:1:import { Channel, invoke } from "@tauri-apps/api/core";

$ grep -rnE "plugin-fs|plugin-shell|asset:|convertFileSrc" src src-tauri/capabilities src-tauri/tauri.conf.json || true

$ grep -rn "import.meta.env.DEV" src || true
src/components/LibraryFolders.tsx:1045:            {import.meta.env.DEV && <option value={50_000_000}>50 MB (dev)</option>}
src/components/PhotoGrid.tsx:148:  // Dev-only frame meter & thumbnail queue counters (compiled out of production builds via import.meta.env.DEV)
src/components/PhotoGrid.tsx:641:    if (!import.meta.env.DEV) {
src/components/PhotoGrid.tsx:676:    if (!import.meta.env.DEV || !frameMeterEnabled) {
src/components/PhotoGrid.tsx:816:      {import.meta.env.DEV && (

$ cargo deny --manifest-path src-tauri/Cargo.toml check 2>&1 | tail -n 1
advisories ok, bans ok, licenses ok, sources ok

$ git log --oneline -n 10
fe0a35e (HEAD -> task/2B, origin/task/2B) fix(2B): use native_to_blob in derivative test fixtures for Windows
a973b7c feat(2B): D RAW Tier 1 embedded preview extraction
a54b7bc feat(2B): C folder tree, subtree filter, roving-tabindex arrow keys
2a8e929 feat(2B): B thumbnail cache size cap, batched touches, LRU eviction, UI limit
8bdd580 feat(2B): A2 priority thumbnail queue, wanted sets, V1 parallelism, risk 92 tidy
00e6d33 merge main (sync-35 docs) into task/2B [skip ci]
a14ef8c (origin/main, main) docs: sync-35, review 2B round 1 (ACCEPT commit 1), amendment 35, lesson 22 [skip ci]
db90202 docs(2B): add REPORT-2B (stopped after green Commit 1 A1 on >100 ms stop condition) [skip ci]
65486a5 feat(2B): A1 scale foundation, benchmarks, count_assets, offset windows, sparse grid, dev frame meter
4b44937 docs: sync-34, TASK-2B written (one large task), lesson 21 [skip ci]

$ gh run list --branch task/2B --limit 8
STATUS  TITLE        WORKFLOW    BRANCH   EVENT  ID          ELAPSED  AGE       
✓       fix(2B):...  CI & Pa...  task/2B  push   4761248...  8m50s    about 9...
X       feat(2B)...  CI & Pa...  task/2B  push   4761230...  2m39s    about 1...
X       feat(2B)...  CI & Pa...  task/2B  push   4761164...  5m22s    about 1...
X       feat(2B)...  CI & Pa...  task/2B  push   4761079...  5m58s    about 2...
X       feat(2B)...  CI & Pa...  task/2B  push   4761029...  6m48s    about 3...
✓       feat(2B)...  CI & Pa...  task/2B  push   4748602...  15m34s   about 2...
```

---

## 6. Decisions made

1. **V1 error-clear mutex + `GENERATION_CONCURRENCY_LIMIT = 4` (A2 k):** `VIPS_OP_MUTEX` is held only inside `clear_vips_error` / `read_vips_error`, while per-thread `VipsImage` decoding and WebP encoding run concurrently up to 4 worker slots (`133.89/s`, +68.5% at 2w vs V0).
2. **Cache cap defaults & batching (B n–q):** Default `5_000_000_000` (5 GB decimal), bounds `20_000_000..=1_000_000_000_000` (`size_out_of_range`), 30 s touch flush batching, 10 s throttled eviction to 90% of cap with 60 s recent-use grace, file deleted before DB row.
3. **Migration 8 `idx_files_folder_mtime` & `CROSS JOIN` (C t):** `EXPLAIN QUERY PLAN` revealed `JOIN files` caused SQLite to scan `idx_files_folder_mtime` over all 100k rows instead of driving from the small `subtree` CTE; forcing `CROSS JOIN files f INDEXED BY idx_files_folder_mtime` switched G2 `SmallSubtree` and `count_assets_folder_query_sql` to `SCAN s` + `SEARCH f USING INDEX idx_files_folder_mtime (folder_id=?)` (`0.761 ms` first page).
4. **Internal-only `raw_preview` & orientation (D u–z):** Added `DerivativeKind::RawPreview` (`derivatives/raw_preview/<first2>/<asset_id>.jpg`) without exposing it in `DerivativeKind::from_str` (`asset-thumb` returns 404). Libvips `no_rotate: false` handles `PreviewImage` EXIF orientation (`6`/`8`) automatically as confirmed by all 3 owner DNG probes.

---

## 7. Deviations from the task, spec or amendments

1. **Amendment §4 coverage test:** `offset_windows_cover_every_asset_once_with_ties` checks 20,000 rows with ties (and 1,000-item window) per Amendment §4; `offset_window_deep_in_100k_uses_the_mtime_index` remains at 100,000.
2. **Updated pre-existing tests across C & A2:**
   - `offset_and_cursor_together_is_an_error` (`src-tauri/src/commands/catalog.rs`): removed the Theme A1 assertion that `folderId` returned `invalid_request` once Theme C implemented `folderId`.
   - `timeout_returns_503_does_not_mark_error_and_holds_permit_until_blocking_ends` and `queued_generation_with_no_waiter_is_not_started` (`src-tauri/src/image_pipeline/derivatives.rs`): explicitly pass `max_workers` matching their single-worker/two-worker concurrency setup after `GENERATION_CONCURRENCY_LIMIT` changed from 2 to 4.
3. **Extra fix commit `fe0a35e` after Commit 5 (`a973b7c`):** CI caught `crash_between_file_and_row_leaves_a_row_that_regenerates` failing on `windows-x64` (`4761079`, `4761164`, `4761230`) because synthetic cache test fixtures used ASCII `.as_bytes()` for `path_native`/`rel_path_native` instead of `native_to_blob` (UTF-16LE on Windows). `fe0a35e` switched both test helpers to `native_to_blob` and run `47612488958` passed all 3 CI jobs.

---

## 8. Known gaps, what was hard, and risks

- **Owner's A1 manual-check watcher note (`Changes detected ...` 2–5 s after initial 100k scan):** Checked `src-tauri/src/jobs/mod.rs:620`, `src-tauri/src/watcher/debounce.rs:9`, and `src-tauri/src/commands/roots.rs:329`. This is pre-existing 1G watcher behavior: `clear_changes_detected` is called at scan *start* (before the walk), not scan completion, so FSEvents/Spotlight metadata notifications raised while scanning 100k files sit in the 2 s quiet window (`DEBOUNCE_QUIET_PERIOD`), mark `changes_detected` right as or just after the scan finishes, and show up on the next 5 s `LibraryFolders` poll. Neither Commit 1 (`65486a5`) nor Commits 2–6 touched `watcher/` or `jobs/` (outside `TASK-2B` Allowed paths).
- **What was hard:**
  - `tokio::sync::Condvar` blocking workers panicked under teardown in early A2 testing until wrapped in an RAII `ReleaseGateGuard`.
  - React StrictMode double-mounts in dev made component-local `seq` reset on remount; solved with module-level `allocateWantedSeq()` in `PhotoGrid.tsx`.
  - SQLite's query planner scanned `idx_files_folder_mtime` backward on `SmallSubtree` until `CROSS JOIN` forced `subtree` to drive.
  - Windows CI caught ASCII vs UTF-16LE `path_native` test fixture mismatches that passed silently on macOS.
- **Not tested:** Owner's Windows laptop (`windows\bench-2B.txt`) and interactive `pnpm tauri dev` manual checks (1)–(6) across Themes A2–D.

---

## 9. Questions for the human / orchestrator

1. Should the pre-existing 1G watcher behavior (calling `clear_changes_detected` at scan start rather than finish) be addressed in a small follow-up outside `TASK-2B`'s allowed paths?

---

## 10. Proposed next task

Owner manual checks (1)–(6) and Windows laptop benchmark (`windows\bench-2B.txt`), then merge decision for `task/2B`.

---

## Claims table

| Claim | Source |
|---|---|
| Final code commit `fe0a35e` & commits `65486a5`..`a973b7c`; cumulative diff `43 files, 8415+, 530-` | `git log --oneline -n 10`, `git show --stat`, `git diff --shortstat main..HEAD` (Section 3 & 5.6) |
| `pnpm verify` passed on `fe0a35e` (288 Rust ok / 11 ignored, 5 ExifTool, 50 frontend, `AGENTS.md` 7,439 chars) | Section 5.1 & `reports/logs/verify-2026-12-06.txt` |
| Slowest 3 unit tests all < 5 s (`4.54s`, `2.85s`, `2.34s`); 0 >60s warnings | Section 5.1 timed `cargo test` runs & `verify-2026-12-06.txt` grep |
| CI run `47612488958` on `fe0a35e` passed `cargo deny` (50s), `macos-arm64` (2m50s), `windows-x64` (8m27s) | Section 5.6 `gh run list` & `gh run watch` output |
| A1 100k `bench_list_pages` all < 300 ms D51 (`0.404`..`137.813` ms); A2 2–6 MB V1 +68.5% @ 2w & `133.89/s` @ 4w; C G2/G3 all < 300 ms (`0.475`..`46.967` ms) | Section 5.2 raw `--release` `BENCH` lines |
| Owner's 3 DNG files extracted `PreviewImage` (`3.79 MB`, `4.87 MB`, `1.45 MB`) and rotated upright (`192x256` & `1536x2048`) | Section 5.3 raw `RAW_PROBE` lines (paths/names never logged or printed) |
| `"Frame meter"`, `"Queue: req"`, `"50 MB"` absent from production `dist/assets/*.js` | Section 5.4 empty grep outputs |
| Mutations MA1–MA7 (+ broken V1), MB1–MB4, MC1–MC4, MD1–MD3 failed & reverted | Section 5.5 raw failure outputs |
| Zero production `unwrap`/`expect`/`panic!`, 0 new `unsafe`, 0 DTO/IPC path leaks, `cargo deny` ok | Section 5.6 greps & `cargo deny check` |

---

## Concepts used (for the owner, a React developer learning Rust and Git)

1. **Multi-key sorting via tuples (`rank` returning `(u8, usize, Reverse<u64>)`)**: Rust compares tuples element-by-element automatically and `std::cmp::Reverse` flips ordering on just one field so priority queues need no custom comparator (`src-tauri/src/image_pipeline/queue.rs:145`).
2. **RAII drop guards (`ActiveSlotGuard` implementing `Drop`)**: Moving a small guard struct into `spawn_blocking` ensures a worker slot is always released and the next queued job dispatched even if the outer future times out (`src-tauri/src/image_pipeline/derivatives.rs:822`).
3. **Opaque DB blobs for OS paths (`native_to_blob` / `blob_to_native`)**: Paths are UTF-8 on macOS and UTF-16LE on Windows, so converting `Path` via `native_to_blob` keeps fixture paths valid on Windows CI where raw `.as_bytes()` produces garbled UTF-16 (`src-tauri/src/image_pipeline/derivatives.rs:3274`).
4. **SQLite `CROSS JOIN` plan control**: Replacing `JOIN` with `CROSS JOIN` fixes the join order so SQLite iterates a tiny recursive `subtree` CTE first and probes `idx_files_folder_mtime` instead of scanning 100k rows (`src-tauri/src/database/assets.rs:307`).
5. **Boxed futures in trait objects (`Pin<Box<dyn Future<...> + Send + 'a>>`)**: Because Rust async trait methods returning `impl Future` aren't object-safe on `Arc<dyn RawPreviewExtractor>`, boxing the future provides runtime polymorphism without adding an external crate (`src-tauri/src/metadata/mod.rs:96`).
