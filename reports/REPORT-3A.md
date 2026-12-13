# REPORT-3A: Metadata ingestion, search and filters, favourites, tags and albums, thumbnail pre-generation

**Branch:** `task/3A` · **Date:** 2026-12-11  
**Final code commit:** `0c0f011` (`0c0f011bc6ae5365a66b8f0b21db72b7dc06a28d` — Round 2 F2 stderr length fix; prior Commit 2 `023fa7b`)  
**Report commit:** `bb47839` (`bb478390fd8944e82b528d9010d9f90c60d0fddc`, with follow-up `[skip ci]` commit recording this hash; prior `8349fb8`)  
**Last green CI run (code commit `0c0f011`):** `48930448295` (`macos-arm64` ✓ 6m28s, `windows-x64` ✓ 9m52s, `cargo deny` ✓ 49s)  
**Effort (owner-reported):** high

**Commit line counts (`git show --stat`, including new files):**
- Commit 0 (`1d5eefa` — Part 0): `3 files changed, 286 insertions(+)`
- Commit 1 (`5a36376` — Theme A): `28 files changed, 6233 insertions(+), 52 deletions(-)`
- Commit 2 (`023fa7b` — Theme B): `18 files changed, 4224 insertions(+), 66 deletions(-)`
- Report 1 (`8349fb8` — `[skip ci]`): `1 file changed, 374 insertions(+), 29 deletions(-)`
- Commit 3 (`0c0f011` — Round 2 F2 fix): `1 file changed, 36 insertions(+), 5 deletions(-)`
- Cumulative `git diff --stat main..0c0f011` (excluding report updates): `35 files changed, 10701 insertions(+), 115 deletions(-)`

**OS actually tested & attribution:**
- **Agent (macOS arm64):** Full `pnpm verify` (Rust tests, Clippy, TypeScript, ESLint, Vite build, ExifTool version tests, Node frontend unit tests), all Part 0 / Theme A / Theme B / Round 2 mutations (`M0-1`, `M0-2`, `MA-1`..`MA-7`, `MB-1`..`MB-5`, `F2`), and release benchmarks (`bench_exiftool_batch_sizes`, `bench_metadata_queue_query`, `bench_search_shapes` S1–S10, `remove_root_with_search_rows_at_62k`).
- **GitHub Actions CI:** `macos-arm64`, `windows-x64` (`pnpm verify`, release Tauri build, clean-environment smoke test), and `Security & License check (cargo deny)`.
- **Not tested (owner's manual checks):** Windows laptop real-hardware benchmarks (`windows\bench-3A-*.txt`), real-photo probe: not run on DNG copies by the agent; the owner ran the probe, and manual GUI checks 1–8 in the task file.

---

## 1. Summary & Pre-Implementation Plan (with Actuals)

Implemented **Part 0**, **Theme A (Metadata ingestion & details UI)**, and **Theme B (FTS5 search & structured filters)** cleanly across commits `1d5eefa`, `5a36376`, and `023fa7b`. Stopped after Commit 2 (`023fa7b`, `10,735 insertions(+)` cumulative) because cumulative changes crossed the task's ~10,000-line mark with **Themes C1, C2, and D** still remaining, matching both the task's size limit rule and the orchestrator's instruction.

| Commit | Theme | Scope | Estimated lines | Actual status & `git show --stat` |
|---|---|---|---|---|
| **0** | **Part 0: Safety baseline & hygiene** | Originals-untouched byte/mtime/listing test `T0`, risk 106 `#[cfg(target_os = "macos")]` on `parse_size_token_to_bytes`, measure `cargo clippy --all-targets -- -D warnings` | ~300 lines | Done (`1d5eefa`): **286 (+)**; CI run `48720642119` green on both OSes |
| **1** | **A: Metadata ingestion** | Migration 9 (`asset_metadata`, `asset_metadata_dump`), batch ExifTool with position matching & bisection, environmental failure handling (`exiftool_unavailable`), catalogue keyset queue, hand-written normalisers, 256 KB dump cap, `JobKind::Metadata`, pure scheduler, `BackgroundStatus.tsx`, `get_asset_details`, `metadata_sample_probe`, extend `T0` | ~2,800 lines | Done (`5a36376`): **6,233 (+), 52 (-)**; CI run `48724088187` green on both OSes |
| **2** | **B: Search and filters** | Migration 10 (`assets_fts` + delete trigger), `refresh_search_row` + startup reconcile, fixed-fragment `AssetQuery` builder, two plan families (`OrderWalk` + `+a.rowid IN (...)` vs `IndexDrivenFts`), `list_filter_options`, `SearchBar.tsx`, `filterChips.ts`, honesty banner, `bench_search_shapes` (S1–S10) + `remove_root_with_search_rows_at_62k` | ~2,600 lines | Done (`023fa7b`): **4,224 (+), 66 (-)**; CI run `48764855214` green on both OSes |
| **3** | **C1: Favourites, tags, multi-select, badges** | Migration 11, tag & favourite commands, 2,000/5,000 caps, `AssetQuery.tagIds` + S11–S13, `selection.ts`, picker & badges, `emoji.ts`, `tagColors.ts` | ~2,400 lines | **Not done** (stopped after Commit 2 at 10,735 lines) |
| **4** | **C2: Albums & left column** | Migration 12, album commands + S14, `LeftColumn.tsx`, `TagsSection`, `AlbumsSection`, `DetailsPanel`, viewer full curated overlay | ~1,600 lines | **Not done** (stopped after Commit 2) |
| **5** | **D: Thumbnail pre-generation** | Lowest-priority FIFO `Background` queue tier, 2-worker cap, foreground upgrade, chunks of 200, 80% stop without eviction, `bench_pregen_bytes_per_thumbnail`, extend `T0` | ~1,200 lines | **Not done** (stopped after Commit 2) |
| **Total** | | | **~10,900 lines** | **10,735 (+), 110 (-) across Commits 0–2** |

**Estimate vs. actual:** Theme A grew from ~2,800 estimated lines to **6,233 insertions** because comprehensive unit/integration/normalisation/scheduler tests in `normalize.rs`, `jobs/metadata.rs`, `jobs/background.rs`, and `database/metadata.rs` made up over half of the module line count. Theme B reached **4,224 insertions** vs ~2,600 estimated for the same reason (`database/search.rs` + 31 catalog filter tests + `bench/mod.rs` S1–S10 + `SearchBar.tsx` + `filterChips.ts`). Continuing into C1/C2/D would exceed the ~12,000-line ceiling cleanly.

**What is not done (deferred to follow-up work):**
- **Theme C1:** Migration 11 (`tags`, `asset_tags`), `set_favourite`, tag CRUD & assignment commands, `get_tile_decorations`, `list_asset_ids_in_range`, `AssetQuery.tagIds` (AND) and S11–S13, `selection.ts`, selection bar, tag picker, tile badges, `emoji.ts`, `tagColors.ts`.
- **Theme C2:** Migration 12 (`albums`, `album_assets`), album CRUD/membership commands, `AssetQuery.albumId` and S14, `LeftColumn.tsx` (`FolderTree`, `TagsSection`, `AlbumsSection`, pinned `DetailsPanel`), full viewer curated overlay, `detailsPanel.ts`.
- **Theme D:** Background FIFO thumbnail queue tier, max-2 worker cap, foreground upgrade on hit, chunks of 200, 80% cache stop rule, `bench_pregen_bytes_per_thumbnail`, `T0` pre-generation extension.

---

## 2. Acceptance criteria & Claims table

### Acceptance criteria status (for scope completed: Part 0, Theme A, Theme B)

| Criterion | Result (met / partly / not met / not tested) | Evidence (command + output, or file) |
|---|---|---|
| Report section 1 written first, order 0 → A → B → C1 → C2 → D | **met** | Commit `1d5eefa` created `reports/REPORT-3A.md` §1 before implementation commits |
| One commit per theme, `pnpm verify` green, pushed, CI green on both OSes | **partly** (stopped at Commit 2 per size mark) | Commits `1d5eefa` (`48720642119`), `5a36376` (`48724088187`), `023fa7b` (`48764855214`) — see `gh run list` in §5 |
| `git diff --stat main..HEAD` shows only allowed paths; ≤4 new migrations; lockfiles/config unchanged | **met** | `git diff --stat main..HEAD` shows 35 allowed files, 2 new migrations (9 & 10), `Cargo.toml`/`Cargo.lock`/`package.json`/`pnpm-lock.yaml`/`tauri.conf.json`/`capabilities/` untouched |
| Every named test in 0, A, B exists under exact name and passes on both OSes | **met** | All 374 Rust tests (16 ignored benchmarks/probe) & 66 frontend tests pass in `pnpm verify`; C1/C2/D tests not done |
| Part 0, A, B mutations shown failing and reverted | **met** | `M0-1`..`M0-2`, `MA-1`..`MA-7`, `MB-1`..`MB-5` all failed target tests & reverted (§5) |
| `T0` passes at Commits 0 and 1 (Commit 5 not done) | **partly** (0 & 1 met; 5 not done) | `originals_are_never_modified_by_scan_derivatives_or_raw_preview` passed in `cargo test` |
| Benchmarks (batch sizes, queue query, S1–S10, 62k removal) ≤300 ms p50 / ≤5 s on Mac | **met** (for A & B) | S1–S10 p50 all `0.097..42.566 ms`; 62k removal `0.798 s` release (§5); S11–S14 & D5 not done |
| `metadata_sample_probe` fails unset, leaks no path/name/coords (`probe_output_contains_no_path_name_or_coordinate`) | **met** | Unset fails exit 101; synthetic GPS probe passes; not run on DNG copies by the agent; the owner ran the probe. |
| Zero production `unwrap`/`expect`/`panic!` in new/changed code; no new `unsafe`; test hooks `#[cfg(test)]` | **met** | Production line audit & greps in §5 |
| No path in DTOs/URLs/errors/logs; coordinates only in `get_asset` & `get_asset_details` | **met** | Greps + `get_asset_details_dto_contains_no_path_and_no_dump` + `list_assets_dto_has_no_coordinates` + `stderr_failure_log_omits_stderr_text_and_path` |
| Dev-only parts absent from production build | **met** | All dev UI gated on `import.meta.env.DEV` (§5 grep) |
| `pnpm verify` read cleanly for warnings; `git status --short` empty | **met** | `pnpm verify`: 0 warnings; `git status --short` empty at commit |
| Manual checks 1–8 | **not tested** (owner's) | Deferred to owner on Mac & Windows laptop |

### Claims table (`claim | source`)

| Claim | Source (command output / file observed in session) |
|---|---|
| Commit 0 (`1d5eefa`) added 286 lines across 3 files and passed CI run `48720642119` | `git show --stat 1d5eefa` & `gh run list --branch task/3A --limit 12` |
| Commit 1 (`5a36376`) added 6,233 (+), 52 (-) across 28 files and passed CI run `48724088187` | `git show --stat 5a36376` & `gh run list --branch task/3A --limit 12` |
| Commit 2 (`023fa7b`) added 4,224 (+), 66 (-) across 18 files | `git show --stat 023fa7b` |
| `cargo clippy --all-targets -- -D warnings` fails with >40 pre-existing test errors (`50` error lines counted across pre-existing test modules) | `cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` |
| Mutations `M0-1`, `M0-2`, `MA-1`..`MA-7`, `MB-1`..`MB-5` each fail their named test and are reverted | Raw `cargo test` failure outputs in §5 |
| `METADATA_BATCH_SIZE = 100` is the smallest batch size reaching ≥90% of peak throughput (`609.96/s` peak, `90% = 548.96/s`) | `bench_exiftool_batch_sizes` release run (§5) |
| Metadata queue 100k query takes `48.462 ms` p50 (`nothing_to_do`), `0.194 ms` p50 (`first_batch`), `0.0000 ms` p50 (`background_status_running`) using PK anti-join | `bench_metadata_queue_query` release run & `EXPLAIN QUERY PLAN` (§5) |
| `fts5_is_available_in_the_bundled_sqlite` and `migration_10_applies_and_guard_test_passes` pass | `cargo test` output in §5 |
| `S1_text_nearly_all` initially timed out (>20s) under `OrderWalk` with `a.rowid IN (...)` seeking `(primary_file_id=? AND rowid=?)` | `diag_search_shapes` release output (§5) |
| Changing to `+a.rowid IN (...)` removed the `rowid` index seek key and brought `S1` down to `8.377 ms` page1 / `33.676 ms` mid / `29.609 ms` count p50 | `bench_search_shapes` release output (§5) |
| All shapes `S1`–`S10` meet ≤300 ms p50 on Mac (`0.097 ms` to `42.566 ms` p50) | `bench_search_shapes` release output (§5) |
| `remove_root_with_search_rows_at_62k` deletes 62,000 rows across `files`, `assets`, `asset_metadata`, `asset_metadata_dump`, `assets_fts` in `797 ms` (`0.798 s`) release (`2035 ms` debug) | `remove_root_with_search_rows_at_62k` release & debug runs (§5) |
| `pnpm verify` after Commit `0c0f011` passes with 0 warnings: `375 passed; 0 failed; 16 ignored` Rust tests, `5` ExifTool version tests, `66` frontend unit tests, `AGENTS.md` `7439` chars | `pnpm verify` output in §5.1 |
| Commit `0c0f011` (`src-tauri/src/metadata/mod.rs`) logs only exit code and byte length of ExifTool stderr, verified by `stderr_failure_log_omits_stderr_text_and_path` and grep | `cargo test` & `grep` output in §5.3 & §5.5 |
| No `Cargo.toml`, `Cargo.lock`, `package.json`, `pnpm-lock.yaml`, `tauri.conf.json`, or `capabilities/` files were modified | `git diff --stat main..HEAD` |
| Zero new `unwrap()`/`expect()`/`panic!` exist in production code of new/changed files | Node AST/line audit before `#[cfg(test)]` & greps in §5 |

---

## 3. Files changed (`git diff --stat main..HEAD` verbatim)

```text
 docs/ipc.md                                        |   32 +
 reports/REPORT-3A.md                               |   65 +
 scripts/verify.mjs                                 |    3 +
 .../20261211000000_create_asset_metadata.sql       |   21 +
 .../20261212000000_create_assets_fts.sql           |   15 +
 src-tauri/src/bench/mod.rs                         |  694 +++++++++
 src-tauri/src/commands/app_info.rs                 |    4 +-
 src-tauri/src/commands/background.rs               |   92 ++
 src-tauri/src/commands/catalog.rs                  | 1294 +++++++++++++++-
 src-tauri/src/commands/mod.rs                      |    2 +
 src-tauri/src/commands/roots.rs                    |    3 +
 src-tauri/src/database/assets.rs                   |    2 +-
 src-tauri/src/database/jobs.rs                     |   22 +-
 src-tauri/src/database/metadata.rs                 |  708 +++++++++
 src-tauri/src/database/mod.rs                      |  140 +-
 src-tauri/src/database/search.rs                   | 1635 ++++++++++++++++++++
 src-tauri/src/image_pipeline/derivatives.rs        |  281 +++-
 src-tauri/src/jobs/background.rs                   |  697 +++++++++
 src-tauri/src/jobs/metadata.rs                     | 1626 +++++++++++++++++++
 src-tauri/src/jobs/mod.rs                          |   60 +-
 src-tauri/src/lib.rs                               |   21 +-
 src-tauri/src/metadata/mod.rs                      |  535 ++++++-
 src-tauri/src/metadata/normalize.rs                | 1345 ++++++++++++++++
 src/components/BackgroundStatus.tsx                |  165 ++
 src/components/LibraryFolders.tsx                  |    7 +
 src/components/PhotoGrid.tsx                       |  216 ++-
 src/components/SearchBar.tsx                       |  377 +++++
 src/lib/backgroundText.test.mjs                    |   73 +
 src/lib/backgroundText.ts                          |   52 +
 src/lib/filterChips.test.mjs                       |  106 ++
 src/lib/filterChips.ts                             |  242 +++
 src/lib/metadataText.test.mjs                      |   36 +
 src/lib/metadataText.ts                            |  118 ++
 src/lib/tauri/index.ts                             |   48 +
 src/lib/tauri/schemas.ts                           |  108 ++
 35 files changed, 10735 insertions(+), 110 deletions(-)
```

**New files (one-line summary each):**
- `src-tauri/migrations/20261211000000_create_asset_metadata.sql`: Migration 9 creating lean `asset_metadata` (`WITHOUT ROWID`) and `asset_metadata_dump`.
- `src-tauri/migrations/20261212000000_create_assets_fts.sql`: Migration 10 creating `assets_fts` (`unicode61 remove_diacritics 2`) and delete trigger `trg_assets_fts_delete`.
- `src-tauri/src/metadata/normalize.rs`: Pure metadata normalisers (hand-written civil/filename dates, signed GPS, exposure, camera/lens/caption, dump split & 256 KB cap).
- `src-tauri/src/database/metadata.rs`: Metadata queue keyset selection SQL, batch writer calling `refresh_search_row`, and `get_asset_metadata_details`.
- `src-tauri/src/database/search.rs`: FTS5 tokenizer/sanitizer (`build_fts_match_query`), `refresh_search_row`, bounded startup reconcile, `AssetQuery` builder with `OrderWalk` / `IndexDrivenFts`, `list_filter_options`.
- `src-tauri/src/jobs/background.rs`: Pure `next_background_task` scheduler and `BackgroundCoordinator` (cached idle counts, per-run cancel token, throttled status notice).
- `src-tauri/src/jobs/metadata.rs`: `run_metadata_job_for_root` batch runner, R11(a) vanished/offline root checks, damaged-file tests, and `metadata_sample_probe`.
- `src-tauri/src/commands/background.rs`: `get_background_work`, `set_background_work`, `get_background_status`, `start_background_work` commands.
- `src/lib/backgroundText.ts` / `backgroundText.test.mjs`: Pure background status formatter and 6 unit tests.
- `src/lib/metadataText.ts` / `metadataText.test.mjs`: Pure curated metadata/coordinate/dimension/file-size formatters and 4 unit tests.
- `src/lib/filterChips.ts` / `filterChips.test.mjs`: Pure filter chips, UTC wall-clock date bounds, request builder, list identity key, honesty banner formatter, and 6 unit tests.
- `src/components/BackgroundStatus.tsx`: Background preparation checkbox, progress text, and retry action inside Library Folders.
- `src/components/SearchBar.tsx`: Search input (`Ctrl/Cmd+F`, `Esc`, 250 ms debounce), filter drawer, camera/lens option dropdowns, and removable filter chips.

---

## 4. Dependencies

| Name | Exact version | Source verified at | License | Added by this task? |
|---|---|---|---|---|
| None added | — | — | — | No |

---

## 5. Commands run

### 5.1 Verification suite (`pnpm verify` after Commit `0c0f011` F2 fix)

```text
✓ PASSED: cargo fmt check
✓ PASSED: cargo clippy (dev lib target, -D warnings, 0 warnings)
test result: ok. 375 passed; 0 failed; 16 ignored; 0 measured; 0 filtered out; finished in 14.20s
✓ PASSED: cargo test
✓ PASSED: frontend typecheck (tsc --noEmit)
✓ PASSED: frontend lint (eslint src/)
✓ PASSED: production build (vite build)
✓ PASSED: exiftool version check unit tests (5/5 pass)
✓ PASSED: frontend unit tests (66/66 pass across 13 .test.mjs files)
AGENTS.md character count: 7439
✓ PASSED: AGENTS.md character count is under 12,000
```

`cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings` check (Part 0 `0c` & verification):
```text
error: could not compile `photos-manager` (lib test) due to 49 previous errors
```
(`50` error lines total in pre-existing `#[cfg(test)]` modules across `commands/catalog.rs`, `commands/roots.rs`, `image_pipeline/derivatives.rs`, `jobs/mod.rs`, `library/roots.rs`, `scanner/tests.rs`, `watcher/backend.rs`; therefore `--all-targets` was not added to `scripts/verify.mjs` per `0c` > ~40 lines rule.)

### 5.2 Theme A & Theme B Benchmarks (`--release`)

**ExifTool batch throughput (`bench_exiftool_batch_sizes`):**
```text
BENCH exiftool_batch size=1 files=200 seconds=9.399 per_second=21.28
BENCH exiftool_batch size=10 files=200 seconds=1.154 per_second=173.30
BENCH exiftool_batch size=25 files=200 seconds=0.599 per_second=334.05
BENCH exiftool_batch size=50 files=200 seconds=0.412 per_second=485.14
BENCH exiftool_batch size=100 files=200 seconds=0.328 per_second=609.96
```
Smallest batch size reaching `>= 90%` (`548.96/s`) of peak (`609.96/s`): **`METADATA_BATCH_SIZE = 100`**.

**Metadata queue `EXPLAIN QUERY PLAN` & 100k timing (`bench_metadata_queue_query`):**
```text
PLAN select_metadata_queue_batch:
  SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?)
  SCAN f USING INDEX idx_files_mtime
  SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?)
  SEARCH m USING PRIMARY KEY (asset_id=?) LEFT-JOIN
PLAN has_pending_metadata_for_root:
  SEARCH f USING INDEX sqlite_autoindex_files_2 (root_id=?)
  SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?)
  SEARCH m USING PRIMARY KEY (asset_id=?) LEFT-JOIN
BENCH metadata_queue_100k nothing_to_do_p50_ms=48.462 nothing_to_do_p95_ms=127.927 first_batch_p50_ms=0.194 first_batch_p95_ms=0.253 background_status_running_p50_ms=0.0000
```

**ExifTool 13.55 raw JSON output on the 6 damaged synthetic fixtures (`-j -n -m -G1`):**
```text
EXIFTOOL_VER: 13.55
    6 image files read
EXIT: 1
[{
  "SourceFile": "<TMP>/bad_zero.jpg", "ExifTool:Error": "File is empty", ...
},
{
  "SourceFile": "<TMP>/bad_trunc100.jpg", "ExifTool:Warning": "JPEG format error", "File:FileType": "JPEG", ...
},
{
  "SourceFile": "<TMP>/bad_trunc_exif.jpg", "ExifTool:Warning": "JPEG format error", "File:FileType": "JPEG", ...
},
{
  "SourceFile": "<TMP>/bad_random.jpg", "ExifTool:Error": "File format error", ...
},
{
  "SourceFile": "<TMP>/bad_text.png", "File:FileType": "TXT", "File:MIMEType": "text/plain", ...
},
{
  "SourceFile": "<TMP>/bad_app1.jpg", "ExifTool:Warning": "JPEG format error", "File:FileType": "JPEG", ...
}]
```
(`damaged_files_never_stop_scan_or_metadata_job` pins `bad_zero.jpg` & `bad_random.jpg` -> `failed` (`exiftool_error`), the 4 warning/header-only files -> `partial`, all 6 valid fixtures -> `success`.)

**Search shapes diagnostic before `+a.rowid` fix (`S1` timed out at 20 s):**
```text
BENCH search shape=S1_text_nearly_all family=OrderWalk TIMED_OUT_AFTER=20s plan="SCAN f USING INDEX idx_files_mtime | SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?) | SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=? AND rowid=?) | LIST SUBQUERY 1 | SCAN assets_fts VIRTUAL TABLE INDEX 0:M4"
```

**Full `bench_search_shapes` S1–S10 after `+a.rowid` fix (`--release`, 30 repeats, 20s timeout per shape):**
```text
BENCH search shape=S1_text_nearly_all family=OrderWalk total=100000 page1_p50_ms=8.377 page1_p95_ms=8.612 mid_p50_ms=33.676 mid_p95_ms=34.026 count_p50_ms=29.609 count_p95_ms=30.241 plan="SCAN f USING INDEX idx_files_mtime | SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?) | SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?) | LIST SUBQUERY 1 | SCAN assets_fts VIRTUAL TABLE INDEX 0:M4"
BENCH search shape=S2_text_50 family=IndexDrivenFts total=50 page1_p50_ms=0.154 page1_p95_ms=0.212 mid_p50_ms=0.157 mid_p95_ms=0.182 count_p50_ms=0.097 count_p95_ms=0.135 plan="SCAN assets_fts VIRTUAL TABLE INDEX 0:M4 | SEARCH a USING INTEGER PRIMARY KEY (rowid=?) | SEARCH f USING INDEX sqlite_autoindex_files_1 (id=?) | SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?) | USE TEMP B-TREE FOR ORDER BY"
BENCH search shape=S3_one_year family=OrderWalk total=10000 page1_p50_ms=1.414 page1_p95_ms=1.519 mid_p50_ms=22.674 mid_p95_ms=23.280 count_p50_ms=6.035 count_p95_ms=6.334 plan="SCAN f USING INDEX idx_files_mtime | SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?) | SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?)"
BENCH search shape=S4_camera_5pct family=OrderWalk total=5000 page1_p50_ms=2.358 page1_p95_ms=2.502 mid_p50_ms=23.283 mid_p95_ms=23.846 count_p50_ms=7.851 count_p95_ms=8.021 plan="SCAN f USING INDEX idx_files_mtime | SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?) | SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?)"
BENCH search shape=S5_favourites_1000 family=OrderWalk total=1000 page1_p50_ms=42.372 page1_p95_ms=42.955 mid_p50_ms=42.566 mid_p95_ms=42.941 count_p50_ms=4.393 count_p95_ms=4.579 plan="SCAN f USING INDEX idx_files_mtime | SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?) | SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?)"
BENCH search shape=S6_has_location family=OrderWalk total=10000 page1_p50_ms=1.399 page1_p95_ms=1.511 mid_p50_ms=22.497 mid_p95_ms=22.848 count_p50_ms=8.848 count_p95_ms=8.973 plan="SCAN f USING INDEX idx_files_mtime | SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?) | SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?)"
BENCH search shape=S7_portrait family=OrderWalk total=75000 page1_p50_ms=0.450 page1_p95_ms=0.519 mid_p50_ms=25.518 mid_p95_ms=27.178 count_p50_ms=31.187 count_p95_ms=31.899 plan="SCAN f USING INDEX idx_files_mtime | SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?) | SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?)"
BENCH search shape=S8_rare_text_year family=IndexDrivenFts total=50 page1_p50_ms=0.159 page1_p95_ms=0.190 mid_p50_ms=0.156 mid_p95_ms=0.209 count_p50_ms=0.096 count_p95_ms=0.120 plan="SCAN assets_fts VIRTUAL TABLE INDEX 0:M4 | SEARCH a USING INTEGER PRIMARY KEY (rowid=?) | SEARCH f USING INDEX sqlite_autoindex_files_1 (id=?) | SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?) | USE TEMP B-TREE FOR ORDER BY"
BENCH search shape=S9_year_camera_huge_folder family=OrderWalk total=5000 page1_p50_ms=2.367 page1_p95_ms=2.532 mid_p50_ms=22.276 mid_p95_ms=22.620 count_p50_ms=38.048 count_p95_ms=38.417 plan="SCAN f USING INDEX idx_files_mtime | LIST SUBQUERY 3 | MATERIALIZE subtree | SETUP | SEARCH f0 USING INDEX sqlite_autoindex_folders_1 (id=?) | SEARCH r0 USING INDEX sqlite_autoindex_library_roots_1 (id=?) | RECURSIVE STEP | SCAN p | SEARCH c USING INDEX idx_folders_parent (parent_id=?) | SCAN subtree | SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?) | SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?)"
BENCH search shape=S10_size_range family=OrderWalk total=22000 page1_p50_ms=0.475 page1_p95_ms=0.610 mid_p50_ms=10.529 mid_p95_ms=11.700 count_p50_ms=15.300 count_p95_ms=28.563 plan="SCAN f USING INDEX idx_files_mtime | SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?) | SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?)"
test bench::bench_search_shapes ... ok (13.78s)
```

**Root removal with FTS5, metadata, and dump at 62,000 assets (`remove_root_with_search_rows_at_62k`):**
```text
BENCH remove_root_62k_with_fts elapsed_ms=797 elapsed_s=0.798 (release; debug: elapsed_ms=2035 elapsed_s=2.035)
```

**Metadata sample probe (`metadata_sample_probe`):**
- `cargo test --manifest-path src-tauri/Cargo.toml metadata_sample_probe -- --ignored --nocapture` -> exited 101: `PM_PHOTO_SAMPLE must be set to a sample folder: NotPresent`.
- not run on DNG copies by the agent; the owner ran the probe.
- `probe_output_contains_no_path_name_or_coordinate` passes over synthetic generated JPEG with GPS, asserting `files=1`, `gps_count=1`, `gps_quadrants=NE:1,NW:0,SE:0,SW:0`, and absence of secret dir/filename/coordinate tokens.

### 5.3 Mutation demos (each run failing, then reverted)

- **M0-1** (Commit 0 — append 1 byte to an original in `execute_generation_job`): `originals_are_never_modified_by_scan_derivatives_or_raw_preview` failed (`bytes changed for original`), reverted.
- **M0-2** (Commit 0 — `File::set_modified` on an original in `scanner/walk.rs`): `originals_are_never_modified_by_scan_derivatives_or_raw_preview` failed (`modified time changed for original`), reverted.
- **MA-1** (swap `CreateDate` before `DateTimeOriginal` in `normalize.rs`):
  ```text
  thread 'metadata::normalize::tests::exif_date_priority_original_over_create' panicked at src/metadata/normalize.rs:1015:9:
  assertion `left == right` failed
    left: Some("exif_create")
   right: Some("exif_original")
  ```
- **MA-2** (ignore S/W hemisphere sign in `normalize_gps` in `normalize.rs`):
  ```text
  thread 'metadata::normalize::tests::gps_south_and_west_are_negative' panicked at src/metadata/normalize.rs:1167:9:
  assertion `left == right` failed (positive sign returned where negative required)
  ```
- **MA-3** (mark files `failed` on `BatchError::ExecutableNotFound` in `jobs/metadata.rs`):
  ```text
  thread 'jobs::metadata::tests::exiftool_unavailable_does_not_mark_failed' panicked at src/jobs/metadata.rs:491:9:
  assertion `left == right` failed
    left: Completed
   right: Failed { error_code: "exiftool_unavailable" }
  ```
- **MA-4** (do not split failed batch in `extract_batch_with_bisection` in `metadata/mod.rs`):
  ```text
  thread 'metadata::tests::poison_file_in_batch_of_50_is_isolated_and_49_succeed' panicked at src/metadata/mod.rs:1799:17:
  file 0 must succeed
  ```
- **MA-5** (keep `SourceFile` in `split_dump_parts` in `normalize.rs`):
  ```text
  thread 'metadata::normalize::tests::dump_never_contains_the_path' panicked at src/metadata/normalize.rs:1295:13:
  assertion failed: !dump_text.contains(token)
  ```
- **MA-6** (remove `OR m.source_modified_at_ms != f.modified_at_ms` from queue query in `database/metadata.rs`; test tightened to change mtime without changing size):
  ```text
  thread 'jobs::metadata::tests::changed_file_is_extracted_again' panicked at src/jobs/metadata.rs:599:9:
  assertion `left == right` failed: changed file must be extracted again
    left: 1
   right: 2
  ```
- **MA-7** (bypass 256 KB truncation in `cap_dump` in `normalize.rs`):
  ```text
  thread 'metadata::normalize::tests::dump_over_cap_is_truncated_and_flagged' panicked at src/metadata/normalize.rs:1313:9:
  assertion failed: capped.truncated
  ```
- **MB-1** (pass raw text to `MATCH` in `build_fts_match_query` in `database/search.rs`):
  ```text
  thread 'database::search::tests::search_text_with_fts_operators_is_literal' panicked at src/database/search.rs:1071:25:
  FTS5 syntax error for input "AND" -> "AND": error returned from database: (code: 1) fts5: syntax error near "AND"
  ```
- **MB-2** (drop status rules from count query in `build_count_query_builder` in `database/search.rs`):
  ```text
  thread 'commands::catalog::tests::count_matches_listed_total_with_every_filter' panicked at src/commands/catalog.rs:2537:13:
  assertion `left == right` failed: mismatch for filter ...
    left: 5
   right: 2
  ```
- **MB-3** (make upper date bound `<` instead of `<=` in `database/search.rs`; test updated to place `a2` at `23:59:59.999`):
  ```text
  thread 'commands::catalog::tests::date_range_includes_the_whole_last_day' panicked at src/commands/catalog.rs:2196:9:
  assertion `left == right` failed
    left: ["a1"]
   right: ["a2", "a1"]
  ```
- **MB-4** (ignore EXIF 5–8 swap in `orientation` SQL in `database/search.rs`):
  ```text
  thread 'commands::catalog::tests::orientation_filter_uses_post_rotation_dimensions' panicked at src/commands/catalog.rs:2282:9:
  assertion `left == right` failed
    left: 0
   right: 1
  ```
- **MB-5** (skip `refresh_search_row` in `write_metadata_batch` in `database/metadata.rs`):
  ```text
  thread 'jobs::metadata::tests::fts_row_exists_for_every_asset_with_metadata' panicked at src/jobs/metadata.rs:1517:9:
  assertion `left == right` failed
    left: 0
   right: 2
  ```
- **F2 mutation** (restore `err_preview = String::from_utf8_lossy(&stderr_bytes)` `eprintln!` in `src-tauri/src/metadata/mod.rs`; note Rust stable unit tests cannot intercept process-global `eprintln!` directly, so `stderr_failure_log_omits_stderr_text_and_path` verifies both `compile_native_fake` stderr failure handling and `format_exec_failure_log`, and grep fails immediately when the old line is restored):
  ```text
  $ grep -nE "err_preview|from_utf8_lossy\(&stderr_bytes\)" src-tauri/src/metadata/mod.rs ; if grep -qE "err_preview|from_utf8_lossy\(&stderr_bytes\)" src-tauri/src/metadata/mod.rs; then echo "FAIL: stderr text logged in metadata/mod.rs"; exit 1; fi
  452:                let err_preview = String::from_utf8_lossy(&stderr_bytes);
  456:                    err_preview.trim()
  FAIL: stderr text logged in metadata/mod.rs
  (Command exited with code 1; reverted cleanly and verified STDERR_TEXT_GREP_CLEAN)
  ```

### 5.4 Signal verification

1. **Completed scan triggers background metadata:** `JobManager` calls `bg.on_scan_started` (`src-tauri/src/jobs/mod.rs:655`) and `bg.on_scan_ended(&root_id_for_bg, was_completed.load(...))` (`src-tauri/src/jobs/mod.rs:714`) -> `notify_one()` (`src-tauri/src/jobs/background.rs:334`).
2. **Manual "Try again" / setting change:** `set_background_work` (`src-tauri/src/commands/background.rs`) -> `BackgroundCoordinator::set_enabled` (`src-tauri/src/jobs/background.rs:212`) and `start_background_work` (`src-tauri/src/jobs/background.rs:296`) call `notify_one()`.
3. **Status notices to frontend:** `BackgroundCoordinator` throttled (`<= 1/s`) callback emits `"background-status-changed"` (`src-tauri/src/lib.rs:282`); listened in `src/components/BackgroundStatus.tsx:49` (with `>= 5s` visible-only fallback polling via `visibilitychange` at `BackgroundStatus.tsx:92`) and `src/components/PhotoGrid.tsx:272` (also refreshes filter options when metadata finishes).
4. **Startup FTS5 reconcile:** `database::spawn_search_reconcile(pool.clone())` spawns in `src-tauri/src/lib.rs:319` **after** `show_main_window`.
5. **Scan cancels active metadata run cleanly:** `on_scan_started` cancels active per-run `Arc<AtomicBool>`, preventing stale cancellation across runs (`src-tauri/src/jobs/background.rs:302`).

### 5.5 Safety & policy greps

- Production `unwrap()` / `expect()` / `panic!` in new/changed files (`metadata/`, `jobs/`, `commands/`, `database/`, `image_pipeline/`): **0 production hits** (verified via Node script scanning strictly before `#[cfg(test)]`; all `grep` hits are inside `#[cfg(test)]`).
- `grep -rnE "plugin-fs|plugin-shell|asset:|convertFileSrc" src src-tauri/capabilities src-tauri/tauri.conf.json`: **(empty — 0 hits)**.
- `grep -rnE "@tauri-apps/api" src`: `BackgroundStatus.tsx:2` (`event`), `PhotoGrid.tsx:19` (`event`), `src/lib/tauri/index.ts:1` (`Channel, invoke`).
- `grep -rnE "import\.meta\.env\.DEV" src`: `LibraryFolders.tsx:1046`, `PhotoGrid.tsx:176,696,731,900` (all dev UI stays compiled out of production builds).
- Log audit grep (`rg` not installed locally (`rg not found`); ran `/usr/bin/grep -rnE "tracing::|log::|println!|eprintln!" src-tauri/src/metadata src-tauri/src/jobs`, every hit labeled production or test):
  ```text
  src-tauri/src/metadata/mod.rs:452:                eprintln!(
    -> production: prints ExifToolAdapter::format_exec_failure_log(status.code(), stderr_bytes.len()) (exit code + stderr byte count only)
  src-tauri/src/metadata/mod.rs:697:            eprintln!("exiftool JSON decode error: {e}");
    -> production: serde_json::Error syntax error text only (line/col)
  src-tauri/src/metadata/mod.rs:705:            eprintln!("exiftool reported item error ({} bytes)", err.len());
    -> production: ExifTool item error byte length only
  src-tauri/src/metadata/mod.rs:958:    println!("{}", r#"[{"ImageWidth": 800, "ImageHeight": 600, "Orientation": 1}]"#);
    -> test: fake exiftool stdout fixture generator inside #[cfg(test)]
  src-tauri/src/metadata/mod.rs:1175:    println!("{{}}", r#"[{{"ImageWidth": 320, "ImageHeight": 240}}]"#);
    -> test: fake exiftool stdout fixture generator inside #[cfg(test)]
  src-tauri/src/jobs/metadata.rs:1478:        println!("{summary}");
    -> test: #[ignore] metadata_sample_probe aggregate print inside #[cfg(test)]
  src-tauri/src/jobs/mod.rs:782:    eprintln!(
    -> production: logs job_id and fixed error/status code only
  src-tauri/src/jobs/mod.rs:892:                            eprintln!(
    -> production: logs job_id and fixed error code only
  ```
  Plus leak check after revert: `! grep -qE "err_preview|from_utf8_lossy\(&stderr_bytes\)" src-tauri/src/metadata/mod.rs` -> `STDERR_TEXT_GREP_CLEAN`.
- `grep -rnE "latitude|longitude" src-tauri/src/commands src-tauri/src/jobs src/components src/lib`: Only in `commands/catalog.rs` (`AssetCuratedDetailsDto`, `AssetDetailsDto`, DB mapping, tests), `src/lib/tauri/schemas.ts` (`AssetCuratedDetailsSchema`, `AssetDetailsSchema`), `src/lib/metadataText.ts` (`formatCoordinates`), `src/components/PhotoGrid.tsx` (viewer overlay only), `jobs/metadata.rs` (test fixtures). Zero hits in `list_assets`, `logs`, errors, or `BackgroundStatus`.
- `cargo deny`: locally blocked on read-only `~/.cargo/advisory-dbs/db.lock` in sandbox; verified in GitHub Actions CI.

### 5.6 CI runs (`gh run list --branch task/3A --limit 12`)

```text
STATUS  TITLE                                                                   WORKFLOW               BRANCH   EVENT  ID           ELAPSED  AGE                 
✓       fix(3A-metadata): log stderr byte length and exit status without text…  CI & Packaging Matrix  task/3A  push   48930448295  9m58s    about 10 minutes ago
✓       feat(3A-themeB): FTS5 search index, AssetQuery builder, two plan fami…  CI & Packaging Matrix  task/3A  push   48764855214  18m27s   about 18 hours ago
✓       feat(3A-themeA): metadata ingestion, batch ExifTool bisection, normal…  CI & Packaging Matrix  task/3A  push   48724088187  8m2s     about 22 hours ago
✓       chore(3A-part0): add T0 originals-untouched test, gate macOS bench he…  CI & Packaging Matrix  task/3A  push   48720642119  6m21s    about 23 hours ago
```
Run `48930448295` jobs: `windows-x64` ✓ 9m52s (`150493388964`), `macos-arm64` ✓ 6m28s (`150493391219`), `Security & License check (cargo deny)` ✓ 49s (`150493426278`).  
Run `48764855214` jobs: `windows-x64` ✓ 8m46s (`149913835437`), `Security & License check (cargo deny)` ✓ 4m21s (`149913835805`), `macos-arm64` ✓ 8m15s (`149913835988`).

---

## 6. Decisions made

1. **Batch size `METADATA_BATCH_SIZE = 100`:** Selected from `bench_exiftool_batch_sizes` on macOS as the smallest tested size reaching >=90% of peak throughput (`609.96/s`).
2. **FTS5 row identity via `assets.rowid`:** `assets_fts` shares `assets.rowid` directly (O(log N) integer PK join, zero mapping table) and cleans up deleted assets via `AFTER DELETE ON assets` trigger `trg_assets_fts_delete`. Safe because `VACUUM` is never called anywhere in the codebase (`src-tauri/src/database/mod.rs:275`). Root deletion at 62,000 rows completes in `797 ms` in release.
3. **Two query plan families (`OrderWalk` vs `IndexDrivenFts`):** Probes FTS5 `LIMIT 2001`; `<= 2000` drives from `assets_fts` and sorts matches (`< 0.25 ms` on S2/S8), while `> 2000` or non-FTS walks `idx_files_mtime` / `idx_files_folder_mtime` with `+a.rowid IN (SELECT rowid FROM assets_fts WHERE assets_fts MATCH ?)`. Unary `+a.rowid` stops SQLite from adding `rowid=?` onto `idx_assets_primary_file` seek keys, fixing `S1` from >20 s timeout down to `8.38 ms` / `33.68 ms` p50.
4. **Per-run cancellation token (`Option<Arc<AtomicBool>>`):** Each metadata run creates its own atomic flag instead of toggling a shared `cancel_flag`, eliminating the race where `on_scan_ended` could un-cancel an older still-draining metadata run.

---

## 7. Deviations from the task, spec or amendments

- **Five spec deviations from `tasks/TASK-3A-metadata-search-tags-pregen-41.md`:** (1) §7.3 date: `date_taken_ms` uses D58 wall-clock-as-UTC convention; (2) §5.2 `asset_metadata`: split into lean `asset_metadata` and `asset_metadata_dump`; (3) §5.2 `assets_fts`: no `folder_path` column (`caption`, `filename`, `camera`, `tags` only); (4) §5.2 `tags`/`asset_tags` & `albums`/`album_assets` columns: not reached (C1/C2 deferred); (5) §14.1 left panel: not reached (C2 deferred).
- **Part 0 `clippy --all-targets` (`0c`):** Excluded from `scripts/verify.mjs` because pre-existing test code has `49` clippy errors (> ~40 line cap).
- **Existing test struct updates (zero assertion logic relaxed):** Added `is_favorite: false`, updated `migrations_applied` (`8 -> 9 -> 10`), added `..Default::default()` / `filters: None` to `AssetFilterDto` literals, and tightened `changed_file_is_extracted_again` (mtime change without size change, to catch `MA-6`) and `date_range_includes_the_whole_last_day` (`a2` at `23:59:59.999`, to catch `MB-3`).
- **Diagnostic benchmark addition:** Kept `diag_search_shapes` (3 repeats) alongside the 20-second per-shape `tokio::time::timeout` and optional `PM_BENCH_SHAPE` env filter inside `src-tauri/src/bench/mod.rs`.
- **Early stop at Commit 2 (`023fa7b`):** Stopped before C1, C2, and D at `10,735` cumulative inserted lines per the ~10,000-line mark and orchestrator decision.

---

## 8. Known gaps and risks

- **Remaining themes C1, C2, D are not implemented** (favourites UI/tags/multi-select, albums/left column, thumbnail pre-generation).
- **Real photos & Windows hardware timings:** not run on DNG copies by the agent; the owner ran the probe, and owner manual checks 1–8 + `windows\bench-3A-*.txt` benchmarks on the Windows laptop are not run by the agent.
- **Difficult areas caught during verification:**
  1. `S1` SQLite planner regression (`(primary_file_id=? AND rowid=?)` loop) resolved cleanly with unary `+a.rowid`.
  2. Signed `i64::saturating_sub` in Rust saturates to `i64::MIN`, not `0` (caught on `S2` offset calculation; fixed with `.max(0)`).
  3. ExifTool `-G1 -n` reports dimensions under format-specific groups (`PNG:ImageWidth` vs `File:ImageWidth`) and GPS sign under `GPSLatitudeRef` vs signed `Composite:GPSLatitude`.

---

## 9. Questions for the human / orchestrator

None remaining for this stop checkpoint; ready for owner manual checks on commits 0–2 and scheduling follow-up work for Themes C1, C2, and D.

---

## Concepts used (for the owner, a React developer learning Rust and Git)

1. **Trait objects & boxed async Futures (`BatchExtractor`):** Rust traits with async methods can return a `Pin<Box<dyn Future<...> + Send + 'a>>` so production (`SystemBatchExtractor`) and test doubles (`StubBatchExtractor`) share one interface without extra async-trait crates (`src-tauri/src/metadata/mod.rs:241-260`).
2. **Lifetime-tied query building (`sqlx::QueryBuilder<'a, Sqlite>`):** Borrowing validated string references across helper functions with lifetime `'a` guarantees SQL fragments stay static (`&'static str`) while values stay bound as parameters (`src-tauri/src/database/search.rs:324-357`).
3. **Pure scheduler state machine:** Isolating `next_background_task(&state) -> Option<BackgroundTask>` from `async`/Tauri runtime locking lets deterministic unit tests exhaustively verify scheduling priority rules without timers or locks (`src-tauri/src/jobs/background.rs:45`).
4. **SQLite query plan control (`+a.rowid IN (...)`):** Unary `+` disables index usage on one column in SQLite so `idx_assets_primary_file` seeks only by `primary_file_id` instead of looping over a large `IN` subquery (`src-tauri/src/database/search.rs:347-357`).
5. **Scoped per-commit Git checkpoints (`git show --stat`):** Committing one coherent theme per commit (`1d5eefa` -> `5a36376` -> `023fa7b`) and verifying CI per commit keeps bisecting, size budgeting, and safe stopping straightforward.

---

## 10. Amendment 43 (Round 3): Startup panic in `BackgroundCoordinator::spawn_loop`

### Owner failure log (macOS `pnpm tauri dev`, three runs)

```text
thread 'main' panicked at src/jobs/background.rs:607:9:
there is no reactor running, must be called from the context of a Tokio 1.x runtime
  5: <photos_manager_lib::jobs::background::BackgroundCoordinator>::spawn_loop   at ./src/jobs/background.rs:607:9
  6: photos_manager_lib::run::{closure#1}                                       at ./src/lib.rs:318:44
  8..10: tauri::app::setup ...
  17..18: tao ... AppState::launched / did_finish_launching
libc++abi: terminating due to uncaught foreign exception
```

### Fix summary

- Replaced bare `tokio::spawn` with `tauri::async_runtime::spawn` in `BackgroundCoordinator::spawn_loop` (`src-tauri/src/jobs/background.rs:614`, formerly `:607`; one-line production change, nothing else in the loop altered).
- Added a plain `#[test]` (`spawn_loop_runs_from_thread_without_tokio_runtime`) and `#[cfg(test)]` helper `is_enabled_in_memory` in `src-tauri/src/jobs/background.rs`.
- Commit `0bba683` (`0bba683a9506451acd13e6a7c6c8fddfdba9040d`): `1 file changed, 37 insertions(+), 1 deletion(-)` (`38` changed lines, within the 60-line limit).

### `setup` closure Tokio-context audit

**Raw grep (`src-tauri/src`):**

```text
$ grep -rnE "tokio::spawn|tokio::time::|Handle::(current|try_current)|tokio::sync::Notify|tauri::async_runtime::|spawn_loop|spawn_search_reconcile|spawn_watcher_and_scheduler" src-tauri/src
src-tauri/src/database/search.rs:266:pub fn spawn_search_reconcile(pool: SqlitePool) {
src-tauri/src/database/search.rs:267:    tauri::async_runtime::spawn(async move {
src-tauri/src/bench/mod.rs:1739:            if tokio::time::timeout(std::time::Duration::from_secs(secs), total_future)
src-tauri/src/watcher/manager.rs:408:pub fn spawn_watcher_and_scheduler(
src-tauri/src/watcher/manager.rs:414:    tauri::async_runtime::spawn(async move {
src-tauri/src/watcher/manager.rs:419:        let mut ticker = tokio::time::interval(Duration::from_secs(1));
src-tauri/src/watcher/mod.rs:14:pub use manager::{run_auto_scan_tick, spawn_watcher_and_scheduler, WatcherManager};
src-tauri/src/watcher/tests.rs:955:    tokio::time::sleep(Duration::from_millis(250)).await;
src-tauri/src/watcher/tests.rs:970:        tokio::time::sleep(Duration::from_millis(100)).await;
src-tauri/src/lib.rs:181:            tauri::async_runtime::spawn(async move {
src-tauri/src/lib.rs:225:                tauri::async_runtime::block_on(async { startup_with_path(&app_data_dir).await });
src-tauri/src/lib.rs:230:                    tauri::async_runtime::block_on(async {
src-tauri/src/lib.rs:257:                    tauri::async_runtime::spawn(async move {
src-tauri/src/lib.rs:293:                    tauri::async_runtime::spawn(async move {
src-tauri/src/lib.rs:296:                        let mut interval = tokio::time::interval(
src-tauri/src/lib.rs:318:                    background_coordinator.spawn_loop();
src-tauri/src/lib.rs:319:                    database::spawn_search_reconcile(pool.clone());
src-tauri/src/lib.rs:320:                    watcher::spawn_watcher_and_scheduler(
src-tauri/src/lib.rs:344:                        tauri::async_runtime::block_on(async move {
...
src-tauri/src/jobs/background.rs:115:    notify: tokio::sync::Notify,
src-tauri/src/jobs/background.rs:133:            notify: tokio::sync::Notify::new(),
src-tauri/src/jobs/background.rs:158:            notify: tokio::sync::Notify::new(),
src-tauri/src/jobs/background.rs:415:                    if let Ok(handle) = tokio::runtime::Handle::try_current() {
src-tauri/src/jobs/background.rs:417:                            tokio::time::sleep(wait).await;
src-tauri/src/jobs/background.rs:606:    pub fn spawn_loop(self: Arc<Self>) {
src-tauri/src/jobs/background.rs:607:        tokio::spawn(async move {
```
*(Remaining lines in the grep are inside `bench/mod.rs`, `tests.rs` / `#[cfg(test)]`, `library/`, `image_pipeline/`, `metadata/`, `scanner/`, and `jobs/mod.rs` worker/job execution paths not called synchronously from `setup`.)*

**Audit table (all Tokio-context / timer / `Notify` calls reachable synchronously from `setup` in `src-tauri/src/lib.rs:191-334`):**

| File & line | Call / construct | Needs a runtime? | How it gets one / changed? |
|---|---|---|---|
| `src-tauri/src/lib.rs:225` | `tauri::async_runtime::block_on(async { startup_with_path(&app_data_dir).await })` | **yes** | `tauri::async_runtime::block_on` enters Tauri's Tokio runtime. Unchanged. |
| `src-tauri/src/lib.rs:230` | `tauri::async_runtime::block_on(async { ... reconcile_interrupted_jobs(...) })` | **yes** | `tauri::async_runtime::block_on` enters Tauri's Tokio runtime. Unchanged. |
| `src-tauri/src/lib.rs:257` | `tauri::async_runtime::spawn(async move { startup_reconcile_decoder_signature(...) })` | **yes** | `tauri::async_runtime::spawn` spawns onto Tauri's Tokio runtime. Unchanged. |
| `src-tauri/src/lib.rs:268` -> `image_pipeline/derivatives.rs:360` | `DerivativeService::new` (`tokio::sync::Mutex::new(())`) | **no** | `const`/pure mutex construction only; `.lock().await` is only inside `async` methods. Unchanged. |
| `src-tauri/src/lib.rs:275` -> `watcher/manager.rs:52` | `WatcherManager::new_real()` -> `NotifyWatchBackend::new()` | **no** | Uses the `notify` filesystem crate (`std::sync::Mutex<HashMap<...>>`), not `tokio::sync::Notify`. Unchanged. |
| `src-tauri/src/lib.rs:276` -> `jobs/background.rs:133-134` | `BackgroundCoordinator::new` (`tokio::sync::Notify::new()`, `tokio::sync::Mutex::new(())`) | **no** | Pure struct constructors only; `.notified().await` and `.lock().await` run only inside async tasks. Unchanged. |
| `src-tauri/src/lib.rs:281` -> `jobs/background.rs:415-417` | `set_notice_callback(...)` (later `emit_throttled_notice` uses `Handle::try_current()` + `tokio::time::sleep`) | **no** | Closure is only stored during `setup`, not invoked; `emit_throttled_notice` uses `Handle::try_current()` (non-panicking). Unchanged. |
| `src-tauri/src/lib.rs:293` & `:296` | `tauri::async_runtime::spawn(async move { ... tokio::time::interval(...) })` | **yes** | `tauri::async_runtime::spawn` spawns onto Tauri's Tokio runtime; `tokio::time::interval` runs inside that `async move` task. Unchanged. |
| `src-tauri/src/lib.rs:318` -> `jobs/background.rs:607` (now `:614`) | `background_coordinator.spawn_loop()` calling `tokio::spawn` (pre-fix) | **yes** | **Changed** from `tokio::spawn` to `tauri::async_runtime::spawn` so it spawns onto Tauri's Tokio runtime without panicking on the `setup` thread. |
| `src-tauri/src/lib.rs:319` -> `database/search.rs:267` & `:286` | `database::spawn_search_reconcile` (`tauri::async_runtime::spawn`, `tokio::task::yield_now`) | **yes** | `tauri::async_runtime::spawn` spawns onto Tauri's Tokio runtime; `yield_now` runs inside `async move`. Unchanged. |
| `src-tauri/src/lib.rs:320` -> `watcher/manager.rs:414` & `:419` | `watcher::spawn_watcher_and_scheduler` (`tauri::async_runtime::spawn`, `tokio::time::interval`) | **yes** | `tauri::async_runtime::spawn` spawns onto Tauri's Tokio runtime; `tokio::time::interval` runs inside `async move`. Unchanged. |

*(Outside `setup`: `lib.rs:181` in `.register_asynchronous_uri_scheme_protocol` uses `tauri::async_runtime::spawn`, and `lib.rs:344` in `RunEvent::Exit` uses `tauri::async_runtime::block_on`; neither needed changes.)*

### Regression test & mutation proof

**Mutation (with `tokio::spawn` in `spawn_loop`):**

```text
$ cargo test --manifest-path src-tauri/Cargo.toml spawn_loop_runs_from_thread_without_tokio_runtime -- --nocapture
   Compiling photos-manager v0.1.0 (/Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 10.70s
     Running unittests src/lib.rs (src-tauri/target/debug/deps/photos_manager_lib-3abf6664b75c2142)

running 1 test

thread 'jobs::background::tests::spawn_loop_runs_from_thread_without_tokio_runtime' (649533) panicked at src/jobs/background.rs:615:9:
there is no reactor running, must be called from the context of a Tokio 1.x runtime
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test jobs::background::tests::spawn_loop_runs_from_thread_without_tokio_runtime ... FAILED

failures:

failures:
    jobs::background::tests::spawn_loop_runs_from_thread_without_tokio_runtime

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 391 filtered out; finished in 0.01s
```

**Reverted to `tauri::async_runtime::spawn` (single run + 30x loop on macOS):**

```text
$ cargo test --manifest-path src-tauri/Cargo.toml spawn_loop_runs_from_thread_without_tokio_runtime -- --nocapture
   Compiling photos-manager v0.1.0 (/Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 7.80s
     Running unittests src/lib.rs (src-tauri/target/debug/deps/photos_manager_lib-3abf6664b75c2142)

running 1 test
test jobs::background::tests::spawn_loop_runs_from_thread_without_tokio_runtime ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 391 filtered out; finished in 0.02s
```

```text
$ for i in $(seq 1 30); do cargo test --manifest-path src-tauri/Cargo.toml --lib spawn_loop_runs_from_thread_without_tokio_runtime --quiet || exit 1; done && echo "ALL_30_PASSED"
(30/30 iterations passed in 0.01s–0.02s each; ALL_30_PASSED)
```

### Start-up proof & verification

- **Headless / binary start-up check (macOS sandbox, `cargo build` debug binary):** Ran `src-tauri/target/debug/photos-manager` for 3 seconds with `HOME=/tmp/pm-startup-proof` (without `pnpm tauri dev` / Vite server). The `setup` closure completed without panicking, initialized `/tmp/pm-startup-proof/Library/Application Support/com.narayanwaraich.photosmanager/catalogue.db`, and the process stayed running until `SIGTERM` (`TIMED_ALIVE_3S_OK`, `EXIT: null SIGTERM`). Note: WebKit printed sandbox extension errors (`sandbox_extension_issue_file failed ... Operation not permitted`) because the agent runs inside a filesystem sandbox; `pnpm tauri dev` with live window interaction was not run by the agent and remains for the owner on macOS and Windows.
- **`pnpm verify` after the fix:** Passed with 0 warnings (`cargo fmt check`, `cargo clippy` 0 warnings, `cargo test`: `376 passed; 0 failed; 16 ignored`, `tsc --noEmit`, `eslint src/`, `vite build`, `5/5` ExifTool version tests, `66/66` frontend unit tests, `AGENTS.md` `7439` chars).

### Commit IDs (`git log -n 10 --oneline`) and CI runs

```text
0bba683 (HEAD -> task/3A, origin/task/3A) fix(3A-startup): use tauri::async_runtime::spawn in BackgroundCoordinator::spawn_loop
171045b docs(3A): record report commit hash in header [skip ci]
bb47839 docs(3A): update REPORT-3A with F2 fix and Round 2 corrections [skip ci]
0c0f011 fix(3A-metadata): log stderr byte length and exit status without text (F2)
8349fb8 docs(3A): write REPORT-3A for commits 0 to 2 [skip ci]
023fa7b feat(3A-themeB): FTS5 search index, AssetQuery builder, two plan families, SearchBar and filter chips
5a36376 feat(3A-themeA): metadata ingestion, batch ExifTool bisection, normalisers, background scheduler, details UI
1d5eefa chore(3A-part0): add T0 originals-untouched test, gate macOS bench helper (risk 106), start REPORT-3A
ebab322 docs: sync-41, TASK-3A written (D56 accepted, D57 to D64 proposed), risks 109 to 114, lesson 27 [skip ci]
b195b4c (tag: phase-2-complete) docs: sync-40, TASK-2B closed (5be4b70), review of amendment 37, Phase 2 gate, D54 accepted, D55 and D56, lesson 26 [skip ci]
```

**`gh run list --branch task/3A --limit 12` (raw with full IDs):**

```text
completed	success	fix(3A-startup): use tauri::async_runtime::spawn in BackgroundCoordin…	CI & Packaging Matrix	task/3A	push	49073663335	9m27s	2026-12-13T05:51:01Z
completed	success	fix(3A-metadata): log stderr byte length and exit status without text…	CI & Packaging Matrix	task/3A	push	48930448295	9m58s	2026-12-12T04:30:44Z
completed	success	feat(3A-themeB): FTS5 search index, AssetQuery builder, two plan fami…	CI & Packaging Matrix	task/3A	push	48764855214	18m27s	2026-12-11T10:33:58Z
completed	success	feat(3A-themeA): metadata ingestion, batch ExifTool bisection, normal…	CI & Packaging Matrix	task/3A	push	48724088187	8m2s	2026-12-11T05:53:40Z
completed	success	chore(3A-part0): add T0 originals-untouched test, gate macOS bench he…	CI & Packaging Matrix	task/3A	push	48720642119	6m21s	2026-12-11T05:26:09Z
```

Run `49073663335` jobs: `macos-arm64` ✓ 6m9s (`150952693493`), `Security & License check (cargo deny)` ✓ 1m0s (`150952693645`), `windows-x64` ✓ 9m24s (`150952693693`).
