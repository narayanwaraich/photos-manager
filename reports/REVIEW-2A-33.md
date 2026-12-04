# REVIEW-2A (round 3), sync-33, written 2026-12-04

**Verdict: ACCEPT.** R9 to R13 are done. The three things your round-2 manual checks found (the grid not learning that a folder went offline or came back, focus not returning to the tile, an environment failure turning into a permanent `error`) are fixed, and **you saw R9 and R10 work on both machines** (C3 and C5, screenshots included). CI is green on all three jobs on the final code, the laptop is now green with `REQUIRE_HEIC=1` (the HEIC half really ran), and both 30-of-30 loops pass.

**One finding is not closed, and it is my mistake as much as the agent's: R12 works in its test and cannot happen in the app** (N1 below). I accept anyway, because the acceptance text of 2A ("no blank tiles that **never** fill") holds, the cost is speed and not correctness or safety, it is already an honest limit of the task (t), and the real fix is a queue design that belongs with 2B's background job. It goes to 2B as D47 (amended) and stays open as risk 86.

Branch `task/2A`. Code `f3515be` (round 3: `4f1e59e`, 12 files, +1,110/-81; `f3515be`, 1 file, +35/-8). Report commit `86037e1` (changes only `reports/REPORT-2A.md`: +553/-6; `git diff --stat f3515be 86037e1` in my clone). CI run `46824015512` on `f3515be`: success on all three jobs (your Mac `gh run list`: tick, 9m0s). An earlier run `46823243672` on `4f1e59e` was **red** on both OSes (N6).

```
Verdict: ACCEPT
Scope: ok (round 3 touched only the allowed paths; no Cargo, deny, capability, CI, package, migration, AGENTS or spec file between 66b5373 and f3515be)
Evidence: ok. Not seen: R11(b) repairing old `error` rows in a real folder (N3); R12 in the app (N1); two answer-sheet entries contradict the screenshots (N2)
Safety invariants: ok (my own checks, section 1)
Fixes required: none. Carried to 2B: N1, N4, N5, N7, the speed figure of N8
Decisions needed from owner: none blocking. D47 (amended), D48 and D49 below stand unless you veto them
Status updates: STATUS-33 (2A accepted; risks 81, 82, 83, 85, 89 close with the merge; 80 closes; 86 stays open; 52 updated; 90 to 92 new; D46 accepted)
Next task: TASK-2B, written in the next session after your answers to the four questions in NEXT_STEPS-33 Part D
```

## What I read, ran, and did not

**Read (shallow clone of `task/2A` at `86037e1`, code identical to `f3515be`):** `thumbState.ts` (all); the focus effect in `PhotoGrid.tsx` (lines 270 to 335); `derivatives.rs`: `get_or_generate`, the spawn and `CleanupGuard`, `run_generation_task` (lines 210 to 440), `find_bundled_heic_fixture`, `probe_heic_decoder`, `startup_reconcile_decoder_signature` (515 to 682), `handle_protocol_request`; `database/mod.rs` lines 70 to 135 (`reconcile_decoder_signature_and_reset_errors`); `lib.rs` (the `asset-thumb` handler, the probe start-up); `tauri.conf.json` (`resources`); `docs/ipc.md` (honest limits); the task's items (o) to (t) and manual check; and the source of **wry 0.57.1** (the version in `src-tauri/Cargo.lock`; tauri 2.12.5, tokio 1.54.1): `wkwebview/class/url_scheme_handler.rs`, `webview2/mod.rs`, `lib.rs` (`RequestAsyncResponder`), downloaded from `static.crates.io`.
**Ran:** `node --test src/lib/thumbState.test.mjs` (7 of 7 pass; Node v22.23.5); my own greps (section 1); `wc -c AGENTS.md` (7,450 bytes); `git diff --name-only 66b5373 f3515be` filtered for config files (none).
**Did not run:** `cargo test` (no libvips in my sandbox), `pnpm tauri dev`, `gh`. **Did not read:** the 9-line `vips.rs` change, the 9 and 10 lines of `LibraryFolders.tsx` and `App.tsx`, the 789 changed lines of `derivatives.rs` tests (names only), the `PhotoGrid.tsx` diff outside the focus effect. For those I rely on the agent's description, the green CI and your manual checks.
**From your files:** laptop `Laptop_manual_check.txt` (answer sheet, `heic-test-2A-skip.txt` output, `vips-facts-2A-after.txt`, `verify-2A-heic-strict.txt`, `verify-2A-round3.txt`, the loop count, the `pnpm tauri dev` logs, the pinned-libvips download in PowerShell), Mac `Mac_manual_check.rtf` (answer sheet, sync-32 commit output, `verify-2A-round3-mac.txt`, `gh run list`, `gh run view 46823243672 --log-failed`, the `pnpm tauri dev` log, the disk-image commands), your answers to the seven questions, and all 15 images (c1 to c5 per machine, `heic-direct-2A-after.png`). Counts agree with CI: Mac 240 passed and 5 ignored (CI macOS 240), laptop 237 passed and 5 ignored (CI Windows 237), frontend 20 of 20 on both.
**Commits, from your terminals:** both answer sheets print `86037e1`. Laptop: `git log` before the swap shows `e3886d3` (round-2 code plus sync-32 docs); `heic-test-2A-skip.txt` printed `SKIPPED HEIC half: this libvips cannot decode the fixture`, exit 0 (this is the B0b check I asked for in round 2); after the swap `libde265.dll` is in `C:\vips\bin` and `vips copy` of the fixture returned exit code 0; the strict verify of **round-2 code** (`verify-2A-heic-strict.txt`: 236 tests, 231 passed, 5 ignored, exit 0) then the pull to `86037e1` and `verify-2A-round3.txt` (242 tests, 237 passed, 5 ignored, exit 0, `REQUIRE_HEIC=1` set). `git status --short` was empty after every run on both machines.

## 1. R9 to R13

| Item | Result | What I checked |
|---|---|---|
| R9 grid learns availability | **Closed, seen on both machines** | `buildRootAvailabilityMap` / `applyRootAvailability` are pure and return the same array when nothing changed; `reconcileTileFailures` turns a failure recorded just before the poll noticed (`availableAtFailure true`, now offline) into `false`, so the later offline-to-available clears it. My round-2 probe lines are now test R9a; the report shows R9a **failing on the pre-fix code** (`true !== false`) and 7 of 7 passing after; I ran the file: 7 of 7. The wire field `rootId` carries no path (DTO test). **Your C5:** tiles change to "Not available while the folder is offline" within 10 s, and after replug load within 10 s with 0 red tiles, on both machines (Mac via the disk image, laptop via the USB stick); `c52` on both machines shows the red "Not available" badge on the card and amber tiles; `c53` shows every tile loaded. |
| R10 focus returns, visible ring | **Closed, seen on both machines** | The effect waits until the viewer is closed and the background is no longer `inert`, scrolls an off-screen tile into view first, then focuses and draws a 3 px ring. **Your C3:** ring after Esc, Enter reopens, ring after the Close button, and after Tab, Enter, Right, Right, Esc the ring is on the last tile, on both machines (`c3-mac` shows the ring on the bus tile, `c3-laptop` on the sunflower). Your round-2 answer ("the same photo opens again after Esc and Enter, I meant no outline") shows the cause was (ii), the ring, and not (i); the agent's source reading named both and fixed both. |
| R11(a) re-check before `error` | **Closed (tests and mutation)** | After a `DecodeFailed` the original is opened again and the root and file status are re-read; a vanishing original or a non-Active root is `OriginalUnreadable`, no mark. Test `decode_failure_with_vanishing_original_does_not_mark_error`, mutation M7 shown failing on `f3515be` (`left: "error", right: "present"`) and reverted. |
| R11(b) decoder signature | **Closed in code and tests; not seen in a real folder (N3)** | `reconcile_decoder_signature_and_reset_errors` does the compare, the one `UPDATE ... WHERE status = 'error'` and the store in **one transaction**; `None` (unknown probe) returns before opening it. The probe is a real decode of the bundled fixture off the UI thread (`spawn_blocking` inside a detached task, so the window is not delayed). Four named tests and M8 shown failing and reverted. Both `pnpm tauri dev` logs print libheif warnings that name the fixture right after start-up (`...target/debug/resources/fixtures/image_orientation_6.heic` on the Mac, `...tests\fixtures\generated\image_orientation_6.heic` on the laptop); I read these as the start-up probe running (my reading of the log, not proof). |
| R12 drop queued with no waiter | **Closed as written; does not reach the app (N1)** | The select on `tx.closed()` plus the re-check under the `in_flight` lock after the permit is correct: a new request subscribes under the same lock, so it cannot be lost between the check and the removal. Test `queued_generation_with_no_waiter_is_dropped` 30 of 30 on **both** machines (your Mac count `30`, laptop count `30`), M9 shown failing and reverted, `Arc<Semaphore>` unchanged, production delta about 55 lines. |
| R13 report | **Closed** | Header ids and run ids match your terminals; loops and greps have counts, first 5 and last 5 lines as asked; six mutations (M1, M3, M6, M7, M8, M9) on the final commit with the revert; 0 questions asked; the failed run `46823243672` is stated with its cause. The one trimmed output (M1: the WebP byte array) says so. The Claims table rows have a command or a `file:line` |
| Scope and safety | **Ok** | My greps (Python, per-file cut at `#[cfg(test)] mod`): no `execute_sql`, shell, `plugin-fs` or `plugin-shell` hit; 0 production `unwrap`/`expect`/`panic!` (two `panic!` in `scanner/walk.rs` sit inside `#[cfg(test)]` blocks and that file is unchanged); production deletion or rename: `derivatives.rs:639` is the probe's own temp file `.heic-probe-<uuid>.webp` in the cache folder (new, labelled in the report), `vips.rs` 254 and 347 and `smoke.rs` 250 and 558 are older own-temp-file cases. No path in any DTO. |

## 2. Findings

### N1. R12 cannot trigger in the shipped app (from source, not run; no cancel signal exists)

`lib.rs` handles `asset-thumb` with `tauri::async_runtime::spawn(async move { handle_protocol_request(...).await; responder.respond(resp) })`. That task is detached: nothing aborts it. `get_or_generate` can only see "no waiter left" when its `rx.wait_for(...)` future is dropped, which happens only if that spawned task is dropped or aborted. I read the wry 0.57.1 source to see whether the WebView can tell Rust that it gave up: on macOS `stop_task` only does `webview.remove_custom_task_key(task.hash())` (no call into the protocol handler); on Windows the handler holds a WebView2 deferral and there is no cancel callback; `RequestAsyncResponder` has one method, `respond`. So when you drag the scrollbar, the `<img>` elements are unmounted and the WebView drops its requests, but the Rust task keeps waiting for its permit and then decodes a tile nobody will see. The test passes because it aborts the future by hand, which the app never does.
**Whose:** mine first. My R12 text said "a generation that has not yet acquired its permit and whose every requester has gone away", and my own F5 had said "only the WebView half of that is true"; I did not check whether the Rust half could be detected. The agent's round-2 note (report R5: "if the WebView aborts a tile request ... the caller's `rx.wait_for(...)` future drops cleanly", labelled "from reading source") is the unsupported sentence I relied on. The agent did what R12 asked; the report claims only the test result, not a scroll effect. **Evidence gap that matches:** your C2 could not test it (both machines had every thumbnail of the big root cached; you used a 300-photo folder instead).
**What stays correct:** the mechanism is sound and costs nothing; it is right for any caller that does drop its future (2B's own commands). Keep it, do not rely on it.
**Fix path (2B, designed there; D47 amended):** (1) serve the newest request first (LIFO instead of the FIFO permit queue) so the tile you stop on is not behind hundreds of old ones; (2) the grid tells the backend which assets are visible (a small debounced command) and a queued generation that is not wanted is dropped; (3) a staleness limit for waiting requests. (1) needs no WebView help; (2) is the real scroll-away.

### N2. Two answer-sheet entries contradict your own screenshots (not blocking; I go by the screenshots)

C5 on **both** machines says "Card says 'Not available': no", but `c52-mac` and `c52-laptop` both show the red "Not available" badge on the card. Mac also says "Anything says deleted or missing: yes", yet nothing new appears while unplugged: the only "missing" in `c52-mac` is "0 marked missing" in the old scan summary, which is on the card before the unplug too (`c51-mac`). My reading: you answered the opposite question or read "missing" in that summary. I treat C5 as **pass on both**; tell me if I misread (NEXT_STEPS Part D, question 3). Note for 2B: the old summary line stays visible next to "Not available"; harmless, but it is the only place the word "missing" appears next to an offline folder.

### N3. R11(b) was not seen on real data (not blocking)

The laptop test folder `C:\pm-2a-check\real` is new this round (the log shows `mkdir` without an error and the card says "38 new"), so there were no old `error` rows to repair; the answer sheet says "not applicable". The proof is the four tests, mutation M8, and the probe's start-up warnings in both logs. Two things are from source only: the probe finds the fixture in a **packaged** build at `<Resources>/resources/fixtures/` (`tauri.conf.json` bundles `resources/` to `resources`, and the lookup tries that path first); and `lib.rs` swallows the probe's result with `let _ =`, so a failing database write at start-up would be silent. Risk 90.

### N4. Dev-only fixture search is compiled into the release binary (low, 2B tidy)

`find_bundled_heic_fixture` (about 90 lines) also tries `CARGO_MANIFEST_DIR` at run time, `env!("CARGO_MANIFEST_DIR")` baked in at compile time, and a path relative to the current directory. In a release build this stores the build machine's checkout path as a string in the binary and may probe a file found through the working directory. It cannot reach user data. Gate the last three steps with `cfg(debug_assertions)` in 2B. Risk 92.

### N5. The decoder signature covers HEIC only (low)

`v<processor version>:heic=<0|1>`: a libvips that gains or loses AVIF, TIFF or another loader does not reset `error` rows for those formats. HEIC is the format that mattered; bumping `PROCESSOR_VERSION` resets everything. Risk 91.

### N6. The first push of round 3 was red on both OSes (process, small)

Run `46823243672` on `4f1e59e`: the four R11(b) tests panicked on `.expect("bundled heic fixture")` on macOS (236 passed, 4 failed) and Windows (233 passed, 4 failed), because CI runs `pnpm verify` before staging `src-tauri/resources/fixtures/`. They passed on the agent's Mac because the staged folder existed there. `f3515be` falls back to the repo's generated fixtures and CI is green. The report states this. Class: a test that depends on an untracked, staged file passes locally by accident. It is the 1A/2A "green on one machine" pattern again, caught by CI this time.

### N7. Your request: arrow keys between tiles (not a 2A defect)

Task item (s) asked for "keyboard reachable buttons with a visible focus ring" and that is what exists (every tile is a Tab stop). You want the standard grid behaviour: Tab enters the grid once and leaves it once; arrows move between tiles. That is the WAI-ARIA grid pattern (roving `tabindex`): one tile has `tabindex=0`, the others `-1`, and the arrow handlers move the focus (and scroll the windowed grid). **D48** below; it goes into 2B or 2C, where it is cheap.

### N8. Numbers you gave me (information)

Thumbnail speed on the laptop for the 300-photo folder on the USB hard disk: 6.67 s per 10 tiles (about 0.67 s per tile, cold; effective concurrency is 1, risk 52); on the Mac "faster than I could time". Memory: laptop group about 400 MB while loading 12,800+ photos quickly, about 200 MB once loaded, about 100 MB after 2 to 5 minutes idle (`c2-laptop` shows 189.2 MB for the whole group at one moment); Mac, `pnpm tauri dev`: `photos-manager` 99.1 MB, Graphics and Media 25.9 MB, Networking 8.4 MB, `http://localhost:1420` 156.6 MB (about 290 MB for all four; you do not remember at which moment). The task asked only for "memory stays reasonable" and a figure with the column named; these are the figures. The 8 GB laptop was at 89 % memory use in round 2 with everything running; 2B's benchmark should set a real budget.

### N9. Things I accepted from the earlier review and now correct

My round-2 reading that only a Scan could refresh tiles after the replug was too strong: you saw tiles load by themselves (your answer to question 2). The likely path (from source, not proven) is that remounted tiles re-request, and the server side already treats the root as Active after its own poll; R9 makes it deliberate. The "one red tile" you could not reproduce fits finding F2 of round 2 (a failure recorded just before the app noticed), which R9a now covers; there is no way to prove it after the fact.

## 3. Your manual checks, round 3

| Check | Mac (3 Dec, 22:30) | Laptop (2 Dec, 15:45 per the sheet) | My reading |
|---|---|---|---|
| C1 add, scan, tiles | Pass; upright; HEIC shows pictures (`c1-mac`: 44 files, first tile is the truncated file) | Pass; HEIC pictures on the pinned libvips; N/A for the old red folders (`c1-laptop`: 38 files) | Pass on both. F1 of round 2 is closed on the laptop. |
| C2 scroll | Pass; 300 photos loaded in under a second; memory N8 | Pass; cold 6.67 s per 10 tiles on the USB disk; 400, 200, 100 MB | Smooth on both. **The cold fast-scroll of a big root was not done** (all cached), so F5 was not re-tested (N1). |
| C3 viewer, focus | Pass, all four lines yes | Pass, all four lines yes; note: arrow keys between tiles | Pass on both (R10). N7 is a request. |
| C4 truncated JPEG | Pass | Pass | Pass on both. |
| C5 unplug, replug | Pass (disk image); card "no" and "missing yes" contradict `c52-mac` | Pass (USB stick); card "no" contradicts `c52-laptop`; 0 red tiles after replug | **Pass on both** (R9). N2. |

The laptop's `pnpm tauri dev` runs: your answer to question 1 is "I closed the windows". The second run in the log ends with `STATUS_CONTROL_C_EXIT` (Ctrl+C at the "Terminate batch job" prompt); I read the first run's `-1` as the window being closed. Risk 89 closes.

## 4. What I do not know (none of it blocks the merge)

- Which of the two C5 sheet entries you meant (N2); whether any old red HEIC tile on the laptop turned into a picture by itself (N3); which laptop roots contain HEIC photos.
- Whether R12 helps at all in the app: by source it cannot (N1); no measurement exists.
- What the Mac memory figure was at the scroll moment (you do not remember).
- How the packaged app behaves at start-up (probe path, N3); packaging is Phase 7.

## 5. Decisions

- **D41 to D44:** Accepted with the merge (no veto received).
- **D45 (process):** unchanged; this review is `REVIEW-2A-33.md`.
- **D46:** **Accepted.** Implemented as R11(a) and R11(b); N5 is its known limit.
- **D47 (amended):** the mechanism that exists (a queued generation with no waiter is dropped, a started one finishes) stays, and is documented as unreachable from protocol requests. The scroll-away behaviour is designed in 2B: newest request first, a "wanted set" from the grid, a staleness limit; priority between visible tiles and the pre-generation job is part of that design.
- **D48 (Proposed, owner request 2026-12-03):** grid keyboard navigation follows the roving-tabindex pattern: Tab enters and leaves the grid once; Left and Right move one tile, Up and Down one row, Home and End the first and last tile of the row, Enter opens the viewer; the focused tile is scrolled into view; the focus ring stays.
- **D49 (Proposed):** Phase 2 continues as **2B "speed and queue"** (synthetic 10k/100k catalogue and benchmark, queue policy of D47, the parallelism decision of risk 52, cache size cap, honest-limit and fixture-search tidy) and **2C "navigation and RAW"** (folder tree, D48, RAW Tier 1 preview). Two smaller tasks instead of one, because the shrink rule applies (three rounds) and 2B had grown. You may say "one task".

## 6. Calibration record (AGENT_PROFILE §4)

- **Rounds:** 3 (round 1 FIX, round 2 FIX small, round 3 ACCEPT). **Shrink trigger 1 fired** (three rounds); the next task is one size smaller (about 4,000 lines, two themes), and the Phase 2 rest is split in two (D49).
- **Size:** whole branch to `f3515be`: 32 files, +7,110/-115 including the report (+1,248); without the report +5,862/-115 (the agent's `git diff --stat main..f3515be`, quoted in the report). Round 3 code: 12 distinct files, 1,110 + 35 added lines over two commits (`derivatives.rs` is in both); report commit +553.
- **Blocking classes this round:** none found by me. Findings: a fix whose mechanism the app cannot reach (N1; the premise was mine and the agent's unlabelled-as-unchecked WebView sentence); a test that depends on an untracked staged file (N6, caught by CI and fixed in one commit, 7 minutes later by the commit times); dev fallbacks compiled into production (N4).
- **Report statements without a source:** none found in round 3; the WebView-abort sentence of round 2 was labelled "from reading source" but its claim about the WebView is false for wry 0.57.1.
- **Real code defects:** none new in R9 to R11; N1 is a design gap in R12's reach. **Forbidden paths or secrets:** none. **Stop conditions:** none hit; the agent asked 0 questions.
- **Hypotheses:** H1 supported (no invented output in rounds 2 and 3, raw outputs as asked); H2 not contradicted (R9a shown failing on the pre-fix code, M7 to M9 shown failing and reverted; the R12 test is honest but tests a premise I did not check); H3 supported; H4 not supported (three rounds); H5 no sign.
- **Whose hurdles:** the laptop's missing HEVC decoder (owner setup, solved); the "any decode failure is `error`" rule (mine, round 1); the "press Check again" check (mine, round 2); R12's premise (mine, round 3); the unwired retry, focus and CI-fixture dependency (the agent's). The manual checks found F2, F4 and F5 and the CI found N6: the gates did their job.
- **Rule for the next task text:** a fix that depends on a signal says **who sends the signal** and how I know it can be sent (source of the layer that would send it, read before the task is written); every manual check says what must be **cold** (an empty cache) when the claim is about waiting.
