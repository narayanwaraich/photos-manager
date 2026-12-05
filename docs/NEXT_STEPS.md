# Next steps (sync-34, written 2026-12-04, evening: TASK-2B is written)

**This file is `NEXT_STEPS-34.md`. The identical live copy is `NEXT_STEPS.md`. Older ones: `NEXT_STEPS-29.md` to `-33.md`, and `git log --oneline -- docs/NEXT_STEPS.md`.**

**Where we are.** TASK-2A is merged (squash `18614c9`, tag `accepted/2A`, `main` CI `47284686903` green), sync-33 is committed (`7409fda`), and your laptop's `REQUIRE_HEIC=1 pnpm verify` on `main` is green (242 tests: 237 passed, 5 ignored; frontend 20 of 20). Your answers are recorded in STATUS: the C5 "Not available" remark was a misreading and "deleted or missing" should have been no (both ignored or corrected), every laptop folder with HEIC photos repaired itself, **one large task**, and the arrow-key plan is accepted.

**What I wrote today.** **TASK-2B**, one large task for the rest of Phase 2, in five commits that the agent pushes one by one (each green before the next):

1. **A1 Scale foundation:** a generator for synthetic 10,000 and 100,000 photo folders, a benchmark, and a grid that knows the total (today it cannot reach the middle of 100,000 photos), plus a meter that shows frames per second (only in `pnpm tauri dev`).
2. **A2 The queue:** the grid tells the backend which tiles it wants; tiles you scrolled past are not made; the tile you stop on comes first (this is the open finding of 2A, risk 86).
3. **B Cache cap:** the thumbnail cache stays under a size limit (5 GB by default), oldest-used first.
4. **C Folder tree and arrow keys.**
5. **D RAW previews** (from the embedded JPEG), last, because it is the first to drop if the task gets too big.

It is bigger than my own size rules allow. You asked for it, so I treat it as an experiment, and I built in the cut points: if the agent stops at a green commit, we merge what is done and write a smaller follow-up. **Nothing to run in Antigravity until Part A and Part B are done.**

**One correction of mine.** My first plan said a 2 GB cache. The spec says **5 GB** (default, a setting you can change). The task uses 5 GB.

**Order:** Part A (Mac, 10 minutes: commit sync-34), Part B (Mac, 10 minutes: branch, RAW file if you have one, start the agent), Part C (laptop, only if the 2A clean-up is not done), Part D (three questions), Part E (when the agent is done).

## What I would still need to know (none of it blocks Part A)

Three things, one line each, in Part D: whether you have a RAW photo file (DNG, CR3, NEF, ARW...) and may let the agent read one copy of it; whether 5 GB is right for the cache; and whether both machines can take the 100,000-photo test folder (about half a gigabyte of disk and several minutes of scanning). Also my assumptions, which you can veto by saying so: choosing a folder in the tree shows that folder **and everything below it**; the tree replaces the old folder drop-down; the selected folder is not remembered after you close the app.

## Part A: commit sync-34 (Mac, about 10 minutes)

Save `sync-34.zip` to `~/Downloads/`. It has 8 files: `docs/STATUS.md`, `docs/STATUS-34.md`, `docs/NEXT_STEPS.md`, `docs/NEXT_STEPS-34.md`, `docs/AGENT_PROFILE.md`, `docs/AGENT_PROFILE-34.md`, `docs/LEARNING-lesson21-34.md`, `tasks/TASK-2B-scale-queue-cache-tree-raw.md`.

```bash
cd ~/Desktop/Projects/photos-manager
git status --short
git checkout main
git pull
git log --oneline -3
unzip -o ~/Downloads/sync-34.zip -d ~/Desktop/sync-34-unpacked
cp ~/Desktop/sync-34-unpacked/docs/STATUS.md docs/STATUS.md
cp ~/Desktop/sync-34-unpacked/docs/STATUS-34.md docs/STATUS-34.md
cp ~/Desktop/sync-34-unpacked/docs/NEXT_STEPS.md docs/NEXT_STEPS.md
cp ~/Desktop/sync-34-unpacked/docs/NEXT_STEPS-34.md docs/NEXT_STEPS-34.md
cp ~/Desktop/sync-34-unpacked/docs/AGENT_PROFILE.md docs/AGENT_PROFILE.md
cp ~/Desktop/sync-34-unpacked/docs/AGENT_PROFILE-34.md docs/AGENT_PROFILE-34.md
cp ~/Desktop/sync-34-unpacked/docs/LEARNING-lesson21-34.md docs/LEARNING-lesson21-34.md
cp ~/Desktop/sync-34-unpacked/tasks/TASK-2B-scale-queue-cache-tree-raw.md tasks/TASK-2B-scale-queue-cache-tree-raw.md
git status --short
```

Expected: the first `git status --short` prints nothing; `git log` starts with `docs: sync-33` (hash `7409fda`); the last `git status --short` prints exactly these 8 lines (order may differ):

```
 M docs/AGENT_PROFILE.md
 M docs/NEXT_STEPS.md
 M docs/STATUS.md
?? docs/AGENT_PROFILE-34.md
?? docs/LEARNING-lesson21-34.md
?? docs/NEXT_STEPS-34.md
?? docs/STATUS-34.md
?? tasks/TASK-2B-scale-queue-cache-tree-raw.md
```

If the unzip folder is laid out differently, run `find ~/Desktop/sync-34-unpacked -type f` and send me the output. Then:

```bash
git add docs/STATUS.md docs/STATUS-34.md docs/NEXT_STEPS.md docs/NEXT_STEPS-34.md docs/AGENT_PROFILE.md docs/AGENT_PROFILE-34.md docs/LEARNING-lesson21-34.md tasks/TASK-2B-scale-queue-cache-tree-raw.md
git commit -m "docs: sync-34, TASK-2B written (one large task), lesson 21 [skip ci]"
git push origin main
git log --oneline -3
git status --short
```

Expected: the top `git log` line says `docs: sync-34`, then `docs: sync-33`; `git status --short` prints nothing. **Keep the `git log` output.** Optional clean-up: `rm -rf ~/Desktop/sync-34-unpacked`.

## Part B: start TASK-2B (Mac, then Antigravity)

**B1. A RAW file for the probe (optional, only if you have one).** The agent can only prove the RAW preview on a real RAW file, and I will not put a personal photo in the repository. So the file stays **outside** the repo and is read, never copied. Pick **one** RAW file (an iPhone ProRAW `.dng` is ideal), copy it, and note its exact name:

```bash
mkdir -p ~/Desktop/pm-raw-sample
cp "/PATH/TO/YOUR/FILE.dng" ~/Desktop/pm-raw-sample/
ls -l ~/Desktop/pm-raw-sample
```

Replace `/PATH/TO/YOUR/FILE.dng` with the real path (drag the file into Terminal to get it). If you have no RAW file, skip B1 and delete the last paragraph of the prompt below.

**B2. Branch.**

```bash
cd ~/Desktop/Projects/photos-manager
git checkout main
git pull
git status --short
git checkout -b task/2B
git push -u origin task/2B
git branch --show-current
```

Expected: `git status --short` prints nothing, the last command prints `task/2B`.

**B3. Agent.**

1. Open Antigravity on the folder `~/Desktop/Projects/photos-manager` and start a **new conversation**.
2. In the model picker choose **Gemini 4 Hydrogen** and effort **High**.
3. Paste exactly this (with the last paragraph only if you did B1):

```
Read AGENTS.md and tasks/TASK-2B-scale-queue-cache-tree-raw.md. Do exactly that task on branch task/2B.
Effort setting (set by the owner in the picker): high.
Build it as the five commits the task lists, each green and pushed before the next. If you must stop, stop after a green commit and say what is left.
Do not start any other task. When finished (or stopped at a green commit), write reports/REPORT-2B.md and stop.

A real RAW file for the probe in theme D is at ~/Desktop/pm-raw-sample/ (one file). Use it only read-only through the environment variable PM_RAW_SAMPLE as the task says. Never copy it into the repository and never put its content or its folder path in the report.
```

4. **Questions box rule (from 1G):** if Antigravity asks you something you do not fully understand, copy the question into a chat with me and I will explain it before you answer. Do not pick "recommended" without understanding it.
5. This task is long. The agent may take hours. That is expected; it pushes after each commit, so you can see progress with `gh run list --branch task/2B --limit 8` any time.
6. When the agent says it is done (or says it stopped at a green commit), run on the Mac:

```bash
cd ~/Desktop/Projects/photos-manager
git fetch
git checkout task/2B
git pull
pnpm install
pnpm verify
git status --short
git log --oneline -8
gh run list --branch task/2B --limit 8
```

Keep the end of the `pnpm verify` output (the last 30 lines), the `git log` lines and the `gh run list` output. **Do not do the manual check yet**; I will give you the exact commands for both machines in the review session (the cold-cache steps, the synthetic folders and the laptop's benchmark need exact commands).

## Part C: the laptop (only if you have not done the 2A clean-up yet)

In the app, press **Remove** on the cards of the test folders `real` and `pm` (not Research Project, not your own library folders). Close the app, then in Command Prompt:

```
rmdir /s /q C:\pm-2a-check
dir C:\ | findstr pm-2a-check
```

The last line must print nothing. Optional: `rmdir /s /q C:\vips-hevc-dl` and `rmdir /s /q C:\vips-stock`. **Never delete `C:\vips`.** Nothing else is needed on the laptop until the review session.

## Part D: three questions (one line each, in the next session)

1. **RAW file:** do you have one, and did you do B1? (The agent may only read it; it never goes into the repo. If you have none, theme D will be tested with a stand-in and I will say "not proven on a real RAW".)
2. **Cache cap:** is **5 GB** as the default right (you can change it in the app)? (The spec says 5 GB; my first guess of 2 GB was wrong.)
3. **100,000-photo test:** the generated folder is about half a gigabyte and takes several minutes to scan. OK on both machines, or 10,000 on the laptop only?

## Part E: the next session

Open a new session in this Project titled **"TASK-2B review"** and bring: `reports/REPORT-2B.md`, the outputs from Part B step 6, any Antigravity questions with your answers, your answers to Part D, and, if the agent stopped early at a green commit, say so. Above about 5,000 lines I review in two sessions (code first, then tests and report); I will say so at the start.

**Reminder:** the read-only token behind `DEPS_TOKEN` expires on **2027-02-07**. Renew it in January 2027, or every CI run goes red on purpose.

## Concept of the day (lesson 21): a scrollbar is a promise about the total

Read `docs/LEARNING-lesson21-34.md` after Part A (5 minutes, nothing to run). It explains why the grid cannot reach the middle of 100,000 photos today and what the new version does.
