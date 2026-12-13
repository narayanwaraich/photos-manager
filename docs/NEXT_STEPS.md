# Next steps (sync-43, written 2026-12-13: the app panics at start-up on `task/3A`; the agent fixes it first)

**This file is `NEXT_STEPS-43.md`. The identical live copy is `NEXT_STEPS.md`. Older ones: `NEXT_STEPS-29.md` to `-38.md`, `-40.md`, `-41.md`, `-42.md`, and `git log --oneline -- docs/NEXT_STEPS.md`.**

**Shells.** Blocks marked `bash` are for the **Mac Terminal**. Blocks marked `cmd` are for the **laptop's Command Prompt** (prompt like `C:\Users\apsar\...>`; a prompt starting with `PS` is PowerShell: close it and open `cmd`).

**Where we are, in five lines.**
1. Your log is clear: the app **panics before the window opens** (`there is no reactor running`, `src/jobs/background.rs:607`). The cause is one line of the agent's code (`REVIEW-3A-43.md`). Your commands were right; nothing is wrong with your machine.
2. **My sync-42 verdict "ACCEPT" is withdrawn.** Nobody had started the app, and I had not read that piece of code. Round 3 is needed (amendment 43, about 60 lines).
3. **Your Mac's catalogue has probably already been upgraded** to the new tables (the crash happens after the database opens; my inference from the log, not seen). So **do not run the app from `main` until `task/3A` is merged**; run it only from `task/3A`.
4. Manual checks 2, 3 and 8 (`docs/NEXT_STEPS-42.md` Part B), the merge and TASK-3B **wait**. They stay exactly as written in `NEXT_STEPS-42.md`.
5. You do three things: commit sync-43 (Part A), start the agent on amendment 43 (Part B), then bring me its outputs and your launch result (Part C).

## Part A: commit sync-43 (Mac, about 5 minutes)

Save `sync-43.zip` to `~/Downloads/`. It has 9 files: `tasks/TASK-3A-amendment-43.md`, `reports/REVIEW-3A-43.md`, `docs/STATUS.md`, `docs/STATUS-43.md`, `docs/NEXT_STEPS.md`, `docs/NEXT_STEPS-43.md`, `docs/AGENT_PROFILE.md`, `docs/AGENT_PROFILE-43.md`, `docs/LEARNING-lesson29-43.md`. (If the download fails, the same files are in the Photo Manager Project; save the live ones under both names.)

**A1. Check the zip and the tree** (`bash`).

```bash
cd ~/Desktop/Projects/photos-manager
git status --short
ls -l ~/Downloads/sync-43.zip
git checkout main
git pull
git status --short
```

Expected: the first `git status --short` prints nothing (if it prints anything, stop and send it to me); `ls` prints one line with `sync-43.zip` (if "No such file", stop); `git pull` says `Already up to date.` or lists the sync-42 commit `48d04c6`.

**A2. Unpack and copy** (`bash`).

```bash
rm -rf ~/Desktop/sync-43-unpacked
unzip -o ~/Downloads/sync-43.zip -d ~/Desktop/sync-43-unpacked
find ~/Desktop/sync-43-unpacked -type f | sort
cp ~/Desktop/sync-43-unpacked/tasks/TASK-3A-amendment-43.md tasks/TASK-3A-amendment-43.md
cp ~/Desktop/sync-43-unpacked/reports/REVIEW-3A-43.md reports/REVIEW-3A-43.md
cp ~/Desktop/sync-43-unpacked/docs/STATUS.md docs/STATUS.md
cp ~/Desktop/sync-43-unpacked/docs/STATUS-43.md docs/STATUS-43.md
cp ~/Desktop/sync-43-unpacked/docs/NEXT_STEPS.md docs/NEXT_STEPS.md
cp ~/Desktop/sync-43-unpacked/docs/NEXT_STEPS-43.md docs/NEXT_STEPS-43.md
cp ~/Desktop/sync-43-unpacked/docs/AGENT_PROFILE.md docs/AGENT_PROFILE.md
cp ~/Desktop/sync-43-unpacked/docs/AGENT_PROFILE-43.md docs/AGENT_PROFILE-43.md
cp ~/Desktop/sync-43-unpacked/docs/LEARNING-lesson29-43.md docs/LEARNING-lesson29-43.md
git status --short
```

Expected: the `find` lists the 9 paths; the last command prints exactly these 9 lines (order may differ). **If any line mentions `src`, `src-tauri`, `.github` or `Cargo`, stop and send me the output.**

```
 M docs/AGENT_PROFILE.md
 M docs/NEXT_STEPS.md
 M docs/STATUS.md
?? docs/AGENT_PROFILE-43.md
?? docs/LEARNING-lesson29-43.md
?? docs/NEXT_STEPS-43.md
?? docs/STATUS-43.md
?? reports/REVIEW-3A-43.md
?? tasks/TASK-3A-amendment-43.md
```

**A3. Commit and push** (`bash`).

```bash
git add tasks/TASK-3A-amendment-43.md reports/REVIEW-3A-43.md docs/STATUS.md docs/STATUS-43.md docs/NEXT_STEPS.md docs/NEXT_STEPS-43.md docs/AGENT_PROFILE.md docs/AGENT_PROFILE-43.md docs/LEARNING-lesson29-43.md
git commit -m "docs: sync-43, review of TASK-3A corrected (start-up panic, round 3), amendment 43, risk 119, lesson 29 [skip ci]"
git push origin main
git log --oneline -3
git status --short
```

Expected: `9 files changed`; the push succeeds; the log shows the new commit, then `48d04c6`; `git status --short` prints nothing.

## Part B: start the agent on amendment 43 (Mac, then Antigravity)

The amendment file is on `main`, not on `task/3A`, so you **paste** it (as you did last time).

**B1. Switch to the branch and copy the amendment text** (`bash`).

```bash
cd ~/Desktop/Projects/photos-manager
git checkout task/3A
git pull
git status --short
git log --oneline -1
pbcopy < ~/Desktop/sync-43-unpacked/tasks/TASK-3A-amendment-43.md
```

Expected: `git status --short` prints nothing; `git log --oneline -1` prints `171045b ...`. If `git status` shows files, tell me before going on. `pbcopy` prints nothing; the amendment text is now on your clipboard.

**B2. Agent.** In Antigravity open a **new conversation** on the folder `~/Desktop/Projects/photos-manager`, choose **Gemini 4 Hydrogen**, effort **High**. Type this first line, press Return twice, then paste (Cmd+V):

```
Read AGENTS.md and reports/REPORT-3A.md. Do exactly the amendment pasted below on branch task/3A, nothing else. Effort setting (set by the owner in the picker): high. The pasted text is the whole task; stop at its stop conditions.
```

If Antigravity asks you something you do not fully understand, paste the question into a chat with me before you answer. Watch progress with `gh run list --branch task/3A --limit 12` (the last amendment took the agent well under an hour).

## Part C: when the agent says it is done (both machines)

**C1. Mac** (`bash`). This also answers the question that matters: does the window open?

```bash
cd ~/Desktop/Projects/photos-manager
git fetch
git checkout task/3A
git pull
git log --oneline -6
git status --short
pnpm install
pnpm verify 2>&1 | tee ~/Desktop/verify-3A-43.txt | tail -30
grep -n -i warning ~/Desktop/verify-3A-43.txt
gh run list --branch task/3A --limit 12
pnpm tauri dev
```

Expected: `git log` shows new commits above `171045b`; `git status --short` prints nothing; `grep` prints nothing; the last command opens the app window. **Tell me what you see** (the window opens, or the first 15 lines of any error). Do **not** run the manual checks yet. Close the window and press Ctrl+C in the Terminal.

**C2. Laptop** (`cmd`; the `set` lines every time you open a new window).

```
cd C:\Users\apsar\Projects\photos-manager
set VIPS_DIR=C:\vips
set VIPS_LIB_DIR=C:\vips\lib
set EXIFTOOL_DIR=C:\tools\exiftool
set PATH=C:\vips\bin;C:\tools\exiftool;%PATH%
set REQUIRE_HEIC=1
git fetch
git checkout task/3A
git pull
git log --oneline -3
pnpm install
pnpm verify > windows\verify-3A-43.txt 2>&1
git status --short
findstr /i /n "warning" windows\verify-3A-43.txt
pnpm tauri dev
```

Expected: as on the Mac. Tell me whether the window opens.

**C3. Bring me:** the agent's report section (or its chat summary), the Mac and laptop outputs above, and the `git log` lines. Open a session titled **"TASK-3A review 43"**. After that review passes, the manual checks, the merge and TASK-3B go ahead exactly as in `docs/NEXT_STEPS-42.md` (Parts B to E; the file count in the merge check will be a few lines more than 35; I will give the number).

## Questions (defaults in brackets)

1. Was this crash the first time `task/3A` was started on the Mac? [yes, the log shows it]
2. Still open from sync-42: laptop power mode during the probe runs [unknown]; how the Mac release run found ExifTool [unknown]; no veto of D65 [none].

## Keep as they are

- Synthetic roots `cat-10k` and `cat-100k` stay in the app; never add the DNG folder or the sample folders. Do not delete `task/2B` or `task/3A`. `DEPS_TOKEN` expires 2027-02-07.

## Concept of the day (lesson 29)

Read `docs/LEARNING-lesson29-43.md` (5 minutes): what "no reactor running" means, and why every test was green while the app could not start.
