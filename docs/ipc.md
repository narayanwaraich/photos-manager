# IPC Architecture & Command Authoring Guide

## 1. Decision D4: Fallback Taken (Hand-Written DTOs + Zod)

Per Decision D4 (spec §3.5) and TASK-1B, code generation via `tauri-specta` (2.0.0-rc.29) was evaluated first behind a small proof. The proof gate failed on two criteria:
1. Under `ErrorHandlingMode::Throw`, the error path is completely omitted from the generated TypeScript signatures (commands return `Promise<T>` rather than a typed error union), violating Proof Gate (c).
2. Under `ErrorHandlingMode::Result`, `tauri-specta` injects a runtime assertion (`const _assertTypedErrorFollowsContract: <T, E>(result: Promise<T>) => Promise<any> = typedError;`) containing an explicit `any`, an unused variable, and an unused type parameter `E`. This violates the strict TypeScript rules (`noUnusedLocals`, `noUnusedParameters`) and triggers `@typescript-eslint/no-explicit-any`, failing Proof Gate (b) ("the generated file passes pnpm typecheck (strict) and pnpm lint unchanged").

As specified by D4, the project adopted the robust fallback:
- **Rust backend:** Explicit DTO structs derived with `serde::{Serialize, Deserialize}` in `src-tauri/src/commands/`.
- **Frontend boundary:** Runtime validation using Zod schemas in `src/lib/tauri/schemas.ts`, inferring TypeScript types directly from schemas.
- **Error synchronization:** Stable error codes defined in `src/lib/tauri/errorCodes.ts` verified bidirectionally by a Rust test (`test_error_codes_sync_with_typescript`).
- **Typed results:** Commands return a discriminated union `{ status: "ok"; data: T } | { status: "error"; error: IpcError }`, keeping error paths fully typed on the frontend without unhandled promise rejections.

---

## 2. How to Add a Command (in 6 Steps)

1. **Define Rust DTOs:** In `src-tauri/src/commands/`, define input/output structs with `#[derive(Debug, Serialize, Deserialize)]` and `#[serde(rename_all = "camelCase")]`.
2. **Write plain service logic:** Implement an `async fn` taking plain parameters (e.g., `&SqlitePool`) returning `Result<YourDto, IpcError>`, and write a unit test without Tauri runtime.
3. **Expose the Tauri command:** Wrap the plain function in a thin `#[tauri::command]` function that extracts managed state (e.g., `tauri::State<'_, SqlitePool>`) and delegates.
4. **Register in Tauri handler:** Add your command to `tauri::generate_handler![...]` in `src-tauri/src/lib.rs`.
5. **Define Zod schemas:** In `src/lib/tauri/schemas.ts`, create the Zod schema (matching camelCase names) and export the inferred TypeScript type (`z.infer<typeof ...>`).
6. **Wrap in frontend client:** In `src/lib/tauri/index.ts`, export a typed helper that invokes the command and parses the output via `YourSchema.safeParse()`.

---

## 3. Asynchronous Job Streaming via Tauri Channel (`start_scan`, `cancel_scan`)

Long-running operations (such as filesystem scanning) return immediately across the IPC boundary with a job identifier, streaming continuous progress updates back to the UI through a Tauri `Channel` (spec §11, §12.1, TASK-1E decision g).

### Commands & Signatures

1. **`start_scan(rootId: string, onEvent: Channel<ScanEvent>) -> Result<StartScanResult, IpcError>`**
   - Returns `{ jobId: string }` immediately once the `jobs` row is persisted.
   - Streams `ScanEvent` items to `onEvent`.
2. **`cancel_scan(jobId: string) -> Result<(), IpcError>`**
   - Signals cancellation to the running scan and transitions the job row to `cancelling`.
   - Returns `job_not_found` if the job is not running or unknown.

### Event Shape (`ScanEvent`)

Tagged discriminated union on the `kind` field:
- `started`: `{ kind: "started", jobId: string, rootId: string }`
- `progress`: `{ kind: "progress", jobId: string, foldersSeen: number, filesSeen: number, batches: number }`
- `finished`: `{ kind: "finished", jobId: string, outcome: "completed" | "cancelled", counts: ScanCounts, warningCount: number, warnings: ScanWarning[], elapsedMs: number, recorded: boolean }`
- `failed`: `{ kind: "failed", jobId: string, code: string, recorded: boolean }`

### Decision (g) & TASK-1F Invariants
1. **Ordering:** `started` is always delivered first.
2. **Exclusivity:** Exactly one of `finished` or `failed` is delivered last, and no event follows it.
3. **Throttling:** `progress` events are throttled to at most four updates per second (250 ms ticker over a `watch` channel, latest value wins).
4. **Database persistence:** Job progress is persisted to SQLite at most once per second.
5. **Decoupled survival:** Failed delivery over the channel (e.g., WebView window reloaded or closed) is ignored and never aborts or halts the background scanning job.
6. **Bounded warnings:** `warnings` in `finished` contains at most the first 100 root-relative warnings (`{ code, relPath }`), never absolute paths.
7. **Honest terminal recording (risk 63, decision k):** Both `finished` and `failed` carry `recorded: boolean`. The final `finalize_job` + `prune_finished_jobs` transaction retries once after 200 ms on any error. The active-job entry in `JobManager` is removed only after that final write attempt completes and before the terminal event is emitted. If the retry still fails, `recorded` is `false`: the catalogue batches already committed remain intact, while the `jobs` row remains `running` until the next app start-up reconciles it as `interrupted` ("did not finish").

---

## 4. Root Availability & Relocation (`relocate_root`)

### Command Signature

- **`relocate_root(rootId: string) -> Result<RelocateRootResult, IpcError>`**
  - Runs the native folder dialog in Rust under `DialogGuard` (no path ever crosses from the WebView).
  - Returns `{ outcome: "cancelled" }` when the dialog is dismissed, or `{ outcome: "relocated", root: RootSummary }` when re-attached.
  - Enforces: root exists (`not_found`), stored status is `Offline` (`root_not_offline`), no scan active (`root_busy`), valid non-protected non-overlapping path (`root_path_invalid`, `root_not_unicode`, `root_protected`, `root_overlaps`), matching non-NULL volume identity (`relocate_volume_mismatch`), and content spot check of up to 30 `present`/`inaccessible` file rows (`relocate_content_mismatch`).
  - **Known limit:** Roots on volumes without an `fs_uuid` (for example some network shares) cannot be relocated in Phase 1. Two Windows volumes without GUIDs that share the same 8-hex volume serial cannot be distinguished by the availability volume guard.

### Pre-flight Availability & Walk Limit (decision e, risk 54)

- `list_roots` (2 s timeout) and `start_scan` / `scan_root` pre-flight (5 s timeout) run `is_dir()` and `describe_volume()` on a blocking thread with per-root in-flight deduplication (`ActiveReachableChecks`).
- **Known limit:** Once the directory walk inside `scan_root` starts, a single blocking filesystem call on a dead network share still cannot be cancelled until the OS call returns (risk 54).

### Additional Error Codes (TASK-1F)

- `root_offline`: Root is unreachable or check timed out / in flight at scan start.
- `root_volume_changed`: Root path resolves to a different volume `fs_uuid` than stored.
- `root_not_offline`: `relocate_root` called on a root whose stored status is not `Offline`.
- `relocate_volume_mismatch`: Relocate target has a different or missing `fs_uuid`.
- `relocate_content_mismatch`: Fewer than half of the sampled file rows exist under the relocate target.
- `volume_case_changed`: Reused volume changed case sensitivity while roots on that volume already hold file rows.
- `main_window_not_found`: Startup window `"main"` could not be found or shown.

---

## 5. Filesystem Watcher Hints & Automatic Scanning (`get_auto_scan`, `set_auto_scan`)

### New `RootSummary` & `LastJobSummary` Fields (TASK-1G, D35)

- `RootSummary` includes:
  - `changesDetected: boolean`: In-memory hint set after debounced filesystem events (2 s quiet period, 30 s maximum wait) and cleared when a scan starts on that root. Watcher events never modify any catalogue row (`files`, `folders`, `library_roots`, `jobs`).
  - `watching: "on" | "off" | "degraded"`: Live watcher state. Watcher start failures never fail `add_root` or app startup and surface as `"off"` with a fixed reason message; runtime watcher errors mark changes detected and surface as `"degraded"`.
- `LastJobSummary` includes `trigger: "manual" | "auto"` (read from `jobs.payload_json`).

### Settings Commands

- `get_auto_scan() -> Result<bool, IpcError>`: Reads `auto_scan` from `app_settings` (defaults to `false` when unset).
- `set_auto_scan(enabled: bool) -> Result<bool, IpcError>`: Persists `auto_scan` in `app_settings`.

### UI Refresh & Honest Limits

- **UI refresh (decision q):** `LibraryFolders` polls `list_roots` every 5 s while visible (2 s while a scan is active) and pauses polling via `document.visibilityState` / `visibilitychange` whenever the window is hidden or in the background, requiring no extra Tauri capabilities.
- **Watcher limits (decision r):** Filesystem watching is best effort. Network shares, cloud/iCloud-managed folders, Windows event buffer overflows, and macOS FSEvents event coalescing can miss or collapse events. A manual **Scan** always works, and when `auto_scan` is enabled the 24-hour reconciliation scan acts as the safety net for lost events. The directory walk stage on a dead network share remains uncancellable once inside a blocking OS call (risk 54).

---

## 6. On-Demand Derivatives, Custom Protocol & Catalogue Listing (TASK-2A)

### Catalogue Commands (`src-tauri/src/commands/catalog.rs`)

1. **`count_assets(filter: { rootId?: string, folderId?: string }) -> Result<number, IpcError>`**
   - Returns the exact visible asset count matching `filter` using the same visibility predicate as `list_assets`. If both `folderId` and `rootId` are set, `folderId` wins (recursive subtree of non-missing folders under active/offline roots). Invalid IDs return `invalid_request`; an unknown or missing `folderId` returns `0`.

2. **`list_assets(request: { rootId?: string, folderId?: string, cursor?: string, offset?: number, limit?: number }) -> Result<ListAssetsResponse, IpcError>`**
   - Default `limit`: 200; hard maximum: 1000 (values outside `1..=1000` are clamped, not rejected). `cursor` and `offset` are mutually exclusive (`invalid_request`).
   - Ordered by `(files.modified_at_ms DESC, files.id DESC)` over assets with `status IN ('present', 'error')`, primary file `status != 'missing'`, and root `status != 'removed'`. If `folderId` is set, filters recursively to that folder's non-missing subtree using `DirectFolder` (`idx_files_folder_mtime`), `SmallSubtree` (`subtree -> idx_files_folder_mtime`, `<= 2000` files), or `HugeSubtree` (`idx_files_mtime` filtered by `subtree`). `folderId` wins over `rootId`.
   - Offline roots' assets remain listed with `available: false` (spec §14.2).
   - `cursor` is an opaque token (`c1_<hex>`) never constructed by the frontend; an unparseable cursor returns `invalid_cursor`.
   - Item DTO: `{ assetId, rootId, name, format, available, hasError, version }` (`version` is `files.modified_at_ms` used only for `?v=`). Zero filesystem paths cross IPC.

3. **`get_asset(assetId: string) -> Result<AssetDetail, IpcError>`**
   - Returns `{ assetId, name, format, sizeBytes, modifiedAtMs, rootName, available, hasError, version }`, or `not_found`. Zero filesystem paths cross IPC.

4. **`list_folders(rootId: string) -> Result<FolderTreeNode[], IpcError>`**
   - Returns all non-missing folders (excluding the root row itself) for `rootId`, ordered by `parent_id NULLS FIRST, name COLLATE NOCASE, id`, with `{ folderId, parentId, name, assetCount, subtreeCount }`. Root-level top folders have `parentId: null`. Zero filesystem paths cross IPC.

### On-Demand Derivative Serving (`asset-thumb` Protocol)

- **URL shapes:**
  - macOS / WKWebView: `asset-thumb://localhost/<asset_id>/<kind>[?v=<version>]`
  - Windows / WebView2: `http://asset-thumb.localhost/<asset_id>/<kind>[?v=<version>]`
  - `asset_id` must parse as a canonical UUID; `kind` must be `thumb_grid` (256 px, WebP q80) or `preview` (2048 px, WebP q85). Query string `?v=` is ignored by the server (WebView cache-busting only).
  - Malformed methods/URLs return `400` or `404` with an empty body before touching the database or filesystem.
- **Freshness & Cache Path:**
  - Files are stored under `app_cache_dir()/derivatives/<kind>/<first2>/<asset_id>.webp` (`cache_relative_path` uses `/` on both OSes).
  - `source_fingerprint` format: `<size_bytes>:<modified_at_ms>:<file_identity or "-">`.
  - `processor_version`: `1`. Mismatched fingerprint/version or missing cache file triggers regeneration.
- **Failures, Limits & Concurrency:**
  - Unreadable original / non-Active root returns `404` with empty body and never marks `assets.status = 'error'`. Fresh cached derivatives continue to serve when a root is offline.
  - Decode failure on a readable file sets `assets.status = 'error'`, returns `404`, and is not retried until a scan observes a changed fingerprint (which resets status to `present`).
  - Images exceeding 200 megapixels are refused via header-only inspection before pixel decoding.
  - Process-wide limit of 4 parallel worker slots (`GENERATION_CONCURRENCY_LIMIT = 4`, chosen by A2(k) benchmark on 2–6 MB JPEGs: V1 narrow error-clear mutex gave +68.5% at 2 workers over V0, and 4 workers reached 133.89/s vs 74.48/s at 2 workers) with a 30 s per-generation timeout (`503` without marking `error`; worker slot stays held until the blocking libvips call finishes because a blocking libvips call cannot be killed).
  - Concurrent requests for the same `(asset_id, kind)` share one detached generation; aborting a WebView request does not cancel the generation.
  - **Priority queue & wanted-set drops (TASK-2B A2 f–j):**
    - `set_wanted_thumbnails({ seq, ids }) -> Result<(), IpcError>`: accepts up to 600 UUID asset IDs in display priority order (visible rows first, then nearest overscan rows) and an increasing `seq`. Non-increasing `seq` calls are ignored with `Ok(())`; invalid UUIDs or `> 600` IDs return `invalid_request` and store nothing. Pure in-memory state; returns immediately.
    - `get_thumbnail_stats() -> Result<ThumbnailStats, IpcError>`: returns numeric queue counters (`requested`, `started`, `completed`, `dropped`, `failed`, `queuedNow`, `queuedMax`); zero IDs or paths.
    - **Queue ordering:** (1) `preview` requests (newest first), (2) `thumb_grid` requests that arrived after the latest wanted set and are not in it yet (newest first), (3) `thumb_grid` requests in the latest wanted set by list position.
    - **Drops:** Unstarted `thumb_grid` generations that arrived before/at the latest wanted set and are absent from it are dropped immediately with `503 Service Unavailable` (never marked `error`, never cached). Started generations finish and are cached; `preview` requests are never dropped.

- **Cache size cap & LRU eviction (TASK-2B B n–r):**
  - `get_cache_info() -> Result<{ usedBytes, capBytes }, IpcError>` and `set_cache_cap({ capBytes }) -> Result<{ usedBytes, capBytes }, IpcError>`.
  - Decimal units: default cap `5_000_000_000` (5 GB); accepted range `20_000_000..=1_000_000_000_000` (out-of-range returns `size_out_of_range`).
  - Last-use timestamps are batched in memory and flushed in one transaction at most every 30 s, before eviction, and on clean exit.
  - Eviction removes least recently used derivatives (`last_used_at_ms`, `id`) down to 90% of cap, skipping rows used in the last 60 s and keys in flight, deleting the file first and then the DB row (never touching paths outside `<cache_dir>/derivatives/`). Evicting a thumbnail of an on-screen tile simply causes it to be regenerated on the next request.

- **RAW Tier 1 embedded preview extraction (TASK-2B D u–z):**
  - RAW extensions (`dng`, `cr2`, `cr3`, `nef`, `arw`, `raf`, `orf`, `rw2`) extract an embedded JPEG preview via ExifTool (`-b -m`, paths via stdin `-@ -`, concurrency semaphore = 2) in order `JpgFromRaw` -> `PreviewImage` -> `OtherImage` (never `ThumbnailImage`), verified `>= 4096` bytes with `FF D8` JPEG header and `<= 64 MB`.
  - Cached internally under `derivatives/raw_preview/<first2>/<asset_id>.jpg` (`raw_preview` is never accepted or served by `asset-thumb` URLs, which return `404`), guarded per-asset so `thumb_grid` and `preview` share one extraction and `raw_preview` participates in fingerprint freshness and LRU eviction.
  - Missing preview marks `assets.status = 'error'` and returns `404`; ExifTool timeouts or missing executable return `503` without marking `error`. Thumbnailing relies on the extracted JPEG preview's own EXIF orientation (`no_rotate: false`).

### Honest Limits (TASK-2A / TASK-2B A1–D)

- **No background pre-generation job:** Thumbnails are generated only when requested by the grid or viewer; there is still no background pre-generation job.
- **First view speed:** The first view of a large uncached folder generates visible tiles on demand; subsequent views serve directly from cache.
- **RAW scope:** Tier 1 RAW uses the embedded JPEG preview only (`NoPreview` fails with `error` + `404` without falling back to full demosaicing).

---

## 7. Background Metadata Ingestion & Details Commands (TASK-3A Theme A)

### Commands

1. **`get_background_work() -> Result<bool, IpcError>`** / **`set_background_work(enabled: bool) -> Result<bool, IpcError>`**
   - Reads and persists `background_work_enabled` (`app_settings`, default `true`). Turning it off stops any running background task at the next batch boundary.
2. **`get_background_status() -> Result<BackgroundStatusDto, IpcError>`**
   - Returns numeric counts only (`{ enabled, running: "none" | "metadata" | "thumbnails", metadata: { done, total }, thumbnails: { done, total, stoppedForSpace }, lastErrorCode? }`). Counts are cached when idle and tracked in memory while running (zero DB recounts during active work).
   - Updated via throttled (`<= 1/sec`) `"background-status-changed"` events and a visible-only `>= 5 s` fallback poll.
3. **`start_background_work() -> Result<(), IpcError>`**
   - Manual wake / "Try again" trigger clearing failed-root skips and `lastErrorCode`.
4. **`get_asset_details(assetId: string) -> Result<AssetDetailsDto, IpcError>`**
   - Returns curated normalized metadata, exposure, caption, fixed extraction status (`success | partial | failed | unsupported` + optional fixed `errorCode`), and coordinates (`latitude`/`longitude` only here and on `get_asset` detail DTO; never in `list_assets`, logs, or errors; zero paths, zero raw JSON dumps).

### Honest Limits (Theme A)

- **Triggers:** Metadata runs on startup (after the main window is shown), on a completed scan, and on manual "Try again" (`start_background_work`). A root coming back online is **not** a trigger (it runs at the next scan or startup).
- **Fallback dates (D58, risk 113):** `dateTakenMs` stores wall-clock time as UTC; when falling back to `file_mtime`, the file modification instant sits in the same column (`dateTakenSource = "file_mtime"`).

---

## 8. Search & Filters Commands (TASK-3A Theme B)

1. **`count_assets({ rootId?, folderId?, filters?: AssetQuery })`** / **`list_assets({ rootId?, folderId?, filters?: AssetQuery, cursor?, offset?, limit? })`**
   - Extended with optional structured `filters` (`text`, `dateFrom`, `dateTo`, `sizeMin`, `sizeMax`, `minWidth`, `minHeight`, `orientation`, `camera`, `lens`, `hasLocation`, `favouriteOnly`). Legacy callers without `filters` remain unchanged.
   - `text` uses FTS5 `unicode61 remove_diacritics 2` over filename, caption, camera/lens, and tags (words >= 2 chars, at most 8 words, quoted prefix `AND`).
   - Chooses between OrderWalk (`idx_files_mtime` / `idx_files_folder_mtime`) and IndexDrivenFts (`LIMIT 2001` probe <= 2,000 matches) automatically.
2. **`list_filter_options() -> Result<FilterOptionsDto, IpcError>`**
   - Returns up to 200 distinct camera models and lens models ordered by visible asset count descending (`cameras`, `lenses`).
