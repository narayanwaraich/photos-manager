# REPORT-2A: Lock probe, thumbnails on demand, the asset protocol, the first grid and viewer

**Branch:** `task/2A` · **Date:** 2026-11-30  
**Final code commit:** `a10b52e` (commit immediately preceding this report commit on `task/2A`)  
**Last green CI run:** [`46347842140`](https://github.com/narayanwaraich/photos-manager/actions/runs/46347842140) on `a10b52e` (all 3 jobs passed)  
**Effort (owner-reported):** high  
**OS tested:** macOS arm64 (local `pnpm verify`, `cargo deny`, benchmarks, 100k scale & concurrency tests; CI tests, unsigned `.app` packaging, smoke test) and Windows x64 (CI tests, `.exe` installer packaging, smoke test; Part 0 locked-file probe run on owner's Windows laptop `10.0.26300.10075`). **Not tested:** interactive `pnpm tauri dev` UI walkthroughs (1)–(6) on macOS or Windows; 12–24 MP real-photo thumbnail benchmarks on Windows laptop.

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
