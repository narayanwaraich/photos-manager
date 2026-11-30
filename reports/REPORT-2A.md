# REPORT-2A: Lock probe, thumbnails on demand, the asset protocol, the first grid and viewer

**Branch:** `task/2A` · **Date:** 2026-11-30
**Effort (owner-reported):** high

## 1. Summary & Part A: Pre-Implementation Audit (written before code)

*(Pending implementation — Part A written before editing code.)*

### 1.1 Implementation Order & Size Estimate

Per TASK-2A, this task will be built as three code commits in the order **Part 0 → Theme A → Theme B**, running `pnpm verify` and pushing each commit before starting the next.

| Part | Scope | Estimated changed lines (excl. lockfiles & report) |
|---|---|---|
| **Part 0** | Windows-only `#[cfg(windows)]` locked-file scan probe (`scanner/tests.rs`), evidence-gated fix in `database/scan.rs` (only if proven), `node --test` frontend tests step in `scripts/verify.mjs` (`scanText.test.mjs`), manual scan finish time in `scanText.ts` / `LibraryFolders.tsx` / `scanText.test.mjs` | ~220–280 lines |
| **Theme A** | Migration 6 (`derivatives` + `idx_files_mtime`), `ImageProcessor` quality/header-dimensions/atomic write + 200 MP cap (`image_pipeline/`), on-demand `DerivativeService` with in-flight deduplication and 2-permit semaphore + 30 s timeout, async `asset-thumb` protocol handler (`lib.rs`), `list_assets` / `get_asset` commands (`commands/catalog.rs`, `database/assets.rs`), error codes & Zod schemas, 100k-asset scale + `EXPLAIN QUERY PLAN` test, `docs/ipc.md` | ~2,200–2,800 lines |
| **Theme B** | Pure `gridLayout.ts` + `gridLayout.test.mjs`, `thumbUrl` helper + `thumbUrl.test.mjs`, `PhotoGrid.tsx` (160 px square tiles, 8 px gap, manual windowing, root selector, keyset paging, designed states, full-window `role="dialog"` viewer with keyboard navigation & focus management), `App.tsx` spike removal, `scripts/verify.mjs` explicit test paths, `docs/ipc.md` honest limits | ~800–1,100 lines |
| **Total** | Part 0 + Theme A + Theme B | ~3,220–4,180 lines (under the ~6,000-line limit) |

### 1.2 What was found (keep, change, add, and why)

- **Part 0:**
  - `src-tauri/src/scanner/walk.rs` (`file_identity`) calls `platform::windows::file_identity_windows`, which opens with `.read(true).share_mode(7)` and returns `None` on failure; `src-tauri/src/database/scan.rs` (`identity_matches`) maps `(None, Some(_))` and `(Some(_), None)` to `false`. Add a Windows-only probe in `scanner/tests.rs` first to record the four scan outcome lines and `files.file_identity` under an exclusive lock; only modify `database/scan.rs` if the evidence proves identity failure is the cause.
  - `scripts/verify.mjs` does not currently run `src/lib/*.test.mjs`; add one `node --test` step with explicit file paths (`src/lib/scanText.test.mjs`, later adding `src/lib/gridLayout.test.mjs` and `src/lib/tauri/thumbUrl.test.mjs`).
  - `src/lib/scanText.ts` (`formatCompletedSummary`) and `src/components/LibraryFolders.tsx`: extend `formatCompletedSummary` to accept an optional `finishedAtMs` and format `"Scan completed at HH:MM:SS: ..."` through `formatLocalTime24` while keeping automatic scan wording unchanged.
- **Theme A:**
  - `src-tauri/migrations/`: add migration 6 with `derivatives` (spec §5.2) and `idx_files_mtime ON files(modified_at_ms DESC, id DESC)` (per owner-approved Q2 so `EXPLAIN QUERY PLAN` orders via index without a temporary B-tree). Update the two migration-count `5` assertions in `database/mod.rs` and `commands/app_info.rs` to `6`.
  - `src-tauri/src/image_pipeline/`: keep `VIPS_OP_MUTEX`; extend `ImageProcessor` with thumbnail quality (`80` for `thumb_grid` 256 px, `85` for `preview` 2048 px) and header-only dimension reading (`> 200_000_000` pixels refused before decoding); implement atomic write (temp `.webp` in cache dir, `sync_all`, `fs::rename`, temp cleanup on failure, `#[cfg(test)]` hook).
  - `src-tauri/src/image_pipeline/` + `src-tauri/src/database/derivatives.rs`: on-demand `DerivativeService` with `app_cache_dir()/derivatives/<kind>/<first2>/<asset_id>.webp`, fingerprint `<size_bytes>:<modified_at_ms>:<file_identity or "-">` + `PROCESSOR_VERSION = 1`, in-flight deduplication map keyed by `(AssetId, DerivativeKind)` decoupled from requester cancellation, process-wide 2-permit semaphore + `spawn_blocking` + 30 s timeout (`503` without marking asset), and `assets.status = 'error'` on readable decode failure (`process_file_entry` in `database/scan.rs` already resets `assets.status = 'present'` on fingerprint change).
  - `src-tauri/src/lib.rs`: replace the Phase 0 spike handler and delete `get_fixtures_dir`; register `register_asynchronous_uri_scheme_protocol("asset-thumb", ...)` validating UUIDv7/UUID `asset_id` and `thumb_grid | preview` before touching DB or disk, ignoring `?v=`, returning exact headers and empty body on errors.
  - `src-tauri/src/commands/catalog.rs` + `database/assets.rs` + `commands/error.rs` + `src/lib/tauri/` + `docs/ipc.md`: `list_assets` (default 200, clamped `1..=1000`, keyset `(files.modified_at_ms DESC, files.id DESC)`, opaque cursor, `invalid_cursor` error code, no paths in DTO) and `get_asset` (viewer info DTO, no paths).
- **Theme B:**
  - `src/lib/gridLayout.ts` + `src/lib/gridLayout.test.mjs`: pure `computeVisibleRange` and `columnsFor` tested with `node:test`.
  - `src/lib/tauri/`: `thumbUrl(assetId, kind, version, platform)` + `thumbUrl.test.mjs`, `listAssets`, `getAsset`, Zod schemas.
  - `src/components/PhotoGrid.tsx` + `src/App.tsx`: remove spike panel, render `PhotoGrid` under `LibraryFolders` with manual windowing, fixed 160 px square tiles with 8 px gap, root filter, keyset paging on scroll, all designed empty/loading/offline/error states, keyboard-accessible tile buttons, and accessible `role="dialog"` viewer (`preview`, Esc, Left/Right, focus restore).

### 1.3 Owner Questions & Answers (verbatim)

1. **Q1:** "Part 0 (a) expects Windows CI to run the locked-file probe test with --nocapture, but ci.yml runs pnpm verify and scripts/verify.mjs runs cargo test without --nocapture (so passing tests print nothing in CI, and both ci.yml and extra edits to verify.mjs are currently out of scope). How should we capture the four Windows outcome lines?"
   **Answer:** `(Recommended) Push the Part 0 (a) probe test first, and you run it with -- --nocapture on your Windows laptop and paste the four lines here before I decide Part 0 (b)`
2. **Q2:** "In Theme A (m)/(n), SQLite cannot satisfy ORDER BY files.modified_at_ms DESC, assets.id DESC with an index because the columns come from two different tables (EXPLAIN QUERY PLAN always shows USE TEMP B-TREE FOR ORDER BY). Since files and assets are 1:1 in v1 and the cursor is opaque, may I order by (files.modified_at_ms DESC, files.id DESC) with an index on files(modified_at_ms DESC, id DESC)?"
   **Answer:** `(Recommended) Yes — order by (files.modified_at_ms DESC, files.id DESC) with idx_files_mtime so EXPLAIN QUERY PLAN uses the index with no temp B-tree`
