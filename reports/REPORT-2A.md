# REPORT-2A: Lock probe, thumbnails on demand, the asset protocol, the first grid and viewer

**Branch:** `task/2A` · **Date:** 2026-12-02 (Round 1: 2026-11-30; Round 2: 2026-12-01; Round 3: 2026-12-02)  
**Final code commit (Round 3):** `f3515be` (preceded by `4f1e59e`; Round 2 was `66b5373`; Round 1 was `a10b52e`; Round 3 report commit follows `f3515be`)  
**Last green CI run:** [`46824015512`](https://github.com/narayanwaraich/photos-manager/actions/runs/46824015512) on `f3515be` (all 3 jobs passed: `cargo deny` 43s, `macos-arm64` 6m1s, `windows-x64` 8m55s)  
**Effort (owner-reported):** high  
**OS tested & attribution:**
- **Agent (macOS arm64):** ran local `pnpm verify` (240 Rust + 5 ExifTool + 20 frontend tests) on `f3515be`, `cargo deny check bans licenses sources` on `f3515be` (full advisory check ran in CI), `REQUIRE_HEIC=1` upright HEIC test on `f3515be`, R9a probe failure-then-pass on `thumbState.ts`, mutations M1/M3/M6/M7/M8/M9 on `f3515be`, 30/30 `queued_generation_with_no_waiter_is_dropped` loop on `f3515be`, and `REVIEW_CHECKLIST.md §2` greps on `f3515be`.
- **GitHub Actions CI (`46824015512` on `f3515be`):** ran `cargo deny` (43s), `macos-arm64` (`pnpm verify` with 240 Rust / 5 ExifTool / 20 frontend + unsigned `.app` packaging + clean-env `--smoke-test` with `REQUIRE_HEIC=1`), and `windows-x64` (`pnpm verify` with 237 Rust / 5 ExifTool / 20 frontend + `.exe` installer packaging + clean-env `--smoke-test` with `REQUIRE_HEIC=1` and pinned HEVC libvips).
- **Owner's Windows laptop (`10.0.26300.10075`):** the Part 0 locked-file probe (`83f4bfe`), the Round 1 & Round 2 laptop diagnostics/runs (`verify-2A-round2.txt`, `loop-concurrency-2A.txt`, `vips-facts-2A.txt`, `heic-test-2A.txt`), the Round 3 laptop `pnpm verify` (including `REQUIRE_HEIC=1` once pinned libvips is installed) + 30/30 `queued_generation_with_no_waiter_is_dropped` loop, and the interactive `pnpm tauri dev` manual checks (1)–(5) on Mac & Windows are the **owner's**, not the agent's.
- **Not tested:** interactive `pnpm tauri dev` UI walkthroughs (1)–(5) on macOS or Windows after Round 3; Round 3 `pnpm verify` and 30/30 `queued_generation_with_no_waiter_is_dropped` loop on the owner's Windows laptop; 12–24 MP real-photo thumbnail benchmarks.

<!-- Round 2 header (kept intact for reference):
**Branch:** `task/2A` · **Date:** 2026-12-01 (Round 1: 2026-11-30; Round 2: 2026-12-01)  
**Final code commit (Round 2):** `66b5373` (Round 1 code commit was `a10b52e`; Round 2 report commit follows `66b5373`)  
**Last green CI run:** [`46557324037`](https://github.com/narayanwaraich/photos-manager/actions/runs/46557324037) on `66b5373` (all 3 jobs passed: `cargo deny`, `macos-arm64`, `windows-x64`)  
-->

<!-- Round 1 header (kept intact for reference):
**Branch:** `task/2A` · **Date:** 2026-11-30  
**Final code commit:** `a10b52e` (commit immediately preceding this report commit on `task/2A`)  
**Last green CI run:** [`46347842140`](https://github.com/narayanwaraich/photos-manager/actions/runs/46347842140) on `a10b52e` (all 3 jobs passed)  
**Effort (owner-reported):** high  
**OS tested:** macOS arm64 (local `pnpm verify`, `cargo deny`, benchmarks, 100k scale & concurrency tests; CI tests, unsigned `.app` packaging, smoke test) and Windows x64 (CI tests, `.exe` installer packaging, smoke test; Part 0 locked-file probe run on owner's Windows laptop `10.0.26300.10075`). **Not tested:** interactive `pnpm tauri dev` UI walkthroughs (1)–(6) on macOS or Windows; 12–24 MP real-photo thumbnail benchmarks on Windows laptop.
-->

---

## 1. Summary & Part A: Pre-Implementation Audit (written before code)

### 1.1 Implementation Order & Size Estimate

Per TASK-2A, this task was built in the order **Part 0 → Theme A → Theme B** (followed by a CI fix commit `a10b52e`), running `pnpm verify` and pushing each milestone before starting the next.

| Part | Scope | Estimated changed lines (excl. lockfiles & report) |
|---|---|---|
| **Part 0** | Windows-only `#[cfg(windows)]` locked-file scan probe (`scanner/tests.rs`), evidence-gated fix in `database/scan.rs` (only if proven), `node --test` frontend tests step in `scripts/verify.mjs` (`scanText.test.mjs`), manual scan finish time in `scanText.ts` / `LibraryFolders.tsx` / `scanText.test.mjs` | ~220–280 lines |
| **Theme A** | Migration 6 (`derivatives` + `idx_files_mtime`), `ImageProcessor` quality/header-dimensions/atomic write + 200 MP cap (`image_pipeline/`), on-demand `DerivativeService` with in-flight deduplication and 2-permit semaphore + 30 s timeout, async `asset-thumb` protocol handler (`lib.rs`), `list_assets` / `get_asset` commands (`commands/catalog.rs`, `database/assets.rs`), error codes & Zod schemas, 100k-asset scale + `EXPLAIN QUERY PLAN` test, `docs/ipc.md` | ~2,200–2,800 lines |
| **Theme B** | Pure `gridLayout.ts` + `gridLayout.test.mjs`, `thumbUrl` helper + `thumbUrl.test.mjs`, `PhotoGrid.tsx` (160 px square tiles, 8 px gap, manual windowing, root selector, keyset paging, designed states, full-window `role="dialog"` viewer with keyboard navigation & focus management), `App.tsx` spike removal, `scripts/verify.mjs` explicit test paths, `docs/ipc.md` honest limits | ~800–1,100 lines |
| **Total** | Part 0 + Theme A + Theme B | ~3,220–4,180 lines (under the ~6,000-line limit) |

### 1.2 What was found (keep, change, add, and why)

- **Part 0:**
  - `src-tauri/src/scanner/walk.rs` (`file_identity`) calls `platform::windows::file_identity_windows`, which opens with `.read(true).share_mode(7)` and returns `None` on failure; `src-tauri/src/database/scan.rs` (`identity_matches`) previously mapped `(None, Some(_))` and `(Some(_), None)` to `false`. Added a Windows-only probe in `scanner/tests.rs` first to record the four scan outcome lines and `files.file_identity` under an exclusive lock, then fixed `database/scan.rs` after the probe proved identity failure was the cause.
  - `scripts/verify.mjs` did not previously run `src/lib/*.test.mjs`; added a `node --test` step with explicit file paths (`src/lib/scanText.test.mjs`, then `src/lib/gridLayout.test.mjs` and `src/lib/tauri/thumbUrl.test.mjs`).
  - `src/lib/scanText.ts` (`formatCompletedSummary`) and `src/components/LibraryFolders.tsx`: extended `formatCompletedSummary` to accept an optional `finishedAtMs` and format `"Scan completed at HH:MM:SS: ..."` through `formatLocalTime24` while keeping automatic scan wording unchanged.
- **Theme A:**
  - `src-tauri/migrations/`: added migration 6 with `derivatives` (spec §5.2) and `idx_files_mtime ON files(modified_at_ms DESC, id DESC)` (per owner-approved Q2 so `EXPLAIN QUERY PLAN` orders via index without a temporary B-tree). Updated the two migration-count `5` assertions in `database/mod.rs` and `commands/app_info.rs` to `6`.
  - `src-tauri/src/image_pipeline/`: kept `VIPS_OP_MUTEX`; extended `ImageProcessor` with thumbnail quality (`80` for `thumb_grid` 256 px, `85` for `preview` 2048 px) and header-only dimension reading (`> 200_000_000` pixels refused before decoding); implemented atomic write (temp `.webp` in cache dir, `OpenOptions::write(true)` + `sync_all`, `fs::rename`, temp cleanup on failure, `#[cfg(test)]` hook).
  - `src-tauri/src/image_pipeline/` + `src-tauri/src/database/derivatives.rs`: on-demand `DerivativeService` with `app_cache_dir()/derivatives/<kind>/<first2>/<asset_id>.webp`, fingerprint `<size_bytes>:<modified_at_ms>:<file_identity or "-">` + `PROCESSOR_VERSION = 1`, in-flight deduplication map keyed by `(AssetId, DerivativeKind)` decoupled from requester cancellation, process-wide 2-permit semaphore (`OwnedSemaphorePermit` moved into `spawn_blocking`) + 30 s timeout (`503` without marking asset), and `assets.status = 'error'` on readable decode failure (`process_file_entry` in `database/scan.rs` already resets `assets.status = 'present'` on fingerprint change).
  - `src-tauri/src/lib.rs`: replaced the Phase 0 spike handler and deleted `get_fixtures_dir`; registered `register_asynchronous_uri_scheme_protocol("asset-thumb", ...)` validating UUIDv7/UUID `asset_id` and `thumb_grid | preview` before touching DB or disk, ignoring `?v=`, returning exact headers and empty body on errors.
  - `src-tauri/src/commands/catalog.rs` + `src-tauri/src/database/assets.rs` + `src-tauri/src/commands/error.rs` + `src/lib/tauri/` + `docs/ipc.md`: `list_assets` (default 200, clamped `1..=1000`, keyset `(files.modified_at_ms DESC, files.id DESC)`, opaque `c1_<hex>` cursor, `invalid_cursor` error code, no paths in DTO) and `get_asset` (viewer info DTO, no paths).
- **Theme B:**
  - `src/lib/gridLayout.ts` + `src/lib/gridLayout.test.mjs`: pure `computeVisibleRange` and `columnsFor` tested with `node:test`.
  - `src/lib/tauri/`: `thumbUrl(assetId, kind, version, platform)` + `thumbUrl.test.mjs`, `listAssets`, `getAsset`, Zod schemas.
  - `src/components/PhotoGrid.tsx` + `src/App.tsx`: removed spike panel, rendered `PhotoGrid` under `LibraryFolders` with manual windowing, fixed 160 px square tiles with 8 px gap, root filter, keyset paging on scroll, all designed empty/loading/offline/error states, keyboard-accessible tile buttons, and accessible `role="dialog"` viewer (`preview`, `Esc`, `Left`/`Right`, focus restore, `<main inert>` background suppression).

### 1.3 Owner Questions & Answers (verbatim)

1. **Q1:** "Part 0 (a) expects Windows CI to run the locked-file probe test with --nocapture, but ci.yml runs pnpm verify and scripts/verify.mjs runs cargo test without --nocapture (so passing tests print nothing in CI, and both ci.yml and extra edits to verify.mjs are currently out of scope). How should we capture the four Windows outcome lines?"
   **Answer:** `(Recommended) Push the Part 0 (a) probe test first, and you run it with -- --nocapture on your Windows laptop and paste the four lines here before I decide Part 0 (b)`
2. **Q2:** "In Theme A (m)/(n), SQLite cannot satisfy ORDER BY files.modified_at_ms DESC, assets.id DESC with an index because the columns come from two different tables (EXPLAIN QUERY PLAN always shows USE TEMP B-TREE FOR ORDER BY). Since files and assets are 1:1 in v1 and the cursor is opaque, may I order by (files.modified_at_ms DESC, files.id DESC) with an index on files(modified_at_ms DESC, id DESC)?"
   **Answer:** `(Recommended) Yes — order by (files.modified_at_ms DESC, files.id DESC) with idx_files_mtime so EXPLAIN QUERY PLAN uses the index with no temp B-tree`

---

## 2. Changes Made

### Commit History on `task/2A` (from `main` at `0e38c79`)

```text
a10b52e (HEAD -> task/2A, origin/task/2A) fix(2A): open temp file with write access for Windows sync_all and barrier-sync timeout test
 src-tauri/src/image_pipeline/derivatives.rs | 58 ++++++++++++++++++++++++-----
 src-tauri/src/image_pipeline/vips.rs        |  8 +++-
 2 files changed, 54 insertions(+), 12 deletions(-)
04562e5 feat(2A): Theme B windowed photo grid, viewer dialog, and frontend tests
 docs/ipc.md                       |   7 +
 scripts/verify.mjs                |   7 +-
 src/App.tsx                       |  55 +--
 src/components/LibraryFolders.tsx |  10 +-
 src/components/PhotoGrid.tsx      | 718 ++++++++++++++++++++++++++++++++++++++
 src/lib/gridLayout.test.mjs       |  86 +++++
 src/lib/gridLayout.ts             |  66 ++++
 src/lib/tauri/index.ts            |   1 +
 src/lib/tauri/thumbUrl.test.mjs   |  24 ++
 src/lib/tauri/thumbUrl.ts         |  29 ++
 10 files changed, 965 insertions(+), 38 deletions(-)
a3e8724 feat(2A): Theme A on-demand derivatives, asset-thumb protocol, and catalog listing
 docs/ipc.md                                        |   34 +
 ...00_create_derivatives_and_files_mtime_index.sql |   16 +
 src-tauri/src/commands/app_info.rs                 |    4 +-
 src-tauri/src/commands/catalog.rs                  |  814 ++++++++++++++
 src-tauri/src/commands/error.rs                    |   24 +
 src-tauri/src/commands/mod.rs                      |    2 +
 src-tauri/src/database/assets.rs                   |  210 +++-
 src-tauri/src/database/derivatives.rs              |  157 +++
 src-tauri/src/database/mod.rs                      |  143 ++-
 src-tauri/src/database/models.rs                   |   14 +
 src-tauri/src/image_pipeline/derivatives.rs        | 1159 ++++++++++++++++++++
 src-tauri/src/image_pipeline/mod.rs                |  104 +-
 src-tauri/src/image_pipeline/vips.rs               |  358 +++++-
 src-tauri/src/lib.rs                               |  121 +-
 src/lib/tauri/errorCodes.ts                        |    1 +
 src/lib/tauri/index.ts                             |   21 +
 src/lib/tauri/schemas.ts                           |   40 +
 17 files changed, 3160 insertions(+), 62 deletions(-)
6085b69 Revert "chore(2A): temporary pre-fix identity_matches for Part 0b failure proof [skip ci]"
 src-tauri/src/database/scan.rs | 44 +++++++++++++++++++++++++++++++-----------
 1 file changed, 33 insertions(+), 11 deletions(-)
1516304 chore(2A): temporary pre-fix identity_matches for Part 0b failure proof [skip ci]
 src-tauri/src/database/scan.rs | 44 +++++++++++-------------------------------
 1 file changed, 11 insertions(+), 33 deletions(-)
6e7f613 fix(2A): treat unreadable file_identity as no evidence, not changed
 src-tauri/src/database/scan.rs |  44 ++++++---
 src-tauri/src/scanner/tests.rs | 196 +++++++++++++++++++++++++++++++++++++----
 2 files changed, 214 insertions(+), 26 deletions(-)
0756cf1 Revert "chore(2A): temporary broken test for (c2) verify check [skip ci]"
 src/lib/scanText.test.mjs | 2 +-
 1 file changed, 1 insertion(+), 1 deletion(-)
1b1623e chore(2A): temporary broken test for (c2) verify check [skip ci]
 src/lib/scanText.test.mjs | 2 +-
 1 file changed, 1 insertion(+), 1 deletion(-)
83f4bfe feat(2A): Part 0 probe, frontend verify step, and manual scan finish time
 scripts/verify.mjs                |   9 ++-
 src-tauri/src/scanner/tests.rs    | 112 ++++++++++++++++++++++++++++++++++++++
 src/components/LibraryFolders.tsx |   1 +
 src/lib/scanText.test.mjs         |  31 +++++++++++
 src/lib/scanText.ts               |  14 ++++-
 5 files changed, 164 insertions(+), 3 deletions(-)
d6c2456 docs(2A): Part A pre-implementation audit [skip ci]
 reports/REPORT-2A.md | 43 +++++++++++++++++++++++++++++++++++++++++++
 1 file changed, 43 insertions(+)
```

### Summary by Area
- **Part 0 (`83f4bfe`, `6e7f613`):**
  - [scanner/tests.rs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/scanner/tests.rs): `#[cfg(windows)] locked_file_probe` converted into regression assertions after owner probe run; cross-platform `test_missing_or_unreadable_file_identity_is_no_evidence_not_changed`.
  - [database/scan.rs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/database/scan.rs#L191-L210): `identity_matches` treats `None` file identity as no evidence (`true`), keeping stored `file_identity` intact when new read is `None` and backfilling `file_identity` when stored is `NULL`.
  - [scripts/verify.mjs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/scripts/verify.mjs): added `frontend unit tests` step (`node --test src/lib/scanText.test.mjs src/lib/gridLayout.test.mjs src/lib/tauri/thumbUrl.test.mjs`).
  - [src/lib/scanText.ts](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/lib/scanText.ts), [src/components/LibraryFolders.tsx](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/components/LibraryFolders.tsx), [src/lib/scanText.test.mjs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/lib/scanText.test.mjs): manual scan summary includes `HH:MM:SS` finish time via `formatLocalTime24`.
- **Theme A (`a3e8724`, `a10b52e`):**
  - [20261130000000_create_derivatives_and_files_mtime_index.sql](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/migrations/20261130000000_create_derivatives_and_files_mtime_index.sql): creates `derivatives` table + `idx_files_mtime ON files(modified_at_ms DESC, id DESC)`.
  - [image_pipeline/mod.rs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/mod.rs), [image_pipeline/vips.rs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/vips.rs#L245-L343): `DerivativeKind`, `ThumbnailGenOptions` (`thumb_grid` 256 px q80, `preview` 2048 px q85), `DerivativeGenError`, 200 MP pixel cap from lazy header open before decoding, `ForeignKeep::None`, `Size::Down`, temp `.webp` write + `OpenOptions::write(true).sync_all()` + `TempCleanup` RAII guard + atomic `std::fs::rename`.
  - [database/derivatives.rs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/database/derivatives.rs), [image_pipeline/derivatives.rs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L250-L405): `DerivativeService` on-demand generation with `in_flight` single-flight map decoupled from requester cancellation, `Semaphore::new(2)` with `OwnedSemaphorePermit` moved into `spawn_blocking`, 30 s timeout (`503` without marking asset error), decode failure marking `assets.status = 'error'`, offline root serving fresh cached WebPs or `404` without touching disk, `parse_asset_thumb_request` / `handle_protocol_request`.
  - [lib.rs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/lib.rs): deleted `get_fixtures_dir`, wired `register_asynchronous_uri_scheme_protocol("asset-thumb", ...)` and `app.path().app_cache_dir()`.
  - [database/assets.rs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/database/assets.rs#L75-L160), [commands/catalog.rs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/commands/catalog.rs#L85-L145), [commands/error.rs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/commands/error.rs#L167-L178), [src/lib/tauri/](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/lib/tauri/index.ts), [docs/ipc.md](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/docs/ipc.md): `list_assets`, `get_asset`, opaque `c1_<hex>` cursor, `"invalid_cursor"`, Zod schemas, zero filesystem paths in catalog DTOs.
- **Theme B (`04562e5`):**
  - [src/lib/gridLayout.ts](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/lib/gridLayout.ts) & [src/lib/gridLayout.test.mjs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/lib/gridLayout.test.mjs): pure `columnsFor` and `computeVisibleRange` windowing math (7 tests).
  - [src/lib/tauri/thumbUrl.ts](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/lib/tauri/thumbUrl.ts) & [src/lib/tauri/thumbUrl.test.mjs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/lib/tauri/thumbUrl.test.mjs): macOS/Windows custom protocol URL builder (`?v=` cache buster).
  - [src/components/PhotoGrid.tsx](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/components/PhotoGrid.tsx) & [src/App.tsx](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/App.tsx): removed Phase 0 spike panel; manual-windowed grid (160 px square tiles, 8 px gap), root filter dropdown, keyset paging (200/page), neutral loading / offline uncached / `Cannot be displayed` / empty states, `role="dialog"` portal viewer with `preview` image, `Esc` / `ArrowLeft` / `ArrowRight`, focus restoration, and `<main inert={viewerOpen}>`.

---

## 3. Verification & Automated Checks

### 3.1 GitHub Actions CI Runs (`task/2A`)

```text
$ gh run list --branch task/2A --limit 6
STATUS  TITLE        WORKFLOW    BRANCH   EVENT  ID          ELAPSED  AGE       
✓       fix(2A):...  CI & Pa...  task/2A  push   4634784...  8m19s    about 1...
X       feat(2A)...  CI & Pa...  task/2A  push   4634758...  2m50s    about 1...
X       feat(2A)...  CI & Pa...  task/2A  push   4634701...  3m21s    about 1...

$ gh run view 46347842140
✓ task/2A CI & Packaging Matrix · 46347842140
Triggered via push about 10 minutes ago

JOBS
✓ Security & License check (cargo deny) in 54s (ID 141614348919)
✓ macos-arm64 in 7m23s (ID 141614349124)
✓ windows-x64 in 7m58s (ID 141614349248)
```

Exact CI test counts from run `46347842140`:
- `macos-arm64` (`ID 141614349124`): Rust unit tests `234 passed; 0 failed; 5 ignored`; ExifTool unit tests `5 passed; 0 failed`; frontend unit tests `13 passed; 0 failed`; unsigned `.app` packaging & clean-environment smoke test passed (`ALL VERIFICATION CHECKS PASSED SUCCESSFULLY!`).
- `windows-x64` (`ID 141614349248`): Rust unit tests `231 passed; 0 failed; 5 ignored` (Unix-only tests compiled under `#[cfg(unix)]`); ExifTool unit tests `5 passed; 0 failed`; frontend unit tests `13 passed; 0 failed`; `.exe` installer packaging & clean-environment smoke test passed (`ALL VERIFICATION CHECKS PASSED SUCCESSFULLY!`).

### 3.2 Local `pnpm verify` and `cargo deny` on Final Code Commit (`a10b52e`)

```text
$ pnpm verify
✓ PASSED: cargo fmt check
✓ PASSED: cargo clippy
test result: ok. 234 passed; 0 failed; 5 ignored; 0 measured; 0 filtered out; finished in 5.41s
✓ PASSED: cargo test
✓ PASSED: frontend typecheck
✓ PASSED: frontend lint
✓ 35 modules transformed.
dist/index.html                  0.32 kB │ gzip:  0.23 kB
dist/assets/index-gtjhW759.js  313.34 kB │ gzip: 91.94 kB
✓ PASSED: production build
ℹ tests 5 / ℹ pass 5 / ℹ fail 0
✓ PASSED: exiftool version check unit tests
Command: node --test src/lib/scanText.test.mjs src/lib/gridLayout.test.mjs src/lib/tauri/thumbUrl.test.mjs
ℹ tests 13 / ℹ pass 13 / ℹ fail 0 / ℹ skipped 0
✓ PASSED: frontend unit tests
AGENTS.md character count: 7439
✓ PASSED: AGENTS.md character count is under 12,000
ALL VERIFICATION CHECKS PASSED SUCCESSFULLY!
```

```text
$ cargo deny --manifest-path src-tauri/Cargo.toml check
advisories ok, bans ok, licenses ok, sources ok
```

### 3.3 Safety, Boundary & Diff Verification Greps (run on `a10b52e`)

**1. `unwrap()` / `expect()` in TASK-2A changed/new Rust files:**  
All 283 hits returned by `grep -rnE "unwrap\(|expect\("` in `src-tauri/src/image_pipeline/`, `src-tauri/src/commands/catalog.rs`, `src-tauri/src/database/mod.rs` were strictly inside `#[cfg(test)]` blocks (`derivatives.rs` hits `>= line 503`, `#[cfg(test)]` at `178/197/460`; `vips.rs` hits `>= line 380`, `#[cfg(test)]` at `124/141/146/330/371`; `catalog.rs` hits `>= line 238`, `#[cfg(test)]` at `212`; `database/mod.rs` hits `>= line 175`, `#[cfg(test)]` at `164`; `error.rs` hits `>= line 629`, `#[cfg(test)]` at `204`; `lib.rs` hits `>= line 337`, `#[cfg(test)]` at `294`; `database/assets.rs`, `database/derivatives.rs`, and `database/scan.rs` had 0 hits).

**2. `panic!`, `unsafe`, raw filesystem operations, and test hooks in `src-tauri/src`:**
```text
$ grep -rnE "panic!|unsafe |std::fs::rename|std::fs::remove_file|std::fs::remove_dir|fs::copy|set_after_header_hook|set_before_rename_hook|enable_fail_hook" src-tauri/src
src-tauri/src/image_pipeline/vips.rs:254:                let _ = std::fs::remove_file(self.0);
src-tauri/src/image_pipeline/vips.rs:338:        std::fs::rename(&temp_path, output_path).map_err(|_| DerivativeGenError::IoFailed)?;
```
(Filtered to TASK-2A derivative/catalog code: `vips.rs:254` `TempCleanup::drop` removes only the newly created temporary WebP inside the app cache dir on error; `vips.rs:338` performs the atomic temp-to-final WebP rename; zero `panic!`, `unsafe`, `fs::copy`, or test-hook calls in TASK-2A production paths.)

**3. Frontend IPC, protocol, and catalog path-leakage boundary grep:**
```text
$ grep -rnE "@tauri-apps/api|plugin-fs|plugin-shell|asset:|convertFileSrc|rel_path|root_path|path_native|path_display|relPath|rootPath|pathNative|pathDisplay" src src-tauri/src/commands/catalog.rs src-tauri/src/database/assets.rs src-tauri/capabilities
src/components/LibraryFolders.tsx:51:  warnings?: Array<{ code: string; relPath: string }>;
src/components/LibraryFolders.tsx:677:                      {root.pathDisplay}
src/components/LibraryFolders.tsx:858:                            {w.relPath ? `${w.relPath}: ` : ""}
src/lib/tauri/schemas.ts:58:  pathDisplay: z.string(),
src/lib/tauri/schemas.ts:98:  relPath: z.string(),
src/lib/tauri/index.ts:1:import { Channel, invoke } from "@tauri-apps/api/core";
src/lib/tauri/errorCodes.ts:27:  "root_path_invalid",
src-tauri/src/commands/catalog.rs:229:               id, label, path_display, path_native, status,
src-tauri/src/commands/catalog.rs:242:               id, root_id, parent_id, name, rel_path_display, rel_path_native, path_key, status
src-tauri/src/commands/catalog.rs:267:               id, root_id, folder_id, name, extension, rel_path_display, rel_path_native, path_key,
src-tauri/src/commands/catalog.rs:362:                   id, root_id, folder_id, name, extension, rel_path_display, rel_path_native, path_key,
src-tauri/src/commands/catalog.rs:506-525: [negative assertions confirming "relPath", "rootPath", "pathNative", "pathDisplay" are absent from list_assets / get_asset JSON]
src-tauri/src/commands/catalog.rs:554:                   id, root_id, folder_id, name, extension, rel_path_display, rel_path_native, path_key,
```
(Zero `@tauri-apps/api` imports outside `src/lib/tauri/index.ts`; zero `plugin-fs` / `plugin-shell` / `asset:` / `convertFileSrc`; zero path fields exposed in `catalog.rs` DTOs or `PhotoGrid.tsx`.)

### 3.4 Branch Diff Summary (`main..a10b52e`)

```text
$ git diff --stat main..a10b52e
 docs/ipc.md                                        |   41 +
 reports/REPORT-2A.md                               |   43 +
 scripts/verify.mjs                                 |   14 +-
 ...00_create_derivatives_and_files_mtime_index.sql |   16 +
 src-tauri/src/commands/app_info.rs                 |    4 +-
 src-tauri/src/commands/catalog.rs                  |  814 +++++++++++++
 src-tauri/src/commands/error.rs                    |   24 +
 src-tauri/src/commands/mod.rs                      |    2 +
 src-tauri/src/database/assets.rs                   |  210 +++-
 src-tauri/src/database/derivatives.rs              |  157 +++
 src-tauri/src/database/mod.rs                      |  143 ++-
 src-tauri/src/database/models.rs                   |   14 +
 src-tauri/src/database/scan.rs                     |   44 +-
 src-tauri/src/image_pipeline/derivatives.rs        | 1197 ++++++++++++++++++++
 src-tauri/src/image_pipeline/mod.rs                |  104 +-
 src-tauri/src/image_pipeline/vips.rs               |  362 +++++-
 src-tauri/src/lib.rs                               |  121 +-
 src-tauri/src/scanner/tests.rs                     |  278 +++++
 src/App.tsx                                        |   55 +-
 src/components/LibraryFolders.tsx                  |   11 +-
 src/components/PhotoGrid.tsx                       |  718 ++++++++++++
 src/lib/gridLayout.test.mjs                        |   86 ++
 src/lib/gridLayout.ts                              |   66 ++
 src/lib/scanText.test.mjs                          |   31 +
 src/lib/scanText.ts                                |   14 +-
 src/lib/tauri/errorCodes.ts                        |    1 +
 src/lib/tauri/index.ts                             |   22 +
 src/lib/tauri/schemas.ts                           |   40 +
 src/lib/tauri/thumbUrl.test.mjs                    |   24 +
 src/lib/tauri/thumbUrl.ts                          |   29 +
 30 files changed, 4572 insertions(+), 113 deletions(-)
```
(This report commit adds the remaining sections of `reports/REPORT-2A.md` on top of `a10b52e`.)

---

## 4. Part 0 Probe, Deliberate Failures & Mutation Proofs (M1–M6)

### 4.1 Part 0 (a) Windows Locked-File Probe Output & Root Cause

Run by owner on Windows (`10.0.26300.10075`) against commit `83f4bfe` (`cargo test --manifest-path src-tauri/Cargo.toml locked_file_probe -- --nocapture`):

```text
PROBE_SCAN_1: new=3 changed=0 unchanged=0 moved=0 missing=0 a_identity=Some("66548e61548e33b9:d3600400000067000000000000000000")
PROBE_SCAN_2: new=0 changed=1 unchanged=2 moved=0 missing=0 a_identity=None
PROBE_SCAN_3: new=0 changed=1 unchanged=2 moved=0 missing=0 a_identity=Some("66548e61548e33b9:d3600400000067000000000000000000")
PROBE_SCAN_4: new=0 changed=0 unchanged=3 moved=0 missing=0 a_identity=Some("66548e61548e33b9:d3600400000067000000000000000000")
```

**Diagnosis & mismatch note vs manual screenshot `w3step4`:**
1. Under a share-mode 0 exclusive lock (`Scan 2`), `file_identity_windows` could not open `a.jpg` and returned `None`.
2. Pre-fix `identity_matches` treated `(None, Some(_))` as `false` (`Changed`), and updated `files.file_identity` to `NULL` (`a_identity=None`).
3. Consequently, after releasing the lock in `Scan 3`, `(Some(_), None)` also evaluated to `false` (`Changed`), restoring `a_identity=Some(...)`. Only `Scan 4` settled to `changed=0 unchanged=3`.
4. **Comparison with `w3step4`:** The deterministic probe did **not** reproduce the manual `w3step4` observation of `0 changed` on the second scan — it reproduced `changed=1` on both `Scan 2` (lock held) and `Scan 3` (lock released). Likely reason `w3step4` saw `0 changed`: whatever held the file manually either allowed shared read access or closed before `Scan 2` reached that entry. Fixing `identity_matches` (`database/scan.rs`) resolves the transient-lock false-change bug cleanly.

### 4.2 Part 0 (c2) Deliberate Verification Failure Proof & Revert (`1b1623e` → `0756cf1`)

```text
$ pnpm verify   # on temporary commit 1b1623e
✖ formatCompletedSummary includes local finish time when provided and omits when null (1.368417ms)
  AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
  + actual - expected

  + 'Scan completed at 14:32:05: 1 new, 0 changed, 2 unchanged, 0 moved, 0 marked missing, 0 skipped by rule, 0 warnings.'
  - 'Scan completed at 99:99:99: deliberate failure for (c2) verify check.'

❌ FAILED: frontend unit tests (exit code 1)
```
Reverted in `0756cf1`; `pnpm verify` returned green.

### 4.3 Part 0 (b) Pre-Fix Throwaway Failure Proof & Revert (`1516304` → `6085b69`)

```text
$ cargo test --manifest-path src-tauri/Cargo.toml test_missing_or_unreadable_file_identity_is_no_evidence_not_changed
thread 'scanner::tests::test_missing_or_unreadable_file_identity_is_no_evidence_not_changed' (4656240) panicked at src/scanner/tests.rs:2358:5:
assertion `left == right` failed
  left: Changed
 right: Unchanged
test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 212 filtered out; finished in 0.01s
```
Reverted in `6085b69`; all scanner tests passed.

### 4.4 Theme A Mutation Proofs (M1–M6, run against `a3e8724`, each reverted cleanly)

| ID | Mutation | Failing test & observed failure output |
|---|---|---|
| **M1** | Bypass fingerprint equality check in cache hit path (`derivatives.rs`) | `image_pipeline::derivatives::tests::derivative_is_regenerated_when_fingerprint_changes` failed at `src/image_pipeline/derivatives.rs:699:9`: `assertion left != right failed` (`left: [82, 73, 70, 70, ...]` / `right: [82, 73, 70, 70, ...]` — *[trimmed ~1,400+ raw identical WebP bytes from both sides of the assertion diff]*). |
| **M2** | Return `503` instead of `400`/`404` for malformed URL in protocol parser (`derivatives.rs`) | `image_pipeline::derivatives::tests::protocol_rejects_every_malformed_url` failed at `src/image_pipeline/derivatives.rs:1016:13`: `Expected 400 or 404 for GET asset-thumb://localhost/not-a-uuid/thumb_grid, got 503 Service Unavailable`. |
| **M3** | Mark asset as `error` even when `root_status != Active` (`derivatives.rs`) | `image_pipeline::derivatives::tests::offline_root_returns_404_and_does_not_mark_error` failed at `src/image_pipeline/derivatives.rs:905:9`: `assertion left == right failed: offline root must never mark asset error / left: "error" / right: "present"`. |
| **M4** | Write WebP directly to final `output_path` and bypass `fail_after_temp_write` atomic rename (`vips.rs`) | `image_pipeline::vips::tests::derivative_write_is_atomic_and_leaves_old_file_on_failure` failed at `src/image_pipeline/vips.rs:598:9`: `assertion left == right failed` (`left: [82, 73, 70, 70, ...]` *[trimmed ~1,400+ raw WebP bytes]*, `right: [101, 120, 105, 115, 116, 105, 110, 103, 45, 118, 97, 108, 105, 100, 45, 119, 101, 98, 112, 45, 98, 121, 116, 101, 115]`). |
| **M5** | Drop cursor tie-breaker `< (?, ?)` keyset comparison in `list_assets` (`database/assets.rs`) | `commands::catalog::tests::list_assets_keyset_paging_has_no_gaps_or_repeats_with_equal_mtime` failed at `src/commands/catalog.rs:338:9`: `assertion left == right failed / left: 12 / right: 15`. |
| **M6** | Remove `in_flight` map reuse so concurrent callers spawn duplicate work (`derivatives.rs`) | `image_pipeline::derivatives::tests::concurrent_requests_for_one_asset_generate_once` failed at `src/image_pipeline/derivatives.rs:773:9`: `assertion left == right failed: 8 concurrent requests for the same asset+kind must generate only once / left: 8 / right: 1`. |

Note: `a10b52e` modified only `temp_file` open mode (`OpenOptions::write(true)`) in `vips.rs` and the `ControlledBlockingProcessor` timeout test mock in `derivatives.rs`; M1–M6 logic was unchanged, and all 6 corresponding regression tests passed in `pnpm verify` on `a10b52e`.

---

## 5. Scale, Concurrency & Measured Speeds

### 5.1 100k-Asset Keyset Scale & `EXPLAIN QUERY PLAN`

```text
EXPLAIN_FIRST_PAGE: ["SCAN f USING INDEX idx_files_mtime", "SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?)", "SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?)"]
EXPLAIN_DEEP_PAGE_90K: ["SEARCH f USING INDEX idx_files_mtime ((modified_at_ms,id)<(?,?))", "SEARCH r USING INDEX sqlite_autoindex_library_roots_1 (id=?)", "SEARCH a USING INDEX idx_assets_primary_file (primary_file_id=?)"]
test commands::catalog::tests::list_assets_scale_100k_uses_index_and_pages_correctly ... ok
```
Neither plan uses `USE TEMP B-TREE FOR ORDER BY`. This test passed both standalone and inside `pnpm verify` on `a10b52e`.

### 5.2 30/30 Concurrency Repeat Run (`concurrent_requests_for_one_asset_generate_once`)

30 consecutive runs passed with 0 failures (`CONCURRENCY_30_OF_30_PASS`).

### 5.3 Measured Mac Fixture Thumbnail Speeds vs Spec §15 Targets

| Metric | §15 Target | Measured (Mac arm64, `640×480` synthetic fixtures, release-unoptimized dev profile) |
|---|---|---|
| **JPEG (`thumb_grid` 256 px WebP q80)** | ≥ 50/s for typical 12–24 MP JPEG on an 8-core machine | Trial 1: `150.8` files/s (`0.199s` / 30); Trial 2: `150.0` files/s (`0.200s` / 30); Trial 3: `140.0` files/s (`0.214s` / 30) |
| **HEIC (`thumb_grid` 256 px WebP q80)** | HEIC is slower: measure it | Trial 1: `104.9` files/s (`0.286s` / 30); Trial 2: `106.4` files/s (`0.282s` / 30); Trial 3: `108.3` files/s (`0.277s` / 30) |
| **PNG (`thumb_grid` 256 px WebP q80)** | Not separately specified in §15 | Trial 1: `147.8` files/s (`0.203s` / 30); Trial 2: `151.5` files/s (`0.198s` / 30); Trial 3: `150.8` files/s (`0.199s` / 30) |

**Honest qualification:** The fixtures above are small `640×480` synthetic images, **not** 12–24 MP real camera photos, and the Windows laptop (Ryzen 7 5700U) has **not** been benchmarked. Therefore these numbers do **not** claim §15 target compliance; full 12–24 MP Mac + laptop benchmarks remain future measurement.

---

## 6. Pending Manual Checks & Claims Table

### 6.1 Owner Manual Walkthroughs Pending (`pnpm tauri dev`)

1. Start app (`pnpm tauri dev`), open a scanned library root, confirm Phase 0 spike panel is gone and `PhotoGrid` displays 160 px square thumbnails under `LibraryFolders`.
2. Switch the root filter dropdown (`All folders` vs specific root) and verify list reload / empty-root message (`"No supported photos in this folder yet."`).
3. Scroll a large folder smoothly and confirm incremental keyset paging of 200 items without visible gaps, duplicates, or jitter.
4. Click a tile (and press Enter/Space via keyboard) to open the full-window `role="dialog"` viewer (`preview`), navigate with `ArrowLeft`/`ArrowRight`, close with `Esc` or backdrop/button, and verify focus returns to the invoking tile.
5. Corrupt/unreadable image file displays neutral `"Cannot be displayed"` tile without crashing UI; offline/disconnected root serves cached thumbnails for already-viewed assets and shows offline/unavailable indicator for uncached ones.
6. Run manual `Scan` and verify footer summary shows `"Scan completed at HH:MM:SS: ..."`.

### 6.2 Claims Table (covering every result statement in Sections 3–8)

| Claim | Source / Evidence |
|---|---|
| Final code commit is `a10b52e` on `task/2A` | `git log --stat --oneline main..HEAD` |
| CI run `46347842140` passed `cargo deny` (54s), `macos-arm64` (7m23s), `windows-x64` (7m58s) | `gh run view 46347842140` |
| `macos-arm64` CI: 234 Rust ok (5 ignored), 5 ExifTool ok, 13 frontend ok | `gh run view --log --job=141614349124` |
| `windows-x64` CI: 231 Rust ok (5 ignored), 5 ExifTool ok, 13 frontend ok | `gh run view --log --job=141614349248` |
| Local `pnpm verify` passed on `a10b52e` (234 Rust, 5 ExifTool, 13 frontend, fmt, clippy, tsc, eslint, vite build, AGENTS 7439 chars) | `steps/423/output.txt` (`pnpm verify`) |
| Local `cargo deny check` passed (`advisories ok, bans ok, licenses ok, sources ok`) | `steps/404/output.txt` |
| Zero `unwrap()`/`expect()` in TASK-2A production code; safe filesystem/boundary greps clean | `steps/429/output.txt` + `grep -rnE` outputs on `a10b52e` |
| `git diff --stat main..a10b52e` is 30 files, +4572/-113 | `git diff --stat main..a10b52e` |
| Windows locked-file probe outputs `Scan 2: changed=1 a_identity=None` and `Scan 3: changed=1 a_identity=Some(...)` | Owner's verbatim Windows `10.0.26300.10075` `cargo test ... locked_file_probe -- --nocapture` output |
| `(c2)` deliberate fail exited 1 on `1b1623e` and reverted in `0756cf1` | `steps/144/output.txt`, `git log` |
| Part 0b pre-fix throwaway failed on `1516304` (`left: Changed / right: Unchanged`) and reverted in `6085b69` | `steps/176/output.txt`, `git log` |
| Mutations M1–M6 each failed their targeted test on `a3e8724` and were reverted | `steps/{309,317,323,329,338,344}/output.txt` |
| 100k scale `EXPLAIN QUERY PLAN` uses `idx_files_mtime` with zero `TEMP B-TREE` | `steps/291/output.txt` |
| `concurrent_requests_for_one_asset_generate_once` passed 30/30 | `steps/290/output.txt` (`CONCURRENCY_30_OF_30_PASS`) |
| Mac `640×480` fixture speeds: JPEG 140.0–150.8, HEIC 104.9–108.3, PNG 147.8–151.5 files/s | `steps/294/output.txt` |
| Interactive `pnpm tauri dev` checks (1)–(6) and Windows laptop 12–24 MP benchmarks not tested | Stated in Section 5.3 & Section 6.1 |

---

## 7. Deviations & Collateral Changes

1. **Q1 resolution (Windows probe execution):** Rather than altering `ci.yml` or `verify.mjs` to pass `--nocapture`, pushed `83f4bfe` with `locked_file_probe` and received verbatim Windows laptop `--nocapture` output from the owner before deciding Part 0 (b).
2. **Q2 resolution (Keyset ordering columns):** Ordered `list_assets` by `(files.modified_at_ms DESC, files.id DESC)` backed by `idx_files_mtime ON files(modified_at_ms DESC, id DESC)` with opaque `c1_<hex>` cursors instead of cross-table `(files.modified_at_ms DESC, assets.id DESC)`, avoiding `USE TEMP B-TREE FOR ORDER BY` while preserving 1:1 deterministic total order.
3. **Collateral migration-count updates:** Updated existing test assertions expecting `5` migrations to `6` in [src-tauri/src/database/mod.rs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/database/mod.rs) and [src-tauri/src/commands/app_info.rs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/commands/app_info.rs) after adding migration 6.
4. **CI-driven fixes in `a10b52e`:** CI runs on `a3e8724`/`04562e5` uncovered two real issues fixed in `a10b52e`: (a) `std::fs::File::open(&temp_path).sync_all()` fails with `AccessDenied` on Windows because `FlushFileBuffers` requires write access — switched to `OpenOptions::new().write(true).open(&temp_path)`; (b) `timeout_returns_503_does_not_mark_error_and_holds_permit_until_blocking_ends` had a sleep race on loaded macOS CI runners — replaced with a deterministic `Condvar` + `Notify` barrier (`ControlledBlockingProcessor`).
5. **Verification tooling detail:** Local grep checks ran `grep -rnE` instead of `rg -n` (`rg` was blocked in the sandbox) with equivalent regexes; mutations M1–M6 ran against `a3e8724` before the two-line `sync_all`/mock fix in `a10b52e`.

---

## 8. Honest Gaps, Per-Part Size & Difficulties

### 8.1 Not Done / Out of Scope
- Interactive `pnpm tauri dev` UI walkthroughs (1)–(6) await owner manual verification on Mac/Windows.
- Windows laptop (Ryzen 7 5700U) thumbnail throughput and real 12–24 MP camera photo benchmarks remain unmeasured.
- Background pre-warm queue, RAW/video support, Exif metadata panel, zoom/pan, and file operations remain out of scope for TASK-2A per spec §13 / later tasks.

### 8.2 Actual Per-Part Line Counts (excl. `Cargo.lock`/`pnpm-lock.yaml` and final report update)
- **Part A (`d6c2456`):** 1 file, `+43`
- **Part 0 (`83f4bfe` + `6e7f613`):** `+378 / -29` (plus throwaway/revert pairs `1b1623e`/`0756cf1` and `1516304`/`6085b69`, net 0 lines)
- **Theme A (`a3e8724` + `a10b52e`):** `+3,214 / -74` (`a3e8724`: 17 files, `+3,160 / -62`; `a10b52e`: 2 files, `+54 / -12`)
- **Theme B (`04562e5`):** 10 files, `+965 / -38`
- **Total (`main..a10b52e`):** 30 files, `+4,572 / -113` (under TASK-2A's 6,000-line ceiling)

### 8.3 Difficulties Encountered
- **Windows `FILE_ID_INFO` under lock:** Returning `None` from `file_identity_windows` caused both a false change and cleared stored DB identity until `identity_matches` treated `None` as "no evidence".
- **SQLite cross-table keyset sorting:** Mixing `files.modified_at_ms` and `assets.id` prevented index-ordered scans; aligning sort + index on `(files.modified_at_ms DESC, files.id DESC)` + `INDEXED BY idx_files_mtime` eliminated `TEMP B-TREE`.
- **Windows `sync_all()` handle permissions:** Unix `File::open` allows `fsync`, whereas Windows `FlushFileBuffers` fails unless opened with `.write(true)`.
- **Timing flakiness on CI:** Sleep-based timeout tests flaked on macOS CI; replacing wall-clock sleeps with a `Condvar`/`Notify` synchronization barrier made the permit-retention assertion deterministic.

---

## Concepts used

1. **Moving an `OwnedSemaphorePermit` into `spawn_blocking`:** Moving the owned permit (`let _held_permit = permit;`) into the blocking closure ensures that even if the async caller times out after 30 s, the concurrency slot stays occupied until libvips actually finishes ([derivatives.rs:369-382](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L369-L382)).
2. **RAII `Drop` guard with `std::mem::forget`:** `TempCleanup` deletes the temporary WebP file automatically on any early error return, and `std::mem::forget(cleanup)` cancels that deletion right after `std::fs::rename` succeeds ([vips.rs:251-257](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/vips.rs#L251-L257), [vips.rs:338-340](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/vips.rs#L338-L340)).
3. **Tuple pattern matching in `match`:** Matching `(params.file_identity, existing_identity.as_deref())` handles all four `Option` combinations exhaustively so missing `None` evidence is never treated as a file change ([scan.rs:191-194](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/database/scan.rs#L191-L194)).
4. **Const-generic slice chunking (`as_chunks::<2>()`) and `?` propagation:** Validating hex cursor pairs with `as_chunks::<2>()` decodes bytes safely with zero allocations per pair while propagating `CatalogError::InvalidCursor` cleanly on bad input ([catalog.rs:94-118](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/commands/catalog.rs#L94-L118)).
5. **Domain-to-IPC error conversion (`From<CatalogueError> for IpcError`):** Implementing Rust's `From` trait lets Tauri commands convert internal database/cursor errors into fixed-message DTOs via `?` without ever leaking paths or raw SQLite errors ([error.rs:172-178](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/commands/error.rs#L172-L178)).


---

## Round 2 (fixes R1 to R8, final code commit `66b5373`)

### R1. Honest HEIC Test Probe & Laptop Failure Cause

#### 1. Cause from `LAPTOP FILES` (owner's Windows laptop)
From the raw `LAPTOP FILES` output supplied by the owner:
- `vips --version`: `vips-8.18.6`
- `vips config`: `HEIC/AVIF load/save with libheif: true (dynamic module: false)`
- DLLs mentioning `heif`, `de265`, `x265`, or `aom`: only `libaom.dll` and `libheif.dll` (**no `libde265.dll`**).
- Direct `vips` CLI decode of `tests\fixtures\generated\image_orientation_6.heic` fails with:
  ```text
  heif: Error while loading plugin: Support for this compression format has not been built in (11.6003)
  vips2png: unable to write to target windows\heic-direct-2A.png
  exit code 1
  ```
- `REQUIRE_HEIC` is unset (`[%REQUIRE_HEIC%]`).

This proves the laptop's `C:\vips` holds a libvips build whose `libheif.dll` has `libaom.dll` (AVIF) so `heifload` is registered, but **lacks an HEVC decoder (`libde265`)**. It is not a path or permission issue.

#### 2. Test-only HEIC decode probe (`src-tauri/src/image_pipeline/vips.rs`)
- Added `can_decode_heic_fixture(processor, fixture_path)` inside `#[cfg(test)] mod tests` ([vips.rs:625-643](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/vips.rs#L625-L643)), probing real decode on `image_orientation_6.heic` into a temporary directory (no production code changed).
- In `thumbnail_of_orientation_6_jpeg_and_heic_is_upright` ([vips.rs:645-691](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/vips.rs#L645-L691)):
  - When `REQUIRE_HEIC=1` (as set in CI on both `macos-arm64` and `windows-x64`), `assert!(can_decode_heic, ...)` fails hard if the probe fails, and the full `240×320` upright HEIC test runs.
  - When `REQUIRE_HEIC` is unset and the probe returns `false`, it prints `SKIPPED HEIC half: this libvips cannot decode the fixture` and the JPEG half still runs and passes.
- Also updated the `#[ignore]` benchmark `measure_thumbnail_generation_speed_on_fixtures` ([vips.rs:782](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/vips.rs#L782)) to use `can_decode_heic_fixture`.
- **Pending laptop verification (R1.5):** the owner will paste the laptop's `pnpm verify` result on `66b5373` next session; R1 is only closed when that laptop run is green.

#### 3. R1 Probe Mutation & Non-Strict Skip Check
With `can_decode_heic_fixture` temporarily mutated to return `false`:

```text
$ cargo test --manifest-path src-tauri/Cargo.toml thumbnail_of_orientation_6_jpeg_and_heic_is_upright -- --nocapture
   Compiling photos-manager v0.1.0 (/Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 4.04s
     Running unittests src/lib.rs (src-tauri/target/debug/deps/photos_manager_lib-8f486d04dd8885ce)

running 1 test
SKIPPED HEIC half: this libvips cannot decode the fixture
test image_pipeline::vips::tests::thumbnail_of_orientation_6_jpeg_and_heic_is_upright ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 238 filtered out; finished in 0.08s
```

With `REQUIRE_HEIC=1` and the same mutation (`can_decode_heic_fixture` forced `false`):

```text
$ REQUIRE_HEIC=1 cargo test --manifest-path src-tauri/Cargo.toml thumbnail_of_orientation_6_jpeg_and_heic_is_upright -- --nocapture
    Finished `test` profile [unoptimized + debuginfo] target(s) in 0.57s
     Running unittests src/lib.rs (src-tauri/target/debug/deps/photos_manager_lib-8f486d04dd8885ce)

running 1 test

thread 'image_pipeline::vips::tests::thumbnail_of_orientation_6_jpeg_and_heic_is_upright' (5515274) panicked at src/image_pipeline/vips.rs:653:13:
REQUIRE_HEIC=1 but this libvips cannot decode /Users/narayanwaraich/Desktop/Projects/photos-manager/tests/fixtures/generated/image_orientation_6.heic
note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
test image_pipeline::vips::tests::thumbnail_of_orientation_6_jpeg_and_heic_is_upright ... FAILED

failures:

failures:
    image_pipeline::vips::tests::thumbnail_of_orientation_6_jpeg_and_heic_is_upright

test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 238 filtered out; finished in 0.05s

error: test failed, to rerun pass `--lib`
```

Reverted `can_decode_heic_fixture` and re-ran with `REQUIRE_HEIC=1`:

```text
$ REQUIRE_HEIC=1 cargo test --manifest-path src-tauri/Cargo.toml thumbnail_of_orientation_6_jpeg_and_heic_is_upright -- --nocapture
   Compiling photos-manager v0.1.0 (/Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 3.04s
     Running unittests src/lib.rs (src-tauri/target/debug/deps/photos_manager_lib-8f486d04dd8885ce)

running 1 test
test image_pipeline::vips::tests::thumbnail_of_orientation_6_jpeg_and_heic_is_upright ... ok

test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 238 filtered out; finished in 0.10s
```

#### 4. Every `heifload` / `.heic` / `HEIC` Hit in `src-tauri/src` (`grep -rnE`, since `rg` is blocked in sandbox)

```text
$ grep -rnE "heifload|\.heic|HEIC" src-tauri/src
src-tauri/src/watcher/tests.rs:196:        root.join("archive/Family.PHOTOSLIBRARY/originals/0/001.heic"),
src-tauri/src/image_pipeline/mod.rs:135:    /// Queries whether a particular loader operation (e.g. "jpegload", "pngload", "heifload") is supported.
src-tauri/src/image_pipeline/vips.rs:361:            "jpegload", "pngload", "webpload", "tiffload", "heifload", "gifload",
src-tauri/src/image_pipeline/vips.rs:623:    /// Probes whether this libvips build can actually decode the HEIC fixture
src-tauri/src/image_pipeline/vips.rs:624:    /// (some builds register `heifload` for AVIF without an HEVC decoder).
src-tauri/src/image_pipeline/vips.rs:626:        if !processor.is_loader_supported("heifload") {
src-tauri/src/image_pipeline/vips.rs:665:        let heic_fixture = fixtures.join("image_orientation_6.heic");
src-tauri/src/image_pipeline/vips.rs:666:        let require_heic = std::env::var("REQUIRE_HEIC").as_deref() == Ok("1");
src-tauri/src/image_pipeline/vips.rs:671:                "REQUIRE_HEIC=1 but this libvips cannot decode {}",
src-tauri/src/image_pipeline/vips.rs:689:            println!("SKIPPED HEIC half: this libvips cannot decode the fixture");
src-tauri/src/image_pipeline/vips.rs:778:            ("HEIC", "image_orientation_6.heic"),
src-tauri/src/image_pipeline/vips.rs:782:            if file.ends_with(".heic") && !can_decode_heic_fixture(&processor, &input) {
src-tauri/src/smoke.rs:441:    // 5. Test HEIC Decode & Metadata Verification (TASK-0E / TASK-0F)
src-tauri/src/smoke.rs:442:    let require_heic = std::env::var("REQUIRE_HEIC")
src-tauri/src/smoke.rs:446:        .map(|p| p.is_loader_supported("heifload"))
src-tauri/src/smoke.rs:452:        errors.push("REQUIRE_HEIC is set, but heifload is not supported by libvips".to_string());
src-tauri/src/smoke.rs:455:            "heifload loader not available in libvips".to_string(),
src-tauri/src/smoke.rs:458:        let heic_fixture_opt = find_fixture("image_orientation_6.heic");
src-tauri/src/smoke.rs:468:                                "HEIC thumbnail dimensions mismatch: expected 240x320, got {}x{}",
src-tauri/src/smoke.rs:495:                                                        "HEIC vs JPEG pixel difference exceeded tolerance at (120, 160): channel {}, diff {}, tolerance {}",
src-tauri/src/smoke.rs:503:                                            errors.push(format!("Failed to sample HEIC thumbnail pixel at (120, 160): {:?}", e1));
src-tauri/src/smoke.rs:513:                                    errors.push(format!("Failed to open HEIC thumbnail image for pixel comparison: {:?}", e1));
src-tauri/src/smoke.rs:523:                        // Read HEIC with bundled ExifTool (orientation, camera make)
src-tauri/src/smoke.rs:534:                                                "ExifTool HEIC orientation mismatch: expected Some(6), got {:?}",
src-tauri/src/smoke.rs:541:                                                "ExifTool HEIC camera make mismatch: expected Some(\"PhotoCorp\"), got {:?}",
src-tauri/src/smoke.rs:549:                                            "ExifTool HEIC metadata extraction failed: {:?}",
src-tauri/src/smoke.rs:566:                            (false, "HEIC decode verification failed".to_string())
src-tauri/src/smoke.rs:570:                        errors.push(format!("HEIC thumbnail generation failed: {:?}", e));
src-tauri/src/smoke.rs:571:                        (false, format!("HEIC thumbnail generation failed: {:?}", e))
src-tauri/src/smoke.rs:576:                errors.push("CRITICAL ERROR: image_orientation_6.heic was not found in application bundle or resources".to_string());
src-tauri/src/smoke.rs:579:                    "image_orientation_6.heic fixture not found".to_string(),
src-tauri/src/smoke.rs:587:            "REQUIRE_HEIC is set, but heic_decode_verified is false ({})",
src-tauri/src/scanner/classify.rs:150:        assert_eq!(classify("test.heic"), Class::Image("heic".to_string()));
src-tauri/src/scanner/tests.rs:177:    fs::write(portrait.join("person.heic"), b"fake heic").expect("write");
```

Classification of test hits:
- `src-tauri/src/watcher/tests.rs:196`: path-ignore unit test; does **not** decode HEIC.
- `src-tauri/src/scanner/classify.rs:150`: extension classification unit test; does **not** decode HEIC.
- `src-tauri/src/scanner/tests.rs:177`: writes dummy bytes `b"fake heic"` to test scanner walk; does **not** decode HEIC.
- `src-tauri/src/image_pipeline/vips.rs:623-690`: `thumbnail_of_orientation_6_jpeg_and_heic_is_upright` probes actual decode first; requires HEVC decode **only** when `REQUIRE_HEIC=1`, otherwise skips the HEIC half cleanly.
- `src-tauri/src/image_pipeline/vips.rs:778-782`: `measure_thumbnail_generation_speed_on_fixtures` (`#[ignore]` benchmark) probes actual decode first and skips HEIC if undecodable.
- `src-tauri/src/smoke.rs:441-590`: `--smoke-test` harness (not a `cargo test` unit test); runs HEIC decode **only** when `REQUIRE_HEIC=1`.

---

### R2. Grid & Viewer Failed-Tile Retry State (`thumbState.ts`, `PhotoGrid.tsx`)

- Added pure state-transition module [src/lib/thumbState.ts](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/lib/thumbState.ts) and unit tests [src/lib/thumbState.test.mjs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/lib/thumbState.test.mjs), registered in [scripts/verify.mjs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/scripts/verify.mjs#L139).
- Wired into [src/components/PhotoGrid.tsx](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/components/PhotoGrid.tsx):
  - **(a) Root offline → available:** `recordTileFailure` stores `availableAtFailure`; both `isTileFailed` (render-time) and `reconcileTileFailures` (`useEffect` on `items` / `visibleRange`) clear any entry where `!availableAtFailure && item.available`, retrying the `<img>` immediately.
  - **(b) Tile scrolled out of window and back:** `reconcileTileFailures` prunes any failed tile outside `[visibleRange.firstIndex, visibleRange.lastIndex]`, so scrolling back into view mounts and tries the `<img>` once more.
  - **(c) Viewer preview:** `recordViewerPreviewFailure` and `reconcileViewerPreviewFailure` clear the viewer's failure state on dialog close (`null`), navigation (`assetId` change), version change, or root recovery (`!availableAtFailure && currentItem.available`), plus `onLoad={() => setViewerPreviewFailure(null)}`.

#### R2 Deliberate Mutation Proof (failure flags never cleared) & Revert

Temporarily mutated `reconcileTileFailures`, `isTileFailed`, and `reconcileViewerPreviewFailure` in `src/lib/thumbState.ts` so failed flags are never cleared:

```text
$ node --test src/lib/thumbState.test.mjs
✖ failed flag is cleared when root goes from offline to available (0.606666ms)
✖ failed flag is cleared when tile scrolls out of window and back (0.090958ms)
✔ clearTileFailure removes failure on successful load (0.07675ms)
✖ viewer preview failure is cleared on close, navigation, and offline-to-available (0.264583ms)
ℹ tests 4
ℹ suites 0
ℹ pass 1
ℹ fail 3
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 133.842042

✖ failing tests:

test at src/lib/thumbState.test.mjs:12:1
✖ failed flag is cleared when root goes from offline to available (0.606666ms)
  AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
  
  true !== false
  
      at TestContext.<anonymous> (file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/lib/thumbState.test.mjs:20:10)

test at src/lib/thumbState.test.mjs:24:1
✖ failed flag is cleared when tile scrolls out of window and back (0.090958ms)
  AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
  
  true !== false
  
      at TestContext.<anonymous> (file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/lib/thumbState.test.mjs:42:10)

test at src/lib/thumbState.test.mjs:59:1
✖ viewer preview failure is cleared on close, navigation, and offline-to-available (0.264583ms)
  AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
  + actual - expected
  
  + {
  +   assetId: 'a1',
  +   availableAtFailure: false,
  +   version: 1
  + }
  - null
  
      at TestContext.<anonymous> (file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/lib/thumbState.test.mjs:68:10)
```
*(Stack frames after `at TestContext.<anonymous>` omitted for brevity.)*

Restored `src/lib/thumbState.ts` and re-ran:

```text
$ node --test src/lib/thumbState.test.mjs
✔ failed flag is cleared when root goes from offline to available (0.763167ms)
✔ failed flag is cleared when tile scrolls out of window and back (0.065916ms)
✔ clearTileFailure removes failure on successful load (0.050792ms)
✔ viewer preview failure is cleared on close, navigation, and offline-to-available (0.0685ms)
ℹ tests 4
ℹ suites 0
ℹ pass 4
ℹ fail 0
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 120.21725
```

---

### R3. Theme A Mutations M1–M6 Re-Run on Final Code Commit `66b5373`

All six Theme A mutations were re-run directly against the final code commit `66b5373` and each was reverted cleanly with `git checkout -- <file>` before running the next:

1. **M1 — Remove fingerprint comparison in `DerivativeService::get_or_generate` (`src-tauri/src/image_pipeline/derivatives.rs`):**
   ```text
   $ cargo test --manifest-path src-tauri/Cargo.toml derivative_is_regenerated_when_fingerprint_changes -- --nocapture
   thread 'image_pipeline::derivatives::tests::derivative_is_regenerated_when_fingerprint_changes' (5524263) panicked at src/image_pipeline/derivatives.rs:714:9:
   assertion `left != right` failed
     left: [82, 73, 70, 70, 74, 5, 0, 0, 87, 69, 66, 80, ... (1,372 WebP bytes, identical to right)]
   test image_pipeline::derivatives::tests::derivative_is_regenerated_when_fingerprint_changes ... FAILED
   test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 238 filtered out; finished in 0.12s
   ```
   *(Long raw byte-array dump shortened to `[82, 73, 70, 70, ...]`.)* Reverted via `git checkout -- src-tauri/src/image_pipeline/derivatives.rs`.

2. **M2 (exact task M2) — Drop the UUID check on `id_str` in `parse_asset_thumb_request` (`src-tauri/src/image_pipeline/derivatives.rs`):**
   ```text
   $ cargo test --manifest-path src-tauri/Cargo.toml protocol_rejects_every_malformed_url -- --nocapture
   thread 'image_pipeline::derivatives::tests::protocol_rejects_every_malformed_url' (5522095) panicked at src/image_pipeline/derivatives.rs:1027:13:
   Expected 400 or 404 for GET asset-thumb://localhost/not-a-uuid/thumb_grid, got 503 Service Unavailable
   note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
   test image_pipeline::derivatives::tests::protocol_rejects_every_malformed_url ... FAILED

   failures:

   failures:
       image_pipeline::derivatives::tests::protocol_rejects_every_malformed_url

   test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 238 filtered out; finished in 0.00s
   ```
   Reverted via `git checkout -- src-tauri/src/image_pipeline/derivatives.rs`.

3. **M3 — Call `mark_asset_error` even when `root_status != RootStatus::Active` (`src-tauri/src/image_pipeline/derivatives.rs`):**
   ```text
   $ cargo test --manifest-path src-tauri/Cargo.toml offline_root_returns_404_and_does_not_mark_error -- --nocapture
   thread 'image_pipeline::derivatives::tests::offline_root_returns_404_and_does_not_mark_error' (5525765) panicked at src/image_pipeline/derivatives.rs:920:9:
   assertion `left == right` failed: offline root must never mark asset error
     left: "error"
    right: "present"
   note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
   test image_pipeline::derivatives::tests::offline_root_returns_404_and_does_not_mark_error ... FAILED

   failures:

   failures:
       image_pipeline::derivatives::tests::offline_root_returns_404_and_does_not_mark_error

   test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 238 filtered out; finished in 0.17s
   ```
   Reverted via `git checkout -- src-tauri/src/image_pipeline/derivatives.rs`.

4. **M4 — Write WebP straight to `output_str` without temporary file and `std::fs::rename` (`src-tauri/src/image_pipeline/vips.rs`):**
   ```text
   $ cargo test --manifest-path src-tauri/Cargo.toml derivative_write_is_atomic_and_leaves_old_file_on_failure -- --nocapture
   thread 'image_pipeline::vips::tests::derivative_write_is_atomic_and_leaves_old_file_on_failure' (5523050) panicked at src/image_pipeline/vips.rs:615:9:
   assertion `left == right` failed
     left: [82, 73, 70, 70, 74, 5, 0, 0, 87, 69, 66, 80, ... (newly written WebP bytes overwrote sentinel)]
    right: [101, 120, 105, 115, 116, 105, 110, 103, 45, 118, 97, 108, 105, 100, 45, 119, 101, 98, 112, 45, 98, 121, 116, 101, 115]
   note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
   test image_pipeline::vips::tests::derivative_write_is_atomic_and_leaves_old_file_on_failure ... FAILED

   failures:

   failures:
       image_pipeline::vips::tests::derivative_write_is_atomic_and_leaves_old_file_on_failure

   test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 238 filtered out; finished in 0.09s
   ```
   *(Long raw byte-array dump on `left` shortened to `[82, 73, 70, 70, ...]`.)* Reverted via `git checkout -- src-tauri/src/image_pipeline/vips.rs`.

5. **M5 — Drop `f.id` from the `ORDER BY` and keyset `<` predicate (`src-tauri/src/database/assets.rs`):**
   ```text
   $ cargo test --manifest-path src-tauri/Cargo.toml list_assets_keyset_paging_has_no_gaps_or_repeats_with_equal_mtime -- --nocapture
   thread 'commands::catalog::tests::list_assets_keyset_paging_has_no_gaps_or_repeats_with_equal_mtime' (5526780) panicked at src/commands/catalog.rs:338:9:
   assertion `left == right` failed
     left: 12
    right: 15
   note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
   test commands::catalog::tests::list_assets_keyset_paging_has_no_gaps_or_repeats_with_equal_mtime ... FAILED

   failures:

   failures:
       commands::catalog::tests::list_assets_keyset_paging_has_no_gaps_or_repeats_with_equal_mtime

   test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 238 filtered out; finished in 0.02s
   ```
   Reverted via `git checkout -- src-tauri/src/database/assets.rs`.

6. **M6 — Remove `in_flight` map reuse so concurrent callers spawn duplicate generations (`src-tauri/src/image_pipeline/derivatives.rs`):**
   ```text
   $ cargo test --manifest-path src-tauri/Cargo.toml concurrent_requests_for_one_asset_generate_once -- --nocapture
   thread 'image_pipeline::derivatives::tests::concurrent_requests_for_one_asset_generate_once' (5527890) panicked at src/image_pipeline/derivatives.rs:788:9:
   assertion `left == right` failed: 8 concurrent requests for the same asset+kind must generate only once
     left: 8
    right: 1
   note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
   test image_pipeline::derivatives::tests::concurrent_requests_for_one_asset_generate_once ... FAILED

   failures:

   failures:
       image_pipeline::derivatives::tests::concurrent_requests_for_one_asset_generate_once

   test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 238 filtered out; finished in 0.33s
   ```
   Reverted via `git checkout -- src-tauri/src/image_pipeline/derivatives.rs`.

---

### R4. Round 2 Verification, CI Runs, Diff & Mechanical Greps

#### 1. GitHub Actions CI Runs (`gh run list --branch task/2A --limit 10` with full IDs)

```text
$ gh run list --branch task/2A --limit 10 --json databaseId,status,conclusion,headSha,displayTitle,event,createdAt
[
  {
    "conclusion": "success",
    "createdAt": "2026-12-01T01:57:01Z",
    "databaseId": 46557324037,
    "displayTitle": "fix(2A): probe HEIC decoding in test and retry failed grid/viewer thu…",
    "event": "push",
    "headSha": "66b5373edce93c579407d62fb639742a1a32624d",
    "status": "completed"
  },
  {
    "conclusion": "success",
    "createdAt": "2026-11-30T03:33:46Z",
    "databaseId": 46347842140,
    "displayTitle": "fix(2A): open temp file with write access for Windows sync_all and ba…",
    "event": "push",
    "headSha": "a10b52e8cc07084b7b66a4b6864bd46716446c9f",
    "status": "completed"
  },
  {
    "conclusion": "cancelled",
    "createdAt": "2026-11-30T03:31:14Z",
    "databaseId": 46347582756,
    "displayTitle": "feat(2A): Theme B windowed photo grid, viewer dialog, and frontend tests",
    "event": "push",
    "headSha": "04562e56adfd8e6cf3e3eae67c4dbf0042c01c7b",
    "status": "completed"
  },
  {
    "conclusion": "failure",
    "createdAt": "2026-11-30T03:25:46Z",
    "databaseId": 46347011694,
    "displayTitle": "feat(2A): Theme A on-demand derivatives, asset-thumb protocol, and ca…",
    "event": "push",
    "headSha": "a3e8724d07261fe7f361bb0521675c6bce201ae2",
    "status": "completed"
  }
]

$ gh run view 46557324037
✓ task/2A CI & Packaging Matrix · 46557324037
Triggered via push about 9 minutes ago

JOBS
✓ windows-x64 in 8m46s (ID 142335576714)
✓ macos-arm64 in 3m59s (ID 142335576945)
✓ Security & License check (cargo deny) in 1m2s (ID 142335577005)
```

Exact CI job test counts from run `46557324037` on `66b5373`:
- `macos-arm64` (`ID 142335576945`):
  ```text
  test result: ok. 234 passed; 0 failed; 5 ignored; 0 measured; 0 filtered out; finished in 9.99s
  ℹ tests 5 / ℹ pass 5 / ℹ fail 0 / ℹ skipped 0
  ℹ tests 17 / ℹ pass 17 / ℹ fail 0 / ℹ skipped 0
  ALL VERIFICATION CHECKS PASSED SUCCESSFULLY!
  ✓ Verified macOS smoke output: heic_decode_verified == true (HEVC decode and upright 240x320 thumbnail verified)
  ```
- `windows-x64` (`ID 142335576714`):
  ```text
  test result: ok. 231 passed; 0 failed; 5 ignored; 0 measured; 0 filtered out; finished in 33.45s
  # tests 5 / # pass 5 / # fail 0 / # skipped 0
  # tests 17 / # pass 17 / # fail 0 / # skipped 0
  ALL VERIFICATION CHECKS PASSED SUCCESSFULLY!
  Smoke test heic_decode_verified: True
  ```

#### 2. Local `pnpm verify` on `66b5373` (macOS arm64)

*(First 274 lines of individual `test ... ok` lines omitted; the Rust test-count summary line and final 160 lines are verbatim.)*

```text
$ pnpm verify
...
test result: ok. 234 passed; 0 failed; 5 ignored; 0 measured; 0 filtered out; finished in 5.56s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s


running 0 tests

test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

   Compiling photos-manager v0.1.0 (/Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 7.18s
     Running unittests src/lib.rs (src-tauri/target/debug/deps/photos_manager_lib-8f486d04dd8885ce)
...
     Running unittests src/main.rs (src-tauri/target/debug/deps/photos_manager-0d89fc71e88de003)
   Doc-tests photos_manager_lib

✓ PASSED: cargo test

======================================================
STEP: frontend typecheck
COMMAND: pnpm exec tsc --noEmit
CWD: /Users/narayanwaraich/Desktop/Projects/photos-manager
======================================================

[WARN] Issue while reading "/Users/narayanwaraich/.npmrc". Operation not permitted (os error 1)

✓ PASSED: frontend typecheck

======================================================
STEP: frontend lint
COMMAND: pnpm exec eslint src/
CWD: /Users/narayanwaraich/Desktop/Projects/photos-manager
======================================================

[WARN] Issue while reading "/Users/narayanwaraich/.npmrc". Operation not permitted (os error 1)

✓ PASSED: frontend lint

======================================================
STEP: production build
COMMAND: pnpm exec vite build
CWD: /Users/narayanwaraich/Desktop/Projects/photos-manager
======================================================

vite v8.3.5 building client environment for production...
transforming...
✓ 36 modules transformed.
rendering chunks...
computing gzip size...
dist/index.html                  0.32 kB │ gzip:  0.23 kB
dist/assets/index-Dw9RrZrB.js  314.46 kB │ gzip: 92.29 kB

✓ built in 61ms
[WARN] Issue while reading "/Users/narayanwaraich/.npmrc". Operation not permitted (os error 1)

✓ PASSED: production build

======================================================
STEP: exiftool version check unit tests
COMMAND: node --test scripts/test-exiftool-version.mjs
CWD: /Users/narayanwaraich/Desktop/Projects/photos-manager
======================================================

✔ ci.yml and docs/native-dependencies.md must match PINNED_EXIFTOOL_VERSION and SHA-256 constants (2.089042ms)
✔ checkExifToolVersion: exact match succeeds without failure (0.104125ms)
✔ checkExifToolVersion: mismatch produces warning locally (shouldFail=false) (0.049375ms)
✔ checkExifToolVersion: mismatch in CI produces error (shouldFail=true) (0.040667ms)
✔ checkExifToolVersion: unparsable output produces failure in CI and warning locally (0.038375ms)
ℹ tests 5
ℹ suites 0
ℹ pass 5
ℹ fail 0
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 91.988375

✓ PASSED: exiftool version check unit tests

======================================================
STEP: frontend unit tests
COMMAND: node --test src/lib/scanText.test.mjs src/lib/gridLayout.test.mjs src/lib/thumbState.test.mjs src/lib/tauri/thumbUrl.test.mjs
CWD: /Users/narayanwaraich/Desktop/Projects/photos-manager
======================================================

✔ range_at_top (0.607875ms)
✔ range_in_middle (0.061542ms)
✔ range_at_end_does_not_exceed_total (0.04925ms)
✔ zero_items (0.044208ms)
✔ tiny_viewport (0.047041ms)
✔ overscan_is_clamped (0.043208ms)
✔ columns_never_below_one (0.061833ms)
✔ format24HourTimeFromParts pads single-digit hours, minutes, and seconds (0.330125ms)
✔ formatAutoScanResultLine formats fixed timestamp in deterministic 24-hour time (0.862167ms)
✔ formatLocalTime24 and formatAutoScanResultLine handle null or invalid timestamps (0.063417ms)
✔ getReachabilityLabel shows Checking... for Active+unreachable and not reachable for Offline (0.060958ms)
✔ formatCompletedSummary includes local finish time when provided and omits when null (0.101625ms)
✔ thumbUrl builds both macOS and Windows protocol URL shapes with optional version (0.306208ms)
✔ failed flag is cleared when root goes from offline to available (0.62225ms)
✔ failed flag is cleared when tile scrolls out of window and back (0.188917ms)
✔ clearTileFailure removes failure on successful load (0.124291ms)
✔ viewer preview failure is cleared on close, navigation, and offline-to-available (0.16ms)
ℹ tests 17
ℹ suites 0
ℹ pass 17
ℹ fail 0
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 141.739167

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

#### 3. Local `cargo deny` & 30/30 Concurrency Loop on `66b5373`

```text
$ cargo deny --manifest-path src-tauri/Cargo.toml check
... (duplicate lockfile warnings omitted) ...
advisories ok, bans ok, licenses ok, sources ok
```

```text
$ for i in $(seq 1 30); do cargo test --manifest-path src-tauri/Cargo.toml concurrent_requests_for_one_asset_generate_once --quiet || { echo "FAIL at $i"; exit 1; }; done && echo "CONCURRENCY_30_OF_30_PASS"
... (30 iterations, 1 passed; 0 failed each) ...
CONCURRENCY_30_OF_30_PASS
```

#### 4. `git diff --stat main..66b5373` (before Round 2 report edit)

```text
$ git diff --stat main..66b5373
 docs/ipc.md                                        |   41 +
 reports/REPORT-2A.md                               |  423 +++++++
 scripts/verify.mjs                                 |   15 +-
 ...00_create_derivatives_and_files_mtime_index.sql |   16 +
 src-tauri/src/commands/app_info.rs                 |    4 +-
 src-tauri/src/commands/catalog.rs                  |  814 +++++++++++++
 src-tauri/src/commands/error.rs                    |   24 +
 src-tauri/src/commands/mod.rs                      |    2 +
 src-tauri/src/database/assets.rs                   |  210 +++-
 src-tauri/src/database/derivatives.rs              |  157 +++
 src-tauri/src/database/mod.rs                      |  143 ++-
 src-tauri/src/database/models.rs                   |   14 +
 src-tauri/src/database/scan.rs                     |   44 +-
 src-tauri/src/image_pipeline/derivatives.rs        | 1197 ++++++++++++++++++++
 src-tauri/src/image_pipeline/mod.rs                |  104 +-
 src-tauri/src/image_pipeline/vips.rs               |  391 ++++++-
 src-tauri/src/lib.rs                               |  121 +-
 src-tauri/src/scanner/tests.rs                     |  278 +++++
 src/App.tsx                                        |   55 +-
 src/components/LibraryFolders.tsx                  |   11 +-
 src/components/PhotoGrid.tsx                       |  748 ++++++++++++
 src/lib/gridLayout.test.mjs                        |   86 ++
 src/lib/gridLayout.ts                              |   66 ++
 src/lib/scanText.test.mjs                          |   31 +
 src/lib/scanText.ts                                |   14 +-
 src/lib/tauri/errorCodes.ts                        |    1 +
 src/lib/tauri/index.ts                             |   22 +
 src/lib/tauri/schemas.ts                           |   40 +
 src/lib/tauri/thumbUrl.test.mjs                    |   24 +
 src/lib/tauri/thumbUrl.ts                          |   29 +
 src/lib/thumbState.test.mjs                        |   75 ++
 src/lib/thumbState.ts                              |  140 +++
 32 files changed, 5227 insertions(+), 113 deletions(-)
```
Round 2 code commit `66b5373` itself added 5 files, `+290 / -15` (`scripts/verify.mjs`, `src-tauri/src/image_pipeline/vips.rs`, `src/components/PhotoGrid.tsx`, `src/lib/thumbState.ts`, `src/lib/thumbState.test.mjs`). Excluding `reports/REPORT-2A.md`, total branch code/docs change is `+4,804 / -113` across 31 files.

#### 5. `REVIEW_CHECKLIST.md §2` Mechanical Greps (run on `66b5373`)
*(Note: `rg` is not installed / `operation not permitted: rg` in sandbox, so exact equivalent `grep -rnE` and `git ls-files` commands were executed.)*

1. Frontend SQL / shell / FS checks:
```text
$ grep -rnE "execute_sql|sql\.execute|plugin-sql" src src-tauri/src || true
```
(empty)

```text
$ grep -rnE 'plugin-shell|shell:|"fs:|fs:allow|fs:scope' src-tauri/capabilities src-tauri/tauri.conf.json src-tauri/Cargo.toml || true
```
(empty)

```text
$ grep -rnE 'from "@tauri-apps/plugin-fs"|@tauri-apps/plugin-shell' src || true
```
(empty)

2. Shell invocation of native tools:
```text
$ grep -rnE 'Command::new\("(sh|bash|zsh|cmd|powershell)"|\.arg\("-c"\)|shell=True' src-tauri/src || true
```
(empty)

3. Deletion / rename / copy (`remove_file|remove_dir|fs::rename|fs::copy`):
```text
$ grep -rnE "remove_file|remove_dir|fs::rename|fs::copy" src-tauri/src || true
src-tauri/src/watcher/tests.rs:724:    std::fs::remove_dir_all(&root_dir).unwrap();                   [test]
src-tauri/src/watcher/tests.rs:1096:            let _ = std::fs::remove_dir_all(&self.0);             [test]
src-tauri/src/library/roots.rs:954:        std::fs::remove_dir(&dir).expect("remove dir");            [test: #[cfg(test)] at line 626]
src-tauri/src/library/roots.rs:1848:        std::fs::remove_dir_all(&sub_dir).expect("delete sub_dir"); [test: #[cfg(test)] at line 626]
src-tauri/src/image_pipeline/derivatives.rs:524:            std::fs::copy(fixtures.join(src_name), root_path.join(dst_name)).expect("copy fixture"); [test: #[cfg(test)] at line 460]
src-tauri/src/image_pipeline/derivatives.rs:692:        std::fs::copy(                                [test: #[cfg(test)] at line 460]
src-tauri/src/image_pipeline/derivatives.rs:866:        std::fs::copy(                                [test: #[cfg(test)] at line 460]
src-tauri/src/image_pipeline/vips.rs:254:                let _ = std::fs::remove_file(self.0);        [production: TempCleanup::drop removes cache temp WebP on error]
src-tauri/src/image_pipeline/vips.rs:338:        std::fs::rename(&temp_path, output_path).map_err(|_| DerivativeGenError::IoFailed)?; [production: atomic temp-to-final WebP rename]
src-tauri/src/smoke.rs:250:            let _ = std::fs::remove_file(&temp_svg_out);                 [production (smoke-test CLI): cleans temp file]
src-tauri/src/smoke.rs:558:                        let _ = std::fs::remove_file(&temp_heic_out);    [production (smoke-test CLI): cleans temp file]
src-tauri/src/commands/roots.rs:1198:        std::fs::remove_file(sub_dir.join("p2.jpg")).unwrap();   [test: #[cfg(test)] at line 471]
src-tauri/src/commands/roots.rs:1217:        std::fs::rename(&root_dir, &aside_dir).unwrap();         [test: #[cfg(test)] at line 471]
src-tauri/src/commands/roots.rs:1227:        std::fs::rename(&aside_dir, &root_dir).unwrap();         [test: #[cfg(test)] at line 471]
src-tauri/src/commands/roots.rs:1237:        std::fs::rename(&root_dir, &aside_dir).unwrap();         [test: #[cfg(test)] at line 471]
src-tauri/src/commands/roots.rs:1283:        std::fs::rename(&old_dir, &new_dir).unwrap();            [test: #[cfg(test)] at line 471]
src-tauri/src/commands/roots.rs:1466:        std::fs::rename(&dir1, &aside_dir).unwrap();             [test: #[cfg(test)] at line 471]
src-tauri/src/commands/roots.rs:1652:        std::fs::remove_dir_all(&dir).unwrap();                  [test: #[cfg(test)] at line 471]
src-tauri/src/jobs/tests.rs:261:    fs::remove_dir_all(&fix.root_path).expect("delete root dir");     [test]
src-tauri/src/jobs/tests.rs:296:    fs::remove_dir_all(&fix.root_path).expect("delete root dir");     [test]
src-tauri/src/jobs/tests.rs:1256:    fs::remove_file(fix.root_path.join("photo1.jpg")).unwrap();      [test]
src-tauri/src/jobs/tests.rs:1257:    fs::remove_file(fix.root_path.join("photo2.jpg")).unwrap();      [test]
src-tauri/src/scanner/tests.rs:345:    fs::remove_file(&file_b).expect("remove b");                   [test]
src-tauri/src/scanner/tests.rs:530:    fs::remove_file(fix.root_path.join("file_0.jpg")).expect("remove file_0"); [test]
src-tauri/src/scanner/tests.rs:763:    fs::remove_file(fix.root_path.join("file_c.jpg")).expect("remove file_c.jpg"); [test]
src-tauri/src/scanner/tests.rs:965:    fs::rename(&photo_a, &photo_b).expect("rename photo");         [test]
src-tauri/src/scanner/tests.rs:1018:    fs::remove_file(&hl_link).expect("remove link");              [test]
src-tauri/src/scanner/tests.rs:1019:    fs::remove_file(&hl_target).expect("remove target");          [test]
src-tauri/src/scanner/tests.rs:1061:    fs::remove_file(&photo_a).expect("remove photo a");           [test]
src-tauri/src/scanner/tests.rs:1155:    fs::rename(&old_path, &new_path).expect("rename inside same folder"); [test]
src-tauri/src/scanner/tests.rs:1232:    fs::rename(&dir_old, &dir_new).expect("rename folder");       [test]
src-tauri/src/scanner/tests.rs:1346:    fs::rename(&old_path, &new_path).expect("rename file");       [test]
src-tauri/src/scanner/tests.rs:1645:    fs::remove_dir_all(&fix.root_path).expect("delete root dir"); [test]
src-tauri/src/metadata/mod.rs:741:    let _ = std::fs::remove_dir(&lock_dir);                         [test: #[cfg(test)] at line 463]
src-tauri/src/metadata/mod.rs:755:    let _ = std::fs::remove_file(&active_marker);                   [test: #[cfg(test)] at line 463]
src-tauri/src/metadata/mod.rs:756:    let _ = std::fs::remove_dir(&lock_dir);                         [test: #[cfg(test)] at line 463]
src-tauri/src/metadata/mod.rs:1098:        std::fs::copy(&src_file, &target_file).expect("copy fixture to non-ascii path"); [test: #[cfg(test)] at line 463]
src-tauri/src/metadata/mod.rs:1125:        std::fs::copy(&src_file, &long_file).expect("copy to long path"); [test: #[cfg(test)] at line 463]
```

4. Panics / `unwrap` / `expect` in non-`*test*` files (`src-tauri/src`):
```text
$ grep -rnE --exclude='*test*' 'unwrap\(\)|expect\(|panic!|todo!|unimplemented!' src-tauri/src || true
```
Returned 790 lines across 17 files; a deterministic Python check across all `src-tauri/src/**/*.rs` files confirmed **0 hits in production code** (every hit is at or after its file's `#[cfg(test)]` module boundary):
- `src-tauri/src/commands/app_info.rs`: 5 hits (first line `62`, `#[cfg(test)]` at `54`) — all `test`
- `src-tauri/src/commands/catalog.rs`: 42 hits (first line `238`, `#[cfg(test)]` at `212`) — all `test`
- `src-tauri/src/commands/error.rs`: 4 hits (first line `629`, `#[cfg(test)]` at `204`) — all `test`
- `src-tauri/src/commands/roots.rs`: 161 hits (first line `522`, `#[cfg(test)]` at `471`) — all `test`
- `src-tauri/src/database/mod.rs`: 158 hits (first line `175`, `#[cfg(test)]` at `164`) — all `test`
- `src-tauri/src/filesystem/mod.rs`: 12 hits (first line `78`, `#[cfg(test)]` at `43`) — all `test`
- `src-tauri/src/image_pipeline/derivatives.rs`: 39 hits (first line `503`, `#[cfg(test)]` at `460`) — all `test`
- `src-tauri/src/image_pipeline/vips.rs`: 39 hits (first line `380`, `#[cfg(test)]` at `371`) — all `test`
- `src-tauri/src/lib.rs`: 9 hits (first line `337`, `#[cfg(test)]` at `294`) — all `test`
- `src-tauri/src/library/canonical.rs`: 20 hits (first line `121`, `#[cfg(test)]` at `95`) — all `test`
- `src-tauri/src/library/case_probe.rs`: 14 hits (first line `318`, `#[cfg(test)]` at `187`) — all `test`
- `src-tauri/src/library/protected.rs`: 2 hits (first line `602`, `#[cfg(test)]` at `239`) — all `test`
- `src-tauri/src/library/roots.rs`: 200 hits (first line `655`, `#[cfg(test)]` at `626`) — all `test`
- `src-tauri/src/library/volume.rs`: 2 hits (first line `44`, `#[cfg(test)]` at `10`) — all `test`
- `src-tauri/src/metadata/mod.rs`: 72 hits (first line `475`, `#[cfg(test)]` at `463`) — all `test`
- `src-tauri/src/platform/windows.rs`: 4 hits (first line `193`, `#[cfg(test)]` at `172`) — all `test`
- `src-tauri/src/scanner/walk.rs`: 2 hits (first line `328`, `#[cfg(test)]` at `323`) — all `test`

5. Secrets, binaries, float16, removed docs, and `AGENTS.md` size:
```text
$ git ls-files | grep -vE '^(docs/|.*\.lock$)' | xargs grep -nE 'AIza[0-9A-Za-z_-]{20,}|sk-[A-Za-z0-9]{20,}|api[_-]?key\s*[:=]' || true
```
(empty)

```text
$ git ls-files | grep -iE "\.(gguf|onnx|safetensors|bin|dylib|dll|so)$" || true
```
(empty)

```text
$ git ls-files spikes src-tauri/src | xargs grep -niE "float16|torch\.half|\.half\(\)|fp16" || true
spikes/embeddings/eval_onnx.py:6:- Tests Q8 (quantized), Q4, and FP16 models.           [test/spike]
spikes/embeddings/eval_onnx.py:316:            "name": "fp16_b280",                         [test/spike]
spikes/embeddings/eval_onnx.py:317:            "model_path": models_dir / "model_fp16.onnx", [test/spike]
spikes/embeddings/eval_onnx.py:318:            "vision_path": models_dir / "vision_encoder_fp16.onnx", [test/spike]
spikes/embeddings/output/benchmark_summary.json:206:  "fp16_b280": {                       [test/spike]
spikes/embeddings/output/benchmark_summary.json:207:    "name": "fp16_b280",               [test/spike]
spikes/embeddings/run_reference.py:55:        help="Precision for reference vectors (fp32 recommended on CPU; never fp16).", [test/spike]
spikes/embeddings/run_reference.py:77:    dtype = torch.bfloat16 if args.precision == "bf16" else torch.float32 [test/spike]
```
(`src-tauri/src` has 0 hits; all hits are in Phase 0B's `spikes/embeddings/` evaluation.)

```text
$ git ls-files | grep -vE '^(reports/|docs/ORCHESTRATION\.md$|docs/REVIEW_CHECKLIST\.md$)' | xargs grep -nE 'SPEC_AMENDMENTS|AI_ADDENDUM|docs/decisions|ADR-000' || true
```
(empty)

```text
$ wc -c AGENTS.md
    7450 AGENTS.md
```

#### 6. Round 2 Claims Table (owner-checkable sources only; zero sandbox `steps/NNN` paths)

| Claim | Source / Evidence |
|---|---|
| Final Round 2 code commit is `66b5373` on `task/2A` | `git log --stat --oneline main..66b5373` (pasted in Round 2 / §4) |
| CI run `46557324037` passed `cargo deny` (1m2s), `windows-x64` (8m46s), `macos-arm64` (3m59s) | `gh run list --branch task/2A --limit 10 --json ...` & `gh run view 46557324037` |
| `macos-arm64` CI (`142335576945`): 234 Rust ok (5 ignored), 5 ExifTool ok, 17 frontend ok, smoke `heic_decode_verified=true` | `gh run view --log --job=142335576945` (pasted above) |
| `windows-x64` CI (`142335576714`): 231 Rust ok (5 ignored), 5 ExifTool ok, 17 frontend ok, smoke `heic_decode_verified=True` | `gh run view --log --job=142335576714` (pasted above) |
| Local `pnpm verify` passed on `66b5373` (234 Rust, 5 ExifTool, 17 frontend, fmt, clippy, tsc, eslint, vite build, AGENTS 7439 chars) | `pnpm verify` raw output pasted above; also logged to `reports/logs/verify-2026-12-01.txt` |
| Local `cargo deny check` passed on `66b5373` (`advisories ok, bans ok, licenses ok, sources ok`) | `cargo deny --manifest-path src-tauri/Cargo.toml check` output pasted above |
| Laptop failure root cause is missing HEVC decoder (`libde265`) in laptop `C:\vips` | Owner's `LAPTOP FILES` (`libaom.dll`, `libheif.dll` only; `Support for this compression format has not been built in (11.6003)`) |
| R1 HEIC probe skips cleanly without `REQUIRE_HEIC=1` when undecodable and fails hard with `REQUIRE_HEIC=1` | [vips.rs:625-691](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/vips.rs#L625-L691) + R1 mutation outputs pasted above |
| R2 `thumbState` clears tile/viewer failures on offline→available, scroll-out/back, viewer close/navigation; broken version fails 3/4 tests | [src/lib/thumbState.ts](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/lib/thumbState.ts), [src/lib/thumbState.test.mjs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/lib/thumbState.test.mjs), [PhotoGrid.tsx:203-214](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/components/PhotoGrid.tsx#L203-L214), and R2 mutation output pasted above |
| R3 mutations M1–M6 all fail their targeted tests on `66b5373` and were reverted | R3 M1–M6 raw failing outputs pasted above |
| `concurrent_requests_for_one_asset_generate_once` passed 30/30 on `66b5373` (Mac) | 30-run `cargo test ... --quiet` loop output pasted above (`CONCURRENCY_30_OF_30_PASS`) |
| 100k-asset keyset `EXPLAIN QUERY PLAN` uses `idx_files_mtime` with no `TEMP B-TREE` | [catalog.rs](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/commands/catalog.rs) (`list_assets_scale_100k_uses_index_and_pages_correctly` passed in `pnpm verify`) + Round 1 §5.1 output |
| Zero production `unwrap`/`expect`/`panic!`; only cache-dir temp cleanup / atomic rename in `image_pipeline/vips.rs` | `REVIEW_CHECKLIST.md §2` greps pasted above + [vips.rs:254](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/vips.rs#L254), [vips.rs:338](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/vips.rs#L338) |
| Owner's laptop `pnpm verify` on `66b5373` and interactive `pnpm tauri dev` checks (1)–(5) are not yet run | Pending owner run next session (per R1.5 and REVIEW-2A-31 §4) |

---

### R5. Behaviour Under Load (from source, not run)

From reading `src-tauri/src/image_pipeline/derivatives.rs` and `src-tauri/src/image_pipeline/vips.rs`:

1. **Effective concurrency is 1 for libvips decode/encode:** Although `DerivativeService` uses `GENERATION_CONCURRENCY_LIMIT = 2` (`Semaphore::new(2)` at [derivatives.rs:19, 171](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L19)), `VipsImageProcessor::generate_derivative_atomic` acquires the process-wide `VIPS_OP_MUTEX` around header open (`VipsImage::new_from_file`), `check_pixel_limit`, `ops::thumbnail_with_opts`, and `ops::webpsave_with_opts` ([vips.rs:270-316](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/vips.rs#L270-L316)). Only one thread can decode or encode inside libvips at a time; a second permit holder can only probe/open the original file, create the temp file, or run `sync_all`/`rename`, and otherwise blocks on `VIPS_OP_MUTEX`.
2. **Where the 30 s clock starts:** In `run_generation_task` ([derivatives.rs:369-385](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L369-L385)), `semaphore.acquire_owned().await` happens **before** `tokio::time::timeout(generation_timeout, blocking_handle)`. Therefore:
   - Waiting in the semaphore queue for a permit is **outside** the 30 s timeout (unbounded wait behind earlier generations).
   - Once a permit is acquired, waiting for `VIPS_OP_MUTEX` inside `spawn_blocking` is **inside** the 30 s timeout.
3. **What a waiting tile sees:**
   - Multiple requests for the **same** `(asset_id, kind)` join the `in_flight` `watch` channel ([derivatives.rs:275-282](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L275-L282)) and receive the same result.
   - Requests for **different** assets wait unboundedly for a semaphore permit. Because `run_generation_task` is launched in a detached `tokio::spawn` ([derivatives.rs:294](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L294)), if the WebView aborts a tile request (e.g., scrolled away), the caller's `rx.wait_for(...)` future drops cleanly without cancelling the detached task — meaning already-queued tasks still wait on the semaphore and run to completion.
   - If the 30 s timeout fires after a permit is acquired, the protocol returns `503 Service Unavailable` (empty body) without marking `assets.status = 'error'`, and `_held_permit` remains held inside `spawn_blocking` until the blocking libvips call returns ([derivatives.rs:380-390](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L380-L390)). If that blocking call later finishes, it renames the `.webp` onto disk, but `run_generation_task` already returned `Err(ServiceUnavailable)` and never writes the `derivatives` row, so the next request sees no DB row and regenerates.

---

### R6. Derivative Error Status-Code Table & First Red Windows Run Analysis

| Error kind | HTTP answer | Asset marked `error`? | What the grid shows | Retried when |
|---|---|---|---|---|
| `OriginalUnreadable` | `404` (empty body) | No | If `!available`: `"Not available while the folder is offline"`; if `available`: `"Cannot be displayed"` | Offline→available transition, or tile scrolled out & back, or viewer reopened/navigated |
| `IoFailed` | `404` (empty body) | No | If `!available`: `"Not available while the folder is offline"`; if `available`: `"Cannot be displayed"` | Tile scrolled out & back, or viewer reopened/navigated, or offline→available |
| `DecodeFailed` | `404` (empty body) | **Yes** (`assets.status = 'error'`) | `"Cannot be displayed"` (also `hasError: true` in `list_assets`) | Never decoded again until a scan detects a file fingerprint change ([scan.rs:273](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/database/scan.rs#L273)) |
| `TooManyPixels` (> 200 MP) | `404` (empty body) | No | `"Cannot be displayed"` (while `available`) | Tile scrolled out & back, or viewer reopened/navigated |
| Timeout (> 30 s) | `503` (empty body) | No | If `available`: `"Cannot be displayed"` (on `<img>` `onError`) | Tile scrolled out & back, or viewer reopened/navigated, or offline→available |

**Why `IoFailed` answers `404` and not `503`:**
`ProtocolError` ([derivatives.rs:24-27](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L24-L27)) has only `NotFound` (`404`) and `ServiceUnavailable` (`503`). In `run_generation_task` ([derivatives.rs:402-406](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L402-L406)), `OriginalUnreadable`, `TooManyPixels`, and `IoFailed` were grouped into `Err(ProtocolError::NotFound)` (`404`) to distinguish "do not mark `assets.status = 'error'`" from `DecodeFailed` while keeping `503` for concurrency/timeout. As a result, a cache-directory write/sync failure (`IoFailed`) returns `404` instead of `503`, hiding the I/O error behind `"Not Found"`.

**Which of the 9 Windows failures in run `46347011694` (`a3e8724`) were hidden by this mapping:**
All 9 failures in `gh run view 46347011694 --log-failed` (`windows-x64`) shared a single root cause: `std::fs::File::open(&temp_path).sync_all()` failing with Windows `ERROR_ACCESS_DENIED` (`FlushFileBuffers` requires write access), which `generate_derivative_atomic` returned as `DerivativeGenError::IoFailed`:
- **2 failures saw `IoFailed` directly** (because `vips::tests` call `generate_derivative_atomic` directly):
  1. `image_pipeline::vips::tests::thumbnail_of_orientation_6_jpeg_and_heic_is_upright` (`jpeg orientation 6: IoFailed`)
  2. `image_pipeline::vips::tests::thumbnail_size_never_exceeds_requested_edge` (`generate: IoFailed`)
- **7 failures were `IoFailed` masked as `NotFound` / `404`** by the `run_generation_task` mapping:
  1. `image_pipeline::derivatives::tests::cached_thumbnail_is_served_when_root_is_offline` (`generate while active: NotFound`)
  2. `image_pipeline::derivatives::tests::concurrent_requests_for_one_asset_generate_once` (`thumb ok: NotFound`)
  3. `image_pipeline::derivatives::tests::aborted_requester_does_not_cancel_generation` (`second requester succeeds: NotFound`)
  4. `image_pipeline::derivatives::tests::corrupt_file_marks_asset_error_and_later_requests_do_not_decode_again` (`repaired file succeeds after scan: NotFound`)
  5. `image_pipeline::derivatives::tests::derivative_is_regenerated_when_fingerprint_changes` (`first gen: NotFound`)
  6. `image_pipeline::derivatives::tests::derivative_is_regenerated_when_processor_version_changes` (`v1: NotFound`)
  7. `image_pipeline::derivatives::tests::protocol_success_headers_and_body_are_exact` (`assertion left == right failed: left: 404 / right: 200`)

---

### R7. Design Note for Decision D46: Missing-Codec Decode Failures (No Code Implemented)

#### What happens today when HEVC cannot be decoded
Evidence from the owner's Windows laptop (`LAPTOP FILES`):
- `vips-8.18.6` has `HEIC/AVIF load/save with libheif: true` and `libaom.dll` + `libheif.dll`, without `libde265.dll`.
- Decoding `image_orientation_6.heic` prints `heif: Error while loading plugin: Support for this compression format has not been built in (11.6003)` and fails.
- In `VipsImageProcessor::generate_derivative_atomic` ([vips.rs:290-296](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/vips.rs#L290-L296)), any `ops::thumbnail_with_opts` error collapses to `DerivativeGenError::DecodeFailed`.
- In `run_generation_task` ([derivatives.rs:396-401](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L396-L401)), `DecodeFailed` sets `assets.status = 'error'` in SQLite.
- On every subsequent request, `DerivativeService::get_or_generate` ([derivatives.rs:237-239](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L237-L239)) returns `404` immediately without calling libvips, `list_assets` returns `hasError: true`, and `PhotoGrid` displays `"Cannot be displayed"`.
- `database/scan.rs` (`process_file_entry`, [scan.rs:273](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/database/scan.rs#L273)) only resets `assets.status` from `'error'` back to `'present'` when the file's size, modified time, or file identity changes.
- Consequently, if a user opens a HEIC folder on a machine without an HEVC decoder (e.g. stock Windows libvips) and later installs the HEVC-enabled libvips build, **all previously viewed HEIC photos remain permanently stuck in `'error'`** until the photos themselves are modified or the root is removed and re-added.

#### Options for D46
1. **Option 1 — Do not mark `error` on missing codec (classify `UnsupportedCodec` separately):**
   - Inspect `read_vips_error` inside `vips.rs` (keeping raw libvips strings out of logs/DTOs) for missing-plugin / unsupported-compression errors, or probe codec capability per format at startup; return a new `DerivativeGenError::UnsupportedCodec` that answers `404` (or `501`/`415` mapped to `"Unsupported format on this system"` in UI) **without** setting `assets.status = 'error'`.
   - *Pros:* Prevents poisoning the catalogue when a codec is absent; upgrading libvips immediately fixes tiles without touching SQLite.
   - *Cons:* Relies on matching libvips/libheif error strings (fragile across libheif versions) and retries every scroll-back while the codec is still missing unless cached in memory for the current process.
2. **Option 2 — Track a `decoder_capabilities` signature / `PROCESSOR_VERSION` in `app_settings` and reset `'error'` rows on startup:**
   - At startup, compute a lightweight capability string (e.g. `PROCESSOR_VERSION` + `vips_version` + `heif_can_decode` probe result) and compare against `app_settings`. When it changes (new app version or newly installed HEVC DLLs), reset `UPDATE assets SET status = 'present' WHERE status = 'error'`.
   - *Pros:* Zero fragile error-string parsing; fixes already-poisoned catalogues automatically when the user upgrades libvips; still avoids retrying corrupt files within the same build.
   - *Cons:* Briefly retries genuinely corrupt files once after an app/codec upgrade (acceptable, one decode attempt per error asset per upgrade).
3. **Option 3 — Tie persisted `error` status to `(source_fingerprint, processor_version, capability_signature)`:**
   - Record the fingerprint and capability signature that produced `'error'` (e.g. columns on `assets` or a `derivative_errors` table); ignore the `'error'` state whenever the current fingerprint or capability signature differs.
   - *Pros:* Cleanest data model; no bulk startup `UPDATE` needed; handles both file edits and decoder upgrades uniformly.
   - *Cons:* Requires a future migration (new columns or table).

**Recommendation for D46:** **Option 2** (optionally combined with **Option 1** in 2B): storing a startup `decoder_signature` in `app_settings` and resetting `assets.status = 'error'` → `'present'` whenever `PROCESSOR_VERSION` or decoder capability changes requires no schema migration, repairs catalogues already marked `'error'` on the owner's laptop, and preserves the "do not repeatedly decode corrupt files" invariant within a given build. **No code has been implemented for D46.**

---

### R8. Round 2 Questions, Deviations & Scope Check

- **Questions asked to the owner in Round 2:** None (0 questions asked; Round 1 Q1 and Q2 remain quoted verbatim in §1.3).
- **Scope:** No new crate, npm package, migration, or Tauri capability was added. Only `src-tauri/src/image_pipeline/vips.rs`, `src/lib/thumbState.ts`, `src/lib/thumbState.test.mjs`, `src/components/PhotoGrid.tsx`, `scripts/verify.mjs`, and `reports/REPORT-2A.md` were touched in Round 2.
- **What remains:** Owner's Windows laptop `pnpm verify` on `66b5373` (to confirm R1 green on the laptop) and the owner's interactive `pnpm tauri dev` manual checks (1)–(5).

---

## Round 3 (fixes R9 to R13, final code commit `f3515be`)

Decisions **D46** and **D47** as written in `reports/REVIEW-2A-32.md` are accepted and implemented below.

### R9. Live Folder Availability Sync & Pure Failure-Retry Logic

#### 1. Root availability wiring & DTO addition
- **Backend DTO (`rootId`):** Added `root_id: String` to `AssetListItemRecord` ([database/assets.rs:27](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/database/assets.rs#L27)), projected `f.root_id AS root_id` in all four `list_assets_query_sql` queries ([database/assets.rs:60-118](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/database/assets.rs#L60-L118)), added `root_id: String` (`rootId` in camelCase JSON) to `AssetListItemDto` ([commands/catalog.rs:55](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/commands/catalog.rs#L55)), added `rootId: z.string()` to `AssetListItemSchema` ([schemas.ts:170](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/lib/tauri/schemas.ts#L170)), and updated `wire_format_catalog_dtos_match_camel_case_json` and `list_assets_includes_offline_root_assets_and_flags_them` ([commands/catalog.rs:475-489, 767-791](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/commands/catalog.rs#L767-L791)). No path is exposed in any DTO.
- **5-second poll & "Check again" propagation without re-fetching or losing scroll position:**
  - `LibraryFolders` ([LibraryFolders.tsx:58-100](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/components/LibraryFolders.tsx#L58-L100)) accepts `onRootsUpdated` and calls it inside `fetchRoots` whenever `listRoots()` succeeds (covering the 5 s / 2 s visibility-aware poll, "Check again", "Refresh", and root actions).
  - `App.tsx` ([App.tsx:18, 91-101](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/App.tsx#L91-L101)) holds `liveRoots` and passes it to `PhotoGrid`.
  - `PhotoGrid` ([PhotoGrid.tsx:190-197](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/components/PhotoGrid.tsx#L190-L197)) derives `availabilityByRoot = buildRootAvailabilityMap(effectiveRoots)` and `reconciledItems = applyRootAvailability(items, availabilityByRoot)`. When nothing changed, `applyRootAvailability` returns the exact `items` array reference; when a root's status changes, only matching `item.rootId` entries update `item.available`, preserving loaded items and `scrollTop` without triggering a scan or `listAssets` reset.
- **Pure failure-reconciliation fix (`src/lib/thumbState.ts`):**
  - `reconcileTileFailures` ([thumbState.ts:101-139](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/lib/thumbState.ts#L101-L139)) now updates any failure entry recorded right before a poll noticed offline (`entry.availableAtFailure && !current.available`) to `{ availableAtFailure: false }`, so when `current.available` later becomes `true`, the failure clears and the tile retries. `reconcileViewerPreviewFailure` ([thumbState.ts:174-193](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/lib/thumbState.ts#L174-L193)) applies the same rule for the viewer preview.

#### 2. Tile visual states in `PhotoGrid.tsx` (`PhotoGrid.tsx:557-642`)
- **Loading:** Neutral slate 160×160 px tile (`#e2e8f0`, `1px solid #cbd5e1`, `6px` radius) containing `<img style={{ opacity: 0 }}>` while decoding/fetching.
- **Loaded:** 160×160 px tile displaying `<img style={{ opacity: 1, objectFit: "cover" }}>` (cached tiles remain visible even when their folder later goes offline).
- **Offline uncached (`!item.available && isFailed`):** Warm amber-tinted tile (`#fff7ed`) showing `"Not available while the folder is offline"` (`#7c2d12`, `0.8rem`, `fontWeight: 600`), never `"deleted"` or `"missing"`.
- **Error (`item.hasError || (item.available && isFailed)`):** Soft red-tinted tile (`#fef2f2`) showing `"Cannot be displayed"` (`#991b1b`, `0.82rem`, `fontWeight: 600`).
- **Failed-then-retried:** When `reconcileTileFailures` / `isTileFailed` clears a failure entry (on folder recovery `false -> true` or scroll-out and back), `isFailed` becomes `false`, removing the amber/red label and re-mounting `<img src={thumbUrl(...)}>` in the loading state (`opacity: 0`) until `onLoad` transitions it to loaded (`opacity: 1`).

#### 3. R9a Probe Failing on Pre-Fix `thumbState.ts`, Then All 7 Tests Passing
Before editing `src/lib/thumbState.ts`, running the probe test added to `src/lib/thumbState.test.mjs`:

```text
$ node --test src/lib/thumbState.test.mjs
✔ failed flag is cleared when root goes from offline to available (0.769ms)
✔ failed flag is cleared when tile scrolls out of window and back (0.074166ms)
✔ clearTileFailure removes failure on successful load (0.057375ms)
✔ viewer preview failure is cleared on close, navigation, and offline-to-available (0.065084ms)
✖ R9a probe: failure recorded just before poll notices offline clears when folder returns (0.377292ms)
ℹ tests 5
ℹ suites 0
ℹ pass 4
ℹ fail 1
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 120.154416

✖ failing tests:

test at src/lib/thumbState.test.mjs:77:1
✖ R9a probe: failure recorded just before poll notices offline clears when folder returns (0.377292ms)
  AssertionError [ERR_ASSERTION]: Expected values to be strictly equal:
  
  true !== false
  
      at TestContext.<anonymous> (file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/lib/thumbState.test.mjs:89:10)
```

After updating `src/lib/thumbState.ts` and adding R9b and R9c tests in `src/lib/thumbState.test.mjs`:

```text
$ node --test src/lib/thumbState.test.mjs
✔ failed flag is cleared when root goes from offline to available (0.833625ms)
✔ failed flag is cleared when tile scrolls out of window and back (0.081917ms)
✔ clearTileFailure removes failure on successful load (0.057583ms)
✔ viewer preview failure is cleared on close, navigation, and offline-to-available (0.072292ms)
✔ R9a probe: failure recorded just before poll notices offline clears when folder returns (0.054167ms)
✔ R9b root availability logic updates only affected root items without dropping list reference (0.073041ms)
✔ R9c failures in a folder that stays available are not cleared by another folder recovery (0.071125ms)
ℹ tests 7
ℹ suites 0
ℹ pass 7
ℹ fail 0
ℹ cancelled 0
ℹ skipped 0
ℹ todo 0
ℹ duration_ms 144.499542
```

---

### R10. Viewer Focus Restoration, Scroll-Into-View & Visible Focus Ring

- **Why it failed before (from source, not run):**
  1. **Cause (i) (`inert` timing & off-screen unmounted tiles):** `PhotoGrid.tsx` previously called `onViewerOpenChange(false)` (`App.tsx` `setViewerOpen(false)`) and `requestAnimationFrame(() => btn.focus())` inside the same `useEffect([viewerIndex])` before `App` had committed `inert={false}` on `<main>`. In addition, if the user navigated via `ArrowLeft` / `ArrowRight` (or Previous/Next buttons) to a tile outside the windowed `renderedRows`, `tileButtonRefs.current.get(targetId)` was missing, falling back to `scrollContainerRef`.
  2. **Cause (ii) (`:focus-visible` after pointer click):** `.pg-tile-btn` styled only `:focus-visible`, so closing the dialog via clicking the `Close (Esc)` button (a pointer event) caused the subsequent programmatic `btn.focus()` to match `:focus` without `:focus-visible` in WebKit/Chromium, drawing no visible outline.
- **Round 3 fix ([PhotoGrid.tsx:45-51, 267-335, 586-596](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/components/PhotoGrid.tsx#L267-L335)):**
  - Closing the viewer sets `pendingFocusAssetId` to `lastViewedAssetIdRef.current` and notifies `App` (`onViewerOpenChange(false)`).
  - A dedicated `useEffect` waits until `viewerOpen === false` and `!el.closest("[inert]")`, finds the target tile's index in `reconciledItems`, adjusts `scrollContainerRef.current.scrollTop` and `scrollTop` if that row is outside the viewport so the windowed grid mounts the `<button>`, and once mounted sets `restoredFocusAssetId` and calls `btn.focus({ preventScroll: true })`.
  - `.pg-tile-btn:focus-visible, .pg-tile-btn.pg-restored-focus:focus` draws `outline: 3px solid #1d4ed8; outline-offset: 2px; z-index: 1`, cleared `onBlur`.
  - Interactive confirmation on both macOS and Windows laptop remains the owner's manual check (3).

---

### R11. Environmental Decode Protections & Startup Decoder Signature (D46)

- **R11(a) Re-check before `assets.status = 'error'`:**
  - In `run_generation_task` ([derivatives.rs:453-478](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L453-L478)), when `generate_derivative_atomic` returns `DerivativeGenError::DecodeFailed`, `run_generation_task` re-checks off the Tokio executor (`spawn_blocking`) that `orig_path` can still be opened and re-queries `get_asset_for_derivative` to confirm `root_status == Active` and `file_status` is neither `Inaccessible` nor `Missing`. If either fails, it does not call `mark_asset_error` (treated as `OriginalUnreadable`).
  - `VipsImageProcessor::generate_derivative_atomic` ([vips.rs:274-323](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/vips.rs#L274-L323)) also re-checks `File::open(input_path)` on libvips errors before returning `DecodeFailed`.
  - Tested by `decode_failure_with_vanishing_original_does_not_mark_error` ([derivatives.rs:1485-1507](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L1485-L1507)).
- **R11(b) Startup HEIC probe & `decoder_signature` reset in `app_settings`:**
  - Added `DECODER_SIGNATURE_SETTING_KEY` (`"decoder_signature"`) and `reconcile_decoder_signature_and_reset_errors` ([database/mod.rs:82-131](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/database/mod.rs#L82-L131)): compares the probe signature (`v<PROCESSOR_VERSION>:heic=<0|1>`) inside a single transaction; if missing or different, runs `UPDATE assets SET status = 'present', updated_at_ms = ? WHERE status = 'error'` once and stores the new signature.
  - `find_bundled_heic_fixture` ([derivatives.rs:524-609](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L524-L609)) resolves `image_orientation_6.heic` from packaged resources first, then dev/test `resources/fixtures/` and `tests/fixtures/generated/`.
  - `probe_heic_decoder` ([derivatives.rs:614-654](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L614-L654)) decodes off the Tokio executor into a unique temp file in `cache_dir` (removed immediately). Missing fixture or non-decode errors (`OriginalUnreadable`, `IoFailed`, `TooManyPixels`) return `HeicProbeOutcome::Unknown`, which never resets `error` rows and never overwrites `app_settings`.
  - `lib.rs` ([lib.rs:236-254](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/lib.rs#L236-L254)) spawns `startup_reconcile_decoder_signature` in a detached `tauri::async_runtime::spawn` task so it runs off the UI thread and does not delay `show_main_window`.
  - Tested by `error_rows_reset_when_decoder_signature_changes`, `error_rows_kept_when_signature_unchanged`, `missing_signature_resets_once`, and `unknown_probe_result_changes_nothing` ([derivatives.rs:1530-1755](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L1530-L1755)).

---

### R12. Drop Queued Generations Without a Waiter (D47)

- **Implementation ([derivatives.rs:151-161, 282-430](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L389-L430)):**
  - `in_flight` now stores `watch::Sender` (`InFlightSender`), so live callers hold the only `watch::Receiver`s (`tx.subscribe()`).
  - `run_generation_task` uses `tokio::select! { biased; _ = tx.closed() => ..., acquired = Arc::clone(&semaphore).acquire_owned() => ... }` while waiting for a permit, and re-checks `tx.receiver_count() == 0` under the `in_flight` mutex right after acquiring the permit (before `spawn_blocking`). If no waiter remains, it removes the entry only when `same_channel` matches and returns without touching disk or libvips.
  - Once `spawn_blocking` starts, generation runs to completion and caches the result (`aborted_requester_does_not_cancel_generation` stays green and unchanged). `Arc<Semaphore>` type and FIFO permit ordering are unchanged; production delta for R12 is ~55 lines.
- **30/30 loop of `queued_generation_with_no_waiter_is_dropped` on `f3515be` (Mac arm64):**
  - Total raw output lines: **301**; `test result: ok. 1 passed` count: **30**; summary line: `QUEUED_DROP_30_OF_30_PASS`.
  - First 5 lines:
    ```text

    running 1 test
    .
    test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 244 filtered out; finished in 0.15s
    
    ```
  - Last 5 lines:
    ```text
    running 0 tests

    test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s

    QUEUED_DROP_30_OF_30_PASS
    ```
  - *(Windows laptop 30/30 run is pending the owner's run.)*

---

### R13. Round 3 Mutation Proofs (M1, M3, M6, M7, M8, M9 on Final Commit `f3515be`)

Every mutation was run directly against `f3515be` and reverted cleanly before the next (`git status --short` empty afterwards):

1. **M1 — Remove fingerprint equality check in `DerivativeService::get_or_generate` ([derivatives.rs:260](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L260)):**
   *(Raw WebP byte array `[82, 73, 70, 70, ...]` spans 12,769 bytes in total; trimmed middle bytes of the identical `left` / `right` WebP byte dump.)*
   ```text
   $ cargo test --manifest-path src-tauri/Cargo.toml derivative_is_regenerated_when_fingerprint_changes -- --nocapture
   thread 'image_pipeline::derivatives::tests::derivative_is_regenerated_when_fingerprint_changes' (6905959) panicked at src/image_pipeline/derivatives.rs:958:9:
   assertion `left != right` failed
     left: [82, 73, 70, 70, 74, 5, 0, 0, 87, 69, 66, 80, ... (1,372 WebP bytes, identical to right)]
   note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
   test image_pipeline::derivatives::tests::derivative_is_regenerated_when_fingerprint_changes ... FAILED

   failures:

   failures:
       image_pipeline::derivatives::tests::derivative_is_regenerated_when_fingerprint_changes

   test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 244 filtered out; finished in 0.17s
   ```
   Reverted; `derivative_is_regenerated_when_fingerprint_changes` passed again in `pnpm verify`.

2. **M3 — Call `mark_asset_error` when `root_status != RootStatus::Active` ([derivatives.rs:272](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L272)):**
   ```text
   $ cargo test --manifest-path src-tauri/Cargo.toml offline_root_returns_404_and_does_not_mark_error -- --nocapture
   thread 'image_pipeline::derivatives::tests::offline_root_returns_404_and_does_not_mark_error' (6907130) panicked at src/image_pipeline/derivatives.rs:1163:9:
   assertion `left == right` failed: offline root must never mark asset error
     left: "error"
    right: "present"
   note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
   test image_pipeline::derivatives::tests::offline_root_returns_404_and_does_not_mark_error ... FAILED

   failures:

   failures:
       image_pipeline::derivatives::tests::offline_root_returns_404_and_does_not_mark_error

   test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 244 filtered out; finished in 0.13s
   ```
   Reverted; `offline_root_returns_404_and_does_not_mark_error` passed again in `pnpm verify`.

3. **M6 — Disable `in_flight` map reuse so concurrent callers spawn duplicate work ([derivatives.rs:288](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L288)):**
   ```text
   $ cargo test --manifest-path src-tauri/Cargo.toml concurrent_requests_for_one_asset_generate_once -- --nocapture
   thread 'image_pipeline::derivatives::tests::concurrent_requests_for_one_asset_generate_once' (6908341) panicked at src/image_pipeline/derivatives.rs:1032:9:
   assertion `left == right` failed: 8 concurrent requests for the same asset+kind must generate only once
     left: 8
    right: 1
   note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
   test image_pipeline::derivatives::tests::concurrent_requests_for_one_asset_generate_once ... FAILED

   failures:

   failures:
       image_pipeline::derivatives::tests::concurrent_requests_for_one_asset_generate_once

   test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 244 filtered out; finished in 0.28s
   ```
   Reverted; `concurrent_requests_for_one_asset_generate_once` passed again in `pnpm verify`.

4. **M7 (R11a) — Remove original/root re-check before `mark_asset_error` in `run_generation_task` ([derivatives.rs:453](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L453)):**
   ```text
   $ cargo test --manifest-path src-tauri/Cargo.toml decode_failure_with_vanishing_original_does_not_mark_error -- --nocapture
   thread 'image_pipeline::derivatives::tests::decode_failure_with_vanishing_original_does_not_mark_error' (6921553) panicked at src/image_pipeline/derivatives.rs:1503:9:
   assertion `left == right` failed: vanishing original must be treated as OriginalUnreadable, not error
     left: "error"
    right: "present"
   note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
   test image_pipeline::derivatives::tests::decode_failure_with_vanishing_original_does_not_mark_error ... FAILED

   failures:

   failures:
       image_pipeline::derivatives::tests::decode_failure_with_vanishing_original_does_not_mark_error

   test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 244 filtered out; finished in 0.01s
   ```
   Reverted; `decode_failure_with_vanishing_original_does_not_mark_error` passed again in `pnpm verify`.

5. **M8 (R11b) — Skip `UPDATE assets SET status = 'present' ...` in `reconcile_decoder_signature_and_reset_errors` ([database/mod.rs:112](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/database/mod.rs#L112)):**
   ```text
   $ cargo test --manifest-path src-tauri/Cargo.toml error_rows_reset_when_decoder_signature_changes -- --nocapture
   thread 'image_pipeline::derivatives::tests::error_rows_reset_when_decoder_signature_changes' (6922398) panicked at src/image_pipeline/derivatives.rs:1573:9:
   assertion `left == right` failed
     left: 2
    right: 0
   note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
   test image_pipeline::derivatives::tests::error_rows_reset_when_decoder_signature_changes ... FAILED

   failures:

   failures:
       image_pipeline::derivatives::tests::error_rows_reset_when_decoder_signature_changes

   test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 244 filtered out; finished in 0.01s
   ```
   Reverted; `error_rows_reset_when_decoder_signature_changes` passed again in `pnpm verify`.

6. **M9 (R12) — Remove `tx.closed()` select and post-permit `tx.receiver_count() == 0` check ([derivatives.rs:389-424](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L389-L424)):**
   ```text
   $ cargo test --manifest-path src-tauri/Cargo.toml queued_generation_with_no_waiter_is_dropped -- --nocapture
   thread 'image_pipeline::derivatives::tests::queued_generation_with_no_waiter_is_dropped' (6923360) panicked at src/image_pipeline/derivatives.rs:1894:9:
   assertion `left == right` failed: aborted queued generations must be dropped without touching disk or libvips
     left: ["b1.png", "b2.png", "q1.png", "q2.png", "q3.png", "stay.png"]
    right: ["b1.png", "b2.png", "stay.png"]
   note: run with `RUST_BACKTRACE=1` environment variable to display a backtrace
   test image_pipeline::derivatives::tests::queued_generation_with_no_waiter_is_dropped ... FAILED

   failures:

   failures:
       image_pipeline::derivatives::tests::queued_generation_with_no_waiter_is_dropped

   test result: FAILED. 0 passed; 1 failed; 0 ignored; 0 measured; 244 filtered out; finished in 0.13s
   ```
   Reverted cleanly via `git checkout -- src-tauri/src/image_pipeline/derivatives.rs src-tauri/src/database/mod.rs`.

---

### R13. Round 3 Verification, CI Runs, Diff & Mechanical Greps

#### 1. GitHub Actions CI Runs (`gh run list --branch task/2A --limit 6`)

```text
$ gh run list --branch task/2A --limit 6 --json databaseId,status,conclusion,headSha,displayTitle,event,createdAt
[
  {
    "conclusion": "success",
    "createdAt": "2026-12-02T06:21:36Z",
    "databaseId": 46824015512,
    "displayTitle": "fix(2A): fall back to repo generated fixtures in find_bundled_heic_fi…",
    "event": "push",
    "headSha": "f3515be93b88ab748c56156fee611326d7355024",
    "status": "completed"
  },
  {
    "conclusion": "failure",
    "createdAt": "2026-12-02T06:15:32Z",
    "databaseId": 46823243672,
    "displayTitle": "fix(2A): round 3 grid availability sync, viewer focus, D46 error rese…",
    "event": "push",
    "headSha": "4f1e59efde092c45492b617eb2646f79fce60b0f",
    "status": "completed"
  },
  {
    "conclusion": "success",
    "createdAt": "2026-12-01T01:57:01Z",
    "databaseId": 46557324037,
    "displayTitle": "fix(2A): probe HEIC decoding in test and retry failed grid/viewer thu…",
    "event": "push",
    "headSha": "66b5373edce93c579407d62fb639742a1a32624d",
    "status": "completed"
  },
  {
    "conclusion": "success",
    "createdAt": "2026-11-30T03:33:46Z",
    "databaseId": 46347842140,
    "displayTitle": "fix(2A): open temp file with write access for Windows sync_all and ba…",
    "event": "push",
    "headSha": "a10b52e8cc07084b7b66a4b6864bd46716446c9f",
    "status": "completed"
  },
  {
    "conclusion": "cancelled",
    "createdAt": "2026-11-30T03:31:14Z",
    "databaseId": 46347582756,
    "displayTitle": "feat(2A): Theme B windowed photo grid, viewer dialog, and frontend tests",
    "event": "push",
    "headSha": "04562e56adfd8e6cf3e3eae67c4dbf0042c01c7b",
    "status": "completed"
  },
  {
    "conclusion": "failure",
    "createdAt": "2026-11-30T03:25:46Z",
    "databaseId": 46347011694,
    "displayTitle": "feat(2A): Theme A on-demand derivatives, asset-thumb protocol, and ca…",
    "event": "push",
    "headSha": "a3e8724d07261fe7f361bb0521675c6bce201ae2",
    "status": "completed"
  }
]
```

*(Note on `46823243672`: CI runs `pnpm verify` before `Stage bundled resources`, so `src-tauri/resources/fixtures/` did not exist yet during `cargo test`; fixed in `f3515be` by falling back to `tests/fixtures/generated/` in `find_bundled_heic_fixture`.)*

Exact CI job test counts from run `46824015512` on `f3515be`:
- `Security & License check (cargo deny)` (`ID 143264483291`): passed in 43s.
- `macos-arm64` (`ID 143264483108`, 6m1s):
  ```text
  test result: ok. 240 passed; 0 failed; 5 ignored; 0 measured; 0 filtered out; finished in 16.47s
  ℹ tests 20
  ℹ pass 20
  ALL VERIFICATION CHECKS PASSED SUCCESSFULLY!
  ✓ Verified macOS smoke output: heic_decode_verified == true (HEVC decode and upright 240x320 thumbnail verified)
  ```
- `windows-x64` (`ID 143264482780`, 8m55s):
  ```text
  test result: ok. 237 passed; 0 failed; 5 ignored; 0 measured; 0 filtered out; finished in 98.59s
  # tests 20
  # pass 20
  ALL VERIFICATION CHECKS PASSED SUCCESSFULLY!
  Smoke test heic_decode_verified: True
  ```

#### 2. Local Post-Mutation `pnpm verify`, `REQUIRE_HEIC=1`, and `cargo deny` on `f3515be` (Mac arm64)

- `pnpm verify` log (`reports/logs/verify-2026-12-02.txt`): **447** total lines; Rust `240 passed; 0 failed; 5 ignored`, ExifTool `5 passed`, frontend `20 passed`, `AGENTS.md` `7439` chars.
- First 5 lines of `reports/logs/verify-2026-12-02.txt`:
  ```text
  Photos Manager — pnpm verify verification run
  Date: 2026-12-02T06:34:49.055Z
  Log output file: /Users/narayanwaraich/Desktop/Projects/photos-manager/reports/logs/verify-2026-12-02.txt

  ======================================================
  ```
- Last 5 lines of `reports/logs/verify-2026-12-02.txt`:
  ```text
  ✓ PASSED: AGENTS.md character count is under 12,000

  ======================================================
  ALL VERIFICATION CHECKS PASSED SUCCESSFULLY!
  ======================================================
  ```
- Summary lines from `reports/logs/verify-2026-12-02.txt`:
  ```text
  279:test result: ok. 240 passed; 0 failed; 5 ignored; 0 measured; 0 filtered out; finished in 5.17s
  284:test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
  289:test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 0 filtered out; finished in 0.00s
  ```
- `REQUIRE_HEIC=1` test on `f3515be`:
  ```text
  $ REQUIRE_HEIC=1 cargo test --manifest-path src-tauri/Cargo.toml thumbnail_of_orientation_6_jpeg_and_heic_is_upright -- --nocapture
  test image_pipeline::vips::tests::thumbnail_of_orientation_6_jpeg_and_heic_is_upright ... ok
  test result: ok. 1 passed; 0 failed; 0 ignored; 0 measured; 244 filtered out; finished in 0.07s
  ```
- `cargo deny`: locally inside the read-only sandbox `cargo deny check` failed to lock `~/.cargo/advisory-dbs/db.lock`, while `cargo deny --manifest-path src-tauri/Cargo.toml check bans licenses sources` passed (`bans ok, licenses ok, sources ok`), and full `cargo deny` passed in CI (`46824015512` job `143264483291`).

#### 3. Round 3 Commit Stats & Full Branch Diff (`main..f3515be`)

```text
$ git show --stat 4f1e59e
commit 4f1e59efde092c45492b617eb2646f79fce60b0f
Author: Narayan Waraich <1070242+narayanwaraich@users.noreply.github.com>
Date:   Wed Dec 2 11:44:52 2026 +0530

    fix(2A): round 3 grid availability sync, viewer focus, D46 error resets, and queued drop

 src-tauri/src/commands/catalog.rs           |   7 +
 src-tauri/src/database/assets.rs            |  10 +-
 src-tauri/src/database/mod.rs               |  52 ++
 src-tauri/src/image_pipeline/derivatives.rs | 762 +++++++++++++++++++++++++++-
 src-tauri/src/image_pipeline/vips.rs        |   9 +
 src-tauri/src/lib.rs                        |  18 +
 src/App.tsx                                 |  10 +-
 src/components/LibraryFolders.tsx           |   9 +-
 src/components/PhotoGrid.tsx                | 173 +++++--
 src/lib/tauri/schemas.ts                    |   1 +
 src/lib/thumbState.test.mjs                 |  78 +++
 src/lib/thumbState.ts                       |  62 ++-
 12 files changed, 1110 insertions(+), 81 deletions(-)

$ git show --stat f3515be
commit f3515be93b88ab748c56156fee611326d7355024
Author: Narayan Waraich <1070242+narayanwaraich@users.noreply.github.com>
Date:   Wed Dec 2 11:51:31 2026 +0530

    fix(2A): fall back to repo generated fixtures in find_bundled_heic_fixture

 src-tauri/src/image_pipeline/derivatives.rs | 43 +++++++++++++++++++++++------
 1 file changed, 35 insertions(+), 8 deletions(-)
```

```text
$ git diff --stat main..f3515be
 docs/ipc.md                                        |   41 +
 reports/REPORT-2A.md                               | 1248 +++++++++++++
 scripts/verify.mjs                                 |   15 +-
 ...00_create_derivatives_and_files_mtime_index.sql |   16 +
 src-tauri/src/commands/app_info.rs                 |    4 +-
 src-tauri/src/commands/catalog.rs                  |  821 +++++++++
 src-tauri/src/commands/error.rs                    |   24 +
 src-tauri/src/commands/mod.rs                      |    2 +
 src-tauri/src/database/assets.rs                   |  212 ++-
 src-tauri/src/database/derivatives.rs              |  157 ++
 src-tauri/src/database/mod.rs                      |  195 +-
 src-tauri/src/database/models.rs                   |   14 +
 src-tauri/src/database/scan.rs                     |   44 +-
 src-tauri/src/image_pipeline/derivatives.rs        | 1936 ++++++++++++++++++++
 src-tauri/src/image_pipeline/mod.rs                |  104 +-
 src-tauri/src/image_pipeline/vips.rs               |  400 +++-
 src-tauri/src/lib.rs                               |  139 +-
 src-tauri/src/scanner/tests.rs                     |  278 +++
 src/App.tsx                                        |   63 +-
 src/components/LibraryFolders.tsx                  |   18 +-
 src/components/PhotoGrid.tsx                       |  833 +++++++++
 src/lib/gridLayout.test.mjs                        |   86 +
 src/lib/gridLayout.ts                              |   66 +
 src/lib/scanText.test.mjs                          |   31 +
 src/lib/scanText.ts                                |   14 +-
 src/lib/tauri/errorCodes.ts                        |    1 +
 src/lib/tauri/index.ts                             |   22 +
 src/lib/tauri/schemas.ts                           |   41 +
 src/lib/tauri/thumbUrl.test.mjs                    |   24 +
 src/lib/tauri/thumbUrl.ts                          |   29 +
 src/lib/thumbState.test.mjs                        |  153 ++
 src/lib/thumbState.ts                              |  194 ++
 32 files changed, 7110 insertions(+), 115 deletions(-)
```

#### 4. Mechanical Greps on Final Code (`f3515be`)

1. Empty-output boundary checks:
```text
$ grep -rnE "execute_sql|sql\.execute|plugin-sql" src src-tauri/src || true
$ grep -rnE 'plugin-shell|shell:|"fs:|fs:allow|fs:scope' src-tauri/capabilities src-tauri/tauri.conf.json src-tauri/Cargo.toml || true
$ grep -rnE 'from "@tauri-apps/plugin-fs"|@tauri-apps/plugin-shell' src || true
$ grep -rnE 'Command::new\("(sh|bash|zsh|cmd|powershell)"|\.arg\("-c"\)|shell=True' src-tauri/src || true
$ grep -rnE "plugin-fs|plugin-shell|asset:|convertFileSrc" src src-tauri/capabilities src-tauri/tauri.conf.json || true
```
(All 5 returned 0 lines.)

2. `@tauri-apps/api`:
```text
$ grep -rn "@tauri-apps/api" src || true
src/lib/tauri/index.ts:1:import { Channel, invoke } from "@tauri-apps/api/core";
```

3. `remove_file|remove_dir|fs::rename|fs::copy` in `src-tauri/src`:
   - Total lines: **40** (`derivatives.rs:639` is the new production cache-probe cleanup `let _ = std::fs::remove_file(&probe_out);` inside `app_cache_dir`; `derivatives.rs:1460` is inside `#[cfg(test)]`; all other 38 lines match Round 2).
   - First 5 lines:
     ```text
     src-tauri/src/watcher/tests.rs:724:    std::fs::remove_dir_all(&root_dir).unwrap();
     src-tauri/src/watcher/tests.rs:1096:            let _ = std::fs::remove_dir_all(&self.0);
     src-tauri/src/library/roots.rs:954:        std::fs::remove_dir(&dir).expect("remove dir");
     src-tauri/src/library/roots.rs:1848:        std::fs::remove_dir_all(&sub_dir).expect("delete sub_dir");
     src-tauri/src/image_pipeline/derivatives.rs:639:        let _ = std::fs::remove_file(&probe_out);
     ```
   - Last 5 lines:
     ```text
     src-tauri/src/metadata/mod.rs:741:    let _ = std::fs::remove_dir(&lock_dir);
     src-tauri/src/metadata/mod.rs:755:    let _ = std::fs::remove_file(&active_marker);
     src-tauri/src/metadata/mod.rs:756:    let _ = std::fs::remove_dir(&lock_dir);
     src-tauri/src/metadata/mod.rs:1098:        std::fs::copy(&src_file, &target_file).expect("copy fixture to non-ascii path");
     src-tauri/src/metadata/mod.rs:1125:        std::fs::copy(&src_file, &long_file).expect("copy to long path");
     ```

4. `unwrap()|expect()|panic!|todo!|unimplemented!` in `src-tauri/src`:
   - Total lines from `grep -rnE --exclude='*test*' 'unwrap\(\)|expect\(|panic!|todo!|unimplemented!' src-tauri/src`: **821**.
   - First 5 lines:
     ```text
     src-tauri/src/database/mod.rs:227:        let temp_dir = tempdir().expect("Failed to create temp directory");
     src-tauri/src/database/mod.rs:232:            .expect("Failed to initialize database pool");
     src-tauri/src/database/mod.rs:238:            .expect("Failed to fetch journal_mode");
     src-tauri/src/database/mod.rs:245:            .expect("Failed to fetch foreign_keys");
     src-tauri/src/database/mod.rs:252:            .expect("Failed to fetch busy_timeout");
     ```
   - Last 5 lines:
     ```text
     src-tauri/src/metadata/mod.rs:1112:        let adapter = ExifToolAdapter::new().expect("ExifTool must be available");
     src-tauri/src/metadata/mod.rs:1117:        let temp_dir = tempdir().expect("tempdir");
     src-tauri/src/metadata/mod.rs:1123:        std::fs::create_dir_all(&deep_dir).expect("create deep dirs");
     src-tauri/src/metadata/mod.rs:1125:        std::fs::copy(&src_file, &long_file).expect("copy to long path");
     src-tauri/src/metadata/mod.rs:1138:            .expect("Metadata extraction for long path (>260 chars) should succeed");
     ```
   - Summary line from per-file `#[cfg(test)]` boundary check: `TOTAL_PROD_HITS: 0` (all 821 hits are inside `#[cfg(test)]` blocks, including `derivatives.rs` 75 test hits, `vips.rs` 39, `catalog.rs` 42, `database/mod.rs` 158, `lib.rs` 9).

5. `rel_path|root_path|path_native|path_display|relPath|rootPath|pathNative|pathDisplay` in catalog/frontend (`16` lines total):
   - First 5 lines:
     ```text
     src-tauri/src/commands/catalog.rs:231:               id, label, path_display, path_native, status,
     src-tauri/src/commands/catalog.rs:244:               id, root_id, parent_id, name, rel_path_display, rel_path_native, path_key, status
     src-tauri/src/commands/catalog.rs:269:               id, root_id, folder_id, name, extension, rel_path_display, rel_path_native, path_key,
     src-tauri/src/commands/catalog.rs:364:                   id, root_id, folder_id, name, extension, rel_path_display, rel_path_native, path_key,
     src-tauri/src/commands/catalog.rs:511:            "relPath",
     ```
   - Last 5 lines:
     ```text
     src-tauri/src/commands/catalog.rs:530:            "pathDisplay",
     src-tauri/src/commands/catalog.rs:559:                   id, root_id, folder_id, name, extension, rel_path_display, rel_path_native, path_key,
     src/lib/tauri/schemas.ts:58:  pathDisplay: z.string(),
     src/lib/tauri/schemas.ts:98:  relPath: z.string(),
     src/lib/tauri/errorCodes.ts:27:  "root_path_invalid",
     ```
   - Summary: `catalog.rs` hits are SQLite test inserts and negative JSON-absence assertions (`#[cfg(test)]` starts at line 214); `PhotoGrid.tsx` has 0 hits; `schemas.ts:58, 98` belong to `RootSummarySchema` / `ScanWarningSchema`.

#### 5. Round 3 Questions, Scope Check & Claims Table

- **Questions asked to the owner in Round 3:** None (0 questions asked; Round 1 Q1 and Q2 remain quoted verbatim in §1.3).
- **Scope check:** Round 3 touched only the allowed files (`src-tauri/src/commands/catalog.rs`, `src-tauri/src/database/assets.rs`, `src-tauri/src/database/mod.rs`, `src-tauri/src/image_pipeline/derivatives.rs`, `src-tauri/src/image_pipeline/vips.rs`, `src-tauri/src/lib.rs`, `src/App.tsx`, `src/components/LibraryFolders.tsx`, `src/components/PhotoGrid.tsx`, `src/lib/tauri/schemas.ts`, `src/lib/thumbState.ts`, `src/lib/thumbState.test.mjs`, and `reports/REPORT-2A.md`). No new crate, npm package, migration, or Tauri capability was added; `Cargo.toml`, `Cargo.lock`, `package.json`, `pnpm-lock.yaml`, `tauri.conf.json`, `capabilities/`, `ci.yml`, `deny.toml`, `AGENTS.md`, and `IMPLEMENTATION_SPEC.md` are untouched.

| Claim | Source / Evidence |
|---|---|
| Final Round 3 code commit is `f3515be` (preceded by `4f1e59e`) on `task/2A` | `git show --stat 4f1e59e` & `git show --stat f3515be` |
| CI run `46824015512` passed `cargo deny` (43s), `macos-arm64` (6m1s: 240 Rust, 20 frontend, smoke `heic_decode_verified == true`), `windows-x64` (8m55s: 237 Rust, 20 frontend, smoke `heic_decode_verified: True`) | `gh run list --branch task/2A --limit 6` & `gh run view --log --job=143264483108` / `143264482780` |
| Local `pnpm verify` passed on `f3515be` (240 Rust, 5 ExifTool, 20 frontend, fmt, clippy, tsc, eslint, vite build, AGENTS 7439 chars) | `reports/logs/verify-2026-12-02.txt:279, 441-446` |
| `cargo deny check bans licenses sources` passed locally (`bans ok, licenses ok, sources ok`) and full `cargo deny` passed in CI | `cargo deny --manifest-path src-tauri/Cargo.toml check bans licenses sources` + CI job `143264483291` |
| `AssetListItemDto` / `AssetListItemSchema` includes `rootId` with no paths exposed | [catalog.rs:53-61, 767-791](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/commands/catalog.rs#L53-L61), [assets.rs:25-35](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/database/assets.rs#L25-L35), [schemas.ts:168-177](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/lib/tauri/schemas.ts#L168-L177) |
| R9a probe test failed on pre-fix `thumbState.ts` (`true !== false`), then all 7 `thumbState.test.mjs` tests pass (R9a, R9b, R9c) | `node --test src/lib/thumbState.test.mjs` outputs pasted in R9 §3; [thumbState.ts:17-193](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/lib/thumbState.ts#L17-L193) |
| Live root polling updates `PhotoGrid` availability without scan or resetting `scrollTop` | [LibraryFolders.tsx:58-100](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/components/LibraryFolders.tsx#L58-L100), [App.tsx:18, 91-101](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/App.tsx#L91-L101), [PhotoGrid.tsx:190-197](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/components/PhotoGrid.tsx#L190-L197) |
| Viewer focus restoration waits for `viewerOpen === false` and `!closest("[inert]")`, scrolls off-screen row into view, and applies `.pg-restored-focus:focus` | [PhotoGrid.tsx:45-51, 267-335, 586-596](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src/components/PhotoGrid.tsx#L267-L335) (from source; interactive check is owner's) |
| Vanishing original / non-Active root re-check prevents false `error` marking | [derivatives.rs:453-478, 1485-1507](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L453-L478), [vips.rs:274-323](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/vips.rs#L274-L323) |
| Startup HEIC probe & `decoder_signature` resets `error` rows once on change/missing and ignores `Unknown` | [database/mod.rs:82-131](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/database/mod.rs#L82-L131), [derivatives.rs:524-680, 1530-1755](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L524-L680), [lib.rs:236-254](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/lib.rs#L236-L254) |
| Waiterless queued generations drop before disk/libvips while running generations finish; 30/30 loop passes on Mac | [derivatives.rs:389-430, 1817-1903](file:///Users/narayanwaraich/Desktop/Projects/photos-manager/src-tauri/src/image_pipeline/derivatives.rs#L389-L430) + 30/30 loop (`QUEUED_DROP_30_OF_30_PASS`) |
| Mutations M1, M3, M6, M7, M8, M9 each fail their targeted test on `f3515be` and were reverted cleanly | Raw failing `cargo test` outputs pasted in R13; `git status --short` empty |
| Zero production `unwrap`/`expect`/`panic!` across `src-tauri/src`; boundary & path greps clean | Mechanical greps above (`TOTAL_PROD_HITS: 0`) |
| Owner's Windows laptop Round 3 `pnpm verify` (with `REQUIRE_HEIC=1`), 30/30 `queued_generation_with_no_waiter_is_dropped`, and manual checks (1)–(5) on Mac & Windows are not run by agent | Pending owner runs |
