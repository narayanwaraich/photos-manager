# REVIEW-2B (review of amendment 36, parts A, B, C), sync-37, written 2026-12-08

**Verdict: Parts B and C ACCEPT. Part A delivered as asked (an experiment that ends in my decision, not in a code change). TASK-2B is NOT merged: one thing is still missing, the laptop's numbers for the Part A variants (NEXT_STEPS-37 Part B). After them a very small amendment 37 adopts a setting, or not.**

The agent did what amendment 36 asked, in the order asked, and waited for green CI between the parts (D52 b was honoured; the three non-green runs and the startup failure are listed in the report with causes). The one open gate is a number from your laptop, and that number is not in the agent's hands: the amendment says I decide adoption.

Branch `task/2B`. Final code `e607f9a` (Part B), Part C `5790cae`, report header commit `64809cf` (from your terminal; this time the report header names the hashes correctly). Final CI: `47905137948` green on `e607f9a`; Part A's own CI run `47894823209` failed (cargo deny advisories RUSTSEC-2026-0649 and RUSTSEC-2026-0650, plus a macOS runner cancelled before it was assigned), was handled by the approved `Cargo.lock` exception (`4821ed4`), and a startup failure `47900628698` was retried green as `47901048858`.

```
Verdict: B and C ACCEPT; A delivered, decision pending the laptop; not merged
Scope: ok (45 files, +10,288/-548 including the report; without reports, docs, tasks and Cargo.lock: 42 files, +9,073/-532; only Cargo.lock (6 lines) among the forbidden paths, the approved exception; Cargo.toml, package.json, pnpm-lock, tauri.conf.json, capabilities, .github, deny.toml, AGENTS.md untouched)
Evidence: ok with two small slips (G6); NOT seen: the laptop on the final code, the laptop variants
Safety invariants: ok (V1 never uses the libvips error text; D28 mapping read; 0 production unwrap/expect/panic in the 19 changed .rs files)
Fixes required: none from the agent. Mine: the laptop variants, then the adoption decision (D53)
Decisions needed from owner: none; D53 (adoption rule) may be vetoed
Status updates: STATUS-37 (D53; risks 52 closes, 87, 98, 100, 102 updated; 103 new)
Next: NEXT_STEPS-37 Part B (laptop, about 1 to 1.5 hours, mostly waiting), then a new session "TASK-2B decision (variants)"
```

## What I read, ran, and did not

**Read (shallow clone of `task/2B` at `64809cf`, public repo):** `database/mod.rs` `init_pool` (unchanged: WAL, foreign keys, busy timeout 5000, 5 connections, no `cache_size`, no `mmap_size`); `bench/mod.rs` (the variant selection, the pragma code, the pragma test at line 1150); `image_pipeline/vips.rs` lines 24 to 56 (the corrected comment with its citation and the date); `derivatives.rs` around the error mapping (1098 to 1109) and the limit (line 30); `metadata/mod.rs` (RAW tags, the loop, `looks_like_jpeg`, the tag-order test at line 1335); the diff against `origin/main` (file list, forbidden paths, migrations).
**Ran:** a name check of every task-named RAW test plus the two V1 tests (all present); a scan of the 19 changed `.rs` files for production `unwrap`, `expect`, `panic!` (0 hits outside test code: the 67 hits in `bench/mod.rs` are test-only because `lib.rs` declares `#[cfg(test)] pub mod bench;`, and the `lib.rs` hits are after the test module that starts at line 349); the arithmetic of the benchmark tables below (parsed from the report with a script). `rg` is not installed here, so I used grep and a short Python scan. **I did not run** `cargo test`, any benchmark, or the app.
**From your files:** the laptop terminal log, the Mac terminal log, the agent's report, nine screenshots, the Task Manager recording (I read frames at 28, 38, 41, 46 and 50 seconds). For the two quiet laptop benchmark files I used the numbers in your terminal log; **I did not open `windows\bench-2B-lists-quiet.txt` and `windows\bench-2B-folders.txt` themselves** (bring them with the next batch for the record; the numbers should be identical).
**Did not read:** the keyboard and tree components, most of the test bodies, the second half of `derivatives.rs`, the whole 10,000-line diff line by line.

## Findings

### G1. The laptop is still over the line, and it is not because it was busy (blocking, waits for the variants)

Quiet laptop, release build, 100,000 assets, p50, three runs, on `cd4c197` (the code before Part A; Part A rewrote the benchmark harness, so this is not the harness of the final commit):

| Shape | Run 1 | Run 2 | Run 3 | Earlier (busy) run | D51 line |
|---|---|---|---|---|---|
| `count_assets` | 1,104.2 | 1,240.6 | 1,198.8 | 1,196.0 | 600 |
| `offset_50000` | 1,528.1 | 1,713.4 | 1,656.4 | 2,102.3 | 600 |
| `offset_99800` | 265.0 | 296.5 | 287.9 | 270.7 | 600 |
| `keyset_50000` | 11.7 | 12.2 | 10.0 | 14.3 | |
| first page / offset 0 | about 2.9 / 2.6 | | | 2.93 / 2.44 | |

Laptop folder pages (same runs): first page of a small folder 7.7 to 9.9 ms, first page of the huge folder 3.6 to 4.5 ms, `offset_50000` in the huge folder 146 to 163 ms, count in the huge folder 276 to 314 ms. These pass.
**What the new evidence settles.** (a) **A busy machine is not the explanation.** The earlier run had disk at 98 to 99 percent and memory at 90 percent; the quiet runs have the same numbers within 10 to 25 percent. Your Task Manager screenshot during the quiet run shows disk 1 percent, memory 65 percent, CPU 12 percent, and the benchmark process at 6.2 percent CPU and about 7.9 MB. On a 16-thread Ryzen 7 5700U, 6.2 percent is one core fully busy (100 / 16 = 6.25). So the query runs on one core at full speed and is not waiting for the disk or for memory. (b) **The loop-order guess is dead** (Mac reverse run below). (c) What is left is the **cost per row**: `count_assets` has to look at 100,000 asset rows and, for each, look up its file and its root (the plan lines in the report: `SCAN a`, `SEARCH f USING INDEX sqlite_autoindex_files_1`, `SEARCH r USING INDEX sqlite_autoindex_library_roots_1`). My arithmetic: 1,104 ms / 100,000 rows is **11 microseconds per row on the laptop**, against 27.7 ms / 100,000 = **0.28 microseconds per row on the Mac**, a factor of 40. A factor of 40 is not a faster or slower CPU. It looks like each lookup that misses SQLite's small default page cache (2 MB; as far as I know the SQLite default, and `init_pool` does not change it) turns into a system call to read the page, and on Windows that call is much more expensive. That is a **guess that fits**, not a proof; the variants decide it.
**What is odd and unexplained:** on the laptop the folder-filtered count and offset on the same 100,000 rows are 4 to 10 times faster than the all-photos shapes (count 276 to 314 against 1,104 to 1,240; offset 146 to 163 against 1,528 to 1,713). On the Mac they are about equal. Same SQLite (from `Cargo.lock`), same generator. The difference is in the data layout or the plan shape; I cannot tell which.
**The laptop has not yet run the Part A variants or the final code.** The Mac numbers below are from `60eb136`; the laptop's from `cd4c197`; absolute numbers move between harness versions (see G2), so the decision needs the laptop's **default** variant on the final code next to its variants, in one sitting. That is NEXT_STEPS-37 Part B.

### G2. Part A as built is correct, and the Mac says a larger page cache helps a lot (accepted)

What I checked: `init_pool` is **unchanged** (as the amendment demanded: a measurement, not a change); the variant is read from `PM_BENCH_SQLITE` (trimmed, lower-cased; an unknown value panics, in test code only); the pragmas are applied through `SqliteConnectOptions::pragma` (`cache64` = `-65536`, `cache256` = `-262144`, `mmap256` = `268435456`); a test (`bench_sqlite_variant_pragmas_apply_to_pool_connections`, `bench/mod.rs:1150`) asks the pool for the pragma values; there are three forward runs and one reverse run; memory is read at the end of run 4 while the pool is open. No counter table, covering index or migration was added.
Mac, release, 100,000 assets, p50 in ms (three forward runs, then the reverse run), from the report:

| Shape | default | cache64 | cache256 | mmap256 | nojoin |
|---|---|---|---|---|---|
| `offset_50000` | 22.3 / 22.3 / 22.6, r 22.9 | 21.2, r 21.7 | 21.1, r 21.2 | 21.6, r 21.7 | 22.7, r 22.9 |
| `offset_99800` | 268.5 / 269.2 / 273.0, r 272.1 | **41.9 / 42.1 / 42.2**, r 42.4 | 41.7, r 42.0 | 42.9, r 42.6 | 273.9, r 272.8 |
| `count_assets` | 27.7 / 27.6 / 28.0, r 28.0 | 25.5, r 25.8 | 25.5, r 25.7 | 26.2, r 26.2 | 23.2 (no join) |
| folder `g3` count | 47.2, r 46.8 | 42.9 | 43.3 | 44.4 | |
| folder `g3` `offset_50000` | 25.5, r 25.1 | 23.1 | 23.2 | 23.6 | 25.2 |

Memory at the end of run 4, `vmmap` physical footprint: default 9.28 MB, cache64 61.5 MB (+52 MB), cache256 61.6 MB, mmap256 8.02 MB (mapped file pages are not counted by `vmmap` the way Windows counts them).
**What this shows.**
- **The reverse run kills the loop-order hypothesis**: `offset_99800` is 272 ms in reverse order as well, and `offset_50000` 22.9 ms. The order of the loop is not the cause.
- **A bigger page cache or a memory map cuts the slow Mac shape (`offset_99800`) from about 270 to about 42 ms (6.4 times)** and everything else is equal or a little better. That is real evidence that the Mac's slow shape is page-cache misses, which supports the guess in G1; it does **not** show the laptop's shape is the same thing (the laptop's slow shape is `offset_50000` and `count_assets`, not `offset_99800`).
- **The join to `library_roots` costs about 4 ms of 27.7 on the Mac** (nojoin count 23.2 ms): not worth removing for the Mac; the laptop variant will say if it matters there.
- **cache64 and cache256 use the same 61 MB**: the database file is smaller than the cache, so both fill the same pages (my reading of the numbers; I did not check the file size). So `cache64` is the cheaper name for the same effect.
- **A warning about absolute numbers.** The Mac default here (`offset_50000` about 22 ms, `offset_99800` about 270 ms, count 27.7 ms) is the **opposite pattern** of the A1 run on `65486a5` (137.8, 46.6 and 103.1 ms). Commit, harness and data all changed in between and I cannot say which moved the numbers; I take only same-run comparisons from these tables (default against variant, forward against reverse).

### G3. Risk 52 closes: the laptop agrees with the Mac about V1 and four workers (accepted)

Laptop, release, on `cd4c197`, `bench_thumbnail_throughput` (files per second at 1, 2 and 4 workers; 2 to 6 MB inputs): **V0** 8.15 / 9.10 / 8.92; **V1** 8.85 / 15.49 / 29.38. V1 at two workers is +70 percent over V0 (the rule asks 25), and the best count is four (the cap); 90 percent of 29.38 is 26.4, which two workers (15.49) do not reach. Mac, same rule: V0 36.5 / 44.2 / 44.2 and V1 37.6 / 74.5 / 133.9 (three repeats later: V1 at four workers 125.7 to 133.9). Same decision on both machines: **V1, 4 workers**. The recording shows the benchmark process at about 55 MB at four workers while the whole machine stayed at 62 to 66 percent memory and 13 to 36 percent CPU; so the 8 GB laptop has room.
The laptop's 29.4 files/s is below the spec §15 target of 50 per second; the Mac is above it. **I record the numbers next to the target and make no claim** (the synthetic files, one machine each, short runs). The two timing tests ran **30 of 30** on the laptop (`concurrent_requests_for_one_asset_generate_once` and `parallel_failing_and_succeeding_decodes_report_their_own_outcome`). Risk 52 closes with this review.

### G4. Parts B and C: accepted

**Part B (the libvips comment and citation):** the comment on `read_vips_error` (`vips.rs` about lines 24 to 56) now says what V1 does (the mutex is held only around reading and clearing the global error buffer), cites the libvips Threading page and says "verify before use, checked 2026-12-07", and states the D28 guarantee. The broken-V1 demo is **deterministic: red 30 of 30**. The 30-of-30 loops for the V1 tests are in the report. **Part C (the RAW names):** all nine task-named RAW tests exist under the task's names, plus the tag-order test (`raw_prefers_largest_listed_tag_over_thumbnail`, asserting `["-JpgFromRaw","-PreviewImage","-OtherImage"]`); MD1 and MD2 were run as the task wrote them with raw failing output; section 7 lists the renames; no "proposed next task" section; no §15 claim (the §15 sentence is gone); header ids are right; seven non-green runs are listed with causes (three failures, three cancelled, one startup failure). This closes risk 102.
**Nits, not blocking, nothing to fix now:** one sentence in the new comment is garbled; the tag loop in `extract_raw_preview_with` ends on an **error** from an earlier tag instead of trying the next (`fetch_tag(...).await?`), so a failing `JpgFromRaw` read would stop the chain; up to three ExifTool runs per RAW file. They go on a list for the next metadata task.

### G5. The laptop's `pnpm verify` is green on `cd4c197` only

`REQUIRE_HEIC=1 pnpm verify` on the laptop: Rust 285 passed, 11 ignored; 50 frontend tests; `AGENTS.md` 7,439 characters, on `cd4c197`. The Mac's, on `64809cf`: 294 passed, 11 ignored; 50 frontend. The tests added after `cd4c197` have not run on the laptop (CI passed them on Windows; CI does not run the HEIC gate). The laptop re-runs verify on `64809cf` in NEXT_STEPS-37 Part B.

### G6. Report slips (small)

The owner commands in the report's section 8.2 would have given you wrong files: (1) they leave out the four `set` lines of this project, which every laptop command needs; (2) they write the output files in the repo root (`windows-bench-list-<variant>.txt`) and not in `windows\`; (3) they have no `2>&1`, so the benchmark's `BENCH` lines that go to the error stream would not be saved. I rewrote them in NEXT_STEPS-37. Cosmetic: the report shows 1-decimal numbers in places where the raw log has more (my table uses the raw log). No invented output found.

### G7. Your manual checks 1 to 6 (both machines): pass

| | Laptop | Mac |
|---|---|---|
| 1 cold fast scroll, Q1 strip (requested / started / completed / dropped / failed / queued max) | 844 / 759 / 759 / 85 / 0 / 130 (cache 9 MB, 46.2 fps, worst 83 ms) | 99 / 91 / 91 / 8 / 0 / 20 |
| 3 cache cap | 78 to 45 MB, tiles still show | 70 to 45 MB, tiles still show (the "after" was not screenshotted) |
| 4 tree, filter | ok; offline row text "Not available while the folder is offline" seen | ok; no USB disk, so the offline text was not seen on the Mac |
| 5 arrows, Tab, Enter, Esc | ok | ok |
| 6 RAW | "All ok"; a `pm-raw-copy` root is in the tree | "All ok" |

In every strip `requested = started + dropped`: 844 = 759 + 85, 99 = 91 + 8; the drops of the queue are counted and none marked a tile `error` (failed = 0). That is the design of D50 working in the app, which nobody had seen. **Two new numbers:** (1) a sustained cold scroll through `cat-100k` on the laptop (your extra run): average 39.8 fps, worst frame 149.9 ms, 48 of 360 frames over 20 ms, requested 18,125 / started 15,935 / dropped 2,190, CPU 46 percent, memory 320 MB (whole group). That is not a failure (the grid kept filling and nothing froze), but it is the worst picture of the grid so far and the first time the laptop's cold decode is felt while dragging: **new risk 103**. (2) Mac memory group: 270.2 + 25.7 + 8.6 + 147.1 = about 452 MB against 233 MB earlier; it was measured after heavy scrolling and I do not know if it settles (risk 87, no budget yet).
Still not seen: R11(b) on real old `error` rows (unchanged); a Mac offline row; the Mac cache figure after the 50 MB preset.

### G8. "Changes detected" did not come back in the control (risk 100)

The control experiment (300-file `ctl-a` and `ctl-b`, plus removing and re-adding `cat-100k`) did not show the card text on the Mac. Together with the earlier sightings, risk 100 stays open at low priority. **A new, unproven hypothesis:** something outside the app (a search indexer or an antivirus) touches the freshly generated files a few seconds after they are written, and the watcher sees that. It fits "a rescan solved it" and "not seen with older folders", and it fits nothing else I have. If it comes back, write down: the time, the folder, and whether thumbnails or a scan had just made files there.

## Assumptions I made

You asked me to list what I need to know that you have not told me; that list is at the top of my reply. Until you answer, I took these assumptions, and each one can change a sentence of this review: (1) the laptop was plugged in and on its normal power mode during the quiet runs (if it was on battery or "Best power efficiency", the 6.2 percent single-core reading still holds but the speed might be understated); (2) the three quiet runs and the laptop's verify are on `cd4c197`, as the logs say; (3) you waited the full three minutes after each scan in the control; (4) the 270 MB Mac figure was taken right after scrolling.

## Decisions

- **D53 (Proposed, owner may veto), the adoption rule for the SQLite settings, written before the laptop numbers exist so that I cannot bend it afterwards.** A variant (mmap256, then cache64, then cache256; `default` and `nojoin` are measurements, not candidates) is adopted in `init_pool` if on the laptop, in **all four runs**, p50 is **under 600 ms** for `count_assets`, `offset_50000` and `offset_99800` at 100,000 assets **and** for the huge folder's count and `offset_50000`; on the Mac no operation is **more than 10 percent slower** than `default` (already true for all three variants, see G2); and the extra memory (the `WorkingSet64` line the benchmark prints, default against variant) is **under 300 MB**. Preference when several pass: mmap256, then cache64, then cache256 (smallest memory first). If **none** passes, nothing is adopted, TASK-2B waits, and you and I choose between a counter table, a covering index and a different join order, each of which costs a migration or a bigger change. If one passes on the laptop but the Mac gets slower than 10 percent, the same stop applies. The adoption itself is a tiny amendment 37 written by me: the pragma in `init_pool`, a test that asks the pool for `PRAGMA cache_size` and `PRAGMA mmap_size`, one mutation showing that test failing when the pragma is removed, and nothing else.
- **D52, D49 to D51:** stand. D52 (b) was followed.
- **Merge:** one squash after amendment 37 (or the decision to stop), the laptop's verify on the final commit, and green CI on both OSes.

## What I do not know

Whether the laptop's slow shapes are page-cache misses (the variants answer it); whether adopting a variant is enough on its own; why the laptop's folder pages are 4 to 10 times cheaper than the all-photos pages; whether the laptop's cold-scroll jank (risk 103) is the decoder or the 8 GB; whether the Mac's 452 MB settles; what causes "Changes detected"; the code I did not read.

## Calibration record (AGENT_PROFILE §4 and §7)

- **Rounds:** TASK-2B has had one FIX review (2026-12-06). This review accepts amendment 36 in one round, so the count is **two rounds to accept, if amendment 37 closes without another FIX**. Amendment 37 is a step I planned (D52: the orchestrator decides adoption) and not a finding against the agent; **it does not count as a round** (a hurdle that is mine). **No stop condition**, **no forbidden path** (the `Cargo.lock` change is the approved exception), **no invented evidence**, **0 questions** in this round.
- **Size:** the whole branch against `origin/main` is 42 files, +9,073/-532 without reports, docs, tasks and `Cargo.lock` (45 files, +10,288/-548 with them). That is 0.8 percent over the task's 9,000-line limit; the last review counted 8,415 with the report's own path filter (F5c of REVIEW-2B-36), so the two counts are not comparable and I did not measure the amendment alone. The excess comes from work the amendment asked for (benchmark variants, V1 comment and tests), so I record it and do not count it against the agent.
- **Blocking findings by class:** none against the agent. **Report statements without a source:** none found; section 8.2's owner commands were wrong in three ways (G6). **Real code defects:** none found in what I read; one design nit (the tag loop stops on an error). **Failures found only on the laptop:** none yet on the final code (not run).
- **Whose hurdles:** the CI cut points and the laptop line were mine (and are fixed); the three advisory and runner failures of Part A were not the agent's (new advisories and a runner that never started); the owner-commands slips are the agent's, small.
- **Shrink triggers (§6):** (1) three or more rounds: no (two); (2) invented evidence: none; (3) a weakened or hollow test: none found; the earlier merged-test concern is closed by the nine named tests; (4) stop condition or boundary: none (the `Cargo.lock` change was approved in advance); (5) a theme half done: none; (6) a review that cannot be finished in two sessions: no. **No trigger fired.**
- **Reading for §7:** provisional. If amendment 37 (or my decision to stop) closes without a FIX, TASK-2B is accepted in **two rounds with no trigger**, which is the grow rule of §6 for a task of this size. I will say so when it is merged, not before.
- **Hypotheses:** H1 supported (no invented output, no forbidden claim, header correct); H2 supported (MD1 and MD2 as written, shown failing, the broken V1 deterministic at 30 of 30); H3 supported (the one forbidden file was changed only after approval); H4 supported so far; H5 no sign (the advisories were new, not stale code).
- **Rule for the next task text:** a decision that depends on numbers from two machines names, before the task, the rule that decides and who runs which machine; **the owner commands in a report are checked by me and rewritten, never pasted** (they cost nothing to get wrong and a lot of time to find).
