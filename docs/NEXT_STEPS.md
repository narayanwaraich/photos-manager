# Next steps (sync-33, written 2026-12-04, after the TASK-2A review, round 3: ACCEPT)

**This file is `NEXT_STEPS-33.md`. The identical live copy is `NEXT_STEPS.md`. Older ones: `NEXT_STEPS-29.md` to `-32.md`, and `git log --oneline -- docs/NEXT_STEPS.md`.**

**Where we are.** TASK-2A is **accepted** (round 3). Details are in `reports/REVIEW-2A-33.md`. You saw the two things that were broken (the grid not noticing a folder going offline and coming back, and focus not returning to the tile) work on both machines. One finding stays open and moves to the next task: the app still decodes thumbnails for tiles you have already scrolled past, and the cancel code the agent added cannot trigger because the WebView never tells Rust that it gave up (lesson 20). That costs speed, not correctness. **Nothing to run in Antigravity now.**

**Order:** Part A (Mac, about 20 minutes: squash-merge, tag), Part B (Mac, 10 minutes: commit sync-33), Part C (laptop, about 20 minutes: verify on `main`, clean-up), Part D (four questions), Part E (next session).

## What I would still need to know (none of it blocks the merge)

These are in Part D as one-line questions: which of your two C5 answers you meant (the sheet says the card does **not** say "Not available" on both machines, but your screenshots show it does; and on the Mac it says something says "missing", but I only find the old "0 marked missing" in the scan line); whether any old red HEIC tile on the laptop turned into a picture by itself; whether you want 2B and 2C as two tasks; and how the arrow keys should work.

## Part A: squash-merge `task/2A` (Mac, about 20 minutes)

```bash
cd ~/Desktop/Projects/photos-manager
git status --short
git checkout task/2A
git pull
git log --oneline -3
```

Expected: the first `git status --short` prints nothing; the top line of `git log` starts with `86037e1`. If not, stop and send me the output.

```bash
git checkout main
git pull
git log --oneline -1
git merge --squash task/2A
git status --short
```

Expected: `git log` says `docs: sync-32` (hash `548d5a9`); the merge prints `Squash commit -- not updating HEAD`; `git status --short` lists about **32 files** (the agent's `git diff --stat main..f3515be` says 32), each starting with `M` or `A`, including `reports/REPORT-2A.md` and `docs/ipc.md`. If you see a conflict, `node_modules`, `target`, `.env` or a file in `windows/`, stop and send me the output.

```bash
git commit -m "feat: TASK-2A on-demand thumbnails, asset-thumb protocol, first grid and viewer (squash of task/2A, accepted round 3)"
git push origin main
git tag accepted/2A
git push origin accepted/2A
git log --oneline -3
gh run list --branch main --limit 3
```

Expected: the top `git log` line is the new squash commit, then `docs: sync-32`. `gh run list` shows a `CI & Packaging Matrix` run for the new commit, probably `in progress`. **Send me the full `gh run list` output, with the full run id.** Repeat `gh run list --branch main --limit 3` after about 10 minutes until the top line shows a tick; the last runs took 9 minutes. If it is red, send me the output of `gh run view <id> --log-failed` (use the id from the list) and do not continue to Part C.

## Part B: commit sync-33 (Mac, 10 minutes)

Save `sync-33.zip` to `~/Downloads/`. It has 8 files in `docs/` and `reports/`: `docs/STATUS.md`, `docs/STATUS-33.md`, `docs/NEXT_STEPS.md`, `docs/NEXT_STEPS-33.md`, `docs/AGENT_PROFILE.md`, `docs/AGENT_PROFILE-33.md`, `docs/LEARNING-lesson20-33.md`, `reports/REVIEW-2A-33.md`.

```bash
cd ~/Desktop/Projects/photos-manager
git status --short
git checkout main
git pull
unzip -o ~/Downloads/sync-33.zip -d ~/Desktop/sync-33-unpacked
cp ~/Desktop/sync-33-unpacked/docs/STATUS.md docs/STATUS.md
cp ~/Desktop/sync-33-unpacked/docs/STATUS-33.md docs/STATUS-33.md
cp ~/Desktop/sync-33-unpacked/docs/NEXT_STEPS.md docs/NEXT_STEPS.md
cp ~/Desktop/sync-33-unpacked/docs/NEXT_STEPS-33.md docs/NEXT_STEPS-33.md
cp ~/Desktop/sync-33-unpacked/docs/AGENT_PROFILE.md docs/AGENT_PROFILE.md
cp ~/Desktop/sync-33-unpacked/docs/AGENT_PROFILE-33.md docs/AGENT_PROFILE-33.md
cp ~/Desktop/sync-33-unpacked/docs/LEARNING-lesson20-33.md docs/LEARNING-lesson20-33.md
cp ~/Desktop/sync-33-unpacked/reports/REVIEW-2A-33.md reports/REVIEW-2A-33.md
git status --short
```

Expected: the first `git status --short` prints nothing; the last prints exactly these 8 lines (order may differ):

```
 M docs/AGENT_PROFILE.md
 M docs/NEXT_STEPS.md
 M docs/STATUS.md
?? docs/AGENT_PROFILE-33.md
?? docs/LEARNING-lesson20-33.md
?? docs/NEXT_STEPS-33.md
?? docs/STATUS-33.md
?? reports/REVIEW-2A-33.md
```

If the unzip folder is laid out differently, run `find ~/Desktop/sync-33-unpacked -type f` and send me the output. Then:

```bash
git add docs/STATUS.md docs/STATUS-33.md docs/NEXT_STEPS.md docs/NEXT_STEPS-33.md docs/AGENT_PROFILE.md docs/AGENT_PROFILE-33.md docs/LEARNING-lesson20-33.md reports/REVIEW-2A-33.md
git commit -m "docs: sync-33, review 2A round 3 (ACCEPT), lesson 20 [skip ci]"
git push origin main
git log --oneline -4
git status --short
```

Expected: the top `git log` line says `docs: sync-33`, the next is the 2A squash commit; `git status --short` prints nothing. **Keep the `git log` output.** Optional clean-up: `rm -rf ~/Desktop/sync-33-unpacked`.

## Part C: the laptop (about 20 minutes)

**C1. Command Prompt: verify on `main`** (after Part A's main CI is green and Part B is pushed).

```
cd C:\Users\apsar\Projects\photos-manager
git fetch
git checkout main
git pull
git log --oneline -4
set VIPS_DIR=C:\vips
set VIPS_LIB_DIR=C:\vips\lib
set EXIFTOOL_DIR=C:\tools\exiftool
set PATH=C:\vips\bin;C:\tools\exiftool;%PATH%
set REQUIRE_HEIC=1
if not exist windows mkdir windows
pnpm verify > windows\verify-main-2A.txt 2>&1
echo exit code %ERRORLEVEL%
git status --short
```

Expected: the top `git log` line says `docs: sync-33`; `exit code 0`; `git status --short` prints nothing. It takes a few minutes. If it is red, keep `windows\verify-main-2A.txt` and send it.

**C2. Clean-up of the test folders, only if you have not done it yet.** In the app, press **Remove** on the cards of the test folders `real` and `pm`; do **not** remove Research Project or any of your own library folders. Then close the app and run:

```
rmdir /s /q C:\pm-2a-check
dir C:\ | findstr pm-2a-check
```

The last line must print nothing. Optional, only after C1 is green: the old libvips copies are no longer needed, so `rmdir /s /q C:\vips-hevc-dl` and `rmdir /s /q C:\vips-stock` may go. **Never delete `C:\vips`**: that is the pinned build with the HEVC decoder. On the Mac the clean-up is already done (the test folder and the disk image).

## Part D: four questions (one line each, in the next session)

1. **C5 answer sheet:** on both machines you wrote that the card does **not** say "Not available", but `c52-mac` and `c52-laptop` show the red "Not available" badge. Did you mean something else (for example "not within 10 seconds"), or did you read the question the other way round? And on the Mac, what exactly did you see that "says deleted or missing"? (I only find "0 marked missing" in the old scan line, which was there before unplugging.)
2. **Old red HEIC tiles (laptop):** before today, which laptop folders had HEIC photos shown as red "Cannot be displayed"? Did any of them show pictures by themselves after the new build, without removing anything? ("Don't know" is fine.)
3. **Task split:** I propose two tasks instead of one for the rest of Phase 2: **2B "speed and queue"** (fix the scrolled-away work properly, a synthetic 10,000 and 100,000 photo catalogue with a benchmark, a cache size cap) and **2C "navigation and RAW"** (folder tree, arrow keys, RAW preview). Two tasks, or one? ("Two" is my default.)
4. **Arrow keys (your request):** my plan: Tab enters the grid once and leaves it once; Left and Right move one tile; Up and Down move one row; Home and End jump to the first and last tile of the row; Enter opens the viewer; the focused tile scrolls into view. Anything to add or change?

## Part E: the next session

Open a new session in this Project titled **"TASK-2B"** and bring: the `git log` lines from Parts A and B, the full `gh run list` output of `main` (with the green run), `windows\verify-main-2A.txt` (the last 30 lines are enough), and your answers to Part D. I will write TASK-2B then. Do not start Antigravity before that.

**Reminder:** the read-only token behind `DEPS_TOKEN` expires on **2027-02-07**. Renew it in January 2027, or every CI run goes red on purpose.

## Concept of the day (lesson 20): a "stop" needs someone to send it

Read `docs/LEARNING-lesson20-33.md` (5 minutes, nothing to run). It uses the one open finding of this round: cancel code that works in its test and cannot run in the app.
