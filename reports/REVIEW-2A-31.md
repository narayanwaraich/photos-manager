# REVIEW-2A (round 1), sync-31, written 2026-12-01

**Verdict: FIX (small to medium).** The design is sound and the scope is clean, but the final code commit is **red on the owner's laptop** (`pnpm verify`, one test), the report says Windows passes (it does, in CI, with the pinned HEVC libvips), and I found one real defect in the grid by reading the source: a tile that fails once never loads again. Round 2 is a short list; nothing needs redesign.

Branch `task/2A`. Code: `83f4bfe` (Part 0) to `a10b52e` (final code commit); report `db2762e`. Last green CI run named in the report: `46347842140` on `a10b52e` (I did not see this run myself; the id is the report's). Runs I know of from the owner's messages: `46347011694` red (the first Theme A run, since fixed by `a10b52e` according to the report), `46347582756` **cancelled** by a newer push ("Canceling since a higher priority waiting request..."), not failed.

```
Verdict: FIX
Scope: ok
Evidence: gaps (listed below)
Safety invariants: ok in what I read (list and detail queries keep the D39 filters; protocol validates before touching DB or disk; no raw path over IPC; no production unwrap/panic)
Fixes required (numbered, minimal): R1 to R8 below
Decisions needed from owner: D45 (process, already given), D46 (after the agent's note, R7)
Status updates: STATUS-31 (2A state, D41 to D46, risks 75, 77, 80 move; new 81 to 84)
Next task: round 2 of 2A, then the manual checks, then 2B
```

## What I read, and what I did not

**Read (shallow clone of `task/2A`, files in the final tree, from source, not run):** `image_pipeline/vips.rs` (init, `generate_derivative_atomic`, the HEIC test at line 624), `image_pipeline/derivatives.rs` (the service, single-flight map, permit and timeout, protocol handler), `database/scan.rs` (the changed-row branch and the asset reset), `src/components/PhotoGrid.tsx` (tile state, viewer), `src/lib/tauri/thumbUrl.ts`, the task file, the report's header, mutation table and claim rows. `git diff --name-only 0e38c79 a10b52e`: 30 files; a grep of the diff for `Cargo.toml`, `Cargo.lock`, `deny.toml`, `tauri.conf.json`, `capabilities/`, `.github/`, `package.json`, `pnpm-lock`, `AGENTS.md` prints nothing, so no new crate, no new npm package, no CI or capability change.
**Commit sizes (from `git show --stat`):** `a3e8724` Theme A 3,160 insertions (17 files); `04562e5` Theme B 965; `a10b52e` 54. Whole branch to `a10b52e`: 30 files, +4,572/-113 (this includes the early Part A audit text of the report); to `db2762e`: +4,952/-113. The two numbers differ because of the report commits; I did not reconcile them line by line and I do not count it as a finding.
**From the owner's files:** `verify-2A.txt` (laptop, 2026-11-30 11:22 UTC), `loop-2A.txt` (laptop), the Mac terminal paste (diff stat, greps), the Task Manager screenshot, the answers to Q1 to Q5.
**Not read or not run:** I ran no test and no app. I did not read the 141 KB failed-run log (`fe75c160-attachment.txt`); it is the earlier red run, which the report says `a10b52e` fixed. I did not read `PhotoGrid.tsx` end to end (viewer focus handling not checked). I did not review the `docs/ipc.md` change.

## 1. Findings

### B1. The laptop's `pnpm verify` is red on the final code commit (blocking)

Owner's `verify-2A.txt`: 236 tests, **230 passed, 1 failed, 5 ignored**; fmt and clippy pass. Failure: `image_pipeline::vips::tests::thumbnail_of_orientation_6_jpeg_and_heic_is_upright`, `vips.rs:659`: `heic orientation 6: DecodeFailed`; exit code 101. The report cannot have seen this (the agent has no laptop), but its Windows claim rests on CI alone, so the headline "Windows ok" is true only for the CI build of libvips.

What is certain (from source): the test runs its HEIC half only if `is_loader_supported("heifload")` is true. The failure is at the HEIC line, so on the laptop **`heifload` exists but decoding this HEIC fails**. "The loader is present" does not mean "HEVC can be decoded". The test treats the two as one thing. `REQUIRE_HEIC` is unset on the laptop, so nothing says the HEIC half is meant to be strict there.

What is **not** known: why the decode fails. Leading hypothesis (labelled as such): the libvips in the laptop's `C:\vips` is the stock zip, which has `heifload` (AVIF works) but no HEVC decoder. Reasons: `docs/macos-validation.md` line 109 says the stock `C:\vips` zip has no HEVC decoder; the CI Windows job passes this same test with the pinned build and `REQUIRE_HEIC=1`. Against: `docs/windows-validation.md` now tells the reader to unpack the HEVC zip into `C:\vips`, and I do not know which zip the owner's folder holds. The warnings in the log (`error in tile 0 x 0 .. 26`, "Permission denied", "premature end of JPEG") are interleaved from parallel tests, so I cannot say which lines belong to the HEIC test. NEXT_STEPS Part B gets the facts: libvips version and config, a direct `vips copy` of the fixture, the DLL list, and the single test with `--test-threads=1 --nocapture`.

### B2. A missing codec would be stored as a permanent `error` (decision D46, risk 82)

From source: any `DecodeFailed` runs `mark_asset_error`, and later requests answer 404 from the status without decoding. `database/scan.rs` resets `error` to `present` only in the changed-fingerprint branch (line 273). So on a build that cannot decode HEVC (the laptop, if the hypothesis holds) **every HEIC photo is marked `error` and stays so**, even after the right libvips is installed, until the file itself changes. This is my task's rule (TASK-2A line 42), implemented as written; the hurdle is mine, not the agent's. It matters for the owner now: the laptop catalogue may already hold such rows, and the Remove-and-add-again fix works only for test roots.

### B3. A tile that fails once never loads again (risk 83, found by reading, not run)

`PhotoGrid.tsx` line 85 keeps `failedThumbs`, set on any `<img>` `onError` (line 506) and **never cleared** (the only `setFailedThumbs` call is that one). The key is `assetId:version` (line 463). Consequences: (a) a 503 (generation timed out, "try again") or a transient local I/O error is shown as "Cannot be displayed" for the rest of the session; (b) an offline folder's tiles that failed while the stick was out stay failed when it comes back, because neither the key nor the state changes, so manual check (5) "plug it back in: tiles load" is predicted to fail. Viewer: same pattern with `viewerPreviewFailed`. This is a prediction from source; the owner's checks will show it.

### B4. Mutation M2 is not the one the task named (evidence)

Task: M2 = drop the UUID check on the id (accept any string and join it into the path) and show `protocol_rejects_every_malformed_url` fail. Report table: M2 = "return `503` instead of `400`/`404` for a malformed URL". That tests a status code, not the id validation, which is the path-safety property. The named mutation has to be run and shown.

### B5. Mutations were run before the last change to `vips.rs` (evidence)

The report's own note says M1 to M6 ran against `a3e8724`; `a10b52e` later changed `vips.rs` (the temp file is now opened with write access before `sync_all`), and M4 mutates `vips.rs` (write to the final name). M4 has to be shown failing on the final code commit.

### B6. Report discipline (same class as 1G round 1, risk 26)

From the owner's files and the report text: the Claims table cites `steps/NNN/output.txt` paths that exist only in the agent's sandbox (for example `steps/290/output.txt` for the 30-run concurrency loop); `gh run list` ids were truncated in the pasted output; the `pnpm verify` block is condensed; the greps are summarised ("283 hits") instead of pasted; the header's OS line does not say that the owner's laptop `pnpm verify` was never run by the agent. Not an invented result: the numbers I could check against the owner's files (30 files, CI run id, test counts per OS) agree with them.

### B7. The 30-run loop on the laptop was the wrong test (owner's step, not the agent's)

`loop-2A.txt` is 30 of 30 for `timeout_returns_503_does_not_mark_error_and_holds_permit_until_blocking_ends` (about 0.25 s each). The task asks for `concurrent_requests_for_one_asset_generate_once` 30 of 30 on both machines. The report shows that loop on the Mac (but with the sandbox path). The laptop loop for the right test is NEXT_STEPS B5. The timing test loop is still useful, because the earlier red macOS run was that test.

### B8. What "2 permits" means in practice (statement missing from the report; risk 52 stays)

From source, not run: `generate_derivative_atomic` takes `VIPS_OP_MUTEX` around the header read, the thumbnail and the WebP save, so the two permits never decode in parallel; the second waits on the mutex, and that wait is **inside** the 30 s timeout (the clock starts after the permit is acquired), while waiting for a permit is **outside** it. A tile can therefore wait without a limit behind a slow decode. Also: on a timeout the blocking call keeps running, finishes, renames the file into place and nobody writes the catalogue row, so the next request generates it again (correct, wasteful; risk 84). The Mac benchmark (JPEG 140 to 151/s, HEIC 105 to 108/s, PNG 148 to 152/s) was measured on 640x480 fixtures; it says nothing about 12 MP phone photos and the report rightly makes no spec §15 claim.

## 2. What is good (checked in source or in the owner's files)

- Every list and detail query keeps `a.status IN ('present','error')`, `f.status != 'missing'`, `r.status != 'removed'` (D39 respected; `database/assets.rs` lines 66 to 184).
- The protocol validates id and kind before the database or filesystem is touched; the cache is served when the root is offline; an offline root never marks `error`; a time-out answers 503 and does not mark; the permit moves into the blocking task and is held until the call ends.
- Part 0 was done the way the task asked: probe, failing proof with a temporary pre-fix commit and its revert (`1516304`, `6085b69`), fix `6e7f613`, frontend tests wired into verify with a temporary broken test shown and reverted (`1b1623e`, `0756cf1`). The laptop run shows `locked_file_probe ... ok` and `test_missing_or_unreadable_file_identity_is_no_evidence_not_changed ... ok`.
- Scope: no new dependency, no capability or CI change; one migration (`20261130000000_...`), as allowed.
- The keyset order by `(files.modified_at_ms DESC, files.id DESC)` with `idx_files_mtime` (owner-approved deviation Q2); the 100k scale test passes on both machines (laptop log line 269) and the report's EXPLAIN shows no temporary B-tree (from the report, not re-run).

## 3. Fixes for round 2 (numbered, minimal)

**R1 (B1). Make the HEIC test honest and make the laptop green.**
1. First get the cause from the owner's laptop files (they are pasted into your prompt under `LAPTOP FILES:`). If they show something other than "no HEVC decoder in this libvips" (for example a path or permission problem), **stop and report what you found; do not guess a fix.**
2. If it is the missing decoder: in the test only, decide "can this build decode the fixture?" by really decoding it (a probe in the test module, not in production). With `REQUIRE_HEIC=1` the HEIC half **must** run and fail hard; without it, an undecodable fixture prints `SKIPPED HEIC half: this libvips cannot decode the fixture` and the JPEG half still runs. The CI behaviour must not weaken.
3. Show the mutation: with `REQUIRE_HEIC=1`, make the probe answer "cannot decode" and show the test failing (and the revert).
4. `rg -n "heifload|\\.heic|HEIC" src-tauri/src` and say, for each test hit, whether it assumes HEVC decode.
5. The owner will paste the laptop's `pnpm verify` result next session; the fix is only done when that is green.

**R2 (B3). A failed tile must be tried again.** Minimum: (a) the failed flag is cleared for a tile when its root goes from offline to available; (b) a tile that scrolls out of the window and back is tried once more; (c) the same for the viewer's preview. Put the decision in a pure function with node tests (for example `thumbState.ts`), include a test that fails if the flag is never cleared, and show it failing against a deliberately broken version. No new package.

**R3 (B4, B5). Mutations.** Run the task's M2 exactly (drop the UUID check) and show `protocol_rejects_every_malformed_url` failing, then the revert. Re-run M4 on the **final** code commit and show it failing and reverted. If it is cheap, re-run all six on the final commit and say so.

**R4 (B6). Report evidence.** Corrections go into `reports/REPORT-2A.md` in place (keep the round-1 text; add a "Round 2" section): a Claims table whose sources the owner can open (a command and its pasted output, or `file:line` in the final tree; no `steps/NNN` paths); the full `gh run list --branch task/2A --limit 10` output with full ids, and the id of the run on the final commit; the `pnpm verify` output raw (or the last 80 lines plus the test-count line, said so); the greps from REVIEW_CHECKLIST §2 raw, with each hit labelled test or production (an empty result is the command and nothing); a header that says which OS ran what and that the owner's laptop `pnpm verify` and manual checks are the owner's, not yours.

**R5 (B8). Say how it behaves under load.** One short section (from source, labelled as such): effective concurrency is one because of `VIPS_OP_MUTEX`; where the 30 s clock starts; what a waiting tile sees. No code change unless you find a real defect; risk 52 stays for 2B.

**R6. Status-code table.** One table: error kind (`OriginalUnreadable`, `IoFailed`, `DecodeFailed`, `TooManyPixels`, timeout) | HTTP answer | asset marked `error`? | what the grid shows | retried when. Explain why `IoFailed` answers 404 and not 503 (the first red Theme A run had nine Windows failures of the `IoFailed` and `NotFound` kind, per the earlier log; say which of them were this mapping hiding a real I/O error).

**R7 (B2). Design note, no code.** One page: what happens today to a HEIC when HEVC cannot be decoded (use the owner's laptop paste as evidence); two or three options with a recommendation (for example: do not mark `error` when the cause is a missing codec; reset `error` rows when the processor or capability version changes; or tie the `error` status to the decoder build). The owner decides D46 next session; do not implement it.

**R8. Size and stop.** No new crate, package, migration or capability. Touch only what the items need. When done, update `reports/REPORT-2A.md` and **stop**; do not start 2B.

## 4. Owner's manual checks (task list (1) to (6))

The owner ran checks on Windows only; the answers carried no per-check result and no screenshots, so I treat them as **not shown** and have not used them as evidence for or against the grid and viewer. Task Manager (idle, no scan, grid or viewer): the `photos-manager` group of 7 processes totals 47.8 MB, 0 % CPU (WebView2 Manager 15.1, WebView2 Photos Manager 14.3, GPU 8.4, `photos-manager` 5.6, Network 2.8, Storage 0.8, Crashpad 0.7). That is an idle number, not the scroll number the task asked for. NEXT_STEPS Part C gives structured checks for both machines, with an answer sheet. Check (6) (the locked file on the laptop) is **dropped**: the probe test and the no-evidence test exist and pass on the laptop and in Windows CI, and the earlier folders were deleted.

On the laptop expect HEIC tiles to say "Cannot be displayed" if B1's hypothesis holds (a prediction from source); write down what you see and do not treat it as a mistake in the check.

## 5. Decisions

- **D41 to D44** (proposed in sync-30): implemented in round 1 as written (D41 on-demand derivatives with the list order recorded; D42 hand windowing, no new npm package, confirmed by the empty package.json diff; D43 offline roots listed and flagged, tests present; D44 manual scan finish time). They become accepted when the task closes; no owner veto was received.
- **D45 (process, accepted, owner request 2026-11-30):** every file in a sync carries its sync number in the file name; STATUS and NEXT_STEPS also keep an unnumbered live copy.
- **D46 (proposed, after R7):** policy for decode failures caused by a missing codec.

## 6. Calibration record (AGENT_PROFILE §4)

- Rounds: round 1 of 2A FIX. Size: Part 0 plus Theme A 3,160 lines in one commit, Theme B 965, CI fix 54; about 4,570 changed lines to `a10b52e`. Themes: Part 0, A, B all delivered; none left half done; the agent said the hard part was the Windows `sync_all` and the timing race (both fixed in `a10b52e`).
- Blocking classes: failure found only on the laptop (B1, a test that confuses the loader with the codec); a UI defect found by reading (B3); mutation not as specified (B4, B5); report statements without an owner-checkable source (B6).
- Report statements without a source: the Claims table paths (at least the concurrency-loop row cites `steps/290/output.txt`; I did not count the others); no invented output seen.
- Real code defects: B3 (grid), B2 (my rule). Stop conditions: none hit. Forbidden paths or secrets: none.
- Hypotheses: H1 partly (no invented output; sandbox paths again); H2 not contradicted but weakened by B1 and B4; H3 supported; H4 open (round 2 decides); H5 no sign.
