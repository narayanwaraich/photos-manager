# REVIEW-2B (round 1), sync-35, written 2026-12-05

**Verdict: ACCEPT commit 1 (theme A1), provisional. Not merged. The task continues on `task/2B`.**

The agent did one thing exactly as the task said: it finished A1, got it green on both OSes, measured the 100,000-photo case, saw two figures over my 100 ms limit, **stopped and asked**. That is the stop condition working. The limit was my guess (I wrote 100 ms without saying what it protects), so the hurdle is mine. I replace it (D51) and the agent carries on with commits 2 to 5.

"Provisional" means: A1 is the grid's new base and A2 to D build on it, so nothing is merged until your own A1 check on both machines (NEXT_STEPS-35 Parts B and C) shows the sparse grid behaves, as 2A's manual checks did for the grid then.

Branch `task/2B`. Code `65486a5` (16 files, +1,609/-119, estimate was 2,000). Report commit `db90202` (from your terminal; the report itself does not name it). CI run `47486027347` on `65486a5`: success on 3 jobs, elapsed 15m34s.

```
Verdict: ACCEPT commit 1 (A1), provisional; continue with A2, B, C, D
Scope: ok (diff stat of 4b44937..65486a5 in my clone: 16 files, all allowed paths; no Cargo, package, lockfile, capability, tauri.conf, CI or migration file)
Evidence: ok with slips (N6); not seen: the grid running (N5), the laptop's figures (N2), the dev-only meter running
Safety invariants: ok (production-cut scan of the 5 changed Rust files: 0 hits; no path in the new DTOs)
Fixes required: none to commit 1; changes to the plan are in tasks/TASK-2B-amendment-35.md
Decisions needed from owner: none blocking. D51 below stands unless you veto it
Status updates: STATUS-35 (2B round 1; D51; risks 96 to 99; 52, 93 updated)
Next task: TASK-2B continues (commits 2 to 5), after your A1 checks
```

## What I read, ran, and did not

**Read (shallow clone of `task/2B` at `db90202`):** `database/assets.rs` (the filter, the count query, all six list-query shapes), `commands/catalog.rs` (`count_assets_impl`, the start of `list_assets_impl`), `bench/mod.rs` (the 100k catalogue builder, the measuring loop, the thumbnail throughput loop), `src/lib/gridWindows.ts` (all), `PhotoGrid.tsx` (the total/reset function, the needed-windows computation, the window loader), `database/mod.rs` `init_pool`, the migration index list.
**Ran:** a script that cuts each of the five changed Rust files at its first `#[cfg(test)]` and looks for `unwrap()`, `expect(`, `panic!`, `todo!`, `unimplemented!` in what is above: 0 hits in all five (`lib.rs` is cut at char 0 because the first `#[cfg(test)]` is the bench module line, so I also looked: it has no production hit in what I read; the check there is weak). `git diff --stat 4b44937 65486a5`.
**Did not run:** `cargo test`, any benchmark, `pnpm tauri dev`, `vite build`. **Did not read:** the 548 lines of `bench/mod.rs` outside the parts above (the two JPEG generators' pixel code), the test bodies of the four A1 (c) tests (names and the agent's description only), the rest of `PhotoGrid.tsx` (keyboard, viewer, retry, R9, R10), `schemas.ts`, `index.ts`, `frameMeter.ts`.
**From your files:** your `pnpm verify` on `db90202`: Rust 244 passed, 9 ignored (2A final was 240 passed, 5 ignored: +4 tests, +4 ignored benchmarks: the four A1 (c) tests and the four `bench_*` names, as the task lists them); frontend 28 of 28 (20 before: +5 `gridWindows`, +3 `frameMeter`); `AGENTS.md` 7,439 characters; `git log` and `gh run list` ids match the report. These agree with the report.

## Findings

### N1. The stop (the decision of this review)

At 100,000 assets, Mac, release build (report section 5.2, raw lines): `count_assets` p50 103.1 ms (p95 106.0); `offset_50000` p50 137.8 ms (p95 143.1). Everything the grid does on a normal scroll is far under the limit: first page 0.40 ms, keyset 50,000 deep 1.0 ms, offset 0 0.35 ms. The two slow shapes are the ones the grid uses **once per refresh** (count) and **when you jump** (a deep window), both behind grey placeholders.
**Why they cost what they cost (from the plans, not measured further):** a count and an offset window must visit every row they count or skip; each row is checked against three tables (`files`, `assets`, `library_roots`) for the status rules. The keyset page does not skip, it starts at the cursor, so it is 100 times cheaper at the same depth. This is the price of being able to jump, and lesson 22 explains it.
**Decision (D51, mine, you may veto):** one limit, **300 ms on the Mac at 100,000 assets** for `count_assets`, any offset window and a folder page; the laptop's figures (you bring them, Part C) are judged at the final review, and a figure over 600 ms there means a small A1 fix follows. Why 300: a placeholder that is replaced within about a third of a second is not felt as waiting; I have not measured this on you. **No counter table and no covering index now:** both are schema work with a cost (writes, migrations) to solve something not yet shown to hurt. The agent's Option A.

### N2. Two numbers I cannot explain (not blocking)

`offset_99800` took 46.6 ms but `offset_50000` took 137.8 ms, although skipping 99,800 rows should cost more than skipping 50,000. And `count_assets` grew 32 times for 10 times the rows (3.2 ms at 10,000, 103.1 ms at 100,000). From source: `init_pool` sets WAL, foreign keys and a busy timeout and nothing about `cache_size` or `mmap_size`, so SQLite uses its default page cache; my guess (not proven) is that the files table at 100,000 rows no longer fits it and the order of the calls in the benchmark loop decides which calls find warm pages. The benchmark loop runs the six operations in turn, 50 times, so each operation warms or cools the others. I do not know. The laptop figures and, if needed, one experiment (a larger `cache_size` in `init_pool`, measured) answer it. Risk 98.

### N3. The thumbnail benchmark input is not like a photo

`bench_generate_large_jpegs` printed `min_file_bytes=18398869`: each "4000x3000" test file is 18.4 MB. My task said "at least 1.5 MB" as a floor so they would not be solid colours; the agent made them noise at high quality, 12 times my floor. A phone JPEG of 12 megapixels is a few MB (my estimate, not measured on your files). Noise makes the entropy decoder do far more work, so **9.2 to 9.5 files/s is pessimistic for decoding**. What the numbers do show is real: 9.18, 9.50 and 9.52 files/s at 1, 2 and 4 workers is +3.7 percent for four times the workers, which agrees with the source reading that the whole libvips operation sits inside one mutex (risk 52). The amendment regenerates the files at 2 to 6 MB and reruns the three worker counts at the start of A2. Risk 96.

### N4. One test makes every verify and every CI run longer

`offset_windows_cover_every_asset_once_with_ties` printed "has been running for over 60 seconds" in your `pnpm verify`, which spent 84.8 s in `cargo test` (the report says 100.5 s on the agent's run). CI elapsed on the last two code commits: **9m0s** on 2A's `f3515be` against **15m34s** on `65486a5`. Cause: the test pulls all 500 windows of a 100,000-row catalogue, and each window costs time in proportion to its depth (the same effect as N1), so the whole test costs about 500 times the average depth. This was my text ("all 100,000"). Amendment: the full-coverage test runs on 20,000 rows (a 25-fold saving, since the cost grows with the square of the size); the 100,000-row test keeps the plan and count checks. Risk 97.

### N5. Things in the grid I read and want to see running

From source, not run: `PhotoGrid.tsx` requests windows as the visible range changes, at most 2 in flight (`MAX_IN_FLIGHT_WINDOWS`), with no delay and no way to cancel one in flight; during a drag it starts requests for every window the thumb passes, newest-needed first, and discards answers for a stale generation. That is bounded (2 at a time) and correct, but a drag across the middle of a 100,000 list can queue many 138 ms requests. Also `refreshTotalAndReset` sets `loadingInitial` and empties the windows on **every** refresh signal (a finished scan, a removed or relocated root), and the grid shows "Loading photos…" meanwhile; whether you keep your place after a scan finishes is unknown (risk 99). Both go into your manual check (M3 and M4). I do not ask for a change before I know it hurts.

### N6. Report slips (the report is rewritten at the end of the task; these are rules for that report)

(a) Section 5.5 shows `node -e '/* check unwrap()/expect()/panic! ... */'` with "no output": a comment-only command proves nothing. The claim is true (my own scan, above, found 0 hits), but the line as evidence is empty. (b) Section 5.1 and 5.5 use `...` lines and prose ("all hits are inside `#[cfg(test)]` modules") where the task asked for raw output; `gh run list` shows `4748602...`. Your terminal has the full line. (c) The header says "Report commit follows" and never names `db90202`. (d) The MA3 mutation: the first try (drop `f.id DESC` and keep `INDEXED BY idx_files_mtime`) **survived**, because the index already fixes the tie order, so it was an equivalent mutation: my mutation text could not be killed as written. The agent said so, changed two things at once (removed `INDEXED BY` and made the order `+f.modified_at_ms DESC`), showed the failure and the revert, and listed it as deviation 2. That is honest handling; the hurdle is mine. No invented output found: every number I could check against your terminal matches.

### N7. What is good

Stopped at a green commit, as written; asked the question in the report with both options and the numbers (the task asked for the plan: it is there); no new crate, package, migration or capability; the frame meter is gated by `import.meta.env.DEV` (3 hits) and the agent's `grep "Frame meter" dist/assets/` found nothing in a production build (their command, not re-run by me); the new `invalid_request` code is in `ALL_CODES`, the TypeScript list and both sync tests, which pass; `windowsForRange`, `windowsToKeep` and `isStale` are pure and tested (5 tests), and MA2 was shown failing and reverted; A1 is 1,609 lines against 2,000 estimated.

## What I do not know

Whether the grid works at 10,000 and 100,000 (no manual check yet); whether the laptop is over 300 ms; whether N2 is a cache effect; whether you keep your place after a scan (N5); how the packaged build behaves (Phase 7).

## Decisions

- **D49:** stays (one large task). The size estimate of the rest: A2 1,800 + B 1,400 + C 2,300 + D 1,200 = 6,700; with A1's 1,609 the total is about 8,300, under the 9,000 limit.
- **D50:** unchanged. **(d)** (the grid learns the total and loads offset windows) is implemented; (e) to (j) follow.
- **D51 (Proposed):** the single 300 ms limit, the 2 to 6 MB benchmark input, the 20,000-row coverage test. Text in STATUS-35 and `tasks/TASK-2B-amendment-35.md`.
- **Cache cap default:** 5 GB stays (you said "up to you"; spec §7.1).

## Calibration record (AGENT_PROFILE §4 and §7)

- **Rounds:** 1 of at least 1 (the agent stopped at commit 1 on a stop condition; the verdict is a continue, not a FIX). **Stopped at commit 1 of 5.** Reading of §7: a stop at commit 3 or earlier counts toward "the table's limit was right", but this stop was caused by **my limit**, not by the agent's size or quality, so I do not count it as evidence either way. Data point kept: commit 1 took the whole first run and was 1,609 lines.
- **Size per commit:** A1 1,609 against 2,000 estimated.
- **Blocking findings by class:** none against commit 1. **Report statements without a source:** none found; the comment-only command (N6a) is a form slip, not an invented result. **Real code defects:** none found in what I read. **Forbidden paths or secrets:** none. **Stop condition:** hit and honoured (the first time a task of this size stops on one). **Questions asked:** 1, in the report (answered above).
- **Whose hurdles:** the 100 ms limit (mine, no reason written beside it); the "all 100,000" coverage test (mine); the unkillable MA3 text (mine); the 18 MB benchmark input (the agent's choice inside my floor, mine for writing only a floor); the report's evidence form (the agent's).
- **Hypotheses:** H1 supported (no invented output), H2 not contradicted (MA1 and MA2 shown failing; MA3 honest), H3 supported (the stop was obeyed), H4 open, H5 no sign.
- **Rule for the next task text:** a limit names what it protects and who measured it; a benchmark input is checked against the thing it stands for (here: file size against a photo).
