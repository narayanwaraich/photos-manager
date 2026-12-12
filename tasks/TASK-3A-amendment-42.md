# TASK-3A amendment 42 (round 2 on `task/3A`)

**Status (added 2026-12-12 at sync-42):** executed by the agent as `0c0f011` (code), `bb47839` and `171045b` (report, `[skip ci]`); accepted in `reports/REVIEW-3A-42.md`. The text below is what the agent was given (pasted into its prompt; this file was not in the repo then). **Known gap in this text (mine):** the review's F4 also named the `...` and `<TMP>` placeholders in the pasted ExifTool output; item 2 below did not list them, so they stayed.

**Branch:** `task/3A`, from `8349fb8`. **Effort:** high (owner reports it). **Size limit:** 60 changed lines in total, excluding the report. Do not start C1, C2 or D.

## 1. Code: no ExifTool stderr text in a log line (review F2)
`src-tauri/src/metadata/mod.rs`, the `eprintln!` in the single-file path that prints `err_preview` (line 449 at `8349fb8`). Replace it so that only the byte length of stderr and the exit code are printed (same style as the item-error line). Add one test that runs the adapter against the fake ExifTool script used by the existing tests, with a stderr text that contains a unique token, and asserts that the token is not in the captured log output **or** (if capturing is not possible) prove it by a grep and say so. Show a mutation: restore the old line, the test or grep fails, revert.
Then paste raw: `rg -n "tracing::|log::|println!|eprintln!" src-tauri/src/metadata src-tauri/src/jobs` and label every hit test or production.

## 2. Report corrections only (review F3, F4)
In `reports/REPORT-3A.md`:
- Replace the section 7 line "Five deliberate spec deviations" with the task's real five (D58 date convention; split `asset_metadata` and `asset_metadata_dump`; no `folder_path` in `assets_fts`; tags and albums columns: not reached; left panel: not reached). Remove "C++ FFI", "on-demand metadata status" and "Assets.is_favorite reuse" unless you can point to a commit that did it.
- Paste `gh run list --branch task/3A --limit 12` raw with full ids and no `...`.
- Name the report commit and the new code commit in the header from `git log`.
- Remove references to files only the sandbox has. Remove the sentence about `pm-raw-sample` not existing (not given to you; say "not run on DNG copies by the agent; the owner ran the probe.").
- Say in section 6 that the claim "Zero paths logged" is replaced by the new grep output.
- Do not change any other result sentence.

## 3. Gate
`pnpm verify` green, `git status --short` empty, CI green on both OSes (`gh run list` raw, no `...`), then stop.

## Stop conditions
Any change over 60 lines, any change outside `metadata/mod.rs` and its tests, the report and `docs/`: stop and ask.
