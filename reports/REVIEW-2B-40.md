# REVIEW-2B-40: amendment 37 accepted, TASK-2B closed (merged `5be4b70`), Phase 2 gate, sync-40, written 2026-12-10

**Verdict: ACCEPT amendment 37. TASK-2B is closed: squash `5be4b70` on `main`, tag `accepted/2B`, main CI `48278278100` green, `pnpm verify` green on `main` on both machines (Mac 295 passed, laptop 292 passed, 11 ignored on each). Phase 2 gate: ACCEPT with findings (tag `phase-2-complete` after you commit sync-40).** Three things in this review are not clean wins and you should read them before the table: **(1)** the laptop's grey time is not shown to have shrunk (G3); **(2)** "originals untouched" is shown from source and one existing test, not by a byte-level test (G4); **(3)** the sync-39 files I wrote in the last session never reached you, so this review replaces them and re-checks the evidence from your raw logs (G5).

```
Verdict: ACCEPT (amendment 37); TASK-2B closed and merged (5be4b70, accepted/2B); Phase 2 gate ACCEPT with findings
Scope: ok (E1: one file, database/mod.rs, +58/-1; E2: report only; the squash holds 45 files and no forbidden path)
Evidence: ok (Mac and laptop verify logs of main, Mac merge log, C2 sheets for both machines, the repo read from a public clone)
NOT seen: the laptop's power mode and charger during C2; the column of the Mac memory figures; the grey time by stopwatch; the full 1,367-line REPORT-2B (I read the Amendment 37 section and the header); real iPhone/GPS metadata (Phase 3)
Fixes required: none from the agent. One small cleanup assigned to TASK-3A (risk 106, a Windows-only warning)
Decisions needed from owner: none to close; questions Q1 to Q7 for TASK-3A (NEXT_STEPS-40 Part C)
Status updates: STATUS-40 (2B closed, Phase 2 gate, D54 accepted, D55 and D56 proposed, risks 87 98 103 105 updated, 106 to 108 new), AGENT_PROFILE-40 (calibration, grow rule applied), lesson 26
Next: NEXT_STEPS-40 (commit sync-40 and tag phase-2-complete), then a session "TASK-3A: write" to write the first Phase 3 task
```

## What I read, ran, and did not

**Read:** your Mac terminal log (the squash, the commit, the push, the CI list, the tag, `pnpm verify` on `main`, and the failed `cp` of the sync-39 files); your laptop Command Prompt paste and its `verify-main-2B.txt` (2026-12-10 01:27 UTC); your answer sheets for both machines; a public clone of `main` (`5be4b70`) and of `task/2B`: the whole diff of `fe0a3e1` (E1), `tasks/TASK-2B-amendment-37.md`, the section "Amendment 37" of `reports/REPORT-2B.md` from `20b0264` and `c7eaac7`, `bench/mod.rs` lines 150 to 262 (the warning), `lib.rs` line 1 and 2, the write sites of `image_pipeline/derivatives.rs`, `image_pipeline/vips.rs`, `platform/windows.rs` and `lib.rs`; the repo's STATUS-38, NEXT_STEPS-38, AGENT_PROFILE, REVIEW-2B-38 and lesson 25 (for format and numbering).
**Ran (here, not on your machines):** `git show`, `git log`, `git ls-remote --tags`, `grep` for file-writing calls in `src-tauri/src` (G4), and arithmetic on the squash's line counts (G2). **Did not run:** `cargo`, `pnpm`, any benchmark, the app. Every test count below is read from your logs.
**Your answers (resolved):** both machines' C2 sheets; the shell of the laptop run was Command Prompt; you never received the sync-39 files.

## Findings

### G1. Amendment 37 (E1 `fe0a3e1`, E2 `20b0264` and `c7eaac7`): ACCEPT

I checked the amendment's acceptance list line by line against the diff and the report.
- **E1 is one file** (`git show --stat`: `src-tauri/src/database/mod.rs | 59 +++-`, +58/-1). `init_pool` gets `.pragma("mmap_size", SQLITE_MMAP_SIZE_BYTES.to_string())` through `SqliteConnectOptions` and one doc-comment line; no other pragma; the constant is `268_435_456`. The doc comment carries the three caveats, the citation and the dates ("checked 2026-12-08 ... re-fetched 2026-12-09") and says plainly that the SQLite page names OpenBSD and does not confirm macOS or Windows.
- **The test** `init_pool_sets_mmap_size_on_every_pool_connection` acquires five connections at once, keeps all five alive, asks each for `PRAGMA mmap_size`, asserts the constant equals the literal, and closes the pool before the temporary folder is removed. It is what I asked for.
- **MA37** (the pragma line removed) fails exactly that test with `left: 0`, `right: 268435456`, raw lines pasted, then passes again after the revert.
- **CI on E1:** run `48220089786`, all three jobs `success` (`windows-x64` 8m40s, `macos-arm64` 5m51s, `cargo deny` 47s), finished 03:28:56 UTC; **E2 was committed at 09:00:44 IST (03:30:44 UTC)**, after it: D52 (b) honoured. Stop condition (a) did not fire: the value is 268,435,456 on both OSes (the new test is `ok` in your laptop log and in the Mac log).
- **Report section:** run ids complete (not truncated), a Claims table, the raw outputs, the diff stat with the three sync commits named and excluded, a scan for production `unwrap`/`expect`/`panic!` (0 production hits in `database/mod.rs`; 168 test hits), the benchmark sentence ("from this commit `default` means SQLite's own defaults, not what the app does"), what the SQLite pages say, and a "Not done by the agent" section. No "proposed next task" section; no sentence says the laptop's speed is fixed. This also closes **risk 105**.
- **Nit (not a finding):** the report calls the `unwrap` scan an "AST/line scan"; the script shown is a line scan with a test-module cut-off. Harmless, labelled.
- **Not read:** the other 1,300 lines of `REPORT-2B.md`; the `fe0a3e1` test is read in full, the rest of the branch was reviewed in REVIEW-2B-35 to 37.

### G2. The merge, checked from your log

`git merge --squash task/2B` on `main` (`3545d8f`), one commit `5be4b70`, **45 files, +10,535/-549**. My arithmetic: the report's last stat (45 files, +9,674) minus the old 564-line report plus the new 1,367-line report plus E1's +58 is 9,674 - 564 + 1,367 + 58 = **10,535**, which matches your commit exactly, so nothing else came in. The file list has **no** `.github/`, `Cargo.toml`, `capabilities/`, `tauri.conf.json`, `deny.toml`, `AGENTS.md` or spec change; `src-tauri/Cargo.lock` (6 lines) is the approved advisory exception; two migrations (`20261206000000_...`, `20261206000001_...`) as D49 allowed. Main CI `48278278100` is `success` on `5be4b70` and you tagged after it: the right order. `git ls-remote --tags origin` shows `accepted/2B` at `5be4b708...` and `phase-1-complete` at `0e38c79...` (that closes the old question "was the Phase 1 tag pushed": yes).
**Evidence on `main`:**

| | Mac (2026-12-09 14:11 UTC) | Laptop (2026-12-10 01:27 UTC, Command Prompt, four `set` lines and `REQUIRE_HEIC=1`) |
|---|---|---|
| Rust tests | 306 listed: **295 passed**, 0 failed, 11 ignored | 303 listed: **292 passed**, 0 failed, 11 ignored |
| ExifTool version tests | 5 of 5 | 5 of 5 |
| Frontend tests | 50 of 50 | 50 of 50 |
| `AGENTS.md` | 7,439 characters | 7,439 characters |
| `git status --short` | empty | empty before and after |
| other | `vite build` green | `vite build` 333.04 kB JS (97.80 kB gzip); clippy 34.79 s; one **warning** in the test build (risk 106) |

The laptop count is 291 (on `64809cf`) plus exactly the new test, as I predicted; the 3-test gap between machines is the platform-specific tests of risk 67. The laptop's VIPS warnings ("Bogus Huffman table", "unable to load profile") come from the tests that feed libvips damaged JPEGs on purpose (risk 88); they are noise, not failures. The `Γ£ô` signs in the older paste were a display encoding artefact; the new log shows `✓`.
**Nit:** the squash message does not say that the commit holds two migrations (1G's rule D37 asked for that; the task text did not). Low; the report and STATUS say so.

### G3. Your C2 check, both machines (the same protocol as M3 of 2026-12-06)

| | Mac | Laptop |
|---|---|---|
| Total shown for `cat-100k` | 100,000 | 100,000 |
| Grey seconds, middle, rounds 1 / 2 / 3 | under 1 / under 1 / under 1 | 1 to 2 / 1 to 2 / 1 to 2 |
| Grey seconds, end, rounds 1 / 2 / 3 | under 1 / under 1 / under 1 | 1 to 2 / 1 to 2 / 1 to 2 |
| A square grey more than 10 s | no | no |
| Frame meter (average fps / worst frame ms / frames over 20 ms) | 99.7 / 11 / 0 | 60 / 17.2 / 0 |
| Memory after two minutes idle | 49.8 + 21.8 + 8.6 + 132.2 = **212.4 MB** (column not named: I assume Memory) | group **85 MB**, CPU 0.1 percent, disk 0 MB/s |
| Anything odd | no | no |

**Against 2026-12-06 (`96cffb8`, before the setting):** Mac frame meter 99.7 / 17.0 / 0, so the same speed and a lower worst frame (17.0 to 11 ms); Mac memory 233 MB, now 212.4 MB. Laptop frame meter 60 / 16.7 / 0, now 60 / 17.2 / 0 (no change; the old run of 57 fps / 50 ms did not repeat); laptop memory 165.4 MB, now 85 MB (different moments: this one is after two minutes idle, the way risk 87 asked). Idle CPU 0.1 percent meets the spec's "zero CPU when no jobs run" as far as one Task Manager reading shows.
**What this shows:** at 100,000 photos the grid works on both machines, nothing stays grey for 10 seconds, no frame over 20 ms in the drag test, and memory after idle is far under the spec's 500 MB (§15) on both. **What it does not show: that the memory map shortened your grey time.** You wrote "about 2 seconds" on 2026-12-06 and "1 to 2 seconds" now; both are guesses by eye on a debug build, and the difference is smaller than the guess. The benchmark's 3.5 s shape (the window near photo 99,800) is gone in the benchmark, but the grey you see on the laptop is probably the thumbnails (about 29 decodes a second: 50 to 60 tiles take about 2 seconds, my estimate in REVIEW-2B-38 G5) and not the list query. That makes **risk 98 (the list speed) closed** and **risk 103 (the laptop's cold thumbnails) the real remaining item**; the lever is a background pre-generation job (Q6 in NEXT_STEPS-40), not more SQLite settings.
**Not seen:** the laptop's power mode and charger (your sheet left those lines out; the benchmark days were plugged in); a stopwatch time; which commit `pnpm tauri dev` ran (I assume `task/2B` at `c7eaac7`, which equals `main` apart from docs).

### G4. Phase 2 gate (spec §18): ACCEPT with findings (D55)

The gate reads: "10k/100k synthetic scroll target; originals untouched; Windows manual pass."
- **10k/100k scroll target: met and measured on both machines.** 10,000: M1 to M5 on 2026-12-06. 100,000: M1 to M5 then and C2 now. Frame meter above. The spec's 60 fps is met on the Mac (99.7) and on the laptop's drag test (60); the **sustained cold scroll on the laptop (2026-12-08: 39.8 fps, worst 149.9 ms, risk 103) is below it** and is printed, not claimed.
- **Originals untouched: shown from source, not by a byte-level test.** I ran `grep` on `5be4b70` for `remove_file`, `remove_dir`, `fs::write`, `fs::rename`, `File::create`, `OpenOptions`, `set_permissions`, `create_dir`, `set_len`, `truncate` in `src-tauri/src` and read every production hit. They are: the cache writers (`write_bytes_atomic`, `generate_derivative_atomic`: a temp file in the cache folder, fsync, rename), the eviction `remove_file` (guarded by `eviction_never_touches_paths_outside_the_cache`), the HEIC probe's temp file in the cache folder, `create_dir_all` of the app folders in `lib.rs`, the smoke program's temp outputs, and `platform/windows.rs:143`, which opens a file **read-only** with share-all to read its identity. Every other hit is inside a test module. RAW extraction goes through ExifTool `-b` (read-only by the spec). There is no code path that opens an original for writing. **What is missing:** a test that scans a temporary tree, generates every derivative kind (including RAW preview) and compares the bytes and modification times of the originals before and after. It is the first item of TASK-3A (T0, risk 107); until it exists this half of the gate rests on a grep that I ran once.
- **Windows manual pass: done in parts.** The laptop ran 2A C1 to C5 (offline and back), 2B manual checks 1 to 6 (queue, cache cap, folder tree, arrow keys, RAW) and C2. **Not covered:** 125 and 150 percent display scaling, dark and light theme (ORCHESTRATION §6 list), and a viewer zoom (not built). Risk 108 carries them to the Phase 5 Windows pass.
**Verdict (D55, Proposed, owner may veto):** the gate is ticked; tag `phase-2-complete` on the sync-40 commit (like `phase-1-complete` on sync-30); findings carried as risks 103, 107, 108.

### G5. What went wrong in the hand-over (mine, small)

The last session wrote REVIEW-2B-39, NEXT_STEPS-39 and NEXT_STEPS, and told you to copy them from `~/Downloads/`. They did not arrive (your `cp` printed "No such file or directory"; `git status` stayed clean, so nothing was harmed). You merged and tagged from the instructions in the chat, correctly, and the evidence above shows it. **There is no sync-39 in the repo and none is needed: sync-40 is the one that closes TASK-2B, and the sync number in a file name stays tied to the sync that commits it (D45).** I changed two things: (1) NEXT_STEPS-40 starts with `ls -l ~/Downloads/sync-40.zip` and stops you if it is missing, before any `cp`; (2) I also write the pack into the Project's own files, so that a failed download can never leave you without the text (you can open the same files in the Project). The first laptop paste showed the `set` lines failing the way they do in PowerShell; you reran in Command Prompt, and this review uses that run only. Lesson 26 shows how to tell the two shells apart from the prompt.

## Assumptions I made

You asked me to list what I would need that you have not told me; the list was at the top of this session's reply. Still assumed: the C2 memory figures are the Memory column (Mac) and the group's Memory column (laptop); C2 ran on the final code; the laptop was plugged in; you do not veto D54 (no veto was received, and the code is merged), D55 and D56.

## What I do not know

Whether the laptop's grey is thumbnails (a pre-generation job would show it: risk 103); whether a real catalogue's metadata (iPhone HEIC with GPS, DNG, damaged files) will behave like the synthetic one (TASK-3A will find out); whether the app is under 500 MB after hours of use (risk 87: only short runs measured).

## Calibration record (AGENT_PROFILE §4, §6, §7)

- **Rounds:** TASK-2B: round 1 stopped at commit 1 on my 100 ms limit (not counted: my hurdle); the final review gave one FIX (amendment 36); amendment 36 was accepted with the laptop decision pending; amendment 37 was my planned step and ended in ACCEPT, so it **does not count as a round**. **Rounds to accept: 2.** Review sessions: five (35, 36, 37, 38, 40), but only one of them sent work back.
- **Shrink triggers (§6):** (1) three or more rounds: no (two); (2) invented evidence: none found in any 2B review; (3) hollow or deleted test: none (one merged test and two changed mutations in the final review, all closed in amendment 36); (4) ignored stop or forbidden path: none (the one `Cargo.lock` change was approved in advance); (5) a theme half done: none; (6) a review that cannot be finished in two sessions: **not fired, but stretched**: the 8,415-line review read the code at the risk points and not every test body (REVIEW-2B-36 lists what I did not read). **No trigger fired.** §7's test ("accepted in two rounds or fewer with none of the triggers") **is passed**, so the §6 grow rule applies (D56).
- **Size:** five commits and 8,415 lines against a limit of 9,000, four themes; plus amendments of about 630 (A), 313 (B), 6 (lockfile) and 59 (E1) lines. The size was not what cost rounds.
- **Whose hurdles:** mine: the 100 ms and 600 ms lines, CI cut points, the late request for the laptop number, the cross-harness comparison (all recorded and turned into rules, lessons 22 to 25), and the lost sync-39 hand-over. The agent's: unlisted renames and changed mutations (closed), a Windows-only test fixture (fixed), the changed meaning of `default` not reported (closed in amendment 37's E2), a Windows-only dead-code warning that reached `main` (risk 106, small).
- **Hypotheses:** H1 supported (amendment 37: no invented evidence, complete ids); H2 supported (MA37 failing, then reverted); H3 supported (E2 waited for green E1; no forbidden path); H4 **supported** (accepted in two rounds with four themes in five commits); H5 no sign (the agent fetched the SQLite pages itself and its comment matches them).
- **Rule for the next task text (lesson 26):** every command block names its shell in its first line and the owner's prompt shape (`C:\...>` is Command Prompt, `PS C:\...>` is PowerShell); a sync hand-over starts with a check that the file exists; a warning that only one OS prints is run on that OS before the task's acceptance, and `pnpm verify` is read for warnings, not only for the last line.
