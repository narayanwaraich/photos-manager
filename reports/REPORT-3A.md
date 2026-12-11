# REPORT-3A: Metadata ingestion, search and filters, favourites, tags and albums, thumbnail pre-generation

**Branch:** `task/3A` · **Date:** 2026-12-11  
**Final code commit:** _(in progress)_  
**Report commit:** _(in progress)_  
**Last green CI run:** _(in progress)_  
**Effort (owner-reported):** high  

**Commit line counts (`git show --stat`):**
- _(Recorded after each commit)_

**OS actually tested & attribution:**
- **Agent (macOS arm64):** _(Updated as commits complete)_
- **GitHub Actions CI:** _(Updated as commits complete)_
- **Not tested (owner's):** _(Updated as commits complete)_

---

## 1. Summary & Pre-Implementation Plan (written before code)

### 1.1 Implementation Order & Size Estimate

Per `tasks/TASK-3A-metadata-search-tags-pregen-41.md` (D56, D57–D64), this task executes in order **0 → A → B → C1 → C2 → D**, with each commit passing `pnpm verify`, pushed, and green in GitHub Actions CI on both `macos-arm64` and `windows-x64` (plus `cargo deny`) before the next commit begins:

| Commit | Theme | Scope | Estimated lines | Actual status & `git show --stat` |
|---|---|---|---|---|
| **0** | **Part 0: Safety baseline & hygiene** | Originals-untouched byte/mtime/listing test `T0` (`originals_are_never_modified_by_scan_derivatives_or_raw_preview` + reusable helper), risk 106 `#[cfg(target_os = "macos")]` on `parse_size_token_to_bytes`, measure `cargo clippy --all-targets -- -D warnings` (do not add to `verify.mjs` if > ~40 changed lines) | ~300 lines | _(in progress)_ |
| **1** | **A: Metadata ingestion** | Migration 9 (`asset_metadata`, `asset_metadata_dump`), batch ExifTool with position matching & bisection, environmental failure handling (`exiftool_unavailable`), catalogue-backed keyset queue, hand-written civil/filename date & signed GPS & exposure & caption normalisers, 256 KB dump cap, `JobKind::Metadata`, pure background scheduler, `background_work_enabled`, `get_background_status`, `get_asset_details`, `BackgroundStatus.tsx`, `metadata_sample_probe`, extend `T0` | ~2,800 lines | _(pending)_ |
| **2** | **B: Search and filters** | Migration 10 (`assets_fts`), `refresh_search_row` + background startup reconcile, fixed-fragment `AssetQuery` builder (`list_assets` / `count_assets`), two plan families (`walk` vs `index-driven`), `list_filter_options`, `SearchBar.tsx`, `filterChips.ts`, honesty banner, `bench_search_shapes` (S1–S10) + `remove_root_with_search_rows_at_62k` | ~2,600 lines | _(pending)_ |
| **3** | **C1: Favourites, tags, multi-select, badges** | Migration 11 (`tags`, `asset_tags`), `set_favourite`, tag CRUD & assign/unassign/counts (2,000 id cap), `get_tile_decorations`, `list_asset_ids_in_range`, `AssetQuery.tagIds` (AND) + S11–S13, pure `selection.ts` (5,000 cap), selection bar & tag picker & `F` shortcut, tile star & tag badges, `emoji.ts`, `tagColors.ts`, scale & move tests | ~2,400 lines | _(pending)_ |
| **4** | **C2: Albums & left column** | Migration 12 (`albums`, `album_assets`), album CRUD & membership commands, `AssetQuery.albumId` + S14, `LeftColumn.tsx` (`FolderTree`, `TagsSection`, `AlbumsSection`, pinned `DetailsPanel`), viewer full curated overlay, `detailsPanel.ts` | ~1,600 lines | _(pending)_ |
| **5** | **D: Thumbnail pre-generation** | Lowest-priority FIFO `Background` queue tier (max 2 workers, never dropped by wanted set, upgraded on foreground hit), chunks of 200 (backlog < 200), 80% cache cap stop (no eviction), scheduler integration after metadata, `bench_pregen_bytes_per_thumbnail`, status UI updates, extend `T0` | ~1,200 lines | _(pending)_ |
| **Total** | | | **~10,900 lines** | _(within ~12,000-line limit)_ |

---

## 2. Acceptance criteria
| Criterion | Result (met / partly / not met / not tested) | Evidence (command + output, or file) |
|---|---|---|

## 3. Files changed
_(Updated as commits complete)_

## 4. Dependencies
| Name | Exact version | Source verified at | License | Added by this task? |
|---|---|---|---|---|
| None added | — | — | — | No |

## 5. Commands run
_(Updated as commits complete)_

## 6. Decisions made
_(Updated as commits complete)_

## 7. Deviations from the task, spec or amendments
_(Updated as commits complete)_

## 8. Known gaps and risks
_(Updated as commits complete)_

## 9. Questions for the human / orchestrator
_(Updated if needed)_

## Concepts used (for the owner, a React developer learning Rust and Git)
_(Updated at completion, max 5 items)_
