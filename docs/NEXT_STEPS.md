# Next steps (written 2026-11-30, after the Windows manual pass)

**Where we are.** The Windows pass is reviewed (`reports/WINDOWS-1.md`): **Phase 1 is complete** (gate ACCEPT, with findings). Nothing was lost or wrongly marked missing; the laptop scanned 60,000 files in 1 min 36 s. Main is at sync-29 (`fc96b59`). This session wrote sync-30 and the first Phase 2 task, **TASK-2A**.

**Order:** Part A (Mac, about 5 minutes: commit sync-30 and tag Phase 1), Part B (Mac, about 10 minutes: create the branch and start the agent), Part C (what to bring to the next session). The laptop is not needed again until the TASK-2A manual check.

## Your answers, and what I did with them

1. **"tries needed: what do you mean?" (W7).** My wording was poor. The step asked you to type `taskkill` without pressing Enter, start a scan, and press Enter while it was running. "Tries" meant: how many times you had to repeat that before the kill really landed in the middle of a scan. Your screenshot shows it landed the first time (the yellow "did not finish" text only appears if a scan was running), so I recorded **1 try**.
2. **"15.39 seconds" (W4).** That was the clock time on the screen, 15:39:31, not a duration. Nobody can say how long the automatic scan waited, because ticking the box first scanned your two old folders (Narayan at 15:36:38, Research Project and then `paths` at 15:39:31) one after the other. The lines show only start times, so I cannot say which scan used the almost three minutes in between. You explained it correctly. It is not a bug, but it is surprising, so it is risk 78 in STATUS.
3. **W10 (Remove time forgotten).** No problem. I marked that step "weak evidence" and closed the risk anyway, because the same code was measured on the Mac. You will time it again in the next Windows pass.
4. **W9 memory ("0, sometimes 4K, 8K, 22K").** I cannot tell which column that was, so I asked in Q4 below. It does not block anything.
5. **Part A of your sheet.** The `git log` you pasted from the Mac shows `fc96b59`, `b017213`, `af583ec`, the same as the laptop. Good.

## What I need to know that you have not told me

None of these blocks the next step; answer them in the next session if you remember (it is fine to say "don't remember").

- **Q1.** The first `pnpm tauri dev` after the pull printed `process didn't exit successfully (exit code: 1)`. Did a window open? Was there an error box? Or did you close the window yourself?
- **Q2.** In W5b (the two spellings of "café"), how many times did you press Scan, and what did the first result line say? (Your screenshot shows `7 unchanged`, so an earlier scan had already added the 7th file.)
- **Q3.** W8: after you plugged the USB drive back in, did **Check again** make the red badge go away, and did Scan say `3 unchanged`?
- **Q4.** W9: in Task Manager, which tab and column showed "4K, 8K, 22K", and for which process? And what does the Processes tab show for Photos Manager while idle (in MB)?
- **Q5.** W10: about how long did Remove of `big` take (instant, a few seconds, more than 10 seconds)?
- **D41 to D44 (optional veto).** I made four small decisions for TASK-2A and wrote them in STATUS as "Proposed": thumbnails are made when you look at a tile (not during the scan); the grid is built by hand with no new package; the first task starts by finding out why a locked file counted as "changed"; manual scans show a finish time. If any of them worries you, tell me before you start Part B.

One finding to know about: I found that `pnpm verify` and CI have **never run the small frontend tests** from 1G (`src/lib/scanText.test.mjs`); they only ran when someone typed `node --test` by hand. TASK-2A Part 0 fixes that. This is my review's gap (I accepted "4 tests pass" without checking where they run), not yours.

## Part A: sync-30 (Mac, about 5 minutes)

Save `sync-30.zip` to `~/Downloads/`. It has six files: `docs/STATUS.md`, `docs/windows-validation.md`, `docs/NEXT_STEPS.md` (this file), `docs/LEARNING-lesson17.md`, `reports/WINDOWS-1.md`, `tasks/TASK-2A-thumbnails-and-grid.md`.

```bash
cd ~/Desktop/Projects/photos-manager
git checkout main
git pull
git status --short
```

Expected: `Already up to date.` and nothing printed by `git status --short`. If something is printed, stop and send me the output.

```bash
unzip -o ~/Downloads/sync-30.zip -d ~/Desktop/sync-30-unpacked
cp ~/Desktop/sync-30-unpacked/docs/STATUS.md docs/STATUS.md
cp ~/Desktop/sync-30-unpacked/docs/windows-validation.md docs/windows-validation.md
cp ~/Desktop/sync-30-unpacked/docs/NEXT_STEPS.md docs/NEXT_STEPS.md
cp ~/Desktop/sync-30-unpacked/docs/LEARNING-lesson17.md docs/LEARNING-lesson17.md
cp ~/Desktop/sync-30-unpacked/reports/WINDOWS-1.md reports/WINDOWS-1.md
cp ~/Desktop/sync-30-unpacked/tasks/TASK-2A-thumbnails-and-grid.md tasks/TASK-2A-thumbnails-and-grid.md
git status --short
```

Expected, exactly these six lines (the order may differ):

```
 M docs/NEXT_STEPS.md
 M docs/STATUS.md
 M docs/windows-validation.md
?? docs/LEARNING-lesson17.md
?? reports/WINDOWS-1.md
?? tasks/TASK-2A-thumbnails-and-grid.md
```

If the unzip folder is laid out differently, run `find ~/Desktop/sync-30-unpacked -type f` and send me the output. If any other file name appears, stop and ask. Then:

```bash
git add docs/STATUS.md docs/windows-validation.md docs/NEXT_STEPS.md docs/LEARNING-lesson17.md reports/WINDOWS-1.md tasks/TASK-2A-thumbnails-and-grid.md
git status --short
git commit -m "docs: sync-30, Windows pass accepted, Phase 1 complete, TASK-2A, lesson 17 [skip ci]"
git tag phase-1-complete
git push origin main
git push origin phase-1-complete
git log --oneline -3
```

Expected: the second `git status --short` shows the same six files with `M` or `A` in the first column; the last command's top line starts with a new id, says `docs: sync-30`, and shows `(HEAD -> main, tag: phase-1-complete, origin/main)`; the next line is `fc96b59`.

## Part B: start TASK-2A (Mac, then Antigravity)

TASK-2A is about 6,000 changed lines in three commits (Part 0, Theme A, Theme B). It is smaller than 1G on purpose: 1G needed three rounds, and my own rule says to shrink after that.

```bash
cd ~/Desktop/Projects/photos-manager
git checkout main
git pull
git status --short
git checkout -b task/2A
git push -u origin task/2A
git branch --show-current
```

Expected: `git status --short` prints nothing, the last command prints `task/2A`.

1. Open Antigravity on the folder `~/Desktop/Projects/photos-manager` and start a **new conversation**.
2. In the model picker choose **Gemini 4 Hydrogen** and effort **High**.
3. Paste exactly this:

```
Read AGENTS.md and tasks/TASK-2A-thumbnails-and-grid.md. Do exactly that task on branch task/2A.
Effort setting (set by the owner in the picker): high.
Do not start any other task. When finished, write reports/REPORT-2A.md and stop.
```

4. **Questions box rule (from 1G):** if Antigravity asks you something you do not fully understand, copy the question into a chat with me and I will explain it before you answer. Do not pick "recommended" without understanding it.
5. Part 0 needs the Windows job log from GitHub Actions; the agent will say what it needs. If it asks you to fetch a log, send it to me as well so I can read the raw lines.
6. When the agent says it is done, run on the Mac:

```bash
cd ~/Desktop/Projects/photos-manager
git fetch
git checkout task/2A
git pull
pnpm install
pnpm verify
git status --short
git log --oneline -5
gh run list --branch task/2A --limit 6
```

Keep the end of the `pnpm verify` output (the last 30 lines), the `git log` lines and the `gh run list` output. Do not do the manual check yet; I will give you the exact commands in the review session, for both machines.

## Part C: the next session

Open a new session in this Project titled **"TASK-2A review"** and bring: `reports/REPORT-2A.md`, the three outputs from Part B step 6, any Antigravity questions with your answers, and (optional) your answers to Q1 to Q5. If the agent stops early at a green commit, bring that as well; stopping early is allowed by the task.

**Reminder:** the read-only token behind `DEPS_TOKEN` expires on **2027-02-07**. Renew it in January 2027, or every CI run goes red on purpose.

## Concept of the day (lesson 17, file locks): why "a file in use" is a setting, not a fact

Read `docs/LEARNING-lesson17.md` after Part A (5 minutes, nothing to run). It explains the locked-file result from your W3 test in the app's own terms.
