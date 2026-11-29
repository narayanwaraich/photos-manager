# REVIEW-1G (round 3) — 2026-11-28

**Verdict: ACCEPT.** All six round-3 items (R1 to R6) are done; the evidence I could check holds up; your manual checks closed the four defects they were written for. Two things stay open as low risks, not blockers: the raw filesystem event behind O2 was never seen (the probe saw none), and the real cause of the slow first availability check at start-up is still unknown.

Branch `task/1G`, HEAD `7647552`. Commits: R4 `5c6612d`, R3 `52d4cea`, R1 `d5e6a43`, R2 `a7084ec`, R5 `1f3e2a0`, R6 `33c6e9d`, report `c8763b4` and `7647552`. CI run `46144882039` (HEAD `7647552`): green, from the owner's terminal.

```
Verdict: ACCEPT
Scope: ok
Evidence: ok; gaps listed below (none blocking)
Safety invariants: ok (removal still deletes every row of the root; watcher never writes catalogue rows; no production unwrap/panic added in what I read)
Fixes required: none
Decisions needed from owner: none open (D37 and D39 answered; D38 amended, below)
Status updates: STATUS compact rewrite (sync-28); risks 65, 68, 70 close with the merge; 66 low; 69 and 71 stay open as watch items; new risk 73
Next task: owner's merge and sync-28; then the Windows manual pass that closes Phase 1
```

## Scope

I cloned the branch and compared `git diff --name-only 85be172 HEAD`. Every path is allowed: one new migration, `commands/app_info.rs`, `commands/roots.rs`, `database/mod.rs`, `database/roots.rs`, `library/availability.rs`, `library/roots.rs`, `watcher/backend.rs`, `watcher/manager.rs`, `watcher/scheduler.rs`, `watcher/tests.rs`, `src/components/LibraryFolders.tsx`, `src/lib/scanText.ts`, `src/lib/scanText.test.mjs`, `reports/REPORT-1G.md`. A grep for the forbidden paths (`Cargo.toml`, `Cargo.lock`, `deny.toml`, `tauri.conf.json`, capabilities, `.github`, `scripts/`) found nothing. Exactly one migration was added (`20261128000000_add_foreign_key_indexes.sql`); the older four are unchanged. Code diff `85be172..33c6e9d`: 14 files, +776/-52. Per item (added/removed lines, from the report): R4 264/4, R3 114/17, R1 118/3, R2 106/7, R5 118/11, R6 56/10.

## Round-3 items

| Item | Result | How I know |
|---|---|---|
| R4 FK indexes | **Accepted** | Migration holds exactly the four `CREATE INDEX IF NOT EXISTS` lines I asked for (`files(folder_id)`, `folders(parent_id)`, `assets(primary_file_id)`, `asset_files(file_id)`). Report: `remove_root_scale` took 55.771 s without the migration and 0.261 s with it; `EXPLAIN QUERY PLAN` shows the indexes used; R4 mutation shown failing and reverted. **You** removed the 62,874-file root in under 2 s (the stopwatch, your step 5c). Migration count assertions moved from 4 to 5. |
| Schema guard (D38) | **Accepted, narrower than D38** | `test_cascading_foreign_keys_have_leftmost_index` walks every table with `PRAGMA foreign_key_list`, `index_list`, `index_info`, ignores partial indexes, and names table and column when it fails. It requires an index for every **CASCADE** foreign key. A non-cascade foreign key must be exactly `library_roots.volume_id`, otherwise the test fails. So D38 is amended (below). The report credits an "owner clarification 2026-11-28" for this narrowing; I cannot verify it, see the questions at the end. |
| R3 counts | **Accepted** | `count_files`, `count_folders`, `count_assets` and the two summary subqueries all use `status != 'missing'`; the asset count also requires the file not missing. `delete_root` is unchanged and removes everything. Your step 5d: the card and the Remove dialog agreed (62,874 / 907 / 62,874), and after you deleted a file the card said 5, not 6. |
| R1 never-scanned | **Accepted** | `changes_detected && last_scan_at_ms.is_some()` in the list path, the relocate path and the manager tick; `decide_next_auto_scan` filters on `last_completed_scan_at_ms.is_some()`. `last_scan_at_ms` has one writer (`database/scan.rs`, after a completed scan). R1 mutation shown failing and reverted. Your step 5d.1: no "Changes detected" label on the new folder. |
| R2 probe | **Accepted as a diagnostic, question not answered** | `watch_probe` (ignored test) saw 0 raw callbacks in both runs, so the classifier was correctly left unchanged (my rule: change it only if the probe proves the culprit kinds). The event that fired in round 2 remains unexplained; R1 makes it harmless for first scans. |
| R5 time on the line | **Accepted** | `formatAutoScanResultLine` gives "Started automatically at HH:MM:SS: scan completed." from `finishedAtMs`, 24-hour local time; 4 unit tests pass. Your step 5d: the second automatic scan finished at 21:57:22, about 1 min 56 s after the first (21:55:26). O5 is closed. |
| R6 "Checking…" | **Accepted, cause not found** | `getReachabilityLabel`: Active plus unreachable gives "Checking…", other statuses "not reachable", reachable gives nothing; Scan is disabled with the reason "Checking folder availability…". The slow-stage `eprintln!` (over 500 ms, per stage) is in place. No `stage` line appeared in your terminals, so I do **not** know why the first check was slow (see risk 71). |

## Evidence I accepted

- Mac `pnpm verify` at `7647552`: 212 tests, 208 passed, 4 ignored; every step green; no DEP0190 warning. `git status --short` showed only the two working-tree docs (below).
- Mac 30-run loop of `real_watcher_detects_new_file_smoke`: 30 of 30 `ok. 1 passed` (2.36 s typical).
- Laptop `pnpm verify` at `7647552`: 208 tests, 204 passed, 4 ignored; includes `test_child_killed_after_timeout_windows`. `git status --short` empty. `git branch --list` has no `task/1G-m4test`: the demonstration branch from round 2 is gone.
- Laptop 30-run loop: 30 lines, all `ok. 1 passed`, the `find /c` line says 30.
- Test counts differ by 4 between the machines (212 and 208) because some tests are `#[cfg(unix)]` (risk 67); both ignored counts are 4.

## What I did not get, or could not check (none blocking)

1. The first 5d wait was 38 s, not the 60 s I asked for. The label was absent at 38 s and still absent later, so I accept it, but it is weaker than asked.
2. No stopwatch screenshot for Remove; I have your words ("under 2 seconds") and the report's 0.26 s at 20,000 files.
3. No `date` outputs from step 5d.3 and 5d.5; the order of events is taken from the card times, not from the terminal clock.
4. Step 5d.6 (untick, Remove, `rm -rf ~/Pictures/pm-test-watch`) is not reported.
5. The report calls the modified `docs/STATUS.md` and the untracked `reports/REVIEW-1G.md` in the Mac tree "pre-existing". That fits the diff sizes (the Windows pull and the Mac diff differ by exactly that file), and I believe they are the copies of my documents that you put there. The earlier clean status at step 1 (empty `git status --short`) conflicts with "pre-existing"; I ask you to confirm.
6. The "owner clarification 2026-11-28" in the report (guard scope) I could not trace to anything you wrote to me. See the questions.

## What I read, and what I did not

**Read this round (full or the relevant functions):** the new migration; `database/roots.rs` (counts, summaries, `delete_root`); `database/mod.rs` (the guard test and the migration-count asserts); `commands/roots.rs` (list and relocate paths); `watcher/manager.rs` (tick), `watcher/scheduler.rs` (`decide_next_auto_scan`); `database/scan.rs` line 619 (the only writer of `last_scan_at_ms`); `library/availability.rs`; `src/lib/scanText.ts` and its test file; `src/components/LibraryFolders.tsx` lines 80 to 150 (mount and polling); `src/main.tsx`; the diff stat and path lists; your verify logs, loops, terminal pastes and screenshots 1 to 7; the report's round-3 section. **I did not:** run any Rust test or the app myself; read `watcher/tests.rs` or `library/roots.rs` test bodies line by line (about 400 added lines); read `watcher/backend.rs` changes beyond the probe's shape; read the 3,126-line report in full.

## Findings that do not block

**F1 (watch).** *The start-up label (O4) is fixed in words only.* A plausible mechanism: `main.tsx` wraps the app in `React.StrictMode`, which in development runs effects twice, so `list_roots` starts two availability checks at once; the per-root in-flight guard answers the second one `Unknown` at once, and the card shows "Checking…" until the next 5 s poll. This is a hypothesis; the `stage` log never printed, which also fits a fast check. If true, the 2 to 3 s delay is a development artefact and the packaged app (no StrictMode double effect) should not show it.

**F2 (new low risk 73).** If a root's check keeps returning `Unknown` (a hung network share, say), the card shows "Checking…" and Scan stays disabled with no way out except waiting. The honest wording was the point of R6, but "forever" is not honest either. Not for 1G; design it with the Phase 2 UI or with network-share support (risk 53).

**F3.** `eprintln!` is still the only logging (round-1 note); revisit when logging is designed.

## Decisions

- **D37 (round 3 inside 1G):** you said "do what you think is right". It stands, **Accepted**. The squash commit message must say that it also holds a catalogue migration and a count change (NEXT_STEPS has the text).
- **D38 (amended):** every `ON DELETE CASCADE` foreign key has an index whose leftmost column is the child column, enforced by `test_cascading_foreign_keys_have_leftmost_index` for all tables, present and future. A non-cascade foreign key needs no index, except that the test lists `library_roots.volume_id` by name as the one allowed exception and fails on any other. The first sentence of the old D38 ("every foreign key") was wider than what the test enforces; the narrower rule is the one that is true and testable.
- **D39 (Accepted):** you agreed, I agree. A root that never completed a scan has no "changes detected" and is never auto-scanned; its first scan is always the owner's Scan button; counts exclude `missing` rows; removal deletes every row. My reasons are in the reply of this session: a first scan of a large root takes minutes and a lot of disk and CPU, the owner should choose when; and a watcher mark made before the first scan says nothing about the catalogue (there is none).

## Calibration record (AGENT_PROFILE §4)

- **Rounds to accept: 3** (round 1 FIX small, round 2 FIX, round 3 ACCEPT). **Shrink trigger 1 fires** (three or more rounds). Whose hurdles: round 1 B1 (a licence nobody had checked) was in nobody's task file, mine to anticipate; B2 (Windows test never shown failing) and B3 (report slips) were the agent's. Round 2's O1 (missing indexes) is from 1A's schema and my task design never asked for a scale test; O3 (counts) is from 1C and 1D queries; O4 from 1F semantics; O5 is my evidence gap (my manual check could not tell two identical screenshots apart); O2 (a first-scan state nobody guarded) was 1G's Theme A, the only round-2 defect that is the agent's own. Trigger 1 stands because rounds 1 and 2 each had at least one finding that was the agent's. The next task goes back one size (at most two themes, about 6,000 changed lines) and carries the lessons below.
- Blocking findings by class: report claims without a source, 3 slips in round 1, none in rounds 2 and 3 (H1 not contradicted); a test that never failed (B2, closed); real defects: one (O2). Failures found only on the laptop: none in 1G. Stop conditions: honoured (the cargo-deny stop in round 1 was exactly as the task asked). Forbidden paths or secrets touched: none. Invented output: none seen in round 3; the "owner clarification" is the one statement I could not trace (risk 26 note, below).
- Size: about 3,500 lines for the three themes in rounds 1 and 2 (31 files), +776/-52 in round 3. What the agent found hard: the cargo-deny stop; the Windows kill test; the probe on macOS (saw nothing).
- H1 fewer unsupported statements: supported in rounds 2 and 3, one untraceable attribution in round 3. H2 hollow tests: B2 was a hollow test that the agent then proved real; the R1, R4 mutations were shown. H3 stop conditions: supported. H4 two rounds or fewer: **not supported** (3). H5: no sign.

**Lessons for task writing (mine):** (1) every destructive or bulk operation gets one scale test with a real-size root before acceptance; (2) every manual check that compares two screenshots needs something on the screen that differs (a time, a count); (3) a task that adds a state shown in the UI ("changes detected") says what the state is before the first scan, and what the counts mean for rows marked `missing`.

---

# REVIEW-1G (round 2) — 2026-11-28

**Verdict: FIX (round 3).** Round 2 did what I asked and its evidence is good. Your own manual checks then found four real defects. Two of them are not 1G's fault but were exposed by it. Nothing is lost or corrupted; the merge waits for one more fix round.

Branch `task/1G`, HEAD `85be172` (round-2 report), `eab2e4e` (deny.toml exception), `f034d23` (round-1 report), Theme A `b7de6b5`, Theme B `fa17884`, Theme C `e36bc72`.

## Round-2 items (all closed)

| Item | Result | How I know |
|---|---|---|
| F1 `deny.toml` | **Accepted** | Diff `f034d23..85be172` for `deny.toml` is the 4 added lines I asked for: a per-crate exception `{ crate = "xxhash-rust", allow = ["BSL-1.0"] }` with the reason comment; global allow list unchanged; no pin of `notify`. CI run `46034567663`: cargo deny, macos-arm64, windows-x64 all `success` (owner's terminal). |
| F2 report fixes (a to g) | **Accepted** | Grepped the report at `85be172`: no `<HEAD commit` placeholder; no `steps/NNN` paths; the only "condensed" labels say "NOT evidence"; the M4 row says the Windows test was only seen passing and the owner demonstrates it; `## Owner decisions` exists with the BSL-1.0 line; the `grep`/`rg` note is in the report (twice). Two rows read "code met, manual check pending (owner)". |
| F3 push, CI, scope | **Accepted** | Owner's `git diff f034d23 --stat` lists only `deny.toml` and `reports/REPORT-1G.md`. Status clean. |
| B2 Windows kill test shown failing | **Accepted** | `m4-windows.txt`: with the three kill lines removed, `test_child_killed_after_timeout_windows ... FAILED` at `src\metadata\mod.rs:1074`: "Windows child process 7820 is still alive in tasklist output". The test can see a leaked child. (Cleanup of the throwaway branch is not shown in the evidence; round-3 laptop step checks it.) |
| 30-run loop, Mac | **Accepted** | 26 + 3 + 1 = 30 runs, all `ok. 1 passed`, 2.36 to 2.38 s. |
| 30-run loop, Windows | **Accepted** | `loop-1G.txt` has 30 lines, all `ok. 1 passed` (2.27 to 2.38 s). The `find /c` line was not pasted; I counted the lines. |
| Double scan of "Research Project" (risk 66) | **Not reproduced** | Both scans: 0 new, 0 changed, 62874 unchanged, 0 moved, 0 marked missing, 24636 skipped by rule, 0 warnings. The old "16326 changed" stays unexplained; I downgrade risk 66 to a low watch item. |
| Check A (hidden window) | **ok** | Owner: normal. One clean start is weak evidence for a rare race; I keep risk 55 open as "fixed in code, one clean manual start". |

## What the owner found (Check B and the Remove aside)

| # | Observation | My finding | Whose bug |
|---|---|---|---|
| O1 | **Remove "Research Project" hangs on "Removing…" for 10+ minutes; Cancel is disabled** | Root cause found, see below: missing foreign-key indexes make the cascade delete quadratic. Not a UI bug. | Schema from 1A (`20261116000000_create_phase1_catalogue.sql`); exposed by a 62k-file root. |
| O2 | **Freshly added, never scanned folder shows "Changes detected since the last scan"** | The watcher marks any non-skipped event. Nothing checks that a scan ever happened, so the label is wrong by definition, and the scheduler would auto-scan the folder (it has no guard either). Which raw event fired is **not proven** (see R2). | 1G (Theme A). |
| O3 | **File count stays 6 after deleting a file** | The scan marks the file `missing` (D27: rows are never deleted). The card count is `COUNT(*)` over all rows, `missing` ones included. By design of the query, wrong for a human. | 1C/1D query; exposed by 1G's check. |
| O4 | **"Not reachable" for 2 to 3 seconds at start** | `list_roots` gives each check 2 s (`DEFAULT_REACHABLE_TIMEOUT`); a check that times out becomes `Unknown`, which the DTO reports as `reachable: false`, and the card says "not reachable" and disables Scan. 1F's rule (an unknown check must not change stored status) is respected, but the label is dishonest. Why the first check takes more than 2 s is **not known** (`describe_volume` is plain `statfs`/`getattrlist`, so I suspect the first `is_dir` on `~/Documents`; unproven). | 1F semantics. |
| O5 (mine) | Check B step 5 is **not proven** | The last two screenshots are identical ("Started automatically: scan completed."). The card has no time, and the count could not move either way. I cannot tell whether the second automatic scan ran. | 1G UI. |

Everything else in Check B worked: steps 2 to 4 (a new copy produced "Changes detected" with the count unchanged at 5; ticking auto-scan produced an automatic scan and 6 files). Check B step 1 expected "watched" wording; the card shows no watching indicator when the state is `on`, which is as the report said.

### O1 in detail (measured, not guessed)

`DELETE FROM library_roots` cascades to `folders` and `files` (`ON DELETE CASCADE`), and each deleted `files` row cascades to `assets.primary_file_id` and `asset_files.file_id`. SQLite does **not** create an index on a foreign key's child column. The schema has no index on `files(folder_id)`, `folders(parent_id)`, `assets(primary_file_id)` or `asset_files(file_id)` (the primary key `(asset_id, file_id)` cannot serve a lookup by `file_id`). So every deleted file scans the whole `assets` table and the whole `asset_files` table: n x n work. With 62,874 files that is about 8 billion row visits, inside `BEGIN IMMEDIATE`, which holds SQLite's single write lock the whole time.

I ran the repo's own four migrations in Python's `sqlite3` (foreign keys ON) with one asset per file and deleted the root:

| files (= assets) | no extra indexes | with the four indexes |
|---|---|---|
| 2,000 | 0.344 s | 0.016 s |
| 4,000 | 1.122 s | 0.026 s |
| 8,000 | 4.147 s | 0.057 s |
| 16,000 | 17.225 s | 0.116 s |

Time quadruples whenever the rows double. Extrapolated to 62,874 rows with my narrow test rows: about 4.5 minutes; real `assets` rows have about 25 columns and are much wider, so "more than 10 minutes" is consistent. Limits of this test: Python's SQLite version, not the app's; my rows, not your data. The mechanism (no index on the child column) does not depend on either. After your restart "Research Project" was back with all 62,874 files, so the interrupted transaction rolled back cleanly; no data was lost.

Cancel being disabled is by design from 1E (a started database transaction cannot be safely interrupted from the UI). Once removal takes well under a second, the button does not need to change.

## Decision D37 (Proposed; owner may veto)

Fix all of O1 to O5 inside 1G, as round 3, instead of merging 1G and opening another task. Reasons: one squash-merge for you, every defect was found by 1G's own manual checks, and each fix is small. The honest cost: the squash commit titled 1G will also contain a catalogue migration and a count change that are not about watchers. The report must say so in its own section. Alternative if you veto: merge 1G after R1 only and move R3 to R5 into a new task 1H.

## Round-3 scope (agent)

- **R1** A root that never completed a scan reports no "changes detected" and is never chosen by the automatic scheduler (the watcher keeps running).
- **R2** Reproduce the unexplained first event on the Mac with an `#[ignore]` probe, paste the raw events, and narrow the classifier **only** if the probe proves the culprit kinds.
- **R3** One definition of "files" for the card and the Remove dialog: rows not marked `missing` (same for folders and assets). Removal still deletes every row.
- **R4** New migration (one new file, existing migrations untouched) adding the four foreign-key indexes, a schema guard test that fails when any foreign key lacks a covering index, and a scale test.
- **R5** The last-job line shows the finish time, so an automatic scan can be told apart from the previous one.
- **R6** A root whose check timed out (status Active, not reachable) shows "Checking…", not "not reachable"; log slow checks with the stage that was slow.

Allowed: `src-tauri/src/`, one new file in `src-tauri/migrations/`, `src/`, `docs/ipc.md` if a contract sentence changes, `reports/REPORT-1G.md`. Forbidden: `Cargo.toml`, `Cargo.lock`, `deny.toml`, `tauri.conf.json`, `src-tauri/capabilities/`, `.github/`, `scripts/`, any existing migration.

## What I read, and what I did not

**Read this round (full or the relevant functions):** `watcher/backend.rs`, `watcher/debounce.rs`, `watcher/scheduler.rs`, `watcher/manager.rs` lines 60 to 227, `scanner/classify.rs` (`should_skip_event_path`), `library/roots.rs` (`list_roots*`, `preview_remove_root`, `remove_root`), `commands/roots.rs` (remove path, command wrappers), `database/roots.rs` (delete and count queries), `library/availability.rs` (timeout and outcome), all four migrations (grepped for tables, keys, indexes; the catalogue migration read from line 25 to 110), the front-end grep for the Remove dialog and reachability label. **I ran:** a timing experiment on the real migrations (above). **I did not:** run any Rust test or the app; read `scanner/mod.rs` or `jobs/mod.rs` beyond greps; read the front end beyond greps; read the 160 KB report beyond the greps listed in F2.

**Report check on Round-1 gaps:** in round 1 I had not read `backend.rs`, the logic of `debounce.rs` and `scheduler.rs`. I have now. No production `unwrap`/`panic!` in what I read this round; `watcher/` never writes catalogue rows.

## Calibration record (AGENT_PROFILE §4)

Round 2: perfect scope (2 files), no invented output, every F item verifiable by grep or the owner's terminal. The agent's closing summary said the report has a `rg` note, and it does. Weak spot of the *task design*, not the agent: 1G's manual checks assumed the first-scan state of a folder and a small catalogue; the catalogue schema had never been exercised with a 62k-file root and a Remove. Lesson for task writing: every destructive or bulk operation gets one scale test with a real-size root before acceptance.

---

# REVIEW-1G (round 1) — 2026-11-27

**Verdict: FIX (small).** Code and tests look sound where I read them; three blocking items, none of them a rewrite.

Branch `task/1G`, HEAD `f034d23` (Theme C `e36bc72`, Theme B `fa17884`, Theme A `b7de6b5`, report `f034d23`). About 3,500 inserted lines in 31 files against main (`52a615e`).

## Evidence I accepted
- Mac `pnpm verify` at `f034d23`: 206 tests, 204 passed, 2 ignored, all steps green, no DEP0190 warning.
- Laptop (Windows) `pnpm verify` at `f034d23`: 202 tests, 200 passed, 2 ignored, all steps PASSED; the Windows-only tests ran (`test_child_killed_after_timeout_windows`, `real_watcher_detects_new_file_smoke`, `concurrency_limit_is_two`, `stderr_flood_does_not_block_or_masquerade_as_timeout`). `status-after-verify11.txt` empty.
- CI `45929623693`: windows 200 passed, macOS 204 passed. Theme B CI `45928503558`: all 3 jobs green.
- 1F manual offline check passed on both OSes (screenshots).

## Blocking (all closed in round 2)
**B1.** `cargo deny` red on `xxhash-rust 0.8.21` (BSL-1.0, the Boost licence, via `notify 9.0.0`). Decision D36: per-crate exception, not a global allow, no pin.
**B2.** Windows kill test never shown failing. Closed by the laptop demonstration (round 2).
**B3.** Report slips (placeholder commit, agent-sandbox paths, condensed loop output, "Met" beside unrun manual checks, the `rg` note). Closed in round 2.

## Notes (not blocking)
- `wait_after_stdout_close_is_inside_the_timeout` is `#[cfg(unix)]`: Windows has no coverage of that behaviour (risk 67).
- `eprintln!` in the auto-scan tick (`manager.rs`) is the only logging; revisit when logging is designed.
- Mac "Research Project" root once showed "16326 changed" on a rescan (risk 66; not reproduced in round 2).
