# Next steps (sync-35, written 2026-12-05, evening: TASK-2B round 1 reviewed)

**This file is `NEXT_STEPS-35.md`. The identical live copy is `NEXT_STEPS.md`. Older ones: `NEXT_STEPS-29.md` to `-34.md`, and `git log --oneline -- docs/NEXT_STEPS.md`.**

**Where we are.** The agent finished commit 1 of TASK-2B (the grid that knows its total and loads windows, plus the 10k/100k generators and benchmarks) and stopped on my 100 ms limit, as the task told it to. **Verdict: commit 1 accepted for now, nothing merged, the task continues on `task/2B`.** The limit was my guess, so I replaced it with 300 ms and gave my reason in lesson 22. I also fixed three things in my own task text (the amendment): the test photos of the benchmark were 18 MB each (a phone photo is a few MB), one test takes over a minute and made CI six minutes slower, and your RAW folder holds three files, not one.

**What I need from you before the agent goes on:** you look at the new grid yourself, on both machines, with 10,000 and 100,000 generated photos. The tests prove the pieces. Only you can say whether dragging the scrollbar to the middle feels right. It also gives the laptop's list timings that I still do not have.

**Order:** Part A (Mac, 10 minutes: commit sync-35 and merge it into the branch). Then Part B (Mac, about 40 minutes) and Part C (laptop, about 60 minutes, mostly the first release build) can run at the same time, one on each machine. **Do not start the agent until B and C are done:** it changes the files under you.

**What I do not know yet** (the checks answer them): whether the sparse grid works at 100,000; whether the laptop is under 300 ms for the total and the deep windows; whether you keep your place when a scan finishes while you are scrolled down; the frame meter's figures.

## Part A: commit sync-35 and merge it into the branch (Mac, about 10 minutes)

Save `sync-35.zip` to `~/Downloads/`. It has 9 files: `docs/STATUS.md`, `docs/STATUS-35.md`, `docs/NEXT_STEPS.md`, `docs/NEXT_STEPS-35.md`, `docs/AGENT_PROFILE.md`, `docs/AGENT_PROFILE-35.md`, `docs/LEARNING-lesson22-35.md`, `reports/REVIEW-2B-35.md`, `tasks/TASK-2B-amendment-35.md`.

```bash
cd ~/Desktop/Projects/photos-manager
git status --short
git checkout main
git pull
git log --oneline -3
unzip -o ~/Downloads/sync-35.zip -d ~/Desktop/sync-35-unpacked
cp ~/Desktop/sync-35-unpacked/docs/STATUS.md docs/STATUS.md
cp ~/Desktop/sync-35-unpacked/docs/STATUS-35.md docs/STATUS-35.md
cp ~/Desktop/sync-35-unpacked/docs/NEXT_STEPS.md docs/NEXT_STEPS.md
cp ~/Desktop/sync-35-unpacked/docs/NEXT_STEPS-35.md docs/NEXT_STEPS-35.md
cp ~/Desktop/sync-35-unpacked/docs/AGENT_PROFILE.md docs/AGENT_PROFILE.md
cp ~/Desktop/sync-35-unpacked/docs/AGENT_PROFILE-35.md docs/AGENT_PROFILE-35.md
cp ~/Desktop/sync-35-unpacked/docs/LEARNING-lesson22-35.md docs/LEARNING-lesson22-35.md
cp ~/Desktop/sync-35-unpacked/reports/REVIEW-2B-35.md reports/REVIEW-2B-35.md
cp ~/Desktop/sync-35-unpacked/tasks/TASK-2B-amendment-35.md tasks/TASK-2B-amendment-35.md
git status --short
```

Expected: the first `git status --short` prints nothing; `git log` starts with `docs: sync-34` (hash `4b44937`); the last `git status --short` prints exactly these 9 lines (order may differ):

```
 M docs/AGENT_PROFILE.md
 M docs/NEXT_STEPS.md
 M docs/STATUS.md
?? docs/AGENT_PROFILE-35.md
?? docs/LEARNING-lesson22-35.md
?? docs/NEXT_STEPS-35.md
?? docs/STATUS-35.md
?? reports/REVIEW-2B-35.md
?? tasks/TASK-2B-amendment-35.md
```

If the unzip folder is laid out differently, run `find ~/Desktop/sync-35-unpacked -type f` and send me the output. Then:

```bash
git add docs/STATUS.md docs/STATUS-35.md docs/NEXT_STEPS.md docs/NEXT_STEPS-35.md docs/AGENT_PROFILE.md docs/AGENT_PROFILE-35.md docs/LEARNING-lesson22-35.md reports/REVIEW-2B-35.md tasks/TASK-2B-amendment-35.md
git commit -m "docs: sync-35, review 2B round 1 (ACCEPT commit 1), amendment 35, lesson 22 [skip ci]"
git push origin main
git checkout task/2B
git pull
git merge main -m "merge main (sync-35 docs) into task/2B [skip ci]"
git push origin task/2B
git log --oneline -4
git status --short
```

Expected: the merge prints `Merge made by the 'ort' strategy.` and a list of the 9 files; the top `git log` line is the merge commit, then `docs: sync-35`, then `docs(2B): add REPORT-2B`; `git status --short` prints nothing. **Keep the `git log` output.** If the merge stops with a conflict, do not fix it: send me the output.

## Part B: the A1 check on the Mac (about 40 minutes)

You are on `task/2B`. First make the generated photos (outside the repository, in your home folder, **not** on the Desktop: the Projects folder is the one Syncthing watches, so keep these out of it):

```bash
cd ~/Desktop/Projects/photos-manager
mkdir -p ~/pm-bench
PHOTOS_DEV_HOMEBREW=1 PM_BENCH_DIR=$HOME/pm-bench/cat-10k PM_BENCH_COUNT=10000 cargo test --manifest-path src-tauri/Cargo.toml --release bench_generate_catalogue_files -- --ignored --nocapture
PHOTOS_DEV_HOMEBREW=1 PM_BENCH_DIR=$HOME/pm-bench/cat-100k PM_BENCH_COUNT=100000 cargo test --manifest-path src-tauri/Cargo.toml --release bench_generate_catalogue_files -- --ignored --nocapture
du -sh ~/pm-bench/cat-10k ~/pm-bench/cat-100k
```

Expected: each `cargo test` ends with a line `BENCH generated files=10000 ...` and then `files=100000 ...` and `test result: ok. 1 passed`. The first command may compile for several minutes. `du` shows a few hundred MB for the big folder. If a command says the folder exists and is not empty, you ran it twice: `rm -rf ~/pm-bench/cat-10k` (or `cat-100k`) and run it again. **Keep the two `BENCH generated` lines.**

Then run the app:

```bash
pnpm tauri dev
```

In the app:

1. Add `~/pm-bench/cat-10k` as a library folder (the same button you used for your own photos; in the picker press Cmd+Shift+G and type `~/pm-bench/cat-10k`), press **Scan**, wait for it to finish. Then add `cat-100k` the same way and Scan it (about 2 to 5 minutes).
2. **M1, 10,000.** In the folder drop-down above the grid choose the `cat-10k` folder. Read the total. Drag the scrollbar thumb to the very bottom, then to the middle, then to the top. Watch whether the thumb **jumps while photos load** (it should not) and whether the photos you land on appear (grey squares first, then pictures; the pictures are small coloured patterns that differ from one photo to the next). **Note: on a fast drag over a cold cache pictures may fill in slowly. That is the thumbnail queue, risk 86, which the next commits fix. Tell me only if pictures NEVER appear.**
3. **M2, the frame meter.** Tick **Frame meter** (a small strip above the grid; it exists only in `pnpm tauri dev`). Drag the thumb from the top to the bottom and back, three times, each about 2 seconds. Read the three numbers (average frames per second, the worst frame in ms, frames longer than 20 ms). Take a screenshot with the strip visible.
4. **M3, 100,000.** Choose the `cat-100k` folder. Read the total (should be 100,000). Drag the thumb to the middle and to the end. Roughly how long are the squares grey before pictures show (a guess in seconds is fine)? Does any square stay grey for more than 10 seconds? Read the frame meter again after the same three drags. Screenshot at the middle.
5. **M4, a scan while scrolled.** Choose `cat-10k`, drag the thumb to the middle, then press **Scan** on the `cat-10k` card. When the scan finishes, what does the grid do: stays where it was / jumps to the top / shows "Loading photos…" and then something else? Write exactly what you see.
6. **M5, memory.** With `cat-100k` chosen and the thumb in the middle, open Activity Monitor and write the memory of the same four lines as in 2A (`photos-manager`, `Graphics and Media`, `Networking`, `http://localhost:1420`) and name which column you read.
7. Close the app with Cmd+Q. **Do not remove `cat-10k` and `cat-100k` from the app yet**: later checks use them.

Answer sheet (copy it into a text file and fill it in; photos or screenshots: `c-m1`, `c-m2`, `c-m3` per machine):

```
M1 total shown for cat-10k:
M1 thumb jumps while loading (yes/no):
M1 can reach the end and see photos there (yes/no):
M2 average fps / worst frame ms / frames over 20 ms:
M3 total shown for cat-100k:
M3 seconds grey in the middle (guess), any square grey over 10 s (yes/no):
M3 frame meter after three drags:
M4 what happened when the scan finished:
M5 memory (four lines, column name):
Anything else wrong or odd:
```

**If M1 to M4 show something clearly broken** (pictures never appear, the thumb cannot reach the end, the app freezes, the total is wrong): do not start the agent; bring the answer sheet to me (Part E).

## Part C: the laptop (about 60 minutes, mostly the first build)

**C1. The list timings (the numbers I am missing).** Open Command Prompt (not PowerShell):

```
cd C:\Users\apsar\Projects\photos-manager
git status --short
git fetch
git checkout task/2B
git pull
set VIPS_DIR=C:\vips
set VIPS_LIB_DIR=C:\vips\lib
set EXIFTOOL_DIR=C:\tools\exiftool
set PATH=C:\vips\bin;C:\tools\exiftool;%PATH%
cargo test --manifest-path src-tauri\Cargo.toml --release bench_list_pages -- --ignored --nocapture > windows\bench-2B-lists.txt 2>&1
findstr "list_pages" windows\bench-2B-lists.txt
```

Expected: `git status --short` prints nothing (if it lists files, send me the list); the `cargo test` line prints nothing on screen and **takes 15 to 30 minutes the first time** (it builds everything in release mode on 8 GB of memory; close other programs); the last command prints 12 lines starting `BENCH list_pages total=10000 ...` and `total=100000 ...` with `p50_ms`. **Bring `windows\bench-2B-lists.txt`.** If the build fails, send me the first red lines of that file (`type windows\bench-2B-lists.txt | more`).

**C2. The A1 check on the laptop.** Same Command Prompt window (the four `set` lines are still active):

```
mkdir C:\pm-bench
set PM_BENCH_DIR=C:\pm-bench\cat-10k
set PM_BENCH_COUNT=10000
cargo test --manifest-path src-tauri\Cargo.toml --release bench_generate_catalogue_files -- --ignored --nocapture > windows\gen-10k.txt 2>&1
set PM_BENCH_DIR=C:\pm-bench\cat-100k
set PM_BENCH_COUNT=100000
cargo test --manifest-path src-tauri\Cargo.toml --release bench_generate_catalogue_files -- --ignored --nocapture > windows\gen-100k.txt 2>&1
findstr "BENCH" windows\gen-10k.txt windows\gen-100k.txt
```

Expected: two lines `BENCH generated files=10000 ...` and `files=100000 ...`. Then `pnpm tauri dev` in the same window and do **steps 1 to 7 of Part B** (in the folder picker type or paste `C:\pm-bench\cat-10k` and `C:\pm-bench\cat-100k`; in step 6 read the whole "Photos Manager" group in Task Manager and name the column). Fill the same answer sheet, **with "laptop" at the top.** If the laptop is too slow with 100,000 (the app freezes, memory over 90 percent), stop that step and write what happened: that is a result, not a failure. 10,000 alone is still worth sending.

## Part D: restart the agent (Mac, only after B and C)

1. Open Antigravity on `~/Desktop/Projects/photos-manager` and start a **new conversation**. Make sure the branch is `task/2B` (`git branch --show-current`).
2. Model **Gemini 4 Hydrogen**, effort **High**.
3. Paste exactly this, replacing the line in angle brackets with what you wrote under "Anything else wrong or odd" and "M4" in the Mac answer sheet (write `none` if there was nothing):

```
Read AGENTS.md, tasks/TASK-2B-scale-queue-cache-tree-raw.md, tasks/TASK-2B-amendment-35.md, reports/REPORT-2B.md and reports/REVIEW-2B-35.md.
Continue TASK-2B on the existing branch task/2B (do not create a branch). Commit 1 (A1) is accepted provisionally. Do commits 2 to 5 (A2, B, C, D) in the task's order, each green and pushed before the next. The amendment changes the limits, the benchmark input and one slow test: it wins where it disagrees with the task.
Effort setting (set by the owner in the picker): high.
Do not start any other task. When finished (or stopped at a green commit), rewrite reports/REPORT-2B.md so that it covers all commits, and stop.

The owner's A1 manual check on the Mac found: <paste here, or "none">

The owner's DNG files for the probe in theme D are in ~/Desktop/pm-raw-sample/ (three files). Use them only as section 5 of the amendment says.
```

4. **Questions box rule:** if Antigravity asks you something you do not fully understand, copy it into a chat with me before you answer.
5. It will take hours. You can see progress any time with `gh run list --branch task/2B --limit 8`.
6. When it says it is done (or stopped at a green commit), run on the Mac:

```bash
cd ~/Desktop/Projects/photos-manager
git fetch
git checkout task/2B
git pull
pnpm install
pnpm verify
git status --short
git log --oneline -10
gh run list --branch task/2B --limit 8
```

Keep the last 30 lines of the `pnpm verify` output, the `git log` lines and the `gh run list` output. Do not do the final manual check yet: I will give you the exact commands (cold cache, the thumbnail benchmark on both machines, the RAW probe, the folder tree).

## Part E: the next session

If B or C showed a problem, open a new session in this Project titled **"TASK-2B A1 check"** and bring the answer sheets, the two `BENCH generated` lines per machine, `windows\bench-2B-lists.txt`, the screenshots and the Part A `git log` output. Otherwise, after Part D step 6, open **"TASK-2B review (final)"** and bring: `reports/REPORT-2B.md`, the Part D outputs, `windows\bench-2B-lists.txt` and both answer sheets (if you did not send them already), any Antigravity questions with your answers. The review will be in two sessions if the code is above about 5,000 lines (code first, then tests and report); I will say so at the start.

**Reminder:** the read-only token behind `DEPS_TOKEN` expires on **2027-02-07**. Renew it in January 2027, or every CI run goes red on purpose.

## Concept of the day (lesson 22): why jumping costs more than walking

Read `docs/LEARNING-lesson22-35.md` after Part A (5 minutes, nothing to run). It explains the four numbers behind the stop (0.4 ms, 1.0 ms, 137.8 ms and 103.1 ms for the same 200 photos) and why a limit needs a reason written next to it.
