# REVIEW-2B-38: the decision on the laptop's variant numbers (D53 applied), sync-38, written 2026-12-09

**Verdict: D53 is met by three of the four settings measured. By its own order of preference the adopted setting is `mmap256` (a 256 MiB memory map, SQLite's default page cache). I wrote amendment 37 for exactly that (one constant, one line in `init_pool`, one test, one mutation). TASK-2B is still NOT merged: the agent does amendment 37, both machines run `pnpm verify`, CI must be green, and I review the small diff.**
Two things in this review are corrections or limits you should know before the table: **(1)** one figure in my last review (the "factor of 40") compared two different benchmark harnesses and is withdrawn (G2); **(2)** the laptop numbers below were measured on a harness in which SQLite's defaults behave differently from the one that gave the 1.1 to 1.2 s you saw before, so they prove that the setting removes a 3.5 s shape, but not by themselves that your 2 s of grey will shrink (G5). Your own check after the agent finishes answers that.

```
Verdict: D53 applied: mmap256 adopted (D54, owner may veto); not merged
Scope: n/a (no new code in this session; amendment 37 is written, not yet run)
Evidence: ok (laptop on 64809cf: verify green, ten benchmark files, summary file matches the per-variant files; plugged in, Best performance, nothing in the background)
NOT seen: the Mac's numbers on the final code; the real app on the laptop with the setting; the database file size; five connections used at the same time
Fixes required: none from the agent so far; amendment 37 (the setting)
Decisions needed from owner: none (D54 may be vetoed before you restart the agent; G3 says what a veto costs)
Status updates: STATUS-38 (D53 applied, D54, risks 98, 103 updated, 104 new)
Next: NEXT_STEPS-38 (commit sync-38, merge into task/2B, restart the agent), then a session "TASK-2B final check (amendment 37)"
```

## What I read, ran, and did not

**Read:** your answer sheet and terminal log; `windows\variants-summary.txt` (the file I use for every number below); the ten per-variant files (the `1 passed` list shows all ten finished); the tail of `windows\verify-2B-final.txt` and, with `grep`, its Rust result line; the two quiet files from last time (`windows\bench-2B-lists-quiet.txt`, `windows\bench-2B-folders.txt`, which I could not open in the last review); a shallow clone of `task/2B` at `64809cf` and of `main`: `init_pool` and `bench/mod.rs` (the variants, the pool setup, the pragma test at line 1150), the diff of `bench/mod.rs` between `cd4c197` and `64809cf` (only the data-setup and pool hunks), and a case-insensitive search for `vacuum` in `src-tauri/src` and the migrations (no hit). I fetched the two SQLite pages quoted in G3 (`mmap.html` and the `cache_size` and `mmap_size` sections of `pragma.html`).
**Ran:** a script that parses `variants-summary.txt` (four runs per shape and variant, worst run, memory difference, ratios against `default`). It agrees with the numbers visible in the individual files I opened (for example `default` `offset_99800` 3,566.386 and `mmap256` `count_assets` 211.101). **Did not run:** `cargo`, any benchmark, the app. I did not open the agent's report in full (I searched `REPORT-2B.md` for words that would describe the pool change; see G2).
**Your answers (resolved):** plugged in, Performance mode, nothing in the background, `git status --short` empty before and after, HEAD `64809cf`, all ten commands finished, "anything odd: no".

## Findings

### G1. D53 applied: three pass, `default` fails (the decision)

Laptop, release build, 100,000 assets, **worst of the four runs** (three forward, one reverse), p50 in ms. D53 line: under 600 in **all four** runs. Every run of every variant is in `windows\variants-summary.txt`; per-run values are inside these ranges.

| Shape | default | cache64 | cache256 | mmap256 |
|---|---|---|---|---|
| `count_assets` | 186.1 | 249.3 | 160.2 | 211.1 |
| `offset_50000` | 146.3 | 207.9 | 129.1 | 177.1 |
| `offset_99800` | **3,566.4** (runs 3,546 to 3,566) | 412.1 | 255.0 | 341.7 |
| huge folder: count | 408.7 | 423.7 | 264.3 | 350.9 |
| huge folder: `offset_50000` | 216.2 | 228.8 | 141.6 | 190.6 |
| **D53 (a)** | **fails** (one shape, all four runs) | passes | passes | passes |
| extra memory, list / folder (`WorkingSet64`, MB, against default 18.23 / 21.32) | | +46.6 / +34.0 | +46.5 / +33.9 | +53.6 / +28.6 |
| **D53 (c)**, under 300 MB | | passes | passes | passes |

Not part of the rule, same runs: `keyset_50000` 2.8 / 3.8 / 3.1 / 3.7 ms; first page 11.3 / 5.1 / 2.6 / 3.9 ms; first page of a small folder 10.0 / 3.5 / 2.4 / 4.3 ms; first page of the huge folder 5.0 / 5.9 / 3.8 / 6.4 ms. The header lines confirm the settings really applied on Windows: `cache_size=-65536`, `-262144`, and `mmap_size=268435456` for `mmap256`.
**D53 (b), the Mac (no operation more than 10 percent slower than `default`):** from the tables of REVIEW-2B-37 G2 (the agent's Mac runs on `60eb136`), `mmap256` against `default`: `offset_50000` 21.6 against 22.3 ms, `offset_99800` 42.9 against 268 to 273, count 26.2 against 27.7, huge-folder count 44.4 against 47.2, huge-folder `offset_50000` 23.6 against 25.5: none slower. **I did not open the Mac's raw logs, and the Mac was not re-run on the final code; this condition rests on the agent's report.**
**Preference order (D53): `mmap256`, then `cache64`, then `cache256`. Applied as written: `mmap256`.**
Two side facts from the same files: the roots join costs nothing measurable on the laptop (`nojoin` count 187 to 211 ms against 185 to 186 for `default`), so there is nothing to remove there; and `default` and `nojoin` run the same deep-window query with the same settings in two separate processes and differ by 20 to 30 percent on it (3.55 s against 4.2 to 4.7 s); and the count with the join removed came out 13 percent *slower* than with it (187 to 211 against 185 to 186 ms), the wrong direction for a cheaper query. That is two pairs, thin evidence, but it is all I have: **I treat differences under about 15 percent between two variants on one shape as noise.** Safe to read: the ten-fold differences (`offset_99800`) and `cache64` being the worst of the three on the middle shapes.

### G2. Why `default` no longer shows the 1.1 to 1.2 s: the harness changed (and one figure of mine is withdrawn)

The laptop's `default` on the final code: count 186 ms, `offset_50000` 146 ms, `offset_99800` 3,566 ms. Last time (the quiet run, code before Part A): 1,199, 1,656 and 288 ms. The deep window moved from fast to slow and the other two from slow to fast. The same flip happened on the Mac between the first run (`65486a5`) and `60eb136`, and I warned about it in G2 of REVIEW-2B-37 without knowing the cause.
**The cause, from reading the diff of `bench/mod.rs` between `cd4c197` and `64809cf` (read, not run):** Part A changed how the benchmark builds its database. Before, the benchmark inserted the 100,000 rows through a pool and then measured **through the same pool**, so the pages it had just written were still in SQLite's page cache. Now it inserts through a `setup_pool`, **closes it**, and measures through a **newly opened pool**: a cold cache, like the app after a start. Which pages happen to be warm decides which shape is cheap, and the default cache (2 MB) is far smaller than the pages a full sweep touches (the extra 46 MB with a big cache suggests tens of MB; I did not measure the file). That is a better picture of the app, and it is a different experiment. **A search of `reports/REPORT-2B.md` for "setup pool", "fresh", "warm", "cold cache" and "reopen" finds nothing:** the report does not say that the meaning of `default` changed. I do not count this against the agent (amendment 36 did not forbid it and the result is more faithful), but the numbers of the two harnesses must never be compared.
**Withdrawn:** in REVIEW-2B-37 G1 and in lesson 24 I wrote that one row costs 11 microseconds on the laptop and 0.28 on the Mac, "a factor of 40". The laptop figure came from the old harness and the Mac figure from the new one (`60eb136`). On the same harness: laptop 186 ms against Mac 27.7 ms for the count, **a factor of 6.7** (1.86 against 0.28 microseconds per row). The "Windows system calls" guess I built on the factor of 40 loses its main support. **Also gone:** the unexplained "laptop folder pages are 4 to 10 times cheaper than the all-photos pages": on the final harness the laptop's huge-folder count (303 to 409 ms) is slower than the all-photos count (186 ms).

### G3. Which setting, and what I would tell you if you asked (D54)

D53 gives `mmap256`. The numbers do not separate it clearly from `cache256`, and I want you to see both sides before you let it stand.
- **For `cache256`:** it is the fastest on the laptop on every shape, about 25 percent below `mmap256` on all five (24 to 27 percent: more than the 15 percent I treat as noise in G1, so probably real, though small in absolute terms, everything is under 0.4 s), and its memory is about the same (+46 / +34 MB against +54 / +29). It has no documented failure mode.
- **For `mmap256`:** SQLite's page cache is **per connection** ("per open database file", from the SQLite `cache_size` page) and the pool has 5 connections. A 256 MiB cache can therefore be filled up to 5 times, one per connection, if the app uses all five; the benchmark runs its queries one after the other and mostly reuses one connection, so **it did not measure that**. A memory map is shared through the operating system's file cache and does not multiply. On an 8 GB laptop with a library much bigger than 100,000 photos that matters more than 10 percent of speed.
- **Against `mmap256`** (SQLite's mmap page, fetched 2026-12-08): an I/O error on a mapped file "cannot be caught" and crashes the program; it needs an operating system with a working unified buffer cache; "performance does not always increase"; and on Windows a mapped file cannot be shrunk (harmless here: no `VACUUM` in the code). The first of these is a real, rare risk (a failing disk, a database on a flaky external drive). The catalogue is in the app's local data folder, so I accept it and record it as risk 104.
**D54 (Proposed, owner may veto; orchestrator decision 2026-12-09): amendment 37 puts `mmap_size = 268435456` (256 MiB) into `init_pool`, nothing else.** I did not change D53's thresholds or its order after seeing the numbers: this is D53 as written. If you would rather avoid the crash-on-I/O-error risk, say `cache256` before you restart the agent (NEXT_STEPS-38 Part B); I replace one file, and the price is memory that can grow with every connection, up to 256 MiB each. Your veto does not need a reason.

### G4. The other evidence is in order (accepted)

Laptop `REQUIRE_HEIC=1 pnpm verify` on `64809cf`: **291 passed, 0 failed, 11 ignored** (the Mac, same commit: 294; a few platform-specific tests make the counts differ, as in risk 67; I did not list the three), frontend **50 of 50**, `AGENTS.md` **7,439** characters, status clean. This closes the gap named in REVIEW-2B-37 G5. The two quiet files from last time match the numbers I took from your terminal log: lists 2.85 ms first page, 10.0 ms keyset, **1,656.4** `offset_50000`, 287.9 `offset_99800`, **1,198.8** count (one run each in the file); folders 7.7, 3.6, 157.1 and 300.0 ms (one run). Run times show the same story as the p50s: the `default` list benchmark took 830 s, `nojoin` 923 s, `cache256` 142 s, `mmap256` 184 s, `cache64` 204 s. The `BENCH memory` line works on Windows (the agent's guess about `WorkingSet64` is confirmed): it counts mapped pages, which is why `mmap256` shows the biggest list figure here and the smallest on the Mac (`vmmap` does not count them).

### G5. What the adoption does not prove

(1) **Your 2 s of grey.** It was seen in the app (a real `cat-100k` root, your check M1 to M5); I do not know that it is the `offset_99800` shape, nor even that it is the list query rather than cold thumbnails (the laptop decodes about 29 thumbnails a second, so a screenful of 50 to 60 tiles, my estimate, takes about 2 s too). The setting removes a measured 3.5 s shape; whether it removes your grey is for your manual check (NEXT_STEPS-38 Part C). (2) **Five connections at the same time** (G3). (3) **The real database file size** (not measured; inferred from memory). (4) **Synthetic data:** sequential ids and a perfectly even layout; a real catalogue's pages will not be laid out like this. (5) **The Mac on the final code.** (6) **Other query shapes** (search, duplicates, saved views in later phases) need their own measurement; this decision is about the list and the folder pages. (7) The benchmark's `default` is no longer what the app does once amendment 37 is in; the agent is told to say so in the report.

## Assumptions I made

You asked me to list what I need to know that you have not told me; the list was at the top of the previous reply, and your answer sheet closed two of the seven items (the power mode, the background). Still assumed, each of which can change a sentence here: the Mac's numbers on `64809cf` equal those of `60eb136` for the benchmark (only `bench/mod.rs` touches the benchmark, and it changed in `60eb136` only); you do not veto D53's order; the agent starts a new Antigravity conversation; the `windows\` folder is ignored by git (your `git status --short` was empty with `windows\verify-2B-final.txt` in the folder, so this one is now settled).

## What I do not know

Whether your grey time shrinks (G5); what the real catalogue size is; whether the Mac's memory settles (risk 87); why the laptop's cold scroll janks (risk 103: not touched by this setting except through the list speed); what causes "Changes detected" (risk 100).

## Calibration record (AGENT_PROFILE §4 and §7)

- **Rounds:** TASK-2B has had one FIX review and one accept of amendment 36 (REVIEW-2B-37). Amendment 37 is a step I planned (D52, D53) and **does not count as a round**; it counts as one only if its review ends in FIX. No stop condition, no forbidden path touched, no invented evidence, 0 agent questions in this session (the agent has not been run).
- **Whose hurdles:** the unexplained flip was in part mine: I compared across harnesses (G2), and my first reading of Part A's code (REVIEW-2B-37 G2) did not include the data-setup hunk. The agent changed the meaning of `default` without saying so in the report: small, recorded.
- **Rule for the next task text (lesson 25):** a benchmark change that alters what a measurement means (a fresh pool, a different data builder, a warm-up) is listed in the report's deviations with the old and the new numbers side by side; a comparison across harness versions is never used. I check the diff of the benchmark, not only its output, when a decision rests on it.
- **Shrink triggers (§6):** none fired in this session. Reading for §7: unchanged (provisional).
- **Hypotheses H1 to H5:** nothing new.
