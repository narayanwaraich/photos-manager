# REVIEW-2A (round 2), sync-32, written 2026-12-01

**Verdict: FIX (small): round 3, five items R9 to R13.** R1 to R8 are done and, where I could check them, correct: the HEIC test is honest, the grid retries failed tiles (in the cases the agent tested), the six mutations were re-run on the final commit, and the report's evidence is checkable. The owner's manual checks then found what the first list could not see: the grid never learns that a folder went offline or came back, the viewer does not give focus back to the tile on either machine, and a fast scroll through a huge root leaves tiles blank while the backend works through tiles that are long gone. One of these (R9) is a defect in the agent's R2 fix that its own tests do not reach. D46 also has to be settled **before** 2B, because 2B's background pre-generation job would mark every HEIC `error` on any machine without an HEVC decoder.

Branch `task/2A`. Code `66b5373` (round 2, 5 files, 305 changed lines: `PhotoGrid.tsx` 48, `thumbState.ts` 140, `thumbState.test.mjs` 75, `vips.rs` 41, `verify.mjs` 1); report `25d3537`. CI run `46557324037` on `66b5373`: success on all three jobs (the report's id and `gh` output; I did not run `gh`).

```
Verdict: FIX (small), round 3: R9 to R13
Scope: ok
Evidence: ok for R1 to R8 (two small slips, F6); manual checks: Mac C5 not seen (F7)
Safety invariants: ok (my own greps: no production unwrap/expect/panic; no plugin-fs/shell/sql; no change to Cargo files, deny.toml, tauri.conf.json, capabilities, CI or package files between a10b52e and 66b5373)
Fixes required (numbered, minimal): R9 to R13 below
Decisions needed from owner: none blocking. D46 and D47 are written out below and stand unless you veto them.
Status updates: STATUS-32 (2A round 2, D46 text, D47, risks 81 to 84 move, 85 to 87 new)
Next task: round 3 of 2A, then 2B (smaller, see section 6)
```

## What I read, ran, and did not

**Read (shallow clone of `task/2A` at `25d3537`):** the report's Round 2 section (lines 440 to 1248; I did not re-read the round-1 text), `vips.rs` (probe 620 to 691; `generate_derivative_atomic` 213 to 345), `derivatives.rs` (`get_or_generate`, `run_generation_task`, `parse_asset_thumb_request`), `thumbState.ts` and its tests, the `PhotoGrid.tsx` diff of round 2 plus its focus effect (about lines 245 to 263) and tile button, `LibraryFolders.tsx` (the poll, "Check again", the four `onLibraryChanged` calls), `App.tsx`, the task file items (j), (p) to (s) and the manual-check list, `docs/windows-validation.md` (libvips install steps).
**Ran:** `node --test src/lib/thumbState.test.mjs` (4 of 4 pass, Node v22.23.5); a 12-line probe of the unplug case (section 2, F2); my own greps (list above) and `wc -c AGENTS.md` (7,450 bytes). **Did not run:** `cargo test`, `pnpm tauri dev`, `gh`.
**From the owner's files:** laptop `verify-2A-round2.txt` (236 tests: 231 passed, 5 ignored; frontend 17 of 17), Mac `verify-2A-round2-mac.txt` (239 tests: 234 passed, 5 ignored; frontend 17 of 17), laptop `loop-concurrency-2A.txt` (30 passes: I counted 30 lines `test result: ok. 1 passed`), `vips-facts-2A.txt`, `heic-test-2A.txt`, the Mac round-1 verify, `Manual_Checks.rtf`, the 8 laptop screenshots and the 4 Mac TIFFs (all viewed). The counts agree with the CI numbers in the report (234 on macOS, 231 on Windows).
**Commits (from the terminal logs the owner sent afterwards):** Mac: round-2 verify, `pnpm tauri dev` and `gh run list` on `25d3537` (`git log` printed; `66b5373` is its parent and `25d3537` changes only `reports/REPORT-2A.md`, +825 lines, so the code is the same). Laptop: `vips-facts-2A.txt`, `heic-test-2A.txt` and the 30-run loop ran on `9f46d6b` (round-1 code plus sync-31 docs), then the branch was pulled to `25d3537` (fast-forward, the pull's file list shows the five round-2 code files) and `verify-2A-round2.txt` and the manual checks ran there. `git status --short` was empty after every run, on both machines. Consequences: `heic-test-2A.txt` is the **round-1** test failing (exit 101), not a round-2 result; the laptop loop tested round-1 code, which is still the code under test because `derivatives.rs` is unchanged in round 2 (`git diff --stat 9f46d6b 25d3537` lists six files, none of them `derivatives.rs`). No laptop run shows the round-2 HEIC test printing its `SKIPPED` line; NEXT_STEPS-32 Part B0b asks for it. The `gh run list` line for the laptop was not asked for and is not needed.

## 1. R1 to R8

| Item | Result | What I checked |
|---|---|---|
| R1 HEIC test | **Closed in code; laptop caveat (F1)** | `can_decode_heic_fixture` really decodes the fixture (not just `is_loader_supported`); `REQUIRE_HEIC=1` fails hard, unset prints `SKIPPED HEIC half` and still runs the JPEG half; both mutation outputs shown; CI sets `REQUIRE_HEIC=1` on both OSes (`ci.yml` lines 149, 487); the grep audit labels each hit test or production. Laptop `pnpm verify` is green. |
| R2 retry of failed tiles | **Done, with a gap (F2)** | Tests pass when I run them. Broken version failing 3 of 4 is shown. The gap is in what the tests do not cover. |
| R3 mutations | **Closed** | M2 is the task's own (drop the UUID check; the failure shown is `not-a-uuid` getting 503 instead of 400/404); M4 re-run on the final commit; all six on `66b5373`. |
| R4 report evidence | **Closed, two slips (F6)** | No `steps/NNN` paths; full run ids; header says who ran what; Claims table rows have a command or a `file:line`. |
| R5 behaviour under load | **Closed, matches source** | I read both claims in the code: `VIPS_OP_MUTEX` covers header read, thumbnail and WebP save; the permit is acquired before the 30 s clock starts. |
| R6 status table | **Closed** | Matches `run_generation_task`. The nine-failure breakdown (2 direct `IoFailed`, 7 masked as 404) adds up to 9; I did not re-read the old log. The table does not say that a read that fails *after* `File::open` succeeded is `DecodeFailed` (F3). |
| R7 D46 note | **Closed, but incomplete** | No code, as asked. Option 2 is a good base; it does not cover F3, and its signature needs a real decode probe because the stock and the pinned libvips both say `8.18.6`. |
| R8 scope | **Closed** | Round-2 code touched exactly the five files named; no Cargo, deny, capability, CI, package or migration change. |

## 2. Findings

### F1. The laptop's libvips has no HEVC decoder; "green" there does not mean HEIC works (owner action)

Certain, from `vips-facts-2A.txt`: `vips-8.18.6`, `libheif: true`, the DLLs that mention heif, de265, x265 or aom are `libaom.dll` and `libheif.dll` only, and a direct decode of the fixture ends with `heif: Error while loading plugin: Support for this compression format has not been built in (11.6003)`. So the laptop's `C:\vips` is a build without `libde265`. The pinned HEVC build is also `8.18.6` (`docs/windows-validation.md` lines 33 to 49), so **the version string cannot tell the two apart** (this matters for D46). `heic-test-2A.txt` (run on `9f46d6b`, so the round-1 test) shows the failure on exactly this cause (`heic orientation 6: DecodeFailed`, `vips.rs:659`); its tile warnings belong to the HEIC decode, which answers the round-1 question about interleaved lines.
After R1 the laptop's `pnpm verify` is green (231 passed, 5 ignored), but only because the HEIC half is skipped there; cargo hides the `SKIPPED` line of a passing test, so the log cannot show it (Part B0b of NEXT_STEPS-32 prints it with `--nocapture`). **What this means for you:** the laptop cannot show HEIC photos until the pinned libvips is installed (NEXT_STEPS Part B), and the laptop gate is a `pnpm verify` with `REQUIRE_HEIC=1`. Risk 82 has also happened: `c1-laptop` shows four red tiles at the top of `real` (the truncated JPEG and your three HEIC photos). From source, the HEIC ones are stored as `error` and stay so after the right libvips is installed, until R11 is in. Do **not** remove and re-add roots to repair them; R11(b) repairs them by itself and the first start after round 3 is its real-world test.

### F2. The grid never learns that a folder went offline or came back, and R2(a) cannot work without that (defect, from source plus a probe)

Certain from source: each item's `available` is the value `list_assets` returned when its page was fetched. `PhotoGrid` re-fetches only when `refreshSignal` changes (`App.tsx` `libraryRevision`) or the folder selector changes, and `libraryRevision` is bumped by `onLibraryChanged`, which is called in four places: add folder, remove folder, scan finished, relocate (`LibraryFolders.tsx` lines 177, 220, 321, 404). The 5 s poll and the "Check again" button (`onClick={() => void fetchRoots()}`, about line 700) update only the roots card.
What follows, and how it fits your screenshots (my reading, not proof):
1. `c52-laptop`: the card says "Not available", yet red "Cannot be displayed" rows sit above amber "Not available while the folder is offline" rows. The first page of 200 tiles keeps `available: true` from before the unplug (so a failed tile is red), the later page was fetched while the folder was offline (so it is amber).
2. R2(a) clears a failure when `item.available` turns from false to true. That value only changes after a re-fetch, and nothing re-fetches on reconnect. `c53-laptop` shows a scan at 13:36:07 between `c52` and `c53`; I think the scan, not "Check again", is what refreshed the tiles. NEXT_STEPS-31 told you to press "Check again" only; that instruction could not have worked (my mistake: I wrote it without reading `LibraryFolders.tsx`).
3. The rule also clears only failures recorded while the root already looked offline. A tile that fails in the seconds before the app notices (flag recorded as "available") stays failed after the folder returns while it is in the window. The single red tile left in `c53` fits this.
Probe (run on the current code; Node 22 runs the `.ts` import directly). It prints `true, true, true`; after the fix the last line must be `false`:

```js
import { recordTileFailure, reconcileTileFailures, isTileFailed } from "./src/lib/thumbState.ts";
const before = { assetId: "x", version: 1, available: true };   // root still looked available
const offline = { ...before, available: false };
const back = { ...before, available: true };
let failed = recordTileFailure({}, before);                     // tile fails right after the unplug
console.log(isTileFailed(failed, before));                      // true
failed = reconcileTileFailures(failed, [offline], 0, 0);
console.log(isTileFailed(failed, offline));                     // true
failed = reconcileTileFailures(failed, [back], 0, 0);           // folder is back, tile still in the window
console.log(isTileFailed(failed, back));                        // true = stuck "Cannot be displayed"
```

The agent's four tests pass `onlineItem` objects straight into the function, so they do not exercise the wiring or this case. Task text affected: (j), (q) (offline wording), manual check (5) "plug it back in: tiles load".

### F3. A read that is cut off after the file was opened is stored as a permanent `error` (from source, not seen happening)

`generate_derivative_atomic` separates "unreadable" from "decode failed" only by a `File::open` check at its top (`vips.rs` about lines 218 to 221). Any libvips failure after that is `DecodeFailed`, and `run_generation_task` then calls `mark_asset_error`. If the drive disappears while libvips is reading an original (effective concurrency is 1, so at most one asset is in flight), that asset is marked `error` and stays so until its fingerprint changes. I do not claim this happened in your test; F2 explains the stuck tile better. It matters because the app's main use is external drives, and because the agent's D46 options (reset on a changed capability) do not cover it: the capability did not change.

### F4. Focus does not come back to the tile (owner-reported on both machines; task (r) and (s))

The code tries: `PhotoGrid.tsx` about lines 245 to 263 calls `btn.focus()` for the last viewed tile in a single `requestAnimationFrame` right after `onViewerOpenChange(false)`. Both machines report no visible focus on the tile after closing (Mac: "no focus on the tile, before clicking or after closing"; laptop: "Focus back on the tile: no"; the laptop line then reads "There is focus outline, before or after clicking", which I read as "no outline", because his answer to the question is "no"). Two candidate causes, not told apart by anything I have: (i) `focus()` runs before the parent has removed `inert` from the background, so it does nothing; (ii) focus is there but `:focus-visible` draws no ring for a programmatic focus after a mouse click on the Close button. A cheap test for the owner: close the viewer with Esc, then press Enter; if the same photo opens again, focus was on the tile (cause ii). The task says focus returns to the tile **and** that tiles have a visible focus ring, so either cause is a miss.

### F5. Tiles can stay blank for seconds while the backend works through tiles that are gone (from source and the owner's C2)

R5 (the agent's note, which I checked in the code) says requests for scrolled-away tiles still run to completion, one at a time, in the order they arrived. Dragging the scrollbar through a 62,874-file root queues generations for hundreds of tiles you will never see; the tile you stop on waits behind them. Owner: laptop "Blank tile longer than 3 s: yes"; Mac "no", then "the bottom-most photos can take a long while before getting loaded". Task (2) says "no blank tiles that **never** fill", so the literal criterion holds. Task (p) said scrolled-away requests are cancelled (spec §7.1); only the WebView half of that is true. The 2B pre-generation job would compete for the same permits, so this should be settled first.

### F6. Report slips (minor, labelled, same class as before)

The 30-run loop and the `cargo deny` output are replaced by "... (30 iterations ...)" lines, and the `unwrap/expect/panic` grep is summarised (790 lines, "0 production hits") instead of pasted. I re-ran the production check myself and agree (0 hits). `pnpm verify` is condensed but labelled as round 1's review allowed. No invented output seen.

### F7. Evidence gaps on the owner's side (not blocking)

Mac C5 not seen (the drive is NTFS, read-only on the Mac); NEXT_STEPS-32 Part E gives a disk-image way to do it. The Mac memory figure (196 MB) leaves out the web-content process: your Activity Monitor screenshot shows `http://localhost:1420` at 141.8 MB at idle, next to `photos-manager` 89.3 MB, Graphics and Media 16.6 MB and Networking 8.3 MB (about 256 MB at idle with all four; the screenshot is idle, not the scroll moment). Laptop: group total 234.0 MB while loading and scrolling (`c21`), 76.6 MB idle (`c22`; you wrote 80 to 90 MB), with 85 to 88 % of the 8 GB in use by everything running.
From the `pnpm tauri dev` terminals: (1) the laptop ran `pnpm tauri dev` twice and each run ended with `[ELIFECYCLE] Command failed with exit code -1` (the second line is cut off in the paste); the Mac log shows nothing at the end. I cannot tell whether -1 is what Windows reports when the window is closed or Ctrl+C is pressed, or whether the app exited by itself; the owner is asked (question 1) and nothing in the screenshots shows a crash. (2) One truncated JPEG makes libvips print hundreds of repeated lines per decode on the laptop (`vips__file_open_read: unable to open file "" for reading`, `system error: Permission denied`, `profile_load`), four to six on the Mac; the three HEIC decode failures print `error in tile 0 x N` lines. That is console noise from damaged files, not a failure, but 2B's pre-generation over a library with many damaged files will be loud (risk 88). (3) Mac: `Nonstandard tile width 504, convert file` is a libvips warning for a tiled TIFF in the big root; harmless.
## 3. The owner's manual checks (task list (1) to (5))

| Check | Mac (08:00) | Laptop (11:40) | My reading |
|---|---|---|---|
| C1 add, scan, tiles | Upright; no first/second difference; HEIC shows a picture; under 1 s | Upright; first view slower; HEIC tiles "Cannot be displayed"; 1 to 2 s | Mac pass. Laptop pass except HEIC, which is F1 (expected). In `c1-mac` the first tile is the truncated file. |
| C2 scroll large root | Smooth; slow at the bottom of the list; memory see F7 | Smooth; blank over 3 s; 234 MB loading, 76.6 MB idle | Smooth on both. Blank tiles are F5. |
| C3 viewer | Opens; arrows; Esc; **focus not back** | Opens; arrows; Esc; **focus not back** | Fails the focus clause on both (F4). |
| C4 truncated JPEG | "Cannot be displayed"; others fine | Same, plus the 3 HEIC (F1) | Pass on both. |
| C5 unplug and replug | Not seen (NTFS) | Cached tiles stay; uncached say "Not available while the folder is offline"; nothing says deleted; after replug the tiles load, one stays red (`c53`) | Wording and "nothing says deleted" pass. Red tiles above amber ones and the stuck tile are F2. Recovery seems to have needed a scan. |

## 4. Fixes for round 3 (numbered, minimal)

R1 to R8 are closed and stay closed. **Allowed paths:** `src/components/PhotoGrid.tsx`, `src/lib/thumbState.ts` and its test, `src/components/LibraryFolders.tsx`, `src/App.tsx`, the DTO/schema files only if R9 needs a field (no path in any DTO), `src-tauri/src/image_pipeline/derivatives.rs`, `vips.rs`, `lib.rs`, the settings repository in `database/`, `scripts/verify.mjs` (to register new test files), `reports/REPORT-2A.md`. **No new crate, package, migration or capability.** If a clean fix seems to need one, stop and report.

**R9 (F2). The grid must know when a folder goes offline or comes back.** Outcome: within about 5 s of a folder's availability changing (the poll already knows) the grid shows the right text for its tiles and the failed tiles of that folder are tried again, **without a Scan and without losing the scroll position**. The decision logic is in pure functions in `thumbState.ts` with node tests. Required tests: (a) the probe above turned into a test, **shown failing on the current code first**, then passing; (b) the new availability logic; (c) failures in a folder that stays available are not cleared by another folder's recovery. Say in the report what each tile looks like in each state (loading, loaded, offline uncached, error, failed-then-retried). A DTO field such as `rootId` is allowed if it has a wire-format test.

**R10 (F4). Focus returns to the tile with a visible ring.** After closing the viewer by Esc **and** by the Close button, and also after moving with Previous/Next first (then to the last viewed tile, scrolled into view if the window has moved past it). Say from source why it failed before (cause i or ii); labelled "from source, not run" unless you can show it. The proof is the owner's manual check (3) on both machines.

**R11 (F3, and D46 below). Environment failures must not become permanent.**
(a) Before storing `error`, re-check the original: if it can no longer be opened or the root is no longer Active, treat it as `OriginalUnreadable` (no mark). Test `decode_failure_with_vanishing_original_does_not_mark_error` (a test processor that fails and makes the original vanish) plus a mutation M7 (remove the re-check) shown failing and reverted.
(b) A decoder signature in `app_settings` (no migration): the processor version plus a **real decode probe** of the bundled HEIC fixture (version strings cannot tell the stock libvips from the pinned one). At start, compare with the stored signature; if it differs, or none is stored, run `UPDATE assets SET status = 'present' WHERE status = 'error'` once, in one transaction, and store the new signature. **An unknown probe result (fixture not found, an error that is not a decode error) is never a change and never resets** (1F lesson). Tests: `error_rows_reset_when_decoder_signature_changes`, `error_rows_kept_when_signature_unchanged`, `missing_signature_resets_once`, `unknown_probe_result_changes_nothing`, plus a mutation M8 (skip the reset) shown failing and reverted. The probe runs off the UI thread and must not delay the window.

**R12 (F5, and D47 below). Do not decode tiles nobody is waiting for.** Outcome: a generation that has **not yet acquired its permit** and whose every requester has gone away is dropped without touching the disk or libvips; a generation already running finishes and is cached, as now (`aborted_requester_does_not_cancel_generation` stays green and unchanged). Test (gated with a channel, not a sleep) named exactly `queued_generation_with_no_waiter_is_dropped`: with the permits taken, N requests are queued and aborted, one stays; after release only the one with a live waiter is generated. Mutation M9 (remove the check) shown failing and reverted. **Run the new test 30 of 30 on both machines and paste the loop output.** If the clean fix needs more than about 150 changed lines or changes the semaphore type or its ordering, **stop and report**; the item then moves to 2B.

**R13. Report.** Add a "Round 3" section to `reports/REPORT-2A.md` (keep the earlier text). Claims table rows with a command or a `file:line` the owner can open. Loop outputs and greps raw: if an output is long, say its line count and paste its first 5 lines, its last 5 lines and the summary line; never replace it with "...". Re-run M1, M3 and M6 on the final commit (`derivatives.rs` changes), and show M7 to M9. Header: who ran what; the owner's laptop and manual checks are the owner's. Do not propose the next task. When finished, stop.

## 5. Decisions

- **D41 to D44:** implemented as written; they become Accepted when the task closes (no veto).
- **D45 (process, accepted):** every file carries its sync number. This review is `REVIEW-2A-32.md`.
- **D46 (Proposed; stands unless the owner vetoes):** a decode failure that has an environmental cause must never be permanent. (a) Before storing `error`, re-check the original and the root (R11a). (b) Store a decoder signature with a real decode probe; when it changes, or none is stored, reset `error` rows once; unknown is not a change (R11b). This is the agent's Option 2 plus (a) and the probe. Options 1 and 3 stay out: Option 1 depends on libheif's error text, Option 3 needs a migration.
- **D47 (Proposed):** the thumbnail queue honours scroll-away: a generation that has not started and has no waiter is dropped; a started generation finishes and is cached. Priority between visible tiles and the 2B pre-generation job is 2B's design.

## 6. Calibration record (AGENT_PROFILE §4)

- Rounds: 2A needs a round 3, so **shrink trigger 1 (three or more rounds) fires**. Whose hurdles: the laptop's missing HEVC decoder is the owner's setup; the "any decode failure is `error`" rule (D46) is mine (round 1); the "press Check again" wording of manual check (5) was mine and hid F2 until the owner also pressed Scan. The agent's: F2 (R2's wiring and the unplug case untested), F4, F5.
- Size: round 2 code 305 changed lines; the round-2 report commit `25d3537` adds 825 lines (`git diff --stat 66b5373 25d3537`). Whole branch to `66b5373`: 32 files, +5,227/-113 including the report (+4,804/-113 without it).
- Blocking classes this round: a fix whose tests do not cover the case that matters (F2); a named acceptance item not met on both machines (F4); report outputs summarised instead of pasted (F6, labelled).
- Report statements without a source: none found in Round 2; the Claims table is checkable. No invented output seen. Mutations: all six re-run on the final commit; M2 is the task's own.
- Real code defects: F2, F4 (cause unproven), F3 (latent), F5 (design gap against spec §7.1). Stop conditions: none hit. Forbidden paths or secrets: none.
- Hypotheses: H1 supported (round 2: no invented output, evidence checkable); H2 not contradicted (tests fail when the code is broken) but F2 shows tests that miss the real scenario; H3 supported; H4 not supported (three rounds); H5 no sign.
- Next task (2B): one size smaller than 2A (about 4,000 lines, two themes) as the shrink rule says, after round 3 is accepted.
