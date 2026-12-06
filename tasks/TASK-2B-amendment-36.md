# TASK-2B amendment 36 (small round on `task/2B`), written 2026-12-06

**Read with:** `tasks/TASK-2B-scale-queue-cache-tree-raw.md`, `tasks/TASK-2B-amendment-35.md`, `reports/REVIEW-2B-36.md`. Where this text disagrees with them, this text wins. **Size: about 400 changed lines of code and tests, plus the report.** One commit per part, in this order: A, B, C (D is the report). **New rule (D52): start a commit only after CI is green on both OSes for the previous one** (`gh run list --branch task/2B --limit 3 --json databaseId,conclusion,displayTitle,headSha`); if a run is red, fix it first and say so in the report. Effort (owner-reported): high. Do not touch: `Cargo.toml`, lockfiles, `capabilities/`, `tauri.conf.json`, `ci.yml`, `deny.toml`, `AGENTS.md`, the spec, STATUS, NEXT_STEPS. No new migration (stop condition).

## Part A: the laptop list speed (risk 98; review F1)

**Why (what the limit protects).** D51 set 300 ms on the Mac and 600 ms on the laptop at 100,000 assets. The laptop (Ryzen 7 5700U, 8 GB) measured `count_assets` p50 1,195.95 ms and `offset_50000` p50 2,102.3 ms (owner's `windows\bench-2B-lists.txt`; not run by you, you do not have the file: the key lines are in `reports/REVIEW-2B-36.md` F1). The limit protects the grey time after a far scrollbar jump and after every refresh. The owner sees about 2 s on the laptop today.
**What to do (an experiment, not a design):**
1. In `src-tauri/src/bench/` add parameters to the list benchmark so that the pool settings are chosen by an environment variable (test code only; for example `PM_BENCH_SQLITE=default|cache64|cache256|mmap256`): `cache_size` of 64 MB and of 256 MB (`PRAGMA cache_size = -65536` and `-262144`, KiB), and `mmap_size` of 256 MB (`PRAGMA mmap_size = 268435456`) with the default cache. Apply them through `SqliteConnectOptions::pragma` so that they hold for all 5 pool connections. **Verify each pragma against the SQLite documentation before use** (cutoff rule).
2. One more variant, `nojoin`: print the `count_assets` time of the same query without the `library_roots` join, **as a measurement only**: do not change the semantics (the status rules stay).
3. Print p50 and p95 for every operation of `bench_list_pages` and `bench_folder_pages` per variant, **three full runs per variant**, plus the process memory at the end (RSS; say how you read it). Keep the order of the operations; **add one run per variant with the operations in reverse order** (the review saw `offset_99800` cheaper than `offset_50000` on both machines; that points at the loop order or the cache, and the reverse order shows which).
4. Run it on the Mac and paste the raw lines. **The owner runs the same on the laptop** (the agent prepares the exact commands: put them in the report, section "Commands for the owner", Windows `cmd` form with the four `set` lines; the orchestrator checks them in the next review session and writes them into NEXT_STEPS).
**Adopt** a variant in `init_pool` only if (a) the Mac does not get slower on any operation by more than 10 percent, (b) the laptop numbers (when the owner brings them; see Part D of this text) are under 600 ms for count and deep windows, (c) the extra memory is stated and under 300 MB on the 8 GB laptop at 100,000 (a bound I chose: say if you think it is wrong). Until the laptop numbers exist the code may carry the variant behind **no switch**: commit the benchmark only and stop (the orchestrator decides the adoption in the next review; the agent does not guess from the Mac).
**Stop (report, do not work around):** if no variant brings the Mac and the laptop numbers under their limits, or any variant needs a counter table, a covering index or a migration. Report with the numbers.
**Tests (code part):** a test that `init_pool` still passes its existing tests with the chosen options (only if you change `init_pool`), and the benchmark printing a header line `BENCH sqlite_variant=<name> cache_size=<n> mmap_size=<n>`.
**Mutation MF1 (only if `init_pool` changes):** remove the new pragma → a test that asks the connection for `PRAGMA cache_size` (and `mmap_size`) fails. Show failing, then revert.

## Part B: close the review findings F2, F3, F5, F6

1. **V1 comment and citation (F2a, F2b).** Rewrite the doc comment of `read_vips_error` (`image_pipeline/vips.rs`) so that it describes V1. Cite libvips documentation "Threading" (https://www.libvips.org/API/current/using-threads.html: "Generally, libvips is threaded and thread-safe, with a few exceptions"; "a single global error buffer shared by all threads"). Mark it **verify before use** and state that no outcome, response or log line uses the error text (D28), with the file and line where the error is mapped without text.
2. **Broken V1 (F2c).** Show the deliberately wrong V1 with a count: run `parallel_failing_and_succeeding_decodes_report_their_own_outcome` 30 times under the wrong V1 and paste the raw count of red runs (a deterministic form is better if you can build one). Revert and show 30 of 30 green on the Mac.
3. **Throughput repeat (F2d).** Three repeats of the V0/V1 benchmark at 1, 2 and 4 workers (raw), and do **not** write "exceeds spec §15" anywhere; print the measured number next to the §15 target (F5a).
4. **Task-named tests (F3).** For each of the 9 names below either add a test with that name or put a row in a table in report section 7 (`task name | covered by | why it can fail for that reason`): `raw_preview_is_extracted_once_for_two_kinds`, `raw_thumbnail_comes_from_the_extracted_jpeg_and_is_upright`, `raw_preview_kind_is_not_servable_by_url`, `no_preview_marks_error_and_is_not_retried`, `exiftool_unavailable_does_not_mark_error`, `exiftool_timeout_does_not_mark_error`, `raw_preview_row_is_evictable_and_regenerates`, `small_embedded_preview_is_served_not_failed`, `raw_prefers_largest_listed_tag_over_thumbnail`. **Two of them must exist separately:** `exiftool_unavailable_does_not_mark_error` and `exiftool_timeout_does_not_mark_error` (split the combined test). **`raw_prefers_largest_listed_tag_over_thumbnail` must exist as a test that the tags are tried in the order `JpgFromRaw`, `PreviewImage`, `OtherImage` and that `ThumbnailImage` is never used** (through the injected extractor or a pure function over a fake tag-to-bytes map; a test of the argument list does not prove the order).
5. **Mutations as the task wrote them (F3).** Run and show failing, then reverted: **MD1** (`ThumbnailImage` tried first) and **MD2** (mark `error` on `ExifToolUnavailable`), each naming the failing test. The two mutations you ran before stay in the report, labelled as additional.
6. **Section 7 (F3, F5).** List every renamed or merged test, every changed existing test, and every mutation that differs from the task.

## Part C: the report

Rewrite `reports/REPORT-2B.md` (one report for the whole task, as before) with these changes: the header names the **real report commit** (from `git log`); every run id is complete (from `gh run list --json databaseId,...`, never truncated); `git diff --stat main..HEAD` pasted verbatim, without `...` and without path filters, and `git diff --shortstat` separately if you want it; the task's `rg` commands (Verification commands, the panic/unwrap/expect ones) pasted raw, each with its label test or production; **say how many CI runs were red during the task and why** (list: commit, run id, conclusion, cause, from the `--json` listing); remove the section "Proposed next task"; no sentence says the spec §15 target is met. Add a section "Not done by the agent" listing the owner's manual checks and the laptop runs (Part D below) so that nothing reads as proven.

## Part D: what the owner brings (you do not run these; the report names them as pending)

1. Laptop: the Part A variants (all list and folder operations; three runs each).
2. Laptop: `REQUIRE_HEIC=1 pnpm verify` on the final commit; `bench_thumbnail_throughput` at 1, 2, 4 workers for V0 and V1 (`windows\bench-2B.txt`); the `concurrent_requests_for_one_asset_generate_once` loop 30 times and the `parallel_...` test 30 times.
3. Both machines: manual checks 1 to 6 of the task, with the cold-cache step.
4. Optional control experiment for the "Changes detected" text (risk 100); the agent does not work on it (Out of scope below).
If the laptop's best worker count differs from the Mac's by more than one step, or four workers push the laptop over its memory, the orchestrator decides the shipped limit; you do not tune it.

## Out of scope

The "Changes detected" behaviour (watcher, scheduler; risk 100); any pre-generation job; a counter table, covering index or migration; any change to the task's themes A2 to D beyond Part B; everything the task's out-of-scope list names.

## Stop conditions (additions)

A red CI run on the previous commit that you cannot fix without a change to a forbidden path; any variant needing a schema change; a test named here that cannot fail for its stated reason.

## Acceptance criteria

- [ ] Commits A, B, C each green on both OSes in CI **before** the next starts (ids in the report, complete).
- [ ] Part A: raw benchmark lines for every variant on the Mac, the pasted commands for the owner, a stated decision or a stop with numbers.
- [ ] Part B items 1 to 6 done as written, with raw failing outputs for MD1, MD2, MF1 (if any) and the broken V1 count.
- [ ] Part C report rules; the Claims table covers every result sentence; "all criteria met" appears only beside a green latest run and with the manual checks marked as the owner's.
