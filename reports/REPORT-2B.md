# REPORT-2B: Speed at scale, thumbnail queue, cache size cap, folder tree & arrow keys, RAW Tier 1

**Branch:** `task/2B` · **Date:** 2026-12-08  
**Final code commit:** `fe0a3e1` (`fe0a3e156d389e1bb71a64cd96472f4381db497b`) — Amendment 37 E1 (prior `e607f9a`)  
**Report commit:** `20b0264` (`20b0264e03acb348f7a45f9851c5bc1286acbfb6`, with follow-up `[skip ci]` commit recording this hash; prior `5790cae`)  
**Last green CI run:** [`48220089786`](https://github.com/narayanwaraich/photos-manager/actions/runs/48220089786) on `fe0a3e156d389e1bb71a64cd96472f4381db497b` (all 3 jobs green: `Security & License check (cargo deny)` 47s, `macos-arm64` 5m51s, `windows-x64` 8m40s)  
**Effort (owner-reported):** high  

**Commit line counts (`git show --stat`):**
- Commit 1 (`65486a5` — Theme A1): `16 files changed, 1609 insertions(+), 119 deletions(-)`
- Report 1 (`db90202` — A1 stop report `[skip ci]`): `1 file changed, 427 insertions(+)`
- Sync-35 merge (`00e6d33` `[skip ci]`): `9 files changed, 790 insertions(+), 99 deletions(-)`
- Commit 2 (`8bdd580` — Theme A2 + Amendment 35 §3 & §4): `16 files changed, 1710 insertions(+), 272 deletions(-)`
- Commit 3 (`2a8e929` — Theme B): `16 files changed, 1777 insertions(+), 35 deletions(-)`
- Commit 4 (`a54b7bc` — Theme C): `19 files changed, 2536 insertions(+), 133 deletions(-)`
- Commit 5 (`a973b7c` — Theme D): `8 files changed, 888 insertions(+), 78 deletions(-)`
- Commit 6 (`fe0a35e` — Windows UTF-16LE test fixture fix): `1 file changed, 6 insertions(+), 4 deletions(-)`
- Report 2 (`96cffb8` — A1–D report `[skip ci]`): `1 file changed, 384 insertions(+), 247 deletions(-)`
- Sync-36 merge (`cd4c197` `[skip ci]`): `9 files changed, 960 insertions(+), 119 deletions(-)`
- Commit 7 (`60eb136` — Amendment 36 Part A SQLite benchmark variants): `1 file changed, 629 insertions(+), 195 deletions(-)`
- Commit 8 (`4821ed4` — `serde_json` `1.0.154 -> 1.0.157` lockfile fix for `RUSTSEC-2026-0649` & `RUSTSEC-2026-0650`): `1 file changed, 3 insertions(+), 3 deletions(-)`
- Commit 9 (`e607f9a` — Amendment 36 Part B V1 docs/tests & RAW task-named tests): `3 files changed, 313 insertions(+), 70 deletions(-)`
- Cumulative net diff vs `main` (`git diff --shortstat main..HEAD` before this report rewrite): `45 files changed, 9674 insertions(+), 548 deletions(-)` (`44 files changed, 9110 insertions(+), 548 deletions(-)` excluding `reports/` and `pnpm-lock.yaml`).

**OS actually tested & attribution:**
- **Agent (macOS arm64):** ran full `pnpm verify` on `e607f9a` (305 Rust tests: 294 passed, 11 ignored, 0 failed; 5 ExifTool checks; 50 frontend tests; `tsc`, `eslint`, `vite build`; `AGENTS.md` 7,439 chars), `cargo deny --manifest-path src-tauri/Cargo.toml check` (`advisories ok, bans ok, licenses ok, sources ok`), `--release` benchmarks (`bench_list_pages` & `bench_folder_pages` across all 5 `PM_BENCH_SQLITE` variants `default|cache64|cache256|mmap256|nojoin` on `60eb136`; 3 repeats of `bench_thumbnail_throughput` V0/V1 on `e607f9a`), 30-of-30 concurrency loops on `e607f9a`, `raw_sample_probe` (unset check on `e607f9a`; read-only on the owner's three DNG files on `a973b7c`), production bundle checks (`Frame meter`, `Queue: req`, `50 MB` absent from `dist/assets/*.js`), all mutations (MA1–MA7, broken V1 `30/30` red, MB1–MB4, MC1–MC4, MD1–MD3 + two additional Commit 5 mutations), and static security greps.
- **GitHub Actions CI (`47905137948` on `e607f9a`):** ran `Security & License check (cargo deny)` (54s), `macos-arm64` (`pnpm verify`, unsigned `.app` bundle + clean-env smoke test, 5m55s), and `windows-x64` (`pnpm verify`, `.exe` installer + clean-env smoke test, 8m27s).
- **Owner (prior macOS & Windows A1 checks; recorded in `REVIEW-2B-36.md`):** checked A1 M1–M5 on macOS and Windows laptop and ran `windows\bench-2B-lists.txt` on the laptop (`count_assets` p50 `1,195.95 ms`, `offset_50000` p50 `2,102.3 ms`, `offset_99800` p50 `270.7 ms`).
- **Not tested (owner's — see "Not done by the agent"):** Windows laptop Part A SQLite benchmark variants, `REQUIRE_HEIC=1 pnpm verify`, `bench_thumbnail_throughput` (`windows\bench-2B.txt`), 30-run loops on the laptop, interactive `pnpm tauri dev` manual checks (1)–(6) for Themes A2–D on both machines, and optional "Changes detected" control experiment.

---

## 1. Summary & Pre-Implementation Audit (written before code)

### 1.1 Implementation Order & Size Estimate

Per `tasks/TASK-2B-scale-queue-cache-tree-raw.md`, `tasks/TASK-2B-amendment-35.md`, and `tasks/TASK-2B-amendment-36.md`, this task executed in order **A1 → A2 → B → C → D → Amendment 36 Part A → Cargo.lock advisory fix → Amendment 36 Part B → Part C (this report)**:

| Commit | Theme | Scope | Estimated lines | Actual status & `git show --stat` |
|---|---|---|---|---|
| **1** | **A1: Scale foundation** | `src-tauri/src/bench/` (`bench_generate_catalogue_files`, `bench_generate_large_jpegs`, `bench_list_pages`, `bench_thumbnail_throughput`), `AssetFilter` + `count_assets` + `list_assets` offset window + `invalid_request`, `gridWindows.ts`, sparse `PhotoGrid.tsx`, dev `frameMeter.ts` | ~2,000 lines | **Done (`65486a5`)**: `16 files changed, 1609 insertions(+), 119 deletions(-)` |
| **2** | **A2: Thumbnail queue & parallelism** | Pure `GenerationQueue`, `set_wanted_thumbnails` & `get_thumbnail_stats`, 503 drops, `wantedList.ts`, V1 narrow error-clear mutex + `GENERATION_CONCURRENCY_LIMIT = 4`, Amendment 35 §3 2–6 MB generator, Amendment 35 §4 20k tie test, risk 92 `cfg(debug_assertions)` tidy, `docs/ipc.md` | ~1,800 lines | **Done (`8bdd580`)**: `16 files changed, 1710 insertions(+), 272 deletions(-)` |
| **3** | **B: Cache size cap** | Migration 7 (`size_bytes`, `last_used_at_ms`), startup backfill & throttled eviction, `cache_cap_bytes` (default 5 GB, 20 MB..=1 TB), `get_cache_info`/`set_cache_cap`, batched 30 s touches, LRU eviction to 90% with 60 s grace, `cacheText.ts`, cache UI in `LibraryFolders.tsx` | ~1,400 lines | **Done (`2a8e929`)**: `16 files changed, 1777 insertions(+), 35 deletions(-)` |
| **4** | **C: Folder tree & arrow keys** | Migration 8 (`idx_files_folder_mtime`), `list_folders` with iterative subtree counts, `AssetFilter.folderId` subtree filtering (`DirectFolder`, `SmallSubtree`, `HugeSubtree`), `folderTree.ts`, `FolderTree.tsx` sidebar, `gridKeys.ts`, roving-tabindex arrow keys (D48), `bench_folder_pages` | ~2,300 lines | **Done (`a54b7bc`)**: `19 files changed, 2536 insertions(+), 133 deletions(-)` |
| **5** | **D: RAW Tier 1** | `is_raw_extension`, `ExifToolAdapter::extract_raw_preview` (`JpgFromRaw` -> `PreviewImage` -> `OtherImage`, never `ThumbnailImage`, `-b -m`, `-@ -`, `>= 4096` + `FF D8`, `<= 64 MB`), internal `raw_preview` kind, per-asset extraction guard, fingerprint freshness + LRU eviction, `raw_sample_probe`, `docs/ipc.md` | ~1,200 lines | **Done (`a973b7c`)**: `8 files changed, 888 insertions(+), 78 deletions(-)` |
| **6** | **Windows fixture fix** | Use `crate::filesystem::native_to_blob` for `path_native`/`rel_path_native` in A2/B derivative test helpers | — | **Done (`fe0a35e`)**: `1 file changed, 6 insertions(+), 4 deletions(-)` |
| **7** | **Amendment 36 Part A** | `PM_BENCH_SQLITE=default|cache64|cache256|mmap256|nojoin`, 3 forward + 1 reverse runs, `vmmap`/`WorkingSet64` RSS, `bench_sqlite_variant_pragmas_apply_to_pool_connections` | ~400 total (A+B) | **Done (`60eb136`)**: `1 file changed, 629 insertions(+), 195 deletions(-)` |
| **8** | **Advisory lockfile fix** | `cargo update -p serde_json --precise 1.0.157` (`RUSTSEC-2026-0649` & `RUSTSEC-2026-0650`) | — | **Done (`4821ed4`)**: `1 file changed, 3 insertions(+), 3 deletions(-)` |
| **9** | **Amendment 36 Part B** | V1 `read_vips_error` doc comment + libvips citation + D28 line refs; `extract_raw_preview_with` + `raw_prefers_largest_listed_tag_over_thumbnail`; split & add task-named RAW tests | ~400 total (A+B) | **Done (`e607f9a`)**: `3 files changed, 313 insertions(+), 70 deletions(-)` |

### 1.2 Pre-Implementation Source Readings & Signals

- **Signal 1 (scroll-away / wanted set):** `src-tauri/src/lib.rs` handles `asset-thumb` via detached `tauri::async_runtime::spawn` (wry 0.57.1 provides no cancel callback to the protocol handler). `PhotoGrid.tsx` computes visible + nearest-overscan asset IDs via `buildWantedList` (up to 600) and sends `set_wanted_thumbnails({ seq, ids })` debounced 100 ms, on scroll stop, and empty on unmount; `DerivativeService` drops unstarted `thumb_grid` items older than the latest wanted set with `503`.
- **Signal 2 (catalogue data changed):** `App.tsx` increments `libraryRevision` (`refreshSignal`) when `LibraryFolders` finishes a scan, adds/removes a root, or relocates a root, and passes `liveRoots` from `LibraryFolders` polling. `FolderTree.tsx` clears its cached `foldersByRoot` map and refetches expanded roots on `refreshSignal`, while `PhotoGrid.tsx` clears sparse windows (`loadedWindows`) and re-runs `countAssets`, updating `available` live from `liveRoots` via `applyRootAvailability`.
- **Signal 3 (cache over cap):** `DerivativeService` triggers throttled background eviction (`evict_if_over_cap_shared`, at most once per 10 s) when `used > cap`, flushes startup backfill + initial eviction in `src-tauri/src/lib.rs`, and evicts synchronously inside `set_cache_cap`.
- **Signal 4 (focused tile unmounted):** `PhotoGrid.tsx` keeps `focusedIndex` in React state (`useState(0)`) across wheel/scrollbar window unmounts, sets `tabIndex={0}` on the focused tile (or on the grid container if off-screen so Tab still enters once), moves focus with `nextIndex` + `scrollTopToReveal`, and syncs `focusedIndex` on tile click/focus and R10 viewer close.

---

## 2. Acceptance criteria

All code and Mac/CI verification criteria for `TASK-2B`, Amendment 35, and Amendment 36 are **met** beside green latest CI run [`47905137948`](https://github.com/narayanwaraich/photos-manager/actions/runs/47905137948), with the owner's manual checks and laptop runs explicitly marked `not tested (owner's)` below:

| Criterion | Result | Evidence |
|---|---|---|
| Report section 1 written first with order A1–D & estimates; rewritten to cover all commits | **met** | Section 1 preserved across Commits 1–9; rewritten here |
| Commits pushed in order A1 -> A2 -> B -> C -> D -> fix -> Part A -> `Cargo.lock` fix -> Part B; Amendment 36 Part A -> `Cargo.lock` -> Part B each green on both OSes + `cargo deny` before next | **met** | `47486027347` (`65486a5`), `47612488958` (`fe0a35e`), `47901048858` (`4821ed4`), `47905137948` (`e607f9a`); `60eb136` had `windows-x64` green and `macos-arm64` cancelled before runner assignment (`steps_len: 0`), fixed with `4821ed4` (`47901048858` green on all 3 jobs) before Part B |
| `git diff --stat main..HEAD` only allowed paths (+ orchestrator-approved `Cargo.lock` advisory fix); <=2 new migrations; `Cargo.toml`/`package.json`/`tauri.conf.json`/`capabilities/`/`deny.toml`/`ci.yml` unchanged | **met** | Section 3: 45 files, 2 migrations (7 in B, 8 in C; 0 in D), `Cargo.lock` 6-line fix approved by orchestrator in Section 9 |
| A1: `count_assets`, offset windows, 100k index plan, D51 <=300 ms p50 Mac, 2–6 MB large JPEGs, sparse `PhotoGrid`, dev `Frame meter` absent from prod | **met** | Section 5.2 & 5.4: D51 Mac p50 `0.350..137.813 ms` (A1) and `0.322..272.960 ms` (Part A `default`); large JPEGs `2,502,492..2,524,154` bytes; MA1–MA3 failed & reverted |
| Part A: `PM_BENCH_SQLITE` variants (`default|cache64|cache256|mmap256|nojoin`), 3 forward + 1 reverse runs + RSS on Mac; owner `cmd` commands prepared; `init_pool` unchanged until laptop data | **met** | Section 5.2 (`60eb136`) & Section 8.2 ("Commands for the owner"); Mac `cache64`/`mmap256` cut `offset_99800` from `~269 ms` to `~42 ms` |
| A2 + Part B: `GenerationQueue`, `set_wanted_thumbnails`, `get_thumbnail_stats`, 503 drops without `error`, V1 doc comment + libvips citation + D28 refs, broken V1 `30/30` red -> `30/30` green, 3 repeats of V0/V1 throughput, risk 92 tidy, `Queue:` absent from prod | **met** | Section 5.2, 5.4, 5.5: V1 `read_vips_error` cited (`vips.rs:24-56`), 3 throughput repeats `72.97..73.11/s` @ 2w and `125.71..132.73/s` @ 4w (next to `50/s` target, not claimed), broken V1 `red=30/30`, `V1_PARALLEL_30 green=30/30`, `CONCURRENT_ONCE_30 green=30/30`, MA4–MA7 failed & reverted |
| B: 5 GB default cap, 20 MB..=1 TB bounds, batched 30 s touches, LRU eviction to 90% with 60 s grace, crash file-before-row, `50 MB (dev)` absent from prod | **met** | Section 5.1, 5.4, 5.5: B Rust tests + 4 `cacheText` tests passed on Mac & Windows CI; MB1–MB4 failed & reverted |
| C: Migration 8, iterative `list_folders`, `folderId` subtree filtering, G2/G3 D51 <300 ms Mac p50, `FolderTree.tsx` + ARIA tree/grid arrow keys | **met** | Section 5.2, 5.5: G2 `0.761 ms` (`0.320 ms` under `cache64`), G3 first `0.475 ms`, G3 offset 50k `25.307 ms`, G3 count `46.967 ms`; proptest & 10k-deep chain passed; MC1–MC4 failed & reverted |
| D + Part B: Tier 1 RAW ExifTool extraction (`JpgFromRaw` -> `PreviewImage` -> `OtherImage`, never `ThumbnailImage`), all 9 task-named tests in tree, MD1 & MD2 as task wrote them + MD3 failed & reverted, 3 owner DNG probes | **met** | Section 5.1, 5.3, 5.5, 7: all 9 task-named RAW tests pass on Mac & Windows CI; MD1–MD3 failed & reverted; 3 owner DNG probes upright `192x256` & `1536x2048` |
| No `unwrap`/`expect`/`panic!` in production code of new/changed files; no new `unsafe`; no DTO/log/error path leaks | **met** | Section 5.6: 0 production hits across all changed Rust files (`lib.rs`, `scanner/`, and the 4 directories); 0 new `unsafe`; 0 path leaks |
| Part D (laptop `REQUIRE_HEIC=1 pnpm verify`, Part A variants, `windows\bench-2B.txt`, 30-run loops, manual checks 1–6 on both machines, optional watcher experiment) | **not tested (owner's)** | Pending owner's runs (Section 8.1 & 8.2) |

---

## 3. Files changed

`git diff --stat=200 main..HEAD` verbatim (prior to committing this rewritten `REPORT-2B.md`, without `...` or path filters) plus `git diff --shortstat main..HEAD`:

```text
 docs/ipc.md                                                              |   47 +-
 reports/REPORT-2B.md                                                     |  564 ++++++++++++++++++++++
 scripts/verify.mjs                                                       |    6 +
 src-tauri/Cargo.lock                                                     |    6 +-
 src-tauri/migrations/20261206000000_add_derivative_cache_cap_columns.sql |    6 +
 src-tauri/migrations/20261206000001_add_files_folder_mtime_index.sql     |    3 +
 src-tauri/src/bench/mod.rs                                               | 1183 +++++++++++++++++++++++++++++++++++++++++++++
 src-tauri/src/commands/app_info.rs                                       |    4 +-
 src-tauri/src/commands/catalog.rs                                        |  951 ++++++++++++++++++++++++++++++++++++-
 src-tauri/src/commands/error.rs                                          |   10 +-
 src-tauri/src/commands/mod.rs                                            |    2 +
 src-tauri/src/commands/thumbnails.rs                                     |  195 ++++++++
 src-tauri/src/database/assets.rs                                         |  417 +++++++++++++++-
 src-tauri/src/database/derivatives.rs                                    |  198 +++++++-
 src-tauri/src/database/folders.rs                                        |  162 +++++++
 src-tauri/src/database/mod.rs                                            |   89 +++-
 src-tauri/src/database/models.rs                                         |    4 +-
 src-tauri/src/image_pipeline/derivatives.rs                              | 3086 +++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++++-----------
 src-tauri/src/image_pipeline/mod.rs                                      |   35 +-
 src-tauri/src/image_pipeline/queue.rs                                    |  293 ++++++++++++
 src-tauri/src/image_pipeline/vips.rs                                     |  178 ++++++-
 src-tauri/src/lib.rs                                                     |   63 ++-
 src-tauri/src/metadata/mod.rs                                            |  325 +++++++++++--
 src-tauri/src/scanner/classify.rs                                        |    9 +
 src-tauri/src/scanner/mod.rs                                             |    4 +-
 src/App.tsx                                                              |   32 +-
 src/components/FolderTree.tsx                                            |  527 ++++++++++++++++++++
 src/components/LibraryFolders.tsx                                        |   77 ++-
 src/components/PhotoGrid.tsx                                             |  719 ++++++++++++++++++++++------
 src/lib/cacheText.test.mjs                                               |   22 +
 src/lib/cacheText.ts                                                     |   23 +
 src/lib/folderTree.test.mjs                                              |  122 +++++
 src/lib/folderTree.ts                                                    |  217 +++++++++
 src/lib/frameMeter.test.mjs                                              |   36 ++
 src/lib/frameMeter.ts                                                    |   50 ++
 src/lib/gridKeys.test.mjs                                                |   85 ++++
 src/lib/gridKeys.ts                                                      |   76 +++
 src/lib/gridWindows.test.mjs                                             |   61 +++
 src/lib/gridWindows.ts                                                   |   87 ++++
 src/lib/tauri/errorCodes.ts                                              |    1 +
 src/lib/tauri/index.ts                                                   |   58 ++-
 src/lib/tauri/schemas.ts                                                 |   38 ++
 src/lib/viteEnv.d.ts                                                     |    1 +
 src/lib/wantedList.test.mjs                                              |   57 +++
 src/lib/wantedList.ts                                                    |   93 ++++
 45 files changed, 9674 insertions(+), 548 deletions(-)

$ git diff --shortstat main..HEAD
 45 files changed, 9674 insertions(+), 548 deletions(-)
```

Exact commit `4821ed4` (`src-tauri/Cargo.lock` advisory update):

```text
$ git show 4821ed4 --stat
commit 4821ed42e07d333cbc13eb1f0e4e1b67badf0231
Author: Narayan Waraich <1070242+narayanwaraich@users.noreply.github.com>
Date:   Tue Dec 8 00:56:16 2026 +0530

    chore(deps): update serde_json to 1.0.157 for RUSTSEC-2026-0649 and RUSTSEC-2026-0650 (cssparser-macros syn edge switched by resolver)

 src-tauri/Cargo.lock | 6 +++---
 1 file changed, 3 insertions(+), 3 deletions(-)

$ git show 4821ed4 -- src-tauri/Cargo.lock
diff --git a/src-tauri/Cargo.lock b/src-tauri/Cargo.lock
index 8d53d88..6631c53 100644
--- a/src-tauri/Cargo.lock
+++ b/src-tauri/Cargo.lock
@@ -577,7 +577,7 @@ source = "registry+https://github.com/rust-lang/crates.io-index"
 checksum = "d045de693cb712d0b22c6a64be5b953f67b3ce00ab5ad3dd5d8b441886ab8e1a"
 dependencies = [
  "quote",
- "syn 3.0.9",
+ "syn 2.0.119",
 ]
 
 [[package]]
@@ -3348,9 +3348,9 @@ dependencies = [
 
 [[package]]
 name = "serde_json"
-version = "1.0.154"
+version = "1.0.157"
 source = "registry+https://github.com/rust-lang/crates.io-index"
-checksum = "e7e9cc8b1b85264074fbcc02a88680c4096b1e47df8f739dceb03bf482f04bd6"
+checksum = "debc07d7854b58dfc9e9b75c1ed833dbc8fa7e5a1458fc0c7e33d217567eb9cc"
 dependencies = [
  "itoa",
  "memchr",
```

New files added by this task:
- `src-tauri/migrations/20261206000000_add_derivative_cache_cap_columns.sql`: Migration 7 adding `size_bytes`, `last_used_at_ms`, and `idx_derivatives_last_used`.
- `src-tauri/migrations/20261206000001_add_files_folder_mtime_index.sql`: Migration 8 adding `idx_files_folder_mtime`.
- `src-tauri/src/bench/mod.rs`: `#[cfg(test)]` catalogue/large-JPEG generators, `bench_list_pages`, `bench_folder_pages`, `bench_thumbnail_throughput`, and SQLite pragma test.
- `src-tauri/src/commands/thumbnails.rs`: `set_wanted_thumbnails`, `get_thumbnail_stats`, `get_cache_info`, `set_cache_cap` commands.
- `src-tauri/src/database/folders.rs`: `list_folders` grouped query + iterative `compute_subtree_counts`.
- `src-tauri/src/image_pipeline/queue.rs`: pure 3-tier `GenerationQueue` + drop watermark logic.
- `src/components/FolderTree.tsx`: accessible left sidebar tree (`role="tree"`/`treeitem`, roving tabindex).
- `src/lib/{gridWindows,wantedList,cacheText,folderTree,gridKeys,frameMeter}.{ts,test.mjs}`: pure frontend modules and unit tests.
- `src/lib/viteEnv.d.ts`: Vite client env types for `import.meta.env.DEV`.

---

## 4. Dependencies

No crates or npm packages were added to `Cargo.toml`, `package.json`, or `pnpm-lock.yaml`. One existing locked dependency (`serde_json`) was patch-updated from `1.0.154` to `1.0.157` in `src-tauri/Cargo.lock` (`4821ed4`) by explicit orchestrator exception to resolve `RUSTSEC-2026-0649` and `RUSTSEC-2026-0650`:

| Name | Exact version | Source verified at | License | Added? |
|---|---|---|---|---|
| `serde_json` | `1.0.157` (was `1.0.154`) | `src-tauri/Cargo.lock`, `crates.io` (`RUSTSEC-2026-0649`, `RUSTSEC-2026-0650`) | MIT OR Apache-2.0 | Patch update only |
| `libvips` (Rust crate, Windows fork patch) | `1.7.2` (`rev 80097ad`) | `src-tauri/Cargo.toml`, <https://www.libvips.org/API/current/using-threads.html> (2026-12-07) | MIT | No |
| `vips` (macOS Homebrew) | `8.18.7` | `vips --version` + `/opt/homebrew/include/vips/error.h` | LGPL-2.1+ | No |
| `exiftool` (macOS Homebrew) | `13.55` | `exiftool -ver` + `exiftool -list` | Artistic-2.0 / GPL-1.0+ | No |
| SQLite (`libsqlite3-sys` bundled in `sqlx-sqlite`) | `0.30.1` (`sqlx-sqlite 0.8.6`) | `https://www.sqlite.org/pragma.html` (`cache_size`, `mmap_size`, verified 2026-12-07) + `sqlx-sqlite-0.8.6/src/options/mod.rs:355` | Public domain | No |

---

## 5. Commands run

### 5.1 Final `pnpm verify` (on final code commit `e607f9a`) and slowest 3 tests

```text
$ pnpm verify
Photos Manager — pnpm verify verification run
Date: 2026-12-07T19:49:35.340Z
Log output file: /Users/narayanwaraich/Desktop/Projects/photos-manager/reports/logs/verify-2026-12-07.txt

✓ PASSED: cargo fmt check
✓ PASSED: cargo clippy
running 305 tests
test bench::bench_folder_pages ... ignored, Folder filter G2 small folder and G3 huge folder benchmark (TASK-2B C t, amendment 36 A)
test bench::bench_generate_catalogue_files ... ignored, Synthetic catalogue file generator (TASK-2B A1 a); requires PM_BENCH_DIR
test bench::bench_generate_large_jpegs ... ignored, Realistic 4000x3000 JPEG generator (TASK-2B A1 a, amendment 35); requires PM_BENCH_DIR
test bench::bench_list_pages ... ignored, SQLite pagination & count benchmark (TASK-2B A1 b, amendment 36 A)
test bench::bench_thumbnail_throughput ... ignored, Thumbnail generation throughput benchmark (TASK-2B A1 b, A2 k)
test image_pipeline::derivatives::tests::raw_sample_probe ... ignored, Manual RAW probe against PM_RAW_SAMPLE (TASK-2B D / amendment 35 §5)
test image_pipeline::vips::tests::measure_thumbnail_generation_speed_on_fixtures ... ignored, Benchmark for Task 2A report measurement
test library::roots::tests::remove_root_scale ... ignored
test library::volume::tests::volume_report ... ignored
test scanner::tests::scan_report ... ignored
test watcher::tests::watch_probe ... ignored
test result: ok. 294 passed; 0 failed; 11 ignored; 0 measured; 0 filtered out; finished in 7.45s
✓ PASSED: cargo test
✓ PASSED: frontend typecheck (`pnpm exec tsc --noEmit`)
✓ PASSED: frontend lint (`pnpm exec eslint src/`)
✓ built in 62ms (vite build)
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

Slowest test check on `e607f9a` (after Amendment 35 §4 reduced `offset_windows_cover_every_asset_once_with_ties` to 20,000 rows; `--report-time` is nightly-only, so `verify` log checked for `>60s` warnings and top heavy tests timed directly):

```text
$ grep "has been running for over 60 seconds" reports/logs/verify-2026-12-07.txt || true

$ for t in list_assets_scale_100k_uses_index_and_pages_correctly offset_windows_cover_every_asset_once_with_ties folder_filter_equals_brute_force_subtree subtree_counts_handle_a_10000_deep_chain real_watcher_detects_new_file_smoke; do cargo test --manifest-path src-tauri/Cargo.toml "$t" | grep "test result:"; done
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 304 filtered out; finished in 4.53s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 304 filtered out; finished in 2.82s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 304 filtered out; finished in 0.44s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 304 filtered out; finished in 0.01s
test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 304 filtered out; finished in 2.34s
```

Slowest three unit tests observed: `list_assets_scale_100k_uses_index_and_pages_correctly` (**4.53 s**), `offset_windows_cover_every_asset_once_with_ties` (**2.82 s**), and `real_watcher_detects_new_file_smoke` (**2.34 s**).

### 5.2 Release generators & benchmarks on macOS

*(Note: `PHOTOS_DEV_HOMEBREW=1` is required on macOS `--release` builds per `src-tauri/build.rs:47-51`.)*

#### A1 synthetic catalogue generator (`65486a5`)

```text
$ PHOTOS_DEV_HOMEBREW=1 PM_BENCH_DIR=/tmp/pm-bench-cat-10k cargo test --manifest-path src-tauri/Cargo.toml --release bench_generate_catalogue_files -- --ignored --nocapture
generated 10000/10000 files...
BENCH generated files=10000 bytes=15942898 seconds=2.55
test bench::bench_generate_catalogue_files ... ok
```

#### Amendment 36 Part A: `bench_list_pages` across 5 SQLite variants on macOS (`60eb136`)

Process RSS is read at the end of run 4 (while the 5-connection `SqlitePool` is open) via `/bin/ps -o rss= -p <pid>` with fallback to `/usr/bin/vmmap -summary <pid>` on macOS (`Physical footprint`, `Physical footprint (peak)`, and `Writable regions ... resident=`), and `powershell -NoProfile -Command "(Get-Process -Id <pid>).WorkingSet64"` on Windows (`ps` fails with `EPERM` inside the Seatbelt sandbox, so `vmmap_summary` reported on macOS).

```text
$ PHOTOS_DEV_HOMEBREW=1 PM_BENCH_SQLITE=default cargo test --manifest-path src-tauri/Cargo.toml --release bench_list_pages -- --ignored --nocapture
BENCH sqlite_variant=default cache_size=-2000 mmap_size=0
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
BENCH list_pages variant=default total=10000 run=1 order=forward op=first_page calls=50 p50_ms=0.321 p95_ms=0.364
BENCH list_pages variant=default total=10000 run=1 order=forward op=keyset_5000 calls=50 p50_ms=0.333 p95_ms=0.376
BENCH list_pages variant=default total=10000 run=1 order=forward op=offset_0 calls=50 p50_ms=0.313 p95_ms=0.357
BENCH list_pages variant=default total=10000 run=1 order=forward op=offset_5000 calls=50 p50_ms=3.723 p95_ms=3.903
BENCH list_pages variant=default total=10000 run=1 order=forward op=offset_9800 calls=50 p50_ms=3.636 p95_ms=3.791
BENCH list_pages variant=default total=10000 run=1 order=forward op=count_assets calls=50 p50_ms=2.975 p95_ms=3.129
BENCH list_pages variant=default total=10000 run=2 order=forward op=first_page calls=50 p50_ms=0.320 p95_ms=0.351
BENCH list_pages variant=default total=10000 run=2 order=forward op=keyset_5000 calls=50 p50_ms=0.334 p95_ms=0.379
BENCH list_pages variant=default total=10000 run=2 order=forward op=offset_0 calls=50 p50_ms=0.314 p95_ms=0.354
BENCH list_pages variant=default total=10000 run=2 order=forward op=offset_5000 calls=50 p50_ms=3.733 p95_ms=4.012
BENCH list_pages variant=default total=10000 run=2 order=forward op=offset_9800 calls=50 p50_ms=3.672 p95_ms=3.838
BENCH list_pages variant=default total=10000 run=2 order=forward op=count_assets calls=50 p50_ms=2.991 p95_ms=3.234
BENCH list_pages variant=default total=10000 run=3 order=forward op=first_page calls=50 p50_ms=0.325 p95_ms=0.354
BENCH list_pages variant=default total=10000 run=3 order=forward op=keyset_5000 calls=50 p50_ms=0.335 p95_ms=0.390
BENCH list_pages variant=default total=10000 run=3 order=forward op=offset_0 calls=50 p50_ms=0.315 p95_ms=0.372
BENCH list_pages variant=default total=10000 run=3 order=forward op=offset_5000 calls=50 p50_ms=3.739 p95_ms=3.915
BENCH list_pages variant=default total=10000 run=3 order=forward op=offset_9800 calls=50 p50_ms=3.649 p95_ms=3.851
BENCH list_pages variant=default total=10000 run=3 order=forward op=count_assets calls=50 p50_ms=2.976 p95_ms=3.142
BENCH list_pages variant=default total=10000 run=4 order=reverse op=first_page calls=50 p50_ms=0.311 p95_ms=0.362
BENCH list_pages variant=default total=10000 run=4 order=reverse op=keyset_5000 calls=50 p50_ms=0.389 p95_ms=0.423
BENCH list_pages variant=default total=10000 run=4 order=reverse op=offset_0 calls=50 p50_ms=0.316 p95_ms=0.337
BENCH list_pages variant=default total=10000 run=4 order=reverse op=offset_5000 calls=50 p50_ms=3.093 p95_ms=3.257
BENCH list_pages variant=default total=10000 run=4 order=reverse op=offset_9800 calls=50 p50_ms=3.643 p95_ms=3.871
BENCH list_pages variant=default total=10000 run=4 order=reverse op=count_assets calls=50 p50_ms=3.143 p95_ms=3.368
BENCH memory scope=list_pages total=10000 variant=default method=vmmap_summary phys_footprint_bytes=10695475 phys_footprint_mb=10.20 peak_mb=10.20 writable_resident_mb=9.44
BENCH sqlite_variant=default cache_size=-2000 mmap_size=0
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
BENCH list_pages variant=default total=100000 run=1 order=forward op=first_page calls=50 p50_ms=0.825 p95_ms=0.911
BENCH list_pages variant=default total=100000 run=1 order=forward op=keyset_50000 calls=50 p50_ms=0.404 p95_ms=0.462
BENCH list_pages variant=default total=100000 run=1 order=forward op=offset_0 calls=50 p50_ms=0.762 p95_ms=0.845
BENCH list_pages variant=default total=100000 run=1 order=forward op=offset_50000 calls=50 p50_ms=22.288 p95_ms=22.928
BENCH list_pages variant=default total=100000 run=1 order=forward op=offset_99800 calls=50 p50_ms=268.482 p95_ms=271.510
BENCH list_pages variant=default total=100000 run=1 order=forward op=count_assets calls=50 p50_ms=27.684 p95_ms=28.643
BENCH list_pages variant=default total=100000 run=2 order=forward op=first_page calls=50 p50_ms=0.820 p95_ms=0.897
BENCH list_pages variant=default total=100000 run=2 order=forward op=keyset_50000 calls=50 p50_ms=0.404 p95_ms=0.458
BENCH list_pages variant=default total=100000 run=2 order=forward op=offset_0 calls=50 p50_ms=0.767 p95_ms=0.871
BENCH list_pages variant=default total=100000 run=2 order=forward op=offset_50000 calls=50 p50_ms=22.316 p95_ms=22.649
BENCH list_pages variant=default total=100000 run=2 order=forward op=offset_99800 calls=50 p50_ms=269.160 p95_ms=272.705
BENCH list_pages variant=default total=100000 run=2 order=forward op=count_assets calls=50 p50_ms=27.578 p95_ms=28.125
BENCH list_pages variant=default total=100000 run=3 order=forward op=first_page calls=50 p50_ms=0.836 p95_ms=0.952
BENCH list_pages variant=default total=100000 run=3 order=forward op=keyset_50000 calls=50 p50_ms=0.409 p95_ms=0.494
BENCH list_pages variant=default total=100000 run=3 order=forward op=offset_0 calls=50 p50_ms=0.777 p95_ms=0.916
BENCH list_pages variant=default total=100000 run=3 order=forward op=offset_50000 calls=50 p50_ms=22.620 p95_ms=25.494
BENCH list_pages variant=default total=100000 run=3 order=forward op=offset_99800 calls=50 p50_ms=272.960 p95_ms=293.734
BENCH list_pages variant=default total=100000 run=3 order=forward op=count_assets calls=50 p50_ms=28.030 p95_ms=31.794
BENCH list_pages variant=default total=100000 run=4 order=reverse op=first_page calls=50 p50_ms=0.769 p95_ms=0.882
BENCH list_pages variant=default total=100000 run=4 order=reverse op=keyset_50000 calls=50 p50_ms=0.377 p95_ms=0.431
BENCH list_pages variant=default total=100000 run=4 order=reverse op=offset_0 calls=50 p50_ms=0.808 p95_ms=0.911
BENCH list_pages variant=default total=100000 run=4 order=reverse op=offset_50000 calls=50 p50_ms=22.857 p95_ms=24.011
BENCH list_pages variant=default total=100000 run=4 order=reverse op=offset_99800 calls=50 p50_ms=272.120 p95_ms=290.154
BENCH list_pages variant=default total=100000 run=4 order=reverse op=count_assets calls=50 p50_ms=28.039 p95_ms=32.097
BENCH memory scope=list_pages total=100000 variant=default method=vmmap_summary phys_footprint_bytes=9733120 phys_footprint_mb=9.28 peak_mb=10.40 writable_resident_mb=9.69

$ PHOTOS_DEV_HOMEBREW=1 PM_BENCH_SQLITE=cache64 cargo test --manifest-path src-tauri/Cargo.toml --release bench_list_pages -- --ignored --nocapture
BENCH sqlite_variant=cache64 cache_size=-65536 mmap_size=0
BENCH list_pages variant=cache64 total=10000 run=1 order=forward op=first_page calls=50 p50_ms=0.322 p95_ms=0.395
BENCH list_pages variant=cache64 total=10000 run=1 order=forward op=keyset_5000 calls=50 p50_ms=0.325 p95_ms=0.387
BENCH list_pages variant=cache64 total=10000 run=1 order=forward op=offset_0 calls=50 p50_ms=0.313 p95_ms=0.380
BENCH list_pages variant=cache64 total=10000 run=1 order=forward op=offset_5000 calls=50 p50_ms=2.007 p95_ms=2.417
BENCH list_pages variant=cache64 total=10000 run=1 order=forward op=offset_9800 calls=50 p50_ms=3.687 p95_ms=4.045
BENCH list_pages variant=cache64 total=10000 run=1 order=forward op=count_assets calls=50 p50_ms=2.191 p95_ms=2.335
BENCH list_pages variant=cache64 total=10000 run=2 order=forward op=first_page calls=50 p50_ms=0.326 p95_ms=0.356
BENCH list_pages variant=cache64 total=10000 run=2 order=forward op=keyset_5000 calls=50 p50_ms=0.324 p95_ms=0.389
BENCH list_pages variant=cache64 total=10000 run=2 order=forward op=offset_0 calls=50 p50_ms=0.311 p95_ms=0.352
BENCH list_pages variant=cache64 total=10000 run=2 order=forward op=offset_5000 calls=50 p50_ms=2.001 p95_ms=2.295
BENCH list_pages variant=cache64 total=10000 run=2 order=forward op=offset_9800 calls=50 p50_ms=3.736 p95_ms=3.990
BENCH list_pages variant=cache64 total=10000 run=2 order=forward op=count_assets calls=50 p50_ms=2.192 p95_ms=2.334
BENCH list_pages variant=cache64 total=10000 run=3 order=forward op=first_page calls=50 p50_ms=0.319 p95_ms=0.368
BENCH list_pages variant=cache64 total=10000 run=3 order=forward op=keyset_5000 calls=50 p50_ms=0.324 p95_ms=0.401
BENCH list_pages variant=cache64 total=10000 run=3 order=forward op=offset_0 calls=50 p50_ms=0.311 p95_ms=0.379
BENCH list_pages variant=cache64 total=10000 run=3 order=forward op=offset_5000 calls=50 p50_ms=2.007 p95_ms=2.259
BENCH list_pages variant=cache64 total=10000 run=3 order=forward op=offset_9800 calls=50 p50_ms=3.679 p95_ms=3.912
BENCH list_pages variant=cache64 total=10000 run=3 order=forward op=count_assets calls=50 p50_ms=2.181 p95_ms=2.340
BENCH list_pages variant=cache64 total=10000 run=4 order=reverse op=first_page calls=50 p50_ms=0.308 p95_ms=0.344
BENCH list_pages variant=cache64 total=10000 run=4 order=reverse op=keyset_5000 calls=50 p50_ms=0.322 p95_ms=0.364
BENCH list_pages variant=cache64 total=10000 run=4 order=reverse op=offset_0 calls=50 p50_ms=0.311 p95_ms=0.351
BENCH list_pages variant=cache64 total=10000 run=4 order=reverse op=offset_5000 calls=50 p50_ms=2.016 p95_ms=2.192
BENCH list_pages variant=cache64 total=10000 run=4 order=reverse op=offset_9800 calls=50 p50_ms=3.662 p95_ms=3.838
BENCH list_pages variant=cache64 total=10000 run=4 order=reverse op=count_assets calls=50 p50_ms=2.163 p95_ms=2.318
BENCH memory scope=list_pages total=10000 variant=cache64 method=vmmap_summary phys_footprint_bytes=11429478 phys_footprint_mb=10.90 peak_mb=10.90 writable_resident_mb=10.10
BENCH sqlite_variant=cache64 cache_size=-65536 mmap_size=0
BENCH list_pages variant=cache64 total=100000 run=1 order=forward op=first_page calls=50 p50_ms=0.369 p95_ms=0.407
BENCH list_pages variant=cache64 total=100000 run=1 order=forward op=keyset_50000 calls=50 p50_ms=0.359 p95_ms=0.410
BENCH list_pages variant=cache64 total=100000 run=1 order=forward op=offset_0 calls=50 p50_ms=0.328 p95_ms=0.405
BENCH list_pages variant=cache64 total=100000 run=1 order=forward op=offset_50000 calls=50 p50_ms=21.174 p95_ms=22.094
BENCH list_pages variant=cache64 total=100000 run=1 order=forward op=offset_99800 calls=50 p50_ms=41.876 p95_ms=42.707
BENCH list_pages variant=cache64 total=100000 run=1 order=forward op=count_assets calls=50 p50_ms=25.488 p95_ms=26.547
BENCH list_pages variant=cache64 total=100000 run=2 order=forward op=first_page calls=50 p50_ms=0.366 p95_ms=0.392
BENCH list_pages variant=cache64 total=100000 run=2 order=forward op=keyset_50000 calls=50 p50_ms=0.356 p95_ms=0.374
BENCH list_pages variant=cache64 total=100000 run=2 order=forward op=offset_0 calls=50 p50_ms=0.322 p95_ms=0.351
BENCH list_pages variant=cache64 total=100000 run=2 order=forward op=offset_50000 calls=50 p50_ms=21.242 p95_ms=23.047
BENCH list_pages variant=cache64 total=100000 run=2 order=forward op=offset_99800 calls=50 p50_ms=42.056 p95_ms=46.448
BENCH list_pages variant=cache64 total=100000 run=2 order=forward op=count_assets calls=50 p50_ms=25.604 p95_ms=26.389
BENCH list_pages variant=cache64 total=100000 run=3 order=forward op=first_page calls=50 p50_ms=0.372 p95_ms=0.437
BENCH list_pages variant=cache64 total=100000 run=3 order=forward op=keyset_50000 calls=50 p50_ms=0.361 p95_ms=0.431
BENCH list_pages variant=cache64 total=100000 run=3 order=forward op=offset_0 calls=50 p50_ms=0.325 p95_ms=0.374
BENCH list_pages variant=cache64 total=100000 run=3 order=forward op=offset_50000 calls=50 p50_ms=21.340 p95_ms=23.019
BENCH list_pages variant=cache64 total=100000 run=3 order=forward op=offset_99800 calls=50 p50_ms=42.179 p95_ms=44.376
BENCH list_pages variant=cache64 total=100000 run=3 order=forward op=count_assets calls=50 p50_ms=25.576 p95_ms=27.455
BENCH list_pages variant=cache64 total=100000 run=4 order=reverse op=first_page calls=50 p50_ms=0.327 p95_ms=0.373
BENCH list_pages variant=cache64 total=100000 run=4 order=reverse op=keyset_50000 calls=50 p50_ms=0.361 p95_ms=0.411
BENCH list_pages variant=cache64 total=100000 run=4 order=reverse op=offset_0 calls=50 p50_ms=0.351 p95_ms=0.401
BENCH list_pages variant=cache64 total=100000 run=4 order=reverse op=offset_50000 calls=50 p50_ms=21.663 p95_ms=22.645
BENCH list_pages variant=cache64 total=100000 run=4 order=reverse op=offset_99800 calls=50 p50_ms=42.369 p95_ms=44.347
BENCH list_pages variant=cache64 total=100000 run=4 order=reverse op=count_assets calls=50 p50_ms=25.821 p95_ms=27.582
BENCH memory scope=list_pages total=100000 variant=cache64 method=vmmap_summary phys_footprint_bytes=64487424 phys_footprint_mb=61.50 peak_mb=61.50 writable_resident_mb=60.80

$ PHOTOS_DEV_HOMEBREW=1 PM_BENCH_SQLITE=cache256 cargo test --manifest-path src-tauri/Cargo.toml --release bench_list_pages -- --ignored --nocapture
BENCH sqlite_variant=cache256 cache_size=-262144 mmap_size=0
BENCH list_pages variant=cache256 total=10000 run=1 order=forward op=first_page calls=50 p50_ms=0.327 p95_ms=0.367
BENCH list_pages variant=cache256 total=10000 run=1 order=forward op=keyset_5000 calls=50 p50_ms=0.325 p95_ms=0.457
BENCH list_pages variant=cache256 total=10000 run=1 order=forward op=offset_0 calls=50 p50_ms=0.315 p95_ms=0.406
BENCH list_pages variant=cache256 total=10000 run=1 order=forward op=offset_5000 calls=50 p50_ms=2.015 p95_ms=2.245
BENCH list_pages variant=cache256 total=10000 run=1 order=forward op=offset_9800 calls=50 p50_ms=3.701 p95_ms=3.889
BENCH list_pages variant=cache256 total=10000 run=1 order=forward op=count_assets calls=50 p50_ms=2.192 p95_ms=2.386
BENCH list_pages variant=cache256 total=10000 run=2 order=forward op=first_page calls=50 p50_ms=0.327 p95_ms=0.423
BENCH list_pages variant=cache256 total=10000 run=2 order=forward op=keyset_5000 calls=50 p50_ms=0.326 p95_ms=0.373
BENCH list_pages variant=cache256 total=10000 run=2 order=forward op=offset_0 calls=50 p50_ms=0.318 p95_ms=0.412
BENCH list_pages variant=cache256 total=10000 run=2 order=forward op=offset_5000 calls=50 p50_ms=2.011 p95_ms=2.242
BENCH list_pages variant=cache256 total=10000 run=2 order=forward op=offset_9800 calls=50 p50_ms=3.668 p95_ms=3.904
BENCH list_pages variant=cache256 total=10000 run=2 order=forward op=count_assets calls=50 p50_ms=2.185 p95_ms=2.396
BENCH list_pages variant=cache256 total=10000 run=3 order=forward op=first_page calls=50 p50_ms=0.326 p95_ms=0.375
BENCH list_pages variant=cache256 total=10000 run=3 order=forward op=keyset_5000 calls=50 p50_ms=0.326 p95_ms=0.467
BENCH list_pages variant=cache256 total=10000 run=3 order=forward op=offset_0 calls=50 p50_ms=0.317 p95_ms=0.349
BENCH list_pages variant=cache256 total=10000 run=3 order=forward op=offset_5000 calls=50 p50_ms=2.008 p95_ms=2.223
BENCH list_pages variant=cache256 total=10000 run=3 order=forward op=offset_9800 calls=50 p50_ms=3.695 p95_ms=3.951
BENCH list_pages variant=cache256 total=10000 run=3 order=forward op=count_assets calls=50 p50_ms=2.198 p95_ms=2.353
BENCH list_pages variant=cache256 total=10000 run=4 order=reverse op=first_page calls=50 p50_ms=0.310 p95_ms=0.454
BENCH list_pages variant=cache256 total=10000 run=4 order=reverse op=keyset_5000 calls=50 p50_ms=0.329 p95_ms=0.402
BENCH list_pages variant=cache256 total=10000 run=4 order=reverse op=offset_0 calls=50 p50_ms=0.315 p95_ms=0.364
BENCH list_pages variant=cache256 total=10000 run=4 order=reverse op=offset_5000 calls=50 p50_ms=2.030 p95_ms=2.207
BENCH list_pages variant=cache256 total=10000 run=4 order=reverse op=offset_9800 calls=50 p50_ms=3.654 p95_ms=3.881
BENCH list_pages variant=cache256 total=10000 run=4 order=reverse op=count_assets calls=50 p50_ms=2.188 p95_ms=2.355
BENCH memory scope=list_pages total=10000 variant=cache256 method=vmmap_summary phys_footprint_bytes=11324621 phys_footprint_mb=10.80 peak_mb=10.80 writable_resident_mb=10.10
BENCH sqlite_variant=cache256 cache_size=-262144 mmap_size=0
BENCH list_pages variant=cache256 total=100000 run=1 order=forward op=first_page calls=50 p50_ms=0.378 p95_ms=0.472
BENCH list_pages variant=cache256 total=100000 run=1 order=forward op=keyset_50000 calls=50 p50_ms=0.361 p95_ms=0.394
BENCH list_pages variant=cache256 total=100000 run=1 order=forward op=offset_0 calls=50 p50_ms=0.326 p95_ms=0.354
BENCH list_pages variant=cache256 total=100000 run=1 order=forward op=offset_50000 calls=50 p50_ms=21.135 p95_ms=21.594
BENCH list_pages variant=cache256 total=100000 run=1 order=forward op=offset_99800 calls=50 p50_ms=41.726 p95_ms=42.644
BENCH list_pages variant=cache256 total=100000 run=1 order=forward op=count_assets calls=50 p50_ms=25.499 p95_ms=26.129
BENCH list_pages variant=cache256 total=100000 run=2 order=forward op=first_page calls=50 p50_ms=0.386 p95_ms=0.540
BENCH list_pages variant=cache256 total=100000 run=2 order=forward op=keyset_50000 calls=50 p50_ms=0.364 p95_ms=0.491
BENCH list_pages variant=cache256 total=100000 run=2 order=forward op=offset_0 calls=50 p50_ms=0.329 p95_ms=0.409
BENCH list_pages variant=cache256 total=100000 run=2 order=forward op=offset_50000 calls=50 p50_ms=21.169 p95_ms=22.402
BENCH list_pages variant=cache256 total=100000 run=2 order=forward op=offset_99800 calls=50 p50_ms=41.796 p95_ms=42.314
BENCH list_pages variant=cache256 total=100000 run=2 order=forward op=count_assets calls=50 p50_ms=25.678 p95_ms=27.064
BENCH list_pages variant=cache256 total=100000 run=3 order=forward op=first_page calls=50 p50_ms=0.376 p95_ms=0.420
BENCH list_pages variant=cache256 total=100000 run=3 order=forward op=keyset_50000 calls=50 p50_ms=0.360 p95_ms=0.391
BENCH list_pages variant=cache256 total=100000 run=3 order=forward op=offset_0 calls=50 p50_ms=0.332 p95_ms=0.383
BENCH list_pages variant=cache256 total=100000 run=3 order=forward op=offset_50000 calls=50 p50_ms=21.178 p95_ms=21.859
BENCH list_pages variant=cache256 total=100000 run=3 order=forward op=offset_99800 calls=50 p50_ms=41.800 p95_ms=44.307
BENCH list_pages variant=cache256 total=100000 run=3 order=forward op=count_assets calls=50 p50_ms=25.646 p95_ms=26.454
BENCH list_pages variant=cache256 total=100000 run=4 order=reverse op=first_page calls=50 p50_ms=0.327 p95_ms=0.385
BENCH list_pages variant=cache256 total=100000 run=4 order=reverse op=keyset_50000 calls=50 p50_ms=0.353 p95_ms=0.429
BENCH list_pages variant=cache256 total=100000 run=4 order=reverse op=offset_0 calls=50 p50_ms=0.352 p95_ms=0.408
BENCH list_pages variant=cache256 total=100000 run=4 order=reverse op=offset_50000 calls=50 p50_ms=21.218 p95_ms=22.301
BENCH list_pages variant=cache256 total=100000 run=4 order=reverse op=offset_99800 calls=50 p50_ms=42.039 p95_ms=44.770
BENCH list_pages variant=cache256 total=100000 run=4 order=reverse op=count_assets calls=50 p50_ms=25.666 p95_ms=29.042
BENCH memory scope=list_pages total=100000 variant=cache256 method=vmmap_summary phys_footprint_bytes=64592282 phys_footprint_mb=61.60 peak_mb=61.60 writable_resident_mb=60.80

$ PHOTOS_DEV_HOMEBREW=1 PM_BENCH_SQLITE=mmap256 cargo test --manifest-path src-tauri/Cargo.toml --release bench_list_pages -- --ignored --nocapture
BENCH sqlite_variant=mmap256 cache_size=-2000 mmap_size=268435456
BENCH list_pages variant=mmap256 total=10000 run=1 order=forward op=first_page calls=50 p50_ms=0.327 p95_ms=0.363
BENCH list_pages variant=mmap256 total=10000 run=1 order=forward op=keyset_5000 calls=50 p50_ms=0.331 p95_ms=0.394
BENCH list_pages variant=mmap256 total=10000 run=1 order=forward op=offset_0 calls=50 p50_ms=0.316 p95_ms=0.349
BENCH list_pages variant=mmap256 total=10000 run=1 order=forward op=offset_5000 calls=50 p50_ms=2.007 p95_ms=2.221
BENCH list_pages variant=mmap256 total=10000 run=1 order=forward op=offset_9800 calls=50 p50_ms=3.682 p95_ms=3.938
BENCH list_pages variant=mmap256 total=10000 run=1 order=forward op=count_assets calls=50 p50_ms=2.205 p95_ms=2.376
BENCH list_pages variant=mmap256 total=10000 run=2 order=forward op=first_page calls=50 p50_ms=0.325 p95_ms=0.386
BENCH list_pages variant=mmap256 total=10000 run=2 order=forward op=keyset_5000 calls=50 p50_ms=0.329 p95_ms=0.372
BENCH list_pages variant=mmap256 total=10000 run=2 order=forward op=offset_0 calls=50 p50_ms=0.319 p95_ms=0.360
BENCH list_pages variant=mmap256 total=10000 run=2 order=forward op=offset_5000 calls=50 p50_ms=2.024 p95_ms=2.200
BENCH list_pages variant=mmap256 total=10000 run=2 order=forward op=offset_9800 calls=50 p50_ms=3.706 p95_ms=3.919
BENCH list_pages variant=mmap256 total=10000 run=2 order=forward op=count_assets calls=50 p50_ms=2.197 p95_ms=2.341
BENCH list_pages variant=mmap256 total=10000 run=3 order=forward op=first_page calls=50 p50_ms=0.327 p95_ms=0.421
BENCH list_pages variant=mmap256 total=10000 run=3 order=forward op=keyset_5000 calls=50 p50_ms=0.333 p95_ms=0.376
BENCH list_pages variant=mmap256 total=10000 run=3 order=forward op=offset_0 calls=50 p50_ms=0.317 p95_ms=0.361
BENCH list_pages variant=mmap256 total=10000 run=3 order=forward op=offset_5000 calls=50 p50_ms=2.042 p95_ms=2.226
BENCH list_pages variant=mmap256 total=10000 run=3 order=forward op=offset_9800 calls=50 p50_ms=3.700 p95_ms=3.956
BENCH list_pages variant=mmap256 total=10000 run=3 order=forward op=count_assets calls=50 p50_ms=2.209 p95_ms=2.349
BENCH list_pages variant=mmap256 total=10000 run=4 order=reverse op=first_page calls=50 p50_ms=0.312 p95_ms=0.354
BENCH list_pages variant=mmap256 total=10000 run=4 order=reverse op=keyset_5000 calls=50 p50_ms=0.331 p95_ms=0.359
BENCH list_pages variant=mmap256 total=10000 run=4 order=reverse op=offset_0 calls=50 p50_ms=0.315 p95_ms=0.380
BENCH list_pages variant=mmap256 total=10000 run=4 order=reverse op=offset_5000 calls=50 p50_ms=2.039 p95_ms=2.259
BENCH list_pages variant=mmap256 total=10000 run=4 order=reverse op=offset_9800 calls=50 p50_ms=3.703 p95_ms=3.861
BENCH list_pages variant=mmap256 total=10000 run=4 order=reverse op=count_assets calls=50 p50_ms=2.187 p95_ms=2.364
BENCH memory scope=list_pages total=10000 variant=mmap256 method=vmmap_summary phys_footprint_bytes=8176640 phys_footprint_mb=7.80 peak_mb=7.80 writable_resident_mb=7.05
BENCH sqlite_variant=mmap256 cache_size=-2000 mmap_size=268435456
BENCH list_pages variant=mmap256 total=100000 run=1 order=forward op=first_page calls=50 p50_ms=0.377 p95_ms=0.435
BENCH list_pages variant=mmap256 total=100000 run=1 order=forward op=keyset_50000 calls=50 p50_ms=0.363 p95_ms=0.421
BENCH list_pages variant=mmap256 total=100000 run=1 order=forward op=offset_0 calls=50 p50_ms=0.338 p95_ms=0.370
BENCH list_pages variant=mmap256 total=100000 run=1 order=forward op=offset_50000 calls=50 p50_ms=21.625 p95_ms=23.209
BENCH list_pages variant=mmap256 total=100000 run=1 order=forward op=offset_99800 calls=50 p50_ms=42.923 p95_ms=44.470
BENCH list_pages variant=mmap256 total=100000 run=1 order=forward op=count_assets calls=50 p50_ms=26.220 p95_ms=27.307
BENCH list_pages variant=mmap256 total=100000 run=2 order=forward op=first_page calls=50 p50_ms=0.377 p95_ms=0.420
BENCH list_pages variant=mmap256 total=100000 run=2 order=forward op=keyset_50000 calls=50 p50_ms=0.361 p95_ms=0.454
BENCH list_pages variant=mmap256 total=100000 run=2 order=forward op=offset_0 calls=50 p50_ms=0.332 p95_ms=0.372
BENCH list_pages variant=mmap256 total=100000 run=2 order=forward op=offset_50000 calls=50 p50_ms=21.642 p95_ms=22.845
BENCH list_pages variant=mmap256 total=100000 run=2 order=forward op=offset_99800 calls=50 p50_ms=42.750 p95_ms=43.840
BENCH list_pages variant=mmap256 total=100000 run=2 order=forward op=count_assets calls=50 p50_ms=26.100 p95_ms=27.311
BENCH list_pages variant=mmap256 total=100000 run=3 order=forward op=first_page calls=50 p50_ms=0.369 p95_ms=0.412
BENCH list_pages variant=mmap256 total=100000 run=3 order=forward op=keyset_50000 calls=50 p50_ms=0.362 p95_ms=0.419
BENCH list_pages variant=mmap256 total=100000 run=3 order=forward op=offset_0 calls=50 p50_ms=0.337 p95_ms=0.429
BENCH list_pages variant=mmap256 total=100000 run=3 order=forward op=offset_50000 calls=50 p50_ms=21.538 p95_ms=22.203
BENCH list_pages variant=mmap256 total=100000 run=3 order=forward op=offset_99800 calls=50 p50_ms=42.748 p95_ms=44.044
BENCH list_pages variant=mmap256 total=100000 run=3 order=forward op=count_assets calls=50 p50_ms=26.247 p95_ms=27.547
BENCH list_pages variant=mmap256 total=100000 run=4 order=reverse op=first_page calls=50 p50_ms=0.333 p95_ms=0.376
BENCH list_pages variant=mmap256 total=100000 run=4 order=reverse op=keyset_50000 calls=50 p50_ms=0.357 p95_ms=0.421
BENCH list_pages variant=mmap256 total=100000 run=4 order=reverse op=offset_0 calls=50 p50_ms=0.350 p95_ms=0.389
BENCH list_pages variant=mmap256 total=100000 run=4 order=reverse op=offset_50000 calls=50 p50_ms=21.671 p95_ms=22.302
BENCH list_pages variant=mmap256 total=100000 run=4 order=reverse op=offset_99800 calls=50 p50_ms=42.579 p95_ms=43.941
BENCH list_pages variant=mmap256 total=100000 run=4 order=reverse op=count_assets calls=50 p50_ms=26.164 p95_ms=27.886
BENCH memory scope=list_pages total=100000 variant=mmap256 method=vmmap_summary phys_footprint_bytes=8406016 phys_footprint_mb=8.02 peak_mb=8.02 writable_resident_mb=7.27

$ PHOTOS_DEV_HOMEBREW=1 PM_BENCH_SQLITE=nojoin cargo test --manifest-path src-tauri/Cargo.toml --release bench_list_pages -- --ignored --nocapture
BENCH sqlite_variant=nojoin cache_size=-2000 mmap_size=0
BENCH plan total=100000 shape=count_assets_nojoin detail="SCAN a"
BENCH plan total=100000 shape=count_assets_nojoin detail="SEARCH f USING INDEX sqlite_autoindex_files_1 (id=?)"
BENCH list_pages variant=nojoin total=10000 run=1 order=forward op=count_assets_nojoin calls=50 p50_ms=2.550 p95_ms=2.728
BENCH list_pages variant=nojoin total=10000 run=2 order=forward op=count_assets_nojoin calls=50 p50_ms=2.599 p95_ms=2.837
BENCH list_pages variant=nojoin total=10000 run=3 order=forward op=count_assets_nojoin calls=50 p50_ms=2.524 p95_ms=2.707
BENCH list_pages variant=nojoin total=10000 run=4 order=reverse op=count_assets_nojoin calls=50 p50_ms=2.673 p95_ms=2.865
BENCH memory scope=list_pages total=10000 variant=nojoin method=vmmap_summary phys_footprint_bytes=10590618 phys_footprint_mb=10.10 peak_mb=10.10 writable_resident_mb=9.36
BENCH list_pages variant=nojoin total=100000 run=1 order=forward op=first_page calls=50 p50_ms=0.830 p95_ms=0.901
BENCH list_pages variant=nojoin total=100000 run=1 order=forward op=keyset_50000 calls=50 p50_ms=0.400 p95_ms=0.467
BENCH list_pages variant=nojoin total=100000 run=1 order=forward op=offset_0 calls=50 p50_ms=0.769 p95_ms=0.855
BENCH list_pages variant=nojoin total=100000 run=1 order=forward op=offset_50000 calls=50 p50_ms=22.732 p95_ms=23.173
BENCH list_pages variant=nojoin total=100000 run=1 order=forward op=offset_99800 calls=50 p50_ms=273.880 p95_ms=277.444
BENCH list_pages variant=nojoin total=100000 run=1 order=forward op=count_assets_nojoin calls=50 p50_ms=23.135 p95_ms=24.325
BENCH list_pages variant=nojoin total=100000 run=2 order=forward op=first_page calls=50 p50_ms=0.842 p95_ms=0.914
BENCH list_pages variant=nojoin total=100000 run=2 order=forward op=keyset_50000 calls=50 p50_ms=0.401 p95_ms=0.479
BENCH list_pages variant=nojoin total=100000 run=2 order=forward op=offset_0 calls=50 p50_ms=0.775 p95_ms=0.910
BENCH list_pages variant=nojoin total=100000 run=2 order=forward op=offset_50000 calls=50 p50_ms=22.777 p95_ms=23.508
BENCH list_pages variant=nojoin total=100000 run=2 order=forward op=offset_99800 calls=50 p50_ms=277.446 p95_ms=289.735
BENCH list_pages variant=nojoin total=100000 run=2 order=forward op=count_assets_nojoin calls=50 p50_ms=23.253 p95_ms=24.255
BENCH list_pages variant=nojoin total=100000 run=3 order=forward op=first_page calls=50 p50_ms=0.845 p95_ms=0.945
BENCH list_pages variant=nojoin total=100000 run=3 order=forward op=keyset_50000 calls=50 p50_ms=0.401 p95_ms=0.470
BENCH list_pages variant=nojoin total=100000 run=3 order=forward op=offset_0 calls=50 p50_ms=0.782 p95_ms=0.928
BENCH list_pages variant=nojoin total=100000 run=3 order=forward op=offset_50000 calls=50 p50_ms=22.869 p95_ms=23.618
BENCH list_pages variant=nojoin total=100000 run=3 order=forward op=offset_99800 calls=50 p50_ms=276.220 p95_ms=288.218
BENCH list_pages variant=nojoin total=100000 run=3 order=forward op=count_assets_nojoin calls=50 p50_ms=23.262 p95_ms=24.331
BENCH list_pages variant=nojoin total=100000 run=4 order=reverse op=first_page calls=50 p50_ms=0.765 p95_ms=0.890
BENCH list_pages variant=nojoin total=100000 run=4 order=reverse op=keyset_50000 calls=50 p50_ms=0.372 p95_ms=0.462
BENCH list_pages variant=nojoin total=100000 run=4 order=reverse op=offset_0 calls=50 p50_ms=0.802 p95_ms=0.933
BENCH list_pages variant=nojoin total=100000 run=4 order=reverse op=offset_50000 calls=50 p50_ms=22.860 p95_ms=23.183
BENCH list_pages variant=nojoin total=100000 run=4 order=reverse op=offset_99800 calls=50 p50_ms=272.814 p95_ms=275.011
BENCH list_pages variant=nojoin total=100000 run=4 order=reverse op=count_assets_nojoin calls=50 p50_ms=23.226 p95_ms=24.013
BENCH memory scope=list_pages total=100000 variant=nojoin method=vmmap_summary phys_footprint_bytes=9798656 phys_footprint_mb=9.34 peak_mb=10.40 writable_resident_mb=9.66
```

#### Amendment 36 Part A: `bench_folder_pages` (G2/G3 plans & all 5 variants) on macOS (`60eb136`)

```text
$ PHOTOS_DEV_HOMEBREW=1 PM_BENCH_SQLITE=default cargo test --manifest-path src-tauri/Cargo.toml --release bench_folder_pages -- --ignored --nocapture
BENCH sqlite_variant=default cache_size=-2000 mmap_size=0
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
BENCH folder_pages variant=default run=1 order=forward op=g2_small_first_page calls=50 p50_ms=0.782 p95_ms=1.757
BENCH folder_pages variant=default run=1 order=forward op=g3_huge_first_page calls=50 p50_ms=0.484 p95_ms=0.663
BENCH folder_pages variant=default run=1 order=forward op=g3_huge_offset_50000 calls=50 p50_ms=25.500 p95_ms=32.744
BENCH folder_pages variant=default run=1 order=forward op=g3_huge_count calls=50 p50_ms=47.180 p95_ms=59.852
BENCH folder_pages variant=default run=2 order=forward op=g2_small_first_page calls=50 p50_ms=0.779 p95_ms=0.838
BENCH folder_pages variant=default run=2 order=forward op=g3_huge_first_page calls=50 p50_ms=0.464 p95_ms=0.520
BENCH folder_pages variant=default run=2 order=forward op=g3_huge_offset_50000 calls=50 p50_ms=25.189 p95_ms=25.618
BENCH folder_pages variant=default run=2 order=forward op=g3_huge_count calls=50 p50_ms=46.964 p95_ms=47.656
BENCH folder_pages variant=default run=3 order=forward op=g2_small_first_page calls=50 p50_ms=0.786 p95_ms=0.881
BENCH folder_pages variant=default run=3 order=forward op=g3_huge_first_page calls=50 p50_ms=0.456 p95_ms=0.540
BENCH folder_pages variant=default run=3 order=forward op=g3_huge_offset_50000 calls=50 p50_ms=25.112 p95_ms=25.590
BENCH folder_pages variant=default run=3 order=forward op=g3_huge_count calls=50 p50_ms=46.916 p95_ms=47.682
BENCH folder_pages variant=default run=4 order=reverse op=g2_small_first_page calls=50 p50_ms=0.290 p95_ms=0.324
BENCH folder_pages variant=default run=4 order=reverse op=g3_huge_first_page calls=50 p50_ms=0.494 p95_ms=0.535
BENCH folder_pages variant=default run=4 order=reverse op=g3_huge_offset_50000 calls=50 p50_ms=25.078 p95_ms=25.567
BENCH folder_pages variant=default run=4 order=reverse op=g3_huge_count calls=50 p50_ms=46.787 p95_ms=47.610
BENCH memory scope=folder_pages total=100000 variant=default method=vmmap_summary phys_footprint_bytes=13526630 phys_footprint_mb=12.90 peak_mb=12.90 writable_resident_mb=11.00

BENCH sqlite_variant=cache64 cache_size=-65536 mmap_size=0
BENCH folder_pages variant=cache64 run=1 order=forward op=g2_small_first_page calls=50 p50_ms=0.322 p95_ms=0.354
BENCH folder_pages variant=cache64 run=1 order=forward op=g3_huge_first_page calls=50 p50_ms=0.434 p95_ms=0.493
BENCH folder_pages variant=cache64 run=1 order=forward op=g3_huge_offset_50000 calls=50 p50_ms=23.146 p95_ms=23.445
BENCH folder_pages variant=cache64 run=1 order=forward op=g3_huge_count calls=50 p50_ms=42.925 p95_ms=43.773
BENCH folder_pages variant=cache64 run=2 order=forward op=g2_small_first_page calls=50 p50_ms=0.320 p95_ms=0.376
BENCH folder_pages variant=cache64 run=2 order=forward op=g3_huge_first_page calls=50 p50_ms=0.437 p95_ms=0.482
BENCH folder_pages variant=cache64 run=2 order=forward op=g3_huge_offset_50000 calls=50 p50_ms=23.419 p95_ms=24.032
BENCH folder_pages variant=cache64 run=2 order=forward op=g3_huge_count calls=50 p50_ms=42.874 p95_ms=44.009
BENCH folder_pages variant=cache64 run=3 order=forward op=g2_small_first_page calls=50 p50_ms=0.320 p95_ms=0.368
BENCH folder_pages variant=cache64 run=3 order=forward op=g3_huge_first_page calls=50 p50_ms=0.435 p95_ms=0.483
BENCH folder_pages variant=cache64 run=3 order=forward op=g3_huge_offset_50000 calls=50 p50_ms=23.203 p95_ms=23.768
BENCH folder_pages variant=cache64 run=3 order=forward op=g3_huge_count calls=50 p50_ms=42.875 p95_ms=43.673
BENCH folder_pages variant=cache64 run=4 order=reverse op=g2_small_first_page calls=50 p50_ms=0.281 p95_ms=0.330
BENCH folder_pages variant=cache64 run=4 order=reverse op=g3_huge_first_page calls=50 p50_ms=0.446 p95_ms=0.507
BENCH folder_pages variant=cache64 run=4 order=reverse op=g3_huge_offset_50000 calls=50 p50_ms=23.270 p95_ms=23.598
BENCH folder_pages variant=cache64 run=4 order=reverse op=g3_huge_count calls=50 p50_ms=43.023 p95_ms=43.496
BENCH memory scope=folder_pages total=100000 variant=cache64 method=vmmap_summary phys_footprint_bytes=53162803 phys_footprint_mb=50.70 peak_mb=50.70 writable_resident_mb=50.00

BENCH sqlite_variant=cache256 cache_size=-262144 mmap_size=0
BENCH folder_pages variant=cache256 run=1 order=forward op=g2_small_first_page calls=50 p50_ms=0.320 p95_ms=0.348
BENCH folder_pages variant=cache256 run=1 order=forward op=g3_huge_first_page calls=50 p50_ms=0.435 p95_ms=0.497
BENCH folder_pages variant=cache256 run=1 order=forward op=g3_huge_offset_50000 calls=50 p50_ms=23.189 p95_ms=23.605
BENCH folder_pages variant=cache256 run=1 order=forward op=g3_huge_count calls=50 p50_ms=43.285 p95_ms=44.091
BENCH folder_pages variant=cache256 run=2 order=forward op=g2_small_first_page calls=50 p50_ms=0.317 p95_ms=0.377
BENCH folder_pages variant=cache256 run=2 order=forward op=g3_huge_first_page calls=50 p50_ms=0.427 p95_ms=0.483
BENCH folder_pages variant=cache256 run=2 order=forward op=g3_huge_offset_50000 calls=50 p50_ms=23.099 p95_ms=23.791
BENCH folder_pages variant=cache256 run=2 order=forward op=g3_huge_count calls=50 p50_ms=42.803 p95_ms=43.624
BENCH folder_pages variant=cache256 run=3 order=forward op=g2_small_first_page calls=50 p50_ms=0.324 p95_ms=0.361
BENCH folder_pages variant=cache256 run=3 order=forward op=g3_huge_first_page calls=50 p50_ms=0.437 p95_ms=0.517
BENCH folder_pages variant=cache256 run=3 order=forward op=g3_huge_offset_50000 calls=50 p50_ms=23.238 p95_ms=25.220
BENCH folder_pages variant=cache256 run=3 order=forward op=g3_huge_count calls=50 p50_ms=43.218 p95_ms=47.212
BENCH folder_pages variant=cache256 run=4 order=reverse op=g2_small_first_page calls=50 p50_ms=0.282 p95_ms=0.303
BENCH folder_pages variant=cache256 run=4 order=reverse op=g3_huge_first_page calls=50 p50_ms=0.444 p95_ms=0.501
BENCH folder_pages variant=cache256 run=4 order=reverse op=g3_huge_offset_50000 calls=50 p50_ms=23.307 p95_ms=24.352
BENCH folder_pages variant=cache256 run=4 order=reverse op=g3_huge_count calls=50 p50_ms=42.935 p95_ms=44.532
BENCH memory scope=folder_pages total=100000 variant=cache256 method=vmmap_summary phys_footprint_bytes=53057946 phys_footprint_mb=50.60 peak_mb=50.60 writable_resident_mb=49.80

BENCH sqlite_variant=mmap256 cache_size=-2000 mmap_size=268435456
BENCH folder_pages variant=mmap256 run=1 order=forward op=g2_small_first_page calls=50 p50_ms=0.317 p95_ms=0.363
BENCH folder_pages variant=mmap256 run=1 order=forward op=g3_huge_first_page calls=50 p50_ms=0.435 p95_ms=0.484
BENCH folder_pages variant=mmap256 run=1 order=forward op=g3_huge_offset_50000 calls=50 p50_ms=23.628 p95_ms=24.350
BENCH folder_pages variant=mmap256 run=1 order=forward op=g3_huge_count calls=50 p50_ms=44.422 p95_ms=45.792
BENCH folder_pages variant=mmap256 run=2 order=forward op=g2_small_first_page calls=50 p50_ms=0.319 p95_ms=0.376
BENCH folder_pages variant=mmap256 run=2 order=forward op=g3_huge_first_page calls=50 p50_ms=0.445 p95_ms=0.490
BENCH folder_pages variant=mmap256 run=2 order=forward op=g3_huge_offset_50000 calls=50 p50_ms=23.883 p95_ms=25.816
BENCH folder_pages variant=mmap256 run=2 order=forward op=g3_huge_count calls=50 p50_ms=44.576 p95_ms=47.050
BENCH folder_pages variant=mmap256 run=3 order=forward op=g2_small_first_page calls=50 p50_ms=0.316 p95_ms=0.373
BENCH folder_pages variant=mmap256 run=3 order=forward op=g3_huge_first_page calls=50 p50_ms=0.435 p95_ms=0.487
BENCH folder_pages variant=mmap256 run=3 order=forward op=g3_huge_offset_50000 calls=50 p50_ms=23.765 p95_ms=24.300
BENCH folder_pages variant=mmap256 run=3 order=forward op=g3_huge_count calls=50 p50_ms=44.458 p95_ms=48.589
BENCH folder_pages variant=mmap256 run=4 order=reverse op=g2_small_first_page calls=50 p50_ms=0.286 p95_ms=0.325
BENCH folder_pages variant=mmap256 run=4 order=reverse op=g3_huge_first_page calls=50 p50_ms=0.451 p95_ms=0.754
BENCH folder_pages variant=mmap256 run=4 order=reverse op=g3_huge_offset_50000 calls=50 p50_ms=23.947 p95_ms=30.034
BENCH folder_pages variant=mmap256 run=4 order=reverse op=g3_huge_count calls=50 p50_ms=44.036 p95_ms=58.284
BENCH memory scope=folder_pages total=100000 variant=mmap256 method=vmmap_summary phys_footprint_bytes=8520704 phys_footprint_mb=8.13 peak_mb=8.13 writable_resident_mb=7.38

BENCH sqlite_variant=nojoin cache_size=-2000 mmap_size=0
BENCH folder_plan shape=G3_count_folder_nojoin detail="CO-ROUTINE subtree"
BENCH folder_plan shape=G3_count_folder_nojoin detail="SETUP"
BENCH folder_plan shape=G3_count_folder_nojoin detail="SEARCH f0 USING INDEX sqlite_autoindex_folders_1 (id=?)"
BENCH folder_plan shape=G3_count_folder_nojoin detail="RECURSIVE STEP"
BENCH folder_plan shape=G3_count_folder_nojoin detail="SCAN p"
BENCH folder_plan shape=G3_count_folder_nojoin detail="SEARCH c USING INDEX idx_folders_parent (parent_id=?)"
BENCH folder_plan shape=G3_count_folder_nojoin detail="SCAN s"
BENCH folder_plan shape=G3_count_folder_nojoin detail="SEARCH f USING INDEX idx_files_folder_mtime (folder_id=?)"
BENCH folder_plan shape=G3_count_folder_nojoin detail="SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?)"
BENCH folder_pages variant=nojoin run=1 order=forward op=g2_small_first_page calls=50 p50_ms=0.779 p95_ms=0.854
BENCH folder_pages variant=nojoin run=1 order=forward op=g3_huge_first_page calls=50 p50_ms=0.462 p95_ms=0.545
BENCH folder_pages variant=nojoin run=1 order=forward op=g3_huge_offset_50000 calls=50 p50_ms=25.230 p95_ms=25.879
BENCH folder_pages variant=nojoin run=1 order=forward op=g3_huge_count_nojoin calls=50 p50_ms=42.384 p95_ms=43.624
BENCH folder_pages variant=nojoin run=2 order=forward op=g2_small_first_page calls=50 p50_ms=0.778 p95_ms=0.884
BENCH folder_pages variant=nojoin run=2 order=forward op=g3_huge_first_page calls=50 p50_ms=0.461 p95_ms=0.504
BENCH folder_pages variant=nojoin run=2 order=forward op=g3_huge_offset_50000 calls=50 p50_ms=25.363 p95_ms=25.789
BENCH folder_pages variant=nojoin run=2 order=forward op=g3_huge_count_nojoin calls=50 p50_ms=42.539 p95_ms=43.158
BENCH folder_pages variant=nojoin run=3 order=forward op=g2_small_first_page calls=50 p50_ms=0.779 p95_ms=0.856
BENCH folder_pages variant=nojoin run=3 order=forward op=g3_huge_first_page calls=50 p50_ms=0.462 p95_ms=0.524
BENCH folder_pages variant=nojoin run=3 order=forward op=g3_huge_offset_50000 calls=50 p50_ms=25.369 p95_ms=26.174
BENCH folder_pages variant=nojoin run=3 order=forward op=g3_huge_count_nojoin calls=50 p50_ms=42.453 p95_ms=43.709
BENCH folder_pages variant=nojoin run=4 order=reverse op=g2_small_first_page calls=50 p50_ms=0.286 p95_ms=0.326
BENCH folder_pages variant=nojoin run=4 order=reverse op=g3_huge_first_page calls=50 p50_ms=0.485 p95_ms=0.557
BENCH folder_pages variant=nojoin run=4 order=reverse op=g3_huge_offset_50000 calls=50 p50_ms=25.241 p95_ms=25.638
BENCH folder_pages variant=nojoin run=4 order=reverse op=g3_huge_count_nojoin calls=50 p50_ms=42.361 p95_ms=43.360
BENCH memory scope=folder_pages total=100000 variant=nojoin method=vmmap_summary phys_footprint_bytes=13526630 phys_footprint_mb=12.90 peak_mb=12.90 writable_resident_mb=12.20
```

**Part A analysis on macOS:** With SQLite's default 2 MB page cache (`cache_size = -2000`), `offset_99800` at 100k takes `268.48–272.96 ms` forward and `272.12 ms` reverse while `offset_50000` takes `22.29–22.86 ms`; raising `cache_size` to `64 MB` (`-65536`) or enabling `mmap_size = 256 MB` (`268435456`) drops `offset_99800` ~6.4x to `41.88–42.92 ms` (linear ~2x `offset_50000`) and eliminates the `> 60 s` thrash (`22.9 s` vs `70.3 s` total). `cache64` adds `+52.2 MB` physical footprint (`61.50 MB` vs `9.28 MB`), `cache256` uses `61.60 MB` (no extra benefit at 100k), and `mmap256` uses `8.02 MB` physical footprint on macOS. `nojoin` saves ~4.5 ms on `count_assets` (`23.2 ms` vs `27.7 ms`) and `g3_huge_count` (`42.4 ms` vs `47.0 ms`). Per Amendment 36 Part A, `init_pool` is **not** changed yet pending the owner's laptop numbers.

#### Old A1 vs Amendment 35 §3 vs Part B (3 repeats) 4000x3000 JPEG thumbnail throughput

Old A1 baseline (`65486a5`, `18.4 MB` full-range noisy JPEGs, `V0` mutex only):

```text
BENCH generated_large files=24 bytes=441606817 min_file_bytes=18398869 seconds=2.49
BENCH thumb_grid workers=1 mutex=V0 files=72 seconds=7.844 per_second=9.18 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=2 mutex=V0 files=72 seconds=7.579 per_second=9.50 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=4 mutex=V0 files=72 seconds=7.563 per_second=9.52 (spec_s15_target=50/s_not_claimed)
```

Amendment 35 §3 (`8bdd580`, 2–6 MB Q85 gradient+moderate-noise 4000x3000 JPEGs):

```text
BENCH generated_large files=24 bytes=60362814 min_file_bytes=2502492 max_file_bytes=2524154 seconds=0.98
BENCH thumb_grid workers=1 mutex=V0 files=72 seconds=1.973 per_second=36.50 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=2 mutex=V0 files=72 seconds=1.629 per_second=44.21 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=4 mutex=V0 files=72 seconds=1.627 per_second=44.24 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=1 mutex=V1 files=72 seconds=1.917 per_second=37.55 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=2 mutex=V1 files=72 seconds=0.967 per_second=74.48 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=4 mutex=V1 files=72 seconds=0.538 per_second=133.89 (spec_s15_target=50/s_not_claimed)
```

Amendment 36 Part B item 3 (3 repeats on `e607f9a` against 2–6 MB 4000x3000 JPEGs):

```text
$ rm -rf /tmp/pm-bench-large-b && PHOTOS_DEV_HOMEBREW=1 PM_BENCH_DIR=/tmp/pm-bench-large-b cargo test --manifest-path src-tauri/Cargo.toml --release bench_generate_large_jpegs -- --ignored --nocapture && for rep in 1 2 3; do echo "=== Repeat $rep ==="; PHOTOS_DEV_HOMEBREW=1 PM_BENCH_DIR=/tmp/pm-bench-large-b cargo test --manifest-path src-tauri/Cargo.toml --release bench_thumbnail_throughput -- --ignored --nocapture; done
BENCH generated_large files=24 bytes=60362814 min_file_bytes=2502492 max_file_bytes=2524154 seconds=0.97
=== Repeat 1 ===
BENCH thumb_grid workers=1 mutex=V0 files=72 seconds=1.935 per_second=37.20 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=2 mutex=V0 files=72 seconds=1.632 per_second=44.13 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=4 mutex=V0 files=72 seconds=1.626 per_second=44.29 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=1 mutex=V1 files=72 seconds=1.927 per_second=37.37 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=2 mutex=V1 files=72 seconds=0.985 per_second=73.11 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=4 mutex=V1 files=72 seconds=0.542 per_second=132.73 (spec_s15_target=50/s_not_claimed)
=== Repeat 2 ===
BENCH thumb_grid workers=1 mutex=V0 files=72 seconds=1.919 per_second=37.51 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=2 mutex=V0 files=72 seconds=1.627 per_second=44.26 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=4 mutex=V0 files=72 seconds=1.632 per_second=44.12 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=1 mutex=V1 files=72 seconds=1.922 per_second=37.46 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=2 mutex=V1 files=72 seconds=0.987 per_second=72.97 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=4 mutex=V1 files=72 seconds=0.551 per_second=130.70 (spec_s15_target=50/s_not_claimed)
=== Repeat 3 ===
BENCH thumb_grid workers=1 mutex=V0 files=72 seconds=1.926 per_second=37.39 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=2 mutex=V0 files=72 seconds=1.629 per_second=44.21 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=4 mutex=V0 files=72 seconds=1.626 per_second=44.28 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=1 mutex=V1 files=72 seconds=1.937 per_second=37.17 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=2 mutex=V1 files=72 seconds=0.986 per_second=73.04 (spec_s15_target=50/s_not_claimed)
BENCH thumb_grid workers=4 mutex=V1 files=72 seconds=0.573 per_second=125.71 (spec_s15_target=50/s_not_claimed)
```

**A2(k) decision:** Across the 3 repeats on `e607f9a`, at 2 workers `V1` (`72.97..73.11/s`) beats `V0` (`44.13..44.26/s`) by **+64.9% to +65.7%** (>= 25% threshold) -> keep `V1` (mutex only inside `clear_vips_error` / `read_vips_error`). Under `V1`, peak measured throughput is `125.71..132.73/s` at 4 workers (90% threshold `113.14..119.46/s`), so the smallest tested worker count reaching 90% of peak is **`4`** (`GENERATION_CONCURRENCY_LIMIT = 4`, printed next to the spec §15 target `50/s`; target not claimed). Per libvips "Threading" (<https://www.libvips.org/API/current/using-threads.html>, verified 2026-12-07), libvips operations on immutable `VipsImage` objects are thread-safe except mutable drawing/`VipsRegion` calls, while a single global error buffer is shared across threads; `generate_derivative_atomic` (`src-tauri/src/image_pipeline/vips.rs:316-365`) discards error text and returns only typed variants, mapped without text in `execute_generation_job` (`src-tauri/src/image_pipeline/derivatives.rs:1098-1109`, D28).

30-of-30 concurrency loops on `e607f9a`:

```text
$ green=0; for i in $(seq 1 30); do cargo test --manifest-path src-tauri/Cargo.toml parallel_failing_and_succeeding_decodes_report_their_own_outcome -q >/dev/null 2>&1 && green=$((green + 1)); done; echo "V1_PARALLEL_30 green=$green/30"; cgreen=0; for i in $(seq 1 30); do cargo test --manifest-path src-tauri/Cargo.toml concurrent_requests_for_one_asset_generate_once -q >/dev/null 2>&1 && cgreen=$((cgreen + 1)); done; echo "CONCURRENT_ONCE_30 green=$cgreen/30"
V1_PARALLEL_30 green=30/30
CONCURRENT_ONCE_30 green=30/30
```

### 5.3 Theme D RAW probe on the owner's three DNG files (`raw_sample_probe`)

Unset check on `e607f9a`:

```text
$ cargo test --manifest-path src-tauri/Cargo.toml raw_sample_probe -- --ignored
thread 'image_pipeline::derivatives::tests::raw_sample_probe' (12371235) panicked at src/image_pipeline/derivatives.rs:4410:14:
PM_RAW_SAMPLE must be set to a single RAW file path: NotPresent
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 304 filtered out; finished in 0.00s
```

Read-only single-file probes run on Commit 5 (`a973b7c`; `raw_sample_probe` body unchanged in `e607f9a`) against the owner's DNG files (no folder or file names logged or printed per Amendment 35 §5):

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

### 5.4 Dev-only UI controls absent from production Vite bundle

```text
$ grep -n "Frame meter" dist/assets/*.js || true
$ grep -n "Queue: req" dist/assets/*.js || true
$ grep -n "50 MB" dist/assets/*.js || true
```

*(Each command returned 0 lines.)*

### 5.5 Mutation demonstrations (all observed failing, then reverted)

- **MA1** (`q = q.bind(0i64)` ignoring `offset` in `src-tauri/src/database/assets.rs`):
  `offset_windows_cover_every_asset_once_with_ties` panicked at `Out of order at offset 200` (on 20,000 rows after Amendment 35 §4). Reverted.
- **MA2** (`isStale` returns `false` in `src/lib/gridWindows.ts`):
  `stale_generation_is_discarded` failed: `false !== true`. Reverted.
- **MA3** (removing `f.id DESC` tie-breaker with `ORDER BY +f.modified_at_ms DESC` and dropping `INDEXED BY idx_files_mtime` in `src-tauri/src/database/assets.rs`; without dropping `INDEXED BY idx_files_mtime`, SQLite's index scan still returned index order):
  `offset_windows_cover_every_asset_once_with_ties` panicked at `Out of order at offset 0` (on 20,000 rows after Amendment 35 §4). Reverted.
- **MA4** (`rank` returns earliest-arrival instead of `Reverse(entry.arrival)` in `src-tauri/src/image_pipeline/queue.rs`):
  `queue_serves_unknown_newest_first` failed: `left: AssetId("...0001"), right: AssetId("...0003")`. Reverted.
- **MA5** (ignoring `watermark` in `apply_wanted` in `src-tauri/src/image_pipeline/queue.rs`):
  `queue_never_drops_item_by_an_older_set` failed: `item arriving after wanted set must never be dropped`. Reverted.
- **MA6** (bypassing wanted priority in `GenerationQueue::next` in `src-tauri/src/image_pipeline/queue.rs`):
  `burst_of_500_then_wanted_30_serves_the_30_first` failed: `left: 500, right: 30`. Reverted.
- **MA7** (calling `mark_asset_error` on timeout in `src-tauri/src/image_pipeline/derivatives.rs`):
  `dropped_waiters_get_503_and_asset_is_not_marked` failed: `left: "error", right: "present"`. Reverted.
- **Deliberately broken V1 (`e607f9a`):** checking `!read_vips_error("").is_empty()` after `ops::webpsave_with_opts` succeeds in `src-tauri/src/image_pipeline/vips.rs` (trusting the shared global error buffer text across concurrent decodes):
```text
thread 'image_pipeline::vips::tests::parallel_failing_and_succeeding_decodes_report_their_own_outcome' (12338600) panicked at src/image_pipeline/vips.rs:752:38:
valid plain png must succeed: DecodeFailed
test image_pipeline::vips::tests::parallel_failing_and_succeeding_decodes_report_their_own_outcome ... FAILED
BROKEN_V1 red=30/30
```
Reverted and verified `V1_PARALLEL_30 green=30/30`.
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
  `folder_filter_equals_brute_force_subtree` proptest failed: `assertion failed: (left == right)`. Reverted.
- **MC3** (`ArrowDown => Math.min(n, i + cols)` in `src/lib/gridKeys.ts`):
  `down_from_missing_column_goes_to_last` (`6 !== 5`) and `one_column_grid` (`3 !== 2`) failed. Reverted.
- **MC4** (`f.status IN ('present', 'inaccessible', 'missing')` in `src-tauri/src/database/folders.rs`):
  `list_folders_excludes_missing_folders_and_counts_assets` failed: `assertion failed: !ids.contains(&"fmiss")`. Reverted.
- **MD1 (as task wrote it, `e607f9a`):** `RAW_PREVIEW_TAGS = ["ThumbnailImage", "JpgFromRaw", "PreviewImage"]` in `src-tauri/src/metadata/mod.rs:13`:
```text
thread 'metadata::tests::raw_prefers_largest_listed_tag_over_thumbnail' (12351506) panicked at src/metadata/mod.rs:1377:9:
assertion `left == right` failed
  left: "ThumbnailImage"
 right: "JpgFromRaw"
test metadata::tests::raw_prefers_largest_listed_tag_over_thumbnail ... FAILED
```
Reverted and verified `raw_prefers_largest_listed_tag_over_thumbnail` passed.
- **MD2 (as task wrote it, `e607f9a`):** marking `error` on `RawPreviewError::ExifToolUnavailable` in `src-tauri/src/image_pipeline/derivatives.rs:1043`:
```text
thread 'image_pipeline::derivatives::tests::exiftool_unavailable_does_not_mark_error' (12352483) panicked at src/image_pipeline/derivatives.rs:4246:9:
assertion `left == right` failed
  left: Err(NotFound)
 right: Err(ServiceUnavailable)
test image_pipeline::derivatives::tests::exiftool_unavailable_does_not_mark_error ... FAILED
```
Reverted and verified `pnpm verify` passed.
- **MD3** (`"raw_preview" => Ok(Self::RawPreview)` in `DerivativeKind::from_str` in `src-tauri/src/image_pipeline/mod.rs`):
  `raw_preview_kind_is_not_servable_by_url` (named `raw_preview_is_internal_and_never_served_by_url` in `a973b7c`) failed: `left: 200, right: 404`. Reverted.
- **Additional mutations run in Commit 5 (`a973b7c`, beyond MD1–MD3):**
  - `looks_like_jpeg` returning `true` unconditionally in `src-tauri/src/metadata/mod.rs` failed `looks_like_jpeg_checks_header_and_min_size`: `assertion failed: !looks_like_jpeg(&too_small)`. Reverted.
  - Skipping existing `raw_preview` lookup in `ensure_raw_preview_cached` in `src-tauri/src/image_pipeline/derivatives.rs` failed `raw_preview_is_extracted_once_for_two_kinds` (then named `raw_preview_extracted_once_for_thumb_grid_and_preview`): `left: 2, right: 1`. Reverted.

### 5.6 Verification greps, `cargo deny`, `git log`, and `gh run list`

*(Note: `rg` is not installed in this environment (`which rg` -> `rg not found`), so `grep -rnE` and the Python AST/line checker ran instead.)*

```text
$ grep -rn "panic!" src-tauri/src/image_pipeline src-tauri/src/commands src-tauri/src/metadata src-tauri/src/lib.rs || true
src-tauri/src/image_pipeline/derivatives.rs:3229:                Err(other) => panic!("unexpected error: {other:?}"),   [test]
src-tauri/src/image_pipeline/vips.rs:512:            other => panic!("Expected FileNotFound error, got: {:?}", other),       [test]
src-tauri/src/metadata/mod.rs:1044:            other => panic!("Expected NonAbsolutePath, got: {:?}", other),              [test]
src-tauri/src/metadata/mod.rs:1061:            other => panic!("Expected FileNotFound, got: {:?}", other),                 [test]
src-tauri/src/metadata/mod.rs:1081:            Err(e) => panic!("Expected Ok(empty) or ParseError, got: {:?}", e),         [test]
src-tauri/src/metadata/mod.rs:1108:            other => panic!("Expected Timeout error, got: {:?}", other),                [test]
src-tauri/src/metadata/mod.rs:1146:            other => panic!("Expected Timeout, got: {:?}", other),                      [test]
src-tauri/src/lib.rs:401:            other => panic!(                                                            [test]
src-tauri/src/lib.rs:412:            other => panic!(                                                            [test]
src-tauri/src/lib.rs:451:            other => panic!("Expected PlatformMismatch error, got: {:?}", other),       [test]

$ grep -nE 'unwrap\(\)|expect\(|panic!' src-tauri/src/lib.rs
392:        let temp = tempdir().expect("tempdir");                                                                      [test]
395:        std::fs::write(&regular_file, b"i am a file").expect("write file");                                          [test]
401:            other => panic!(                                                                                         [test]
412:            other => panic!(                                                                                         [test]
421:        let temp = tempdir().expect("tempdir");                                                                      [test]
425:        let pool = database::init_pool(&db_path).await.expect("init_pool");                                          [test]
434:            .bind(serde_json::to_string(opposite_encoding).unwrap())                                                 [test]
437:            .expect("update app_settings");                                                                          [test]
451:            other => panic!("Expected PlatformMismatch error, got: {:?}", other),                                    [test]

$ grep -rnE 'unwrap\(\)|expect\(' src-tauri/src/image_pipeline src-tauri/src/commands src-tauri/src/database src-tauri/src/metadata | wc -l
     775

$ python3 -c '
import pathlib, re
pat = re.compile(r"(unwrap\(|expect\(|panic!\()")
dirs = ["src-tauri/src/image_pipeline", "src-tauri/src/commands", "src-tauri/src/database", "src-tauri/src/metadata"]
prod_hits = []
test_counts = {}
for d in dirs:
    for p in sorted(pathlib.Path(d).glob("*.rs")):
        lines = p.read_text().splitlines()
        mod_test_line = None
        for idx, line in enumerate(lines, 1):
            if line.strip() == "#[cfg(test)]" and idx < len(lines) and "mod tests" in lines[idx]:
                mod_test_line = idx
                break
        for idx, line in enumerate(lines, 1):
            if pat.search(line):
                is_test = mod_test_line is not None and idx >= mod_test_line
                if is_test:
                    test_counts[str(p)] = test_counts.get(str(p), 0) + 1
                else:
                    prod_hits.append(f"{p}:{idx}: {line.strip()}")
for extra, cutoff in [("src-tauri/src/lib.rs", 349), ("src-tauri/src/scanner/classify.rs", None), ("src-tauri/src/scanner/mod.rs", None)]:
    for idx, line in enumerate(pathlib.Path(extra).read_text().splitlines(), 1):
        if cutoff and idx >= cutoff:
            break
        if extra.endswith("scanner/mod.rs") and line.strip().startswith("#[cfg(test)]"):
            break
        if pat.search(line):
            prod_hits.append(f"{extra}:{idx}: {line.strip()}")
print("PRODUCTION_HITS:", len(prod_hits))
for k, v in sorted(test_counts.items()):
    print(f"  {k}: {v} (all inside #[cfg(test)] mod tests)")
'
PRODUCTION_HITS: 0
  src-tauri/src/commands/app_info.rs: 5 (all inside #[cfg(test)] mod tests)
  src-tauri/src/commands/catalog.rs: 108 (all inside #[cfg(test)] mod tests)
  src-tauri/src/commands/error.rs: 4 (all inside #[cfg(test)] mod tests)
  src-tauri/src/commands/roots.rs: 161 (all inside #[cfg(test)] mod tests)
  src-tauri/src/commands/thumbnails.rs: 11 (all inside #[cfg(test)] mod tests)
  src-tauri/src/database/mod.rs: 164 (all inside #[cfg(test)] mod tests)
  src-tauri/src/image_pipeline/derivatives.rs: 207 (all inside #[cfg(test)] mod tests)
  src-tauri/src/image_pipeline/vips.rs: 44 (all inside #[cfg(test)] mod tests)
  src-tauri/src/metadata/mod.rs: 78 (all inside #[cfg(test)] mod tests)

$ grep -rn "unsafe" src-tauri/src || true
src-tauri/src/platform/macos.rs:45:    let stat_res = unsafe { libc::statfs(c_path.as_ptr(), stat.as_mut_ptr()) };        [production, pre-existing]
src-tauri/src/platform/macos.rs:53:    let stat = unsafe { stat.assume_init() };                                         [production, pre-existing]
src-tauri/src/platform/macos.rs:56:    let fstype_raw = unsafe { CStr::from_ptr(stat.f_fstypename.as_ptr()) };           [production, pre-existing]
src-tauri/src/platform/macos.rs:62:    let mut attr_list: libc::attrlist = unsafe { std::mem::zeroed() };                [production, pre-existing]
src-tauri/src/platform/macos.rs:70:    let attr_res = unsafe {                                                           [production, pre-existing]
src-tauri/src/platform/macos.rs:82:        let buf = unsafe { attr_buf.assume_init() };                                  [production, pre-existing]
src-tauri/src/platform/macos.rs:99:                let name_bytes = unsafe { std::slice::from_raw_parts(name_ptr, name_len) }; [production, pre-existing]
src-tauri/src/platform/windows.rs:30:    let res = unsafe {                                                              [production, pre-existing]
src-tauri/src/platform/windows.rs:45:    let drive_type = unsafe { GetDriveTypeW(volume_mount_point.as_ptr()) };         [production, pre-existing]
src-tauri/src/platform/windows.rs:52:    let vol_info_res = unsafe {                                                     [production, pre-existing]
src-tauri/src/platform/windows.rs:90:    let guid_res = unsafe {                                                         [production, pre-existing]
src-tauri/src/platform/windows.rs:151:    let mut info: FILE_ID_INFO = unsafe { std::mem::zeroed() };                    [production, pre-existing]
src-tauri/src/platform/windows.rs:155:    let ok = unsafe {                                                              [production, pre-existing]
src-tauri/src/library/case_probe.rs:49:            let handle = unsafe {                                               [production, pre-existing]
src-tauri/src/library/case_probe.rs:72:            let ok = unsafe { GetFileInformationByHandle(handle, info.as_mut_ptr()) }; [production, pre-existing]
src-tauri/src/library/case_probe.rs:74:            unsafe { CloseHandle(handle) };                                       [production, pre-existing]
src-tauri/src/library/case_probe.rs:81:            let info = unsafe { info.assume_init() };                             [production, pre-existing]
src-tauri/src/image_pipeline/vips.rs:61:    unsafe {                                                                     [production, pre-existing]
src-tauri/src/image_pipeline/vips.rs:108:    unsafe {                                                                    [production, pre-existing]
src-tauri/src/image_pipeline/vips.rs:427:        unsafe { bindings::vips_type_find(c_op.as_ptr(), c_loader.as_ptr()) != 0 } [production, pre-existing]
src-tauri/src/image_pipeline/vips.rs:611:        let type_id = unsafe {                                                  [test, pre-existing]
src-tauri/src/image_pipeline/vips.rs:637:            let rc = unsafe {                                                   [test, pre-existing]
src-tauri/src/smoke.rs:68:    unsafe {                                                                                   [production, pre-existing]
src-tauri/src/smoke.rs:95:    unsafe {                                                                                   [production, pre-existing]
src-tauri/src/smoke.rs:217:    let vips_ver = unsafe {                                                                   [production, pre-existing]
src-tauri/src/main.rs:16:            unsafe {                                                                            [production, pre-existing]
src-tauri/src/metadata/mod.rs:1162:        let res = unsafe { kill(pid, 0) };                                          [test, pre-existing]

$ grep -rnE "fs::rename|remove_file|remove_dir|fs::copy" src-tauri/src/image_pipeline
src-tauri/src/image_pipeline/derivatives.rs:906:            let _ = std::fs::remove_file(self.0);                        [production: TempCleanup Drop]
src-tauri/src/image_pipeline/derivatives.rs:917:    std::fs::rename(&tmp_path, abs_path)?;                               [production: write_bytes_atomic]
src-tauri/src/image_pipeline/derivatives.rs:1335:                tokio::task::spawn_blocking(move || match std::fs::remove_file(&abs_path) { [production: LRU eviction inside validated cache_dir]
src-tauri/src/image_pipeline/derivatives.rs:1535:        let _ = std::fs::remove_file(&probe_out);                         [production: HEIC probe cleanup]
src-tauri/src/image_pipeline/derivatives.rs:1664:            std::fs::copy(fixtures.join(src_name), root_path.join(dst_name)).expect("copy fixture"); [test]
src-tauri/src/image_pipeline/derivatives.rs:1832:        std::fs::copy(                                                    [test]
src-tauri/src/image_pipeline/derivatives.rs:2006:        std::fs::copy(                                                    [test]
src-tauri/src/image_pipeline/derivatives.rs:2357:            let _ = std::fs::remove_file(input_path);                     [test]
src-tauri/src/image_pipeline/derivatives.rs:3303:            std::fs::copy(&src_jpg, root_path.join(&name)).expect("copy fixture"); [test]
src-tauri/src/image_pipeline/derivatives.rs:3468:        std::fs::remove_file(&missing_abs).expect("remove missing file"); [test]
src-tauri/src/image_pipeline/vips.rs:305:                let _ = std::fs::remove_file(self.0);                           [production: TempCleanup Drop]
src-tauri/src/image_pipeline/vips.rs:409:        std::fs::rename(&temp_path, output_path).map_err(|_| DerivativeGenError::IoFailed)?; [production: atomic derivative rename]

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
```

Full `git log` and `gh run list` on `task/2B`:

```text
$ git log --oneline --reverse main..HEAD
65486a5 feat(2B): A1 scale foundation, benchmarks, count_assets, offset windows, sparse grid, dev frame meter
db90202 docs(2B): add REPORT-2B (stopped after green Commit 1 A1 on >100 ms stop condition) [skip ci]
00e6d33 merge main (sync-35 docs) into task/2B [skip ci]
8bdd580 feat(2B): A2 priority thumbnail queue, wanted sets, V1 parallelism, risk 92 tidy
2a8e929 feat(2B): B thumbnail cache size cap, batched touches, LRU eviction, UI limit
a54b7bc feat(2B): C folder tree, subtree filter, roving-tabindex arrow keys
a973b7c feat(2B): D RAW Tier 1 embedded preview extraction
fe0a35e fix(2B): use native_to_blob in derivative test fixtures for Windows
96cffb8 docs(2B): rewrite REPORT-2B covering commits A1-D [skip ci]
cd4c197 merge main (sync-36 docs) into task/2B [skip ci]
60eb136 bench(2B): add SQLite cache/mmap/nojoin variants, reverse run, and RSS to list/folder benchmarks
4821ed4 chore(deps): update serde_json to 1.0.157 for RUSTSEC-2026-0649 and RUSTSEC-2026-0650 (cssparser-macros syn edge switched by resolver)
e607f9a fix(2B): document V1 threading/D28, add task-named RAW tests and tag-order probe

$ gh run list --branch task/2B --limit 20 --json databaseId,conclusion,displayTitle,headSha,event,createdAt
[
  {"conclusion": "success", "createdAt": "2026-12-07T19:54:57Z", "databaseId": 47905137948, "displayTitle": "fix(2B): document V1 threading/D28, add task-named RAW tests and tag-…", "event": "push", "headSha": "e607f9ac50bd3e11010f3d464ecafa3df4bf216e"},
  {"conclusion": "cancelled", "createdAt": "2026-12-07T19:51:14Z", "databaseId": 47904285326, "displayTitle": "CI & Packaging Matrix", "event": "workflow_dispatch", "headSha": "e607f9ac50bd3e11010f3d464ecafa3df4bf216e"},
  {"conclusion": "success", "createdAt": "2026-12-07T19:32:32Z", "databaseId": 47901048858, "displayTitle": "CI & Packaging Matrix", "event": "workflow_dispatch", "headSha": "4821ed42e07d333cbc13eb1f0e4e1b67badf0231"},
  {"conclusion": "startup_failure", "createdAt": "2026-12-07T19:27:42Z", "databaseId": 47900628698, "displayTitle": "CI & Packaging Matrix", "event": "workflow_dispatch", "headSha": "4821ed42e07d333cbc13eb1f0e4e1b67badf0231"},
  {"conclusion": "failure", "createdAt": "2026-12-07T18:47:42Z", "databaseId": 47894823209, "displayTitle": "bench(2B): add SQLite cache/mmap/nojoin variants, reverse run, and RS…", "event": "push", "headSha": "60eb1367ab2d26c4fd788461d1c2dad844575775"},
  {"conclusion": "success", "createdAt": "2026-12-06T05:19:16Z", "databaseId": 47612488958, "displayTitle": "fix(2B): use native_to_blob in derivative test fixtures for Windows", "event": "push", "headSha": "fe0a35ee20a65611a7ed8ac90f029cc7cc8721a6"},
  {"conclusion": "cancelled", "createdAt": "2026-12-06T05:16:57Z", "databaseId": 47612305018, "displayTitle": "feat(2B): D RAW Tier 1 embedded preview extraction", "event": "push", "headSha": "a973b7cac31f3ac34bc63f2d80db3d192eef376f"},
  {"conclusion": "failure", "createdAt": "2026-12-06T05:09:08Z", "databaseId": 47611645230, "displayTitle": "feat(2B): C folder tree, subtree filter, roving-tabindex arrow keys", "event": "push", "headSha": "a54b7bc9c9f377f3dcbbfdddc4b709a775ab280d"},
  {"conclusion": "failure", "createdAt": "2026-12-06T04:58:53Z", "databaseId": 47610797670, "displayTitle": "feat(2B): B thumbnail cache size cap, batched touches, LRU eviction, …", "event": "push", "headSha": "2a8e929a4c5e99bc62bf041e1f81565dc0a1e124"},
  {"conclusion": "cancelled", "createdAt": "2026-12-06T04:52:10Z", "databaseId": 47610291933, "displayTitle": "feat(2B): A2 priority thumbnail queue, wanted sets, V1 parallelism, r…", "event": "push", "headSha": "8bdd58071c8c23035b5357472f111511b3d3f9e1"},
  {"conclusion": "success", "createdAt": "2026-12-05T05:52:31Z", "databaseId": 47486027347, "displayTitle": "feat(2B): A1 scale foundation, benchmarks, count_assets, offset windo…", "event": "push", "headSha": "65486a5e81c38a8c5b0715dfd7faf72c4160565b"}
]
```

**Non-green CI runs during TASK-2B (7 of 11 total runs; 4 green):**
1. `8bdd58071c8c23035b5357472f111511b3d3f9e1` · run `47610291933` · `cancelled` · superseded by next push (`2a8e929`) before completion.
2. `2a8e929a4c5e99bc62bf041e1f81565dc0a1e124` · run `47610797670` · `failure` · `windows-x64` failed `crash_between_file_and_row_leaves_a_row_that_regenerates` (UTF-8 `.as_bytes()` instead of `native_to_blob` UTF-16LE in synthetic B test fixtures).
3. `a54b7bc9c9f377f3dcbbfdddc4b709a775ab280d` · run `47611645230` · `failure` · `windows-x64` failed the same UTF-16LE test fixture bug carried from `2a8e929`.
4. `a973b7cac31f3ac34bc63f2d80db3d192eef376f` · run `47612305018` · `cancelled` · superseded by fix commit `fe0a35e` before completion.
5. `60eb1367ab2d26c4fd788461d1c2dad844575775` · run `47894823209` · `failure` · `windows-x64` passed (`8m17s`); `cargo deny` failed on two newly published `serde_json 1.0.154` advisories (`RUSTSEC-2026-0649`, `RUSTSEC-2026-0650`); `macos-arm64` cancelled at `15m03s` before runner assignment (`runner_name: ""`, `steps_len: 0`).
6. `4821ed42e07d333cbc13eb1f0e4e1b67badf0231` · run `47900628698` · `startup_failure` · `workflow_dispatch` failed at startup (`jobs: []`) before any runner ran; immediate retry `47901048858` passed all 3 jobs.
7. `e607f9ac50bd3e11010f3d464ecafa3df4bf216e` · run `47904285326` · `cancelled` · `workflow_dispatch` superseded by delayed `push` run `47905137948` (`concurrency.cancel-in-progress: true`), which passed all 3 jobs.

---

## 6. Decisions made

1. **No `init_pool` change in Part A (`60eb136`):** Per Amendment 36 Part A, `init_pool` stays unchanged until the owner runs the five variants on the Windows laptop (`cache64` and `mmap256` both reduced `offset_99800` ~6.4x on macOS; `cache64` cost +52 MB physical footprint while `mmap256` cost ~8 MB).
2. **V1 error-clear mutex + `GENERATION_CONCURRENCY_LIMIT = 4` (A2 k):** `VIPS_OP_MUTEX` is held only inside `clear_vips_error` / `read_vips_error`, while per-thread `VipsImage` decoding and WebP encoding run concurrently up to 4 worker slots (`72.97..73.11/s` @ 2w vs `44.13..44.26/s` V0; `125.71..132.73/s` @ 4w). Pending laptop throughput check before finalizing shipped worker count across both OSes.
3. **Cache cap defaults & batching (B n–q):** Default `5_000_000_000` (5 GB decimal), bounds `20_000_000..=1_000_000_000_000` (`size_out_of_range`), 30 s touch flush batching, 10 s throttled eviction to 90% of cap with 60 s recent-use grace, file deleted before DB row.
4. **Migration 8 `idx_files_folder_mtime` & `CROSS JOIN` (C t):** `CROSS JOIN files f INDEXED BY idx_files_folder_mtime` forces SQLite to drive from the small `subtree` CTE in `SmallSubtree` (`0.32–0.78 ms` first page) while `HugeSubtree` drives from `idx_files_mtime` (`23–25 ms` at offset 50k).
5. **Internal-only `raw_preview` & tag-order extraction (D u–z, Part B):** `DerivativeKind::RawPreview` stays unservable by URL (`404`); `extract_raw_preview_with` iterates `RAW_PREVIEW_TAGS` (`JpgFromRaw`, `PreviewImage`, `OtherImage`, never `ThumbnailImage`); libvips `no_rotate: false` handles `PreviewImage` EXIF orientation (`6`/`8`) automatically as observed on all 3 owner DNG probes.

---

## 7. Deviations from the task, spec or amendments

1. **Orchestrator `Cargo.lock` exception (`4821ed4`):** The Amendment 36 stop condition on lockfiles was relaxed once by the orchestrator for `RUSTSEC-2026-0649` and `RUSTSEC-2026-0650` only (`cargo update -p serde_json --precise 1.0.157`), and the "no other package changes" rule was read as "no other version or checksum changes" (allowing Cargo's resolver to switch `cssparser-macros 0.7.1`'s `syn` edge from already-locked `syn 3.0.9` to already-locked `syn 2.0.119`). See verbatim Q&A in Section 9.
2. **Task-named RAW tests (F3, `a973b7c` -> `e607f9a`):** Commit 5 (`a973b7c`) initially used different/merged names (`raw_preview_extracted_once_for_thumb_grid_and_preview`, `raw_preview_is_internal_and_never_served_by_url`, `raw_preview_timeout_and_exiftool_unavailable_return_503_without_marking_error`, `raw_preview_follows_fingerprint_freshness_and_eviction`) and lacked dedicated `small_embedded_preview_is_served_not_failed` and tag-order tests. Commit 9 (`e607f9a`) aligned all 9 task names directly in the codebase:
   - `raw_preview_is_extracted_once_for_two_kinds` (renamed from `raw_preview_extracted_once_for_thumb_grid_and_preview`)
   - `raw_thumbnail_comes_from_the_extracted_jpeg_and_is_upright` (split from `raw_preview_extracted_once_for_thumb_grid_and_preview`)
   - `raw_preview_kind_is_not_servable_by_url` (renamed from `raw_preview_is_internal_and_never_served_by_url`)
   - `no_preview_marks_error_and_is_not_retried` (added alongside baseline `non_image_dng_becomes_error_404`)
   - `exiftool_unavailable_does_not_mark_error` (split from `raw_preview_timeout_and_exiftool_unavailable_return_503_without_marking_error`)
   - `exiftool_timeout_does_not_mark_error` (split from `raw_preview_timeout_and_exiftool_unavailable_return_503_without_marking_error`)
   - `raw_preview_row_is_evictable_and_regenerates` (renamed from `raw_preview_follows_fingerprint_freshness_and_eviction`, extended to assert post-eviction regeneration)
   - `small_embedded_preview_is_served_not_failed` (added new in `e607f9a`)
   - `raw_prefers_largest_listed_tag_over_thumbnail` (added new in `metadata/mod.rs` via `extract_raw_preview_with`)
3. **Mutations differing from task in Commit 5 (`a973b7c`) vs `e607f9a`:** In Commit 5, MD1 tested `looks_like_jpeg` returning `true` (`looks_like_jpeg_checks_header_and_min_size`) and MD2 tested skipping the cached `raw_preview` lookup (`raw_preview_extracted_once_for_thumb_grid_and_preview`). Both are kept in Section 5.5 labelled **Additional**, and `e607f9a` added the exact task-specified **MD1** (`ThumbnailImage` first) and **MD2** (mark `error` on `ExifToolUnavailable`).
4. **Amendment 35 §4 coverage test:** `offset_windows_cover_every_asset_once_with_ties` checks 20,000 rows with ties (plus 1,000-item window); `offset_window_deep_in_100k_uses_the_mtime_index` stays at 100,000.
5. **Updated pre-existing tests across A2 & C:**
   - `offset_and_cursor_together_is_an_error` (`src-tauri/src/commands/catalog.rs`): removed the A1 assertion that `folderId` returned `invalid_request` once Theme C implemented `folderId`.
   - `timeout_returns_503_does_not_mark_error_and_holds_permit_until_blocking_ends` & `queued_generation_with_no_waiter_is_not_started` (`src-tauri/src/image_pipeline/derivatives.rs`): explicitly pass `max_workers` matching their single-worker/two-worker concurrency setup after `GENERATION_CONCURRENCY_LIMIT` changed from 2 to 4.
6. **Commit 6 (`fe0a35e`):** Fixed Windows CI UTF-16LE `path_native`/`rel_path_native` fixture mismatch in `burst_of_500_then_wanted_30_serves_the_30_first` and `setup_cache_test_assets`.

---

## 8. Known gaps, what was hard, and risks

### 8.1 Not done by the agent (pending owner / orchestrator; Amendment 36 Part D)

1. **Windows laptop Part A variants:** `bench_list_pages` and `bench_folder_pages` across `default`, `cache64`, `cache256`, `mmap256`, `nojoin` on the laptop (to decide whether `init_pool` adopts a pragma variant under D51/risk 98).
2. **Windows laptop verification & throughput (`windows\bench-2B.txt`):** `REQUIRE_HEIC=1 pnpm verify` on final code `e607f9a`, `bench_thumbnail_throughput` at 1, 2, and 4 workers for V0 and V1 (risk 52), plus 30-run loops for `concurrent_requests_for_one_asset_generate_once` and `parallel_failing_and_succeeding_decodes_report_their_own_outcome`.
3. **Interactive manual checks (1)–(6) on both macOS and Windows laptop:** cold-cache fast scroll (A2), cache cap & eviction UI (B), folder tree & arrow keys (C), and real RAW rendering (D).
4. **Optional control experiment for "Changes detected" text (risk 100):** pre-existing 1G `clear_changes_detected` timing (`src-tauri/src/jobs/mod.rs:620`, `src-tauri/src/watcher/debounce.rs:9`), out of scope for 2B.

### 8.2 Commands for the owner (Windows `cmd`)

Run from the repo root on the laptop in a quiet state (the four pool-setting `set` lines plus `nojoin`):

```cmd
set PM_BENCH_SQLITE=default
cargo test --manifest-path src-tauri\Cargo.toml --release bench_list_pages -- --ignored --nocapture > windows-bench-list-default.txt
cargo test --manifest-path src-tauri\Cargo.toml --release bench_folder_pages -- --ignored --nocapture > windows-bench-folder-default.txt

set PM_BENCH_SQLITE=cache64
cargo test --manifest-path src-tauri\Cargo.toml --release bench_list_pages -- --ignored --nocapture > windows-bench-list-cache64.txt
cargo test --manifest-path src-tauri\Cargo.toml --release bench_folder_pages -- --ignored --nocapture > windows-bench-folder-cache64.txt

set PM_BENCH_SQLITE=cache256
cargo test --manifest-path src-tauri\Cargo.toml --release bench_list_pages -- --ignored --nocapture > windows-bench-list-cache256.txt
cargo test --manifest-path src-tauri\Cargo.toml --release bench_folder_pages -- --ignored --nocapture > windows-bench-folder-cache256.txt

set PM_BENCH_SQLITE=mmap256
cargo test --manifest-path src-tauri\Cargo.toml --release bench_list_pages -- --ignored --nocapture > windows-bench-list-mmap256.txt
cargo test --manifest-path src-tauri\Cargo.toml --release bench_folder_pages -- --ignored --nocapture > windows-bench-folder-mmap256.txt

set PM_BENCH_SQLITE=nojoin
cargo test --manifest-path src-tauri\Cargo.toml --release bench_list_pages -- --ignored --nocapture > windows-bench-list-nojoin.txt
cargo test --manifest-path src-tauri\Cargo.toml --release bench_folder_pages -- --ignored --nocapture > windows-bench-folder-nojoin.txt
```

### 8.3 What was hard & remaining risks

- **What was hard:** `tokio::sync::Condvar` blocking workers panicked under teardown in A2 until wrapped in an RAII `ReleaseGateGuard`; React StrictMode double-mounts reset component-local `seq` until moved to module-level `allocateWantedSeq()`; SQLite scanned `idx_files_folder_mtime` backward on `SmallSubtree` until `CROSS JOIN` forced `subtree` to drive; Windows CI caught ASCII vs UTF-16LE `path_native` fixture mismatches (`fe0a35e`); Seatbelt sandbox blocked `/bin/ps` (`EPERM`), requiring `/usr/bin/vmmap -summary` fallback for macOS RSS measurement; newly published `RUSTSEC-2026-0649`/`0650` and GitHub Actions runner stalls/webhook delays (`47894823209`, `47900628698`, `47904285326`) gated commit progression under D52.
- **Risks:** Laptop list speed (risk 98) and laptop 4-worker throughput/memory (risk 52) remain open until Part D measurements arrive.

---

## 9. Questions asked & orchestrator answers (verbatim)

**Question 1 (via `ask_question`):**
> CI run 47894823209 on Part A (`60eb136`) passed `windows-x64`, had `macos-arm64` cancelled before runner assignment (`steps_len: 0`), and failed `cargo deny` on two new RustSec advisories for `serde_json 1.0.154` (`RUSTSEC-2026-0649` & `RUSTSEC-2026-0650`, fixed in `1.0.157`). `src-tauri/Cargo.lock` and `deny.toml` are forbidden paths under Amendment 36's stop condition. How should we proceed?

**Answer 1 (verbatim):**
> A1: Option 1, with these limits (orchestrator decision, risk 59):
> - Run exactly: cargo update -p serde_json --precise 1.0.157
> - The Cargo.lock diff must change only the serde_json version and checksum. Paste `git diff --stat` and the Cargo.lock diff raw. If any other package changes, stop and report.
> - Do not touch deny.toml, Cargo.toml, or add any advisory ignore.
> - Make it its own commit, before Part B, with a message that names both RUSTSEC ids. Part A stays as pushed.
> - The macos-arm64 job was cancelled before a runner was assigned (steps_len: 0), so run 47894823209 is not evidence for macOS. The push of this commit starts a new run. Wait until all three jobs (macos-arm64, windows-x64, cargo deny) are green on that run before Part B.
> - In the report, list this as a deviation: the Amendment 36 stop condition on Cargo.lock was relaxed once, by the orchestrator, for this advisory only. Quote this question and answer verbatim.

**Question 2 (via `ask_question`):**
> `cargo update -p serde_json --precise 1.0.157 --manifest-path src-tauri/Cargo.toml` updated `serde_json` `1.0.154 -> 1.0.157` (and `cargo deny check` now returns `advisories ok, bans ok, licenses ok, sources ok`), but Cargo's resolver also switched `cssparser-macros 0.7.1`'s dependency edge from already-locked `"syn 3.0.9"` to already-locked `"syn 2.0.119"` (no other version/checksum changed):
>
> ```
>  src-tauri/Cargo.lock | 6 +++---
> ```
> - line 580 (`cssparser-macros 0.7.1`): `- "syn 3.0.9",` -> `+ "syn 2.0.119",`
> - lines 3351-3353 (`serde_json`): `1.0.154` -> `1.0.157` + new checksum
>
> Because your instruction says "If any other package changes, stop and report", should I commit and push this `Cargo.lock` diff or stop here?

**Answer 2 (verbatim):**
> A1: Option 1 (orchestrator decision). The cssparser-macros edge change is accepted: cssparser-macros 0.7.1 declares syn ">=2,<4", so syn 2.0.119 is allowed, and both syn versions were already locked. Commit and push the Cargo.lock diff exactly as shown (6 lines: the serde_json 1.0.154 -> 1.0.157 version and checksum, and the one cssparser-macros dependency line).
> Conditions:
> - Paste the raw `git diff --stat` and the Cargo.lock diff in the report. If the committed diff differs from the one you showed me, stop and report.
> - Commit message names RUSTSEC-2026-0649 and RUSTSEC-2026-0650, and says the cssparser-macros edge change came from the resolver.
> - Wait until all three CI jobs (macos-arm64, windows-x64, cargo deny) are green on the new run before Part B. If macos-arm64 is cancelled again, report the run id.
> - In the report deviations, list both exceptions: Cargo.lock relaxed once for these two advisories, and the "no other package changes" condition read as "no other version or checksum changes". Quote both questions and my answers verbatim.

---

## Claims table

| Claim | Source |
|---|---|
| Final code commit `e607f9a`; commits `65486a5`..`e607f9a`; cumulative diff `45 files, 9674+, 548-` | `git log --oneline --reverse main..HEAD`, `git show --stat`, `git diff --stat=200 main..HEAD` (Section 3 & 5.6) |
| `4821ed4` modified only `src-tauri/Cargo.lock` (6 lines: `serde_json 1.0.154 -> 1.0.157` + `cssparser-macros` `syn` edge) | `git show 4821ed4 --stat`, `git show 4821ed4 -- src-tauri/Cargo.lock` (Section 3) |
| `pnpm verify` passed on `e607f9a` (305 Rust: 294 ok / 11 ignored, 5 ExifTool, 50 frontend, `AGENTS.md` 7,439 chars) | Section 5.1 & `reports/logs/verify-2026-12-07.txt` |
| Slowest 3 unit tests on `e607f9a` < 5 s (`4.53s`, `2.82s`, `2.34s`); 0 >60s warnings | Section 5.1 timed `cargo test` & verify log grep |
| CI runs `47901048858` (`4821ed4`) & `47905137948` (`e607f9a`) green on all 3 jobs; 7 non-green runs catalogued | Section 5.6 `gh run list` JSON + `gh run watch` outputs |
| Part A SQLite variants (`default|cache64|cache256|mmap256|nojoin`) 3 forward + 1 reverse + `vmmap_summary` RSS on macOS | Section 5.2 raw `BENCH` lines (`60eb136`) |
| 3 repeats of 2–6 MB V0/V1 throughput (`72.97..73.11/s` @ 2w, `125.71..132.73/s` @ 4w); `V1_PARALLEL_30 green=30/30`, `CONCURRENT_ONCE_30 green=30/30` | Section 5.2 raw `BENCH` & loop outputs (`e607f9a`) |
| Owner's 3 DNG files extracted `PreviewImage` (`3.79 MB`, `4.87 MB`, `1.45 MB`) and rotated upright (`192x256` & `1536x2048`) | Section 5.3 raw `RAW_PROBE` lines (`a973b7c`; unset check on `e607f9a`) |
| `"Frame meter"`, `"Queue: req"`, `"50 MB"` absent from production `dist/assets/*.js` | Section 5.4 empty `grep` outputs |
| MA1–MA7, broken V1 (`red=30/30`), MB1–MB4, MC1–MC4, MD1–MD3 (+ 2 additional Commit 5 mutations) failed & reverted | Section 5.5 raw failure outputs |
| Zero production `unwrap`/`expect`/`panic!`, 0 new `unsafe`, 0 DTO/IPC path leaks, `cargo deny` ok | Section 5.6 greps, Python check, & `cargo deny check` |
| Laptop runs (Part A variants, `REQUIRE_HEIC=1`, `windows\bench-2B.txt`, 30-run loops) & manual checks 1–6 pending owner | Section 8.1 (`not tested (owner's)`) |

---

## Concepts used (for the owner, a React developer learning Rust and Git)

1. **Multi-key sorting via tuples (`rank` returning `(u8, usize, Reverse<u64>)`)**: Rust compares tuples element-by-element automatically and `std::cmp::Reverse` flips ordering on just one field so priority queues need no custom comparator ([queue.rs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/queue.rs#L145)).
2. **RAII drop guards (`ActiveSlotGuard` implementing `Drop`)**: Moving a small guard struct into `spawn_blocking` ensures a worker slot is always released and the next queued job dispatched even if the outer future times out ([derivatives.rs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L822)).
3. **Opaque DB blobs for OS paths (`native_to_blob` / `blob_to_native`)**: Paths are UTF-8 on macOS and UTF-16LE on Windows, so converting `Path` via `native_to_blob` keeps fixture paths valid on Windows CI where raw `.as_bytes()` produces garbled UTF-16 ([derivatives.rs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L3274)).
4. **SQLite `CROSS JOIN` plan control**: Replacing `JOIN` with `CROSS JOIN` fixes the join order so SQLite iterates a tiny recursive `subtree` CTE first and probes `idx_files_folder_mtime` instead of scanning 100k rows ([assets.rs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/database/assets.rs#L307)).
5. **Higher-order async tag fetcher (`extract_raw_preview_with`)**: Passing an async closure `F: FnMut(String) -> Fut` lets production code spawn ExifTool while unit tests inject an in-memory tag map over the exact same tag-priority loop ([mod.rs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/metadata/mod.rs#L73)).

---

## Amendment 37

**Date:** 2026-12-09 · **Decision implemented:** D53 applied / D54 (`mmap256`, `SQLITE_MMAP_SIZE_BYTES = 268_435_456`)

### A37.1 Commits and CI runs

- **E1 (code & tests):** `fe0a3e1` (`fe0a3e156d389e1bb71a64cd96472f4381db497b`) — adds `SQLITE_MMAP_SIZE_BYTES` (`268_435_456`), `.pragma("mmap_size", SQLITE_MMAP_SIZE_BYTES.to_string())` and one doc line in `init_pool`, and `init_pool_sets_mmap_size_on_every_pool_connection` in `src-tauri/src/database/mod.rs`.
- **E2 (report):** `20b0264` (`20b0264e03acb348f7a45f9851c5bc1286acbfb6`, with follow-up `[skip ci]` commit recording this hash)

Raw `gh run list --branch task/2B --limit 3 --json databaseId,conclusion,displayTitle,headSha` and per-job conclusions for E1 run `48220089786`:

```json
[
  {
    "conclusion": "success",
    "databaseId": 48220089786,
    "displayTitle": "perf(2B): set SQLite PRAGMA mmap_size to 256 MiB in init_pool (D53/D54)",
    "headSha": "fe0a3e156d389e1bb71a64cd96472f4381db497b"
  },
  {
    "conclusion": "success",
    "databaseId": 47905137948,
    "displayTitle": "fix(2B): document V1 threading/D28, add task-named RAW tests and tag-…",
    "headSha": "e607f9ac50bd3e11010f3d464ecafa3df4bf216e"
  },
  {
    "conclusion": "cancelled",
    "databaseId": 47904285326,
    "displayTitle": "CI & Packaging Matrix",
    "headSha": "e607f9ac50bd3e11010f3d464ecafa3df4bf216e"
  }
]
```

Per-job conclusions on run `48220089786` (`gh run view 48220089786 --json jobs`):
- `windows-x64` (`148017746667`): `success` (`2026-12-09T03:20:16Z` -> `2026-12-09T03:28:56Z`, 8m40s)
- `macos-arm64` (`148017746922`): `success` (`2026-12-09T03:20:16Z` -> `2026-12-09T03:26:07Z`, 5m51s)
- `Security & License check (cargo deny)` (`148017747094`): `success` (`2026-12-09T03:20:16Z` -> `2026-12-09T03:21:03Z`, 47s)

### A37.2 Claims table

| Claim | Evidence | Where |
|---|---|---|
| `SQLITE_MMAP_SIZE_BYTES = 268_435_456` and `.pragma("mmap_size", ...)` added to `init_pool`; no other pragma changed | `git diff 3ea4026..fe0a3e1` shows only `src-tauri/src/database/mod.rs` (`+58/-1`) | `src-tauri/src/database/mod.rs:241-258`, A37.4 |
| `init_pool_sets_mmap_size_on_every_pool_connection` acquires 5 simultaneous connections, checks `PRAGMA mmap_size == 268_435_456` on all 5, and closes the pool | Raw passing test run on macOS + CI `macos-arm64` & `windows-x64` green | `src-tauri/src/database/mod.rs:1941-1969`, A37.3 |
| Mutation MA37 (removing `.pragma("mmap_size", ...)` in `init_pool`) fails `init_pool_sets_mmap_size_on_every_pool_connection` (`left: 0`, `right: 268435456`) and passes again after revert | Raw failing and reverted passing outputs | A37.3 |
| `pnpm verify` passed on macOS on E1 (`295 passed; 0 failed; 11 ignored`, 5 ExifTool, 50 frontend, `tsc`, `eslint`, `vite build`, `AGENTS.md` 7,439 chars) | Raw `reports/logs/verify-2026-12-09.txt` lines & tail | A37.3 |
| CI run `48220089786` on E1 (`fe0a3e156d389e1bb71a64cd96472f4381db497b`) completed `success` on `windows-x64` (`148017746667`), `macos-arm64` (`148017746922`), and `cargo deny` (`148017747094`) before E2 started | `gh run list` & `gh run view 48220089786 --json jobs` | A37.1 |
| Zero production `unwrap`, `expect`, or `panic!` hits in `src-tauri/src/database/mod.rs` (168 hits all inside `#[cfg(test)] mod tests`) | Python AST/line scan + `grep` of `src-tauri/src/database/mod.rs` | A37.4 |
| All three documented mmap caveats verified against live SQLite docs (`mmap.html`, `pragma.html#pragma_mmap_size`); 0 `VACUUM` hits in `src-tauri/src` and `src-tauri/migrations` | `curl -fsSL` of both SQLite pages (2026-12-09) + `grep -rni "vacuum"` | A37.6 |
| Laptop `REQUIRE_HEIC=1 pnpm verify`, owner's manual 100k grey-time check on both machines, and Mac numbers on final code are not done by the agent | Explicit owner/orchestrator boundary; nothing here claims them | A37.7 |

### A37.3 Test, mutation MA37, and `pnpm verify` outputs (macOS)

New test passing before MA37:

```text
$ cargo test --manifest-path src-tauri/Cargo.toml init_pool_sets_mmap_size_on_every_pool_connection -- --nocapture
   Compiling photos-manager v0.1.0 (/Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 7.70s
     Running unittests src/lib.rs (src-tauri/target/debug/deps/photos_manager_lib-3abf6664b75c2142)

running 1 test
test database::tests::init_pool_sets_mmap_size_on_every_pool_connection ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 305 filtered out; finished in 0.03s
```

Mutation MA37 (removed `.pragma("mmap_size", SQLITE_MMAP_SIZE_BYTES.to_string())` from `init_pool` in `src-tauri/src/database/mod.rs`), failing test `database::tests::init_pool_sets_mmap_size_on_every_pool_connection`:

```text
$ cargo test --manifest-path src-tauri/Cargo.toml --lib init_pool_sets_mmap_size_on_every_pool_connection -- --nocapture
   Compiling photos-manager v0.1.0 (/Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.21s
     Running unittests src/lib.rs (src-tauri/target/debug/deps/photos_manager_lib-3abf6664b75c2142)

running 1 test

thread 'database::tests::init_pool_sets_mmap_size_on_every_pool_connection' (13964971) panicked at src/database/mod.rs:1961:13:
assertion `left == right` failed
  left: 0
 right: 268435456
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test database::tests::init_pool_sets_mmap_size_on_every_pool_connection ... FAILED

failures:

failures:
    database::tests::init_pool_sets_mmap_size_on_every_pool_connection

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 305 filtered out; finished in 0.01s
```

Reverted MA37 and re-ran passing:

```text
$ cargo test --manifest-path src-tauri/Cargo.toml --lib init_pool_sets_mmap_size_on_every_pool_connection -- --nocapture
   Compiling photos-manager v0.1.0 (/Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.27s
     Running unittests src/lib.rs (src-tauri/target/debug/deps/photos_manager_lib-3abf6664b75c2142)

running 1 test
test database::tests::init_pool_sets_mmap_size_on_every_pool_connection ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 305 filtered out; finished in 0.01s
```

`pnpm verify` on macOS (`reports/logs/verify-2026-12-09.txt` test summary line and raw tail):

```text
test result: ok. 295 passed; 0 failed; 11 ignored; 0 measured; 0 filtered out; finished in 6.99s
...
✔ overscan_nearest_first (0.076166ms)
✔ unloaded_rows_are_skipped (0.051917ms)
✔ capped_at_600 (0.229333ms)
ℹ tests 50
ℹ suites 0
ℹ pass 50
ℹ fail 0
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 318.768209

✓ PASSED: frontend unit tests

======================================================
STEP: AGENTS.md length check (< 12,000 characters)
======================================================

AGENTS.md character count: 7439
✓ PASSED: AGENTS.md character count is under 12,000

======================================================
ALL VERIFICATION CHECKS PASSED SUCCESSFULLY!
======================================================
```

### A37.4 Diff stat (excluding sync commits) and `unwrap`/`expect`/`panic!` scan

Between the previous report head `64809cf` and E1 `fe0a3e1`, the owner merged three sync commits onto `task/2B`: `4772e9c` (`docs: sync-37 ... [skip ci]`), `3545d8f` (`docs: sync-38 ... [skip ci]`), and `3ea4026` (`merge main (sync-37 and sync-38 docs) into task/2B [skip ci]`). Excluding those three sync commits, `git diff --stat 3ea4026..HEAD` is:

```text
 reports/REPORT-2B.md          | 195 +++++++++++++++++++++++++++++++++++++++++-
 src-tauri/src/database/mod.rs |  59 ++++++++++++-
 2 files changed, 250 insertions(+), 4 deletions(-)
```

Scan of `src-tauri/src/database/mod.rs` for `unwrap(`, `expect(`, `panic!(` (all 4 newly added `expect(` calls are at lines 1945, 1947, 1953, and 1961 inside `#[cfg(test)] mod tests`, labelled `[test]`; lines 47, 119, and 156 use non-panicking `.unwrap_or(...)`):

```text
$ python3 -c '
import pathlib, re
p = pathlib.Path("src-tauri/src/database/mod.rs")
lines = p.read_text().splitlines()
mod_test_line = next(i for i, l in enumerate(lines, 1) if l.strip() == "#[cfg(test)]")
pat = re.compile(r"(unwrap\(|expect\(|panic!\()")
prod, test = [], []
for i, l in enumerate(lines, 1):
    if pat.search(l):
        (test if i >= mod_test_line else prod).append((i, l.strip()))
print(f"file={p} mod_test_line={mod_test_line} prod_hits={len(prod)} test_hits={len(test)}")
for i, s in prod:
    print(f"{i}: {s} [production]")
if not prod:
    print("0 production hits of unwrap(/expect(/panic!(")
print(f"All {len(test)} hits are at lines {test[0][0]}..={test[-1][0]} (>= mod_test_line {mod_test_line}) [test]")
'
file=src-tauri/src/database/mod.rs mod_test_line=294 prod_hits=0 test_hits=168
0 production hits of unwrap(/expect(/panic!(
All 168 hits are at lines 305..=2035 (>= mod_test_line 294) [test]
```

### A37.5 Benchmark note

From this commit the benchmark's variant `default` means "SQLite's own defaults", not "what the app does", because `bench/mod.rs` builds its own pool (it was not changed on purpose; REVIEW-2B-38 G2).

### A37.6 SQLite documentation check (`mmap.html` and `pragma.html#pragma_mmap_size`)

Fetched `https://www.sqlite.org/mmap.html` and `https://www.sqlite.org/pragma.html#pragma_mmap_size` directly on 2026-12-09 (`curl -fsSL`):
- All three caveats in Amendment 37 item 1 match the live pages: (a) an I/O error on a mapped file cannot be caught by SQLite and causes a signal that "results in a program crash" if uncaught; (b) memory-mapped I/O requires a unified buffer cache, buggy implementations "can lead to corrupt databases", and SQLite automatically sets the hard upper bound to zero on platforms such as OpenBSD (the pages do not confirm macOS or Windows unified buffer cache behavior by themselves); (c) Windows cannot truncate a memory-mapped file, so `VACUUM` or `auto_vacuum` size reduction silently fails there, leaving unused space at the end of the file (`grep -rni "vacuum" src-tauri/src src-tauri/migrations` returned 0 hits).
- Two additional details from those pages are included in the doc comment of `SQLITE_MMAP_SIZE_BYTES`: `mmap.html` notes that performance does not always increase on every workload, and `pragma.html#pragma_mmap_size` states that `PRAGMA mmap_size` cannot raise the limit above `SQLITE_MAX_MMAP_SIZE` or `sqlite3_config(SQLITE_CONFIG_MMAP_SIZE)` and may be a no-op if changed while statements are running concurrently on a connection (avoided by setting it at pool connection creation via `SqliteConnectOptions::pragma`).

### A37.7 Not done by the agent

The laptop's `REQUIRE_HEIC=1 pnpm verify` on the final commit, the owner's manual check of the grey time at 100,000 photos on both machines, and the Mac's numbers on the final code are the owner's and the orchestrator's, and nothing in this report claims them.
