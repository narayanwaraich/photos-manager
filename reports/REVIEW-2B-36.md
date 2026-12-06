# REVIEW-2B (final review of commits 2 to 5), sync-36, written 2026-12-06

**Verdict: FIX (small). Commits 2 to 5 (A2, B, C, D) are ACCEPT, provisional. Nothing is merged. One small round on `task/2B`, then the merge.**

The agent delivered all five commits, in the task's order, none half done, 8,415 changed lines against the 9,000 limit, no new crate, package, capability or forbidden path, and the owner's own `pnpm verify` is green on the report commit. That is a good result for a task this size. The FIX has one cause that is a rule I wrote (D51): the **laptop** needs 1.2 s for `count_assets` and 2.1 s for a deep window at 100,000 photos, and D51 says "over 600 ms there, a small A1 fix follows". The rest of the FIX is a list of things the agent said were done or tested and that I could not find as written (test names, two mutations, a code comment, report form). None of it is a defect in the product that I found.

Branch `task/2B`. Final code `fe0a35e`; report commit `96cffb8` (from your terminal; the report header does not name it, see F6). CI run `47612488958` on `fe0a35e`: success on 3 jobs (from the report; I did not see the `gh run list` output, see F7).

```
Verdict: FIX (small); A2, B, C, D accepted provisionally; not merged
Scope: ok (43 files, +8,415/-530 by the report's own count; I re-read the allowed-paths list against the file list in report section 3: no Cargo, package, lockfile, capability, tauri.conf, CI or deny file; two migrations, 7 and 8, as the task allows)
Evidence: ok with slips (F3, F5, F6, F7); NOT seen: the manual checks 1 to 6 for A2, B, C, D; the laptop thumbnail benchmark; the laptop on 96cffb8
Safety invariants: ok as far as I read (cache eviction path validation, raw_preview not servable, D28); I did not read every test body
Fixes required: F1 (laptop list speed), F2 (V1 comment and proof), F3 (task-named D tests and mutations), F4 (laptop and loop evidence), F5 and F6 (report form)
Decisions needed from owner: none blocking. Questions in the agent's section 9: answered below (F8)
Status updates: STATUS-36 (D52, risks 52, 86, 87, 93 to 99 updated, 100 to 102 new)
Next task: TASK-2B amendment 36 (small), then the owner's manual checks, then merge
```

## What I read, ran, and did not

**Read (shallow clone of `task/2B` at `96cffb8`):** `database/mod.rs` `init_pool`; `database/assets.rs` (count and list query shapes, the folder CTE); `image_pipeline/vips.rs` (the mutex, `read_vips_error`, `generate_derivative_atomic`); `image_pipeline/queue.rs` (`apply_wanted_at`); `image_pipeline/derivatives.rs` (the validation of the relative path, the eviction pass, the fixture candidates, the list of test names); `metadata/mod.rs` (RAW tags, argument builder, extractor trait); `PhotoGrid.tsx` (`refreshTotalAndReset`); `lib.rs` (cache dir set-up, `#[cfg(test)] pub mod bench;` at line 1); the whole of report sections 1, 7 and the mutation list; the task and amendment text; every named test in the task checked by name against the tree.
**Ran:** a name check of 75 task-named tests against the tree (9 missing, see F3); a scan for `unwrap()`, `expect(`, `panic!(` in `lib.rs` and `scanner/mod.rs` (hits only at `lib.rs` lines 392 to 451, which are inside the test module); `bench/mod.rs` is declared under `#[cfg(test)]`, so its 50 hits are test code. **I did not run** `cargo test`, any benchmark, `pnpm tauri dev` or `vite build`.
**Did not read:** `list_eviction_candidates`, the keyboard code in `PhotoGrid.tsx`, `FolderTree.tsx`, `gridKeys.ts`, the bodies of most of the 70-odd new tests, the 80 KB terminal attachment line by line (it repeats your pasted terminal), the second half of `derivatives.rs`.
**From your files:** your Mac `pnpm verify` on `96cffb8`: Rust 288 passed, 11 ignored (the same numbers as the agent's run on `fe0a35e`); the report says 50 frontend tests; `AGENTS.md` 7,439 characters. Laptop list benchmark (`windows\bench-2B-lists.txt`); both answer sheets; the generator outputs; six screenshots. Your `gh run list` command failed (a paste artefact) and I have no output from it.
**Assumed, because my list of questions got no answer (you had left):** (1) the laptop was not quiet during the list benchmark (your Task Manager screenshots show disk 98 to 99 percent and memory 90 percent); (2) the laptop has not run `REQUIRE_HEIC=1 pnpm verify` or `windows\bench-2B.txt` (thumbnail throughput) on `96cffb8`; (3) the agent never saw the laptop list numbers; (4) you want one merge of the whole task, after the manual checks. If any of these is wrong, say so and the review text for it changes.

## Findings

### F1. The laptop is over the D51 line (blocking, small fix)

Laptop, release build, 100,000 assets, p50 (your `windows\bench-2B-lists.txt`): first page 2.93 ms, keyset 50,000 deep 14.3 ms, offset 0 2.44 ms, **offset 50,000 2,102.3 ms** (p95 2,381.6), offset 99,800 270.7 ms (p95 346.1), **`count_assets` 1,195.95 ms** (p95 1,413.0). Mac for comparison (A1 run): 0.40, 1.0, 0.35, 137.8, 46.6 and 103.1 ms. D51 judged the laptop at this review and named 600 ms as the line for a small A1 fix. Two numbers are over it, by 2 to 3.5 times.
**What I do not know:** (a) whether the laptop's own load changed the number (disk at 98 to 99 percent and memory at 90 percent in your screenshots; an 8 GB machine with the browser and the app open pages SQLite's file out of the OS cache); (b) why offset 99,800 is much cheaper than offset 50,000 on **both** machines (Mac 46.6 against 137.8, laptop 271 against 2,102). Skipping more rows should cost more, so the loop order or the page cache decides, not the plan. This is the unexplained pattern of risk 98, now seen on a second machine, which makes a benchmark artefact less likely and a cache effect more likely. It is still a guess.
**Not measured on the laptop at all:** `bench_folder_pages` (the folder filter, the task's G2 and G3). The Mac figures for it are 0.475 to 46.967 ms (report); the laptop's are unknown.
**Why this matters to you:** a deep window and a count run behind grey squares; at 2 s per jump the laptop would show grey for 2 s every time you drag the scrollbar far, and every refresh recounts (risk 99). Your M3 sheet says "no, about 2 seconds grey" for the laptop at 100,000, which fits.
**The fix (amendment 36 part A):** one experiment, no schema change. Variants of the connection settings in `init_pool` (`cache_size`, `mmap_size`) measured with the same benchmark on both machines, three runs each in a quiet state, plus one variant that tests whether the join to `library_roots` is needed for the count. Adopt a variant only if the laptop goes under 600 ms and the Mac does not get slower, and say what memory it costs. If nothing reaches 600 ms without a counter table, covering index or migration, **stop and report with the numbers**; that is a decision for me and for you.

### F2. The parallelism decision (A2 k): right on the Mac, not shown on the laptop, and the code says the opposite of what it does

Numbers (report 5.2, Mac, 2 to 6 MB files, 72 files per line): V0: 36.50, 44.21, 44.24 files/s at 1, 2, 4 workers; V1: 37.55, 74.48, 133.89. V1 at 2 workers is +68.5 percent over V0 (rule: at least 25), and 90 percent of 133.89 is 120.5, so the rule picks 4. The arithmetic matches the rule. **Findings:**
(a) The doc comment on `read_vips_error` (`image_pipeline/vips.rs`, about lines 29 to 41) still says the whole operation is behind `VIPS_OP_MUTEX` and that no other libvips call runs concurrently. That is false under V1 and misleads the next reader. (From source.)
(b) The task said to cite libvips documentation or source that concurrent operations are safe. I could not find the citation in the code or the report. I fetched the libvips page today: "Generally, libvips is threaded and thread-safe, with a few exceptions" (the exceptions are the drawing operators); it also says there is "a single global error buffer shared by all threads", so an error message may belong to a different thread's failure. That supports V1 **as long as no outcome, response or log line uses the text** (D28). The code maps errors to `OriginalUnreadable` or `DecodeFailed` without the text (from source). So V1 is sound; the citation is missing and must be added to the code comment and the report.
(c) The deliberately broken V1 "failed intermittently". The task asked to show it failing under a wrong V1. A demo that fails sometimes needs a count (for example 7 of 30 runs red) or a deterministic form.
(d) The numbers are short runs: 72 files in 0.54 s at 4 workers. Noise at that length is large. Three repeats per line, printed.
(e) **Nothing about the laptop.** Eight threads, 8 GB, SSD in a state I do not know. The rule says the laptop is reported and a big disagreement is stated; the laptop thumbnail benchmark (`windows\bench-2B.txt`) was never run. `GENERATION_CONCURRENCY_LIMIT = 4` ships on one machine's numbers. Risk 52 stays open until the laptop run exists. I do not ask to change the number now; I ask for the evidence and, if the laptop's best count differs by more than one step or memory is a problem, a decision from me.

### F3. Task-named tests and mutations that are not what the task says (blocking, small)

By name, 9 of the 75 tests I checked are not in the tree: `raw_preview_is_extracted_once_for_two_kinds`, `raw_thumbnail_comes_from_the_extracted_jpeg_and_is_upright`, `raw_preview_kind_is_not_servable_by_url`, `no_preview_marks_error_and_is_not_retried`, `exiftool_unavailable_does_not_mark_error`, `exiftool_timeout_does_not_mark_error`, `raw_preview_row_is_evictable_and_regenerates`, `small_embedded_preview_is_served_not_failed`, `raw_prefers_largest_listed_tag_over_thumbnail`. The agent wrote differently named tests that probably cover several of them (`raw_preview_extracted_once_for_thumb_grid_and_preview`, `raw_preview_is_internal_and_never_served_by_url`, `raw_preview_rejects_short_or_bad_header_bytes_and_marks_error`, `raw_preview_over_64mb_returns_404_without_writing_cache`, `raw_preview_timeout_and_exiftool_unavailable_return_503_without_marking_error`, `raw_preview_follows_fingerprint_freshness_and_eviction`). Renaming is fine; **doing it without listing it is not**, and section 7 of the report lists three deviations and none of these. Three of the gaps matter:
- **Timeout and unavailable are one test.** The task's MD2 is "mark `error` on `ExifToolUnavailable` → `exiftool_unavailable_does_not_mark_error` fails". With one combined test I cannot tell that each environmental answer is covered separately.
- **MD2 as run is a different mutation** (skipping the existing `raw_preview` lookup; it kills the extract-once test). The task's MD2 was not run.
- **MD1 as run is a different mutation** (`looks_like_jpeg` always true; it kills the header test). The task's MD1 is "take `ThumbnailImage` first". The only tag-order evidence I found is a test of the ExifTool argument list and the constant `RAW_PREVIEW_TAGS` (`metadata/mod.rs:13`); there is no test that the order of tags is the order tried. The probe on your three DNG files used `PreviewImage`, so the chain was only exercised at its second tag.
I did not find a test named for "a small embedded preview is served, not failed" (it may be covered inside another test; I did not read the bodies).
**Fix:** either add the tests under the task's names (or a mapping table that says which new test covers which task name, with the reason), run MD1 and MD2 as the task wrote them and show them failing and reverted, add the tag-order test. Also add the renames and the changed existing tests to section 7. A mapping table is allowed if every task name is covered by a test that can fail for that reason.

### F4. Evidence that does not exist yet

- The laptop on `96cffb8`: `REQUIRE_HEIC=1 pnpm verify` and CI are green on the agent's side only. The CI windows job passed on `fe0a35e`, which covers the tests but not the HEIC gate (`REQUIRE_HEIC` is a laptop gate).
- The 30-run loops: the task asks 30 of 30 on both machines for `concurrent_requests_for_one_asset_generate_once` and (for V1) the parallel tests. The Mac loop is in the report as far as I read (not re-run); the laptop loop does not exist.
- The manual checks 1 to 6 (A2 cold scroll, B cache cap, C tree and arrows, D RAW) have not been done by anyone. The agent said so plainly; I am not counting any of A2 to D as seen working.
- RAW: three DNG files probed on the Mac by the agent: `PreviewImage` was used in all three (3.79 MB, 4.87 MB, 1.45 MB), previews are 4032x3024, the RAW's and the preview's orientation tags agree (6, 8, 6), and thumbnails come out upright (192x256, preview 1536x2048). That closes the main orientation question of spec §13.1 for these three phone-camera DNG files (a different camera may differ: risk 94). The laptop probe has not run.

### F5. Report slips (rules for the rewritten report)

(a) **Spec §15.** The task said "do not claim the spec §15 target". Report line 270 says the Mac run is "exceeding the spec §15 >= 50/s throughput". It hedges about the laptop but still states a claim on a 0.54 s synthetic run. Print the number next to the target; no verb. (b) **Truncated ids.** Section 7 names three red Windows runs as `4761079`, `4761164`, `4761230`: not run ids, truncated. (c) **Diff stat.** The report gives `git diff --shortstat` with a path filter where the task asked for `git diff --stat main..HEAD` verbatim including the report. (d) **Panic scan.** The scan I could verify (mine and, from the report, the agent's) cuts a file at the first `#[cfg(test)]`; for `lib.rs` that is line 1, so it says nothing there. The task lists the `rg` commands: paste them raw. (e) **Test-count claims.** "8 D tests passed" is a prose number: name them or paste the log line.

### F6. The report header does not name the report commit

"`[skip ci]` commit immediately following `fe0a35e`" instead of `96cffb8`. The task said header ids come from `git log`. Same slip as round 1 (N6c): a repeat.

### F7. CI went red on the commits before the last, and the process allowed it

Section 7 deviation 3 says CI caught a Windows failure (`crash_between_file_and_row_leaves_a_row_that_regenerates`: test helpers wrote the path as ASCII bytes; Windows stores UTF-16LE) on three runs, and `fe0a35e` fixed it. From the `gh run list` output you showed me earlier I read four consecutive red commits; the exact number comes from `gh run list --branch task/2B --limit 12 --json databaseId,conclusion,displayTitle,headSha` (NEXT_STEPS-36 Part A3). Whichever it is, **four commits "green and pushed before the next" were not green on Windows when the next started**. Whose hurdle: the task said "`pnpm verify` green and pushed" (Mac-only evidence, and CI takes 15 minutes), so the cut points were not safe on Windows by my wording; the agent did not wait for CI between commits either. A `pnpm verify` run on the Mac cannot show a UTF-16 bug. The rule for the next task text: **the next commit starts after CI is green on the previous one, on both OSes**, and the report says if it did not.

### F8. The agent's question (report section 9)

Section 9 asks whether the "Changes detected" text shown right after a first scan (your sheets) should be handled in 2B. **Answer: no, not in 2B.** It touches the watcher and scheduler (D35, D39), the 2B task did not touch them, and I cannot tell the cause from the evidence yet (risk 100). Your Mac sheet says it appears 2 to 5 seconds after a first scan; your laptop sheet says "immediately"; the laptop screenshot shows it 37 minutes after the scan. These are not the same observation, so the next step is a small control experiment (NEXT_STEPS-36 Part D), not a fix. Section 10 ("Proposed next task") breaks the task's report rule ("do not propose the next task"); ignore it.

### F9. What is good

All five commits in order, sizes 1,609, 1,710, 1,777, 2,536, 888 plus 6 (estimates 2,000, 1,800, 1,400, 2,300, 1,200): C was 10 percent over, B 27 percent over, D 26 percent under; the total is 8,415. The queue is pure and its tiers and the race rule (never drop by an older set) read correctly in `apply_wanted_at`. Eviction: path validation before any filesystem access (`validate_derivative_relative_path`), file removed before the row, `remove_file` in a blocking task, in-flight keys skipped; a test plants a file next to the cache. `raw_preview` is internal and rejected by the URL parser; the preview's own orientation is trusted; `Timeout` and `ExifToolUnavailable` return 503 and never mark `error` (from source and the combined test). The agent stopped on nothing it should have stopped on and hid nothing I found; it listed a deviation I would not have noticed (changed existing tests). The dev-only meter, strip and 50 MB preset are absent from the bundle by the agent's string check (their command, not re-run). The owner's answers: M1 to M5 sheets show the grid works at 10,000 and 100,000 on both machines (below).

## What your checks showed (A1 grid, M1 to M5, both machines)

| | Mac | Laptop |
|---|---|---|
| M1 total 10k, thumb jumps, end reachable | 10,000; no; yes | 10,000; no; yes |
| M2 frame meter | 100 fps, worst 13.0 ms, 0 over 20 ms | 57 fps, worst 50 ms, 6 over 20 ms (your note: worst of several runs, not an average) |
| M3 total 100k, grey time | 100,000; no grey over 10 s (none noted) | 100,000; about 2 s; no square over 10 s |
| M3 meter after drags | 99.7 fps, worst 17.0 ms, 0 | 60 fps, worst 16.7 ms, 0 |
| M4 scan while scrolled | grid stayed where it was | grid stayed where it was |
| M5 memory | 70.4 + 19.2 + 8.3 + 135.1 MB (Memory column) = 233 MB | 165.4 MB (Memory column) |

M4 reads against risk 99: the grid keeps its place after a scan (at 10,000; not tested at 100,000), so risk 99 shrinks to "blank grid while the recount runs at 100,000 on the laptop" (about 1.2 s of count plus the first window). Risk 87: the memory figures are about 233 MB (Mac, group of four) and 165 MB (laptop); 2A's figures were about 290 and 400 MB at a different moment; no budget set yet.
**Both machines show "Changes detected" after a first scan** (risk 100). It was there on the Mac 2 to 5 s after the scan and "a rescan solved it" (your words); on the laptop the sheet says "immediately".

## Decisions

- **D52 (Proposed, owner may veto):** the laptop is now part of the gate: D51's "over 600 ms there, a small A1 fix follows" is applied (F1), and **no commit starts before the previous commit's CI is green on both OSes** (F7). Text: `tasks/TASK-2B-amendment-36.md`.
- **D49, D50, D51:** stand. D50 (a) to (j) is implemented as written, with V1 and 4 workers pending laptop evidence (F2).
- Merge: **one squash after the amendment is accepted and the manual checks pass** (my assumption 4). If you would rather merge A1 to D now and fix the rest in a small follow-up, say so; my advice is not to: the laptop speed fix touches `init_pool`, which every query uses.

## What I do not know

Whether A2 to D work in the app (manual checks 1 to 6); whether the laptop speed is a settings or a hardware effect; the laptop's thumbnail throughput and memory at 4 workers; whether an old `error` row is repaired; what causes "Changes detected"; the code I did not read (keyboard and tree components, most test bodies).

## Calibration record (AGENT_PROFILE §4 and §7)

- **Rounds:** this is the first review with a FIX verdict (round 1 was a stop and a continue, caused by my limit; I do not count it as a round; if you disagree, trigger 1 reads "two rounds so far"). **No stop condition** hit in commits 2 to 5. **Size:** A1 1,609, A2 1,710, B 1,777, C 2,536, D 888, fix 6: 8,415 total (limit 9,000). **Which commit was hard** (agent's section 8, my reading): C (2,536 lines, 19 files); the Windows-only red came in B and was carried into C and D.
- **Blocking findings by class:** a named test or mutation not done as written (F3, 2 mutations and 9 names); a gate not met on both OSes (F1, F2e); evidence not produced (laptop). **Report statements without a source:** the §15 claim (F5a); the rest are form slips. **Real code defects:** none found in what I read (the stale comment is documentation). **Forbidden paths or secrets:** none. **Questions asked:** 1 (answered in F8).
- **Whose hurdles:** the laptop line D51 and its 600 ms (mine, a guess that has now met data); CI cut points not Windows-safe (mine, wording); the unlisted renames, the two mutations, the stale comment, the missing citation, the §15 sentence and the header (the agent's).
- **Shrink triggers (§6):** (1) three or more rounds: not yet; (2) invented evidence: none found; (3) a weakened or hollow test: not found, but a merged test (timeout and unavailable) weakens MD2's meaning, flagged; (4) stop condition or boundary: none; (5) a theme half done: none; (6) a review that cannot be finished in two sessions: this one was finished in one, by not reading everything (see the list above). **No trigger fired.**
- **Reading for §7 (the experiment):** five commits delivered, 8,415 lines, one FIX that is small and mostly mine plus evidence form. Provisional reading: **the size of one large task was not the problem**; the gaps are in evidence form and in what I did not require between commits (CI green; laptop numbers). If the amendment is accepted without another round, §7's rule for growing applies (accepted in two rounds or fewer with none of the triggers).
- **Hypotheses:** H1 mostly supported (no invented output, but a claim sentence on §15 and unlisted renames), H2 weakened a little (merged tests, mutations changed without saying), H3 supported (D17, forbidden paths), H4 supported if the amendment closes it, H5 no sign.
- **Rule for the next task text:** the next commit starts after CI is green on both OSes; a task that names a mutation says the exact mutation and the report says when a different one was run; a number that gates a decision is requested on every machine before the review, not at it.
