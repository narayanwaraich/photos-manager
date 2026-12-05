# TASK-2B amendment 35 (2026-12-05): continue with commits 2 to 5

This file changes `tasks/TASK-2B-scale-queue-cache-tree-raw.md` where it says so; everything else in that file stays in force (effort `high`, the commit order, the named tests, mutations, Claims table, stop conditions, D17). Where this file and the task disagree, this file wins. Read it together with `reports/REPORT-2B.md` (the state after commit 1) and `reports/REVIEW-2B-35.md`.

## 1. State

Commit 1 (A1, `65486a5`) is accepted provisionally (REVIEW-2B-35). You stopped on the A1 (c) stop condition and asked; the answer is D51 below. Continue on the **same branch `task/2B`**: A2, B, C, D in that order, each green and pushed before the next. The owner has run his own A1 manual check on both machines; **if his message to you lists a defect in A1, fix it first, in its own commit named `fix(2B): A1 ...`, before A2.**

## 2. D51: the limits (replaces three places in the task)

The 100 ms limit in A1 (c) and in the Stop conditions, and the 150 ms limit in C (t) G3, are replaced by **one limit: 300 ms at p50 on the Mac, release build, 100,000 assets, for `count_assets`, any offset window, and a page of the folder filter.** Above 300 ms: stop and report with the plan, as before. Between 100 and 300 ms: continue, paste the figure and the plan. The laptop's figures are the owner's (`windows\bench-2B-lists.txt`); do not tune to them. No counter table, no covering index and no new migration for count or offset in this task (the C (t) second migration stays allowed only as C (t) says).

## 3. Benchmark input (start of A2, before the parallelism work)

The large JPEGs of `bench_generate_large_jpegs` were 18.4 MB each (`min_file_bytes=18398869`), which is not a photo. Change the generator so that each of the 24 files (4000x3000) is **between 2 MB and 6 MB**: assert both bounds, JPEG quality about 85, and smoother content (a gradient plus moderate noise, not full-range noise). Rerun `bench_thumbnail_throughput` at 1, 2 and 4 workers with the new files, paste both the old figures (from REPORT-2B section 5.2) and the new ones raw, and use the new ones for A2 (k). The decision rules of A2 (k) are unchanged.

## 4. The slow coverage test

`offset_windows_cover_every_asset_once_with_ties` takes more than 60 s in `pnpm verify` and its CI run is 6.5 minutes longer than 2A's. Change it so that the full coverage (every window of 200, and one window of 1000) runs on **20,000 rows with ties**; keep `offset_window_deep_in_100k_uses_the_mtime_index` at 100,000 for the plan and the counts only (no full walk). Re-show MA1 and MA3 failing against the shortened test and reverted (for MA3 use the form you found; say it again in one line). After this no single test in `pnpm verify` takes more than about 20 s on the Mac; print the slowest three test times from the verify log (`cargo test -- --report-time` is unstable: say what you used instead, or read the log lines "has been running for over 60 seconds").

## 5. The RAW sample

`~/Desktop/pm-raw-sample/` holds **three** DNG files, not one. For `raw_sample_probe` the owner sets `PM_RAW_SAMPLE` to one file at a time; the probe reads only that file, read-only. Never list, copy, print or commit the folder or any file name in it; the report says "the owner's DNG files" and nothing more specific.

## 6. Report rules for the final REPORT-2B.md (rewritten to cover all commits)

Keep section 1 and the order. In addition to the task's rules: (a) a command that does not do the check (a comment-only `node -e`, a pasted summary) is not evidence: run the real command and paste its output, an empty result is the command and nothing; (b) no `...` in pasted output and no prose in place of a grep, `gh run list` or `git log` line; (c) the header names the code commit, the report commit (from `git log` after you commit it) and the last CI run; (d) per commit: changed lines from `git show --stat`, what was hard, and the slowest test times.

## 7. Size

A1 was 1,609 lines (estimate 2,000). Estimates left: A2 1,800, B 1,400, C 2,300, D 1,200. The limit of about 9,000 for the whole task stays; at about 7,500 stop at the next green commit if what remains would pass it.

## 8. Unchanged decisions

Cache cap default 5 GB (owner: "up to you", spec §7.1). The 5 GB/90 percent/60 s rules of B (q) stay. Modifying `Cargo.toml`, `package.json`, `tauri.conf.json`, `capabilities/`, `deny.toml`, `ci.yml` or adding a crate or package remains a stop condition.
