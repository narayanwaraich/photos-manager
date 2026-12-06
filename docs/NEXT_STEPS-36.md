# Next steps (sync-36, written 2026-12-06: TASK-2B reviewed, verdict FIX small)

**This file is `NEXT_STEPS-36.md`. The identical live copy is `NEXT_STEPS.md`. Older ones: `NEXT_STEPS-29.md` to `-35.md`, and `git log --oneline -- docs/NEXT_STEPS.md`.**

**Where we are.** The agent finished all five commits of TASK-2B (8,415 changed lines, the last report commit is `96cffb8`). **Verdict: FIX (small).** Commits 2 to 5 (the thumbnail queue, the cache cap, the folder tree and arrow keys, RAW previews) are accepted for now, **nothing is merged**. The one real problem is your laptop: counting 100,000 photos takes 1.2 seconds and jumping to the middle takes 2.1 seconds there (the Mac needs 0.1 s). My rule said a small fix follows above 0.6 s. The rest is paperwork the agent must correct (tests with different names than I asked, two test-breaking experiments it did not run as written, a code comment that is now false, the report header). Your check of the grid at 10,000 and 100,000 photos passed on both machines.

**What I need from you before the agent goes on:** (1) the laptop numbers I do not have yet: the list speed measured quietly, the thumbnail speed with 1, 2 and 4 workers, and `REQUIRE_HEIC=1 pnpm verify`; (2) your own look at the five new features (the manual checks, Part C). The tests prove the pieces; only you can say whether a fast scroll over a cold cache fills in, whether the folder tree reads well, whether the arrow keys feel right and whether your DNG photos look right. Anything you find goes to the agent in the same restart, so it does not cost an extra round.

**Order:** Part A (Mac, 10 minutes). Then Part B (laptop, mostly waiting) and Part C (both machines, about 45 minutes each) in whatever order suits you. Part D is optional. **Do not start the agent (Part E) until B and C are done:** it changes the files under you.

**What I do not know yet** (these checks answer it): whether a cold fast scroll fills in on both machines; whether the cache cap evicts and regenerates; whether the tree counts add up; whether the arrows and Tab behave; whether your DNGs look right in the app (the agent saw them upright on the Mac, in a test); whether the laptop really is slower because of its memory (the quiet re-run answers it); the laptop's thumbnail speed at four workers and whether it keeps enough memory free.

## Part A: commit sync-36 and merge it into the branch (Mac, about 10 minutes)

Save `sync-36.zip` to `~/Downloads/`. It has 9 files: `docs/STATUS.md`, `docs/STATUS-36.md`, `docs/NEXT_STEPS.md`, `docs/NEXT_STEPS-36.md`, `docs/AGENT_PROFILE.md`, `docs/AGENT_PROFILE-36.md`, `docs/LEARNING-lesson23-36.md`, `reports/REVIEW-2B-36.md`, `tasks/TASK-2B-amendment-36.md`.

**A1.**

```bash
cd ~/Desktop/Projects/photos-manager
git status --short
git checkout main
git pull
git log --oneline -3
unzip -o ~/Downloads/sync-36.zip -d ~/Desktop/sync-36-unpacked
cp ~/Desktop/sync-36-unpacked/docs/STATUS.md docs/STATUS.md
cp ~/Desktop/sync-36-unpacked/docs/STATUS-36.md docs/STATUS-36.md
cp ~/Desktop/sync-36-unpacked/docs/NEXT_STEPS.md docs/NEXT_STEPS.md
cp ~/Desktop/sync-36-unpacked/docs/NEXT_STEPS-36.md docs/NEXT_STEPS-36.md
cp ~/Desktop/sync-36-unpacked/docs/AGENT_PROFILE.md docs/AGENT_PROFILE.md
cp ~/Desktop/sync-36-unpacked/docs/AGENT_PROFILE-36.md docs/AGENT_PROFILE-36.md
cp ~/Desktop/sync-36-unpacked/docs/LEARNING-lesson23-36.md docs/LEARNING-lesson23-36.md
cp ~/Desktop/sync-36-unpacked/reports/REVIEW-2B-36.md reports/REVIEW-2B-36.md
cp ~/Desktop/sync-36-unpacked/tasks/TASK-2B-amendment-36.md tasks/TASK-2B-amendment-36.md
git status --short
```

Expected: the first `git status --short` prints nothing; `git log` starts with `docs: sync-35` (`a14ef8c`); the last `git status --short` prints exactly these 9 lines (order may differ):

```
 M docs/AGENT_PROFILE.md
 M docs/NEXT_STEPS.md
 M docs/STATUS.md
?? docs/AGENT_PROFILE-36.md
?? docs/LEARNING-lesson23-36.md
?? docs/NEXT_STEPS-36.md
?? docs/STATUS-36.md
?? reports/REVIEW-2B-36.md
?? tasks/TASK-2B-amendment-36.md
```

If the unzip folder is laid out differently, run `find ~/Desktop/sync-36-unpacked -type f` and send me the output. Then:

**A2.**

```bash
git add docs/STATUS.md docs/STATUS-36.md docs/NEXT_STEPS.md docs/NEXT_STEPS-36.md docs/AGENT_PROFILE.md docs/AGENT_PROFILE-36.md docs/LEARNING-lesson23-36.md reports/REVIEW-2B-36.md tasks/TASK-2B-amendment-36.md
git commit -m "docs: sync-36, review 2B (FIX small, A2 to D accepted provisionally), amendment 36, lesson 23 [skip ci]"
git push origin main
git checkout task/2B
git pull
git merge main -m "merge main (sync-36 docs) into task/2B [skip ci]"
git push origin task/2B
git log --oneline -4
git status --short
```

Expected: the merge prints `Merge made by the 'ort' strategy.` and the 9 files; the top `git log` line is the merge commit, then `docs: sync-36`, then `docs(2B): ...` (the report commit `96cffb8`) ; `git status --short` prints nothing. If the merge stops with a conflict, do not fix it: send me the output.

**A3. The CI history I could not read** (your last `gh run list` failed because of a stray `~` character in the paste). Run exactly this, one line:

```bash
gh run list --branch task/2B --limit 12 --json databaseId,conclusion,displayTitle,headSha
```

**Keep the whole output** (it is about 12 short records). It tells me how many commits were red in CI and why.

## Part B: the laptop (Command Prompt, about 90 minutes, mostly waiting)

**Make the laptop quiet first.** Close the browser, the app, Spotify, everything that is not Command Prompt. Open Task Manager and wait until **Disk shows under 10 percent and Memory under 70 percent** for a minute. Your earlier screenshots showed disk 98 to 99 percent and memory 90 percent during the list benchmark, so those numbers may have been unfair to the laptop. If the disk stays busy (Windows Update, a search indexer, antivirus), write down what is busy; that is a result too.

**B1. Get the branch and the quiet list benchmark** (the first `cargo test` may rebuild for a few minutes; it should be cached from last time):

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
cargo test --manifest-path src-tauri\Cargo.toml --release bench_list_pages -- --ignored --nocapture > windows\bench-2B-lists-quiet.txt 2>&1
findstr "BENCH" windows\bench-2B-lists-quiet.txt
cargo test --manifest-path src-tauri\Cargo.toml --release bench_folder_pages -- --ignored --nocapture > windows\bench-2B-folders.txt 2>&1
findstr "BENCH" windows\bench-2B-folders.txt
```

Expected: `git status --short` prints nothing (if it lists files, send me the list). Each benchmark prints its `BENCH` lines (the list one takes about 3 to 4 minutes at 100,000 photos). **Bring `windows\bench-2B-lists-quiet.txt` and `windows\bench-2B-folders.txt`.** Take a screenshot of Task Manager (Performance tab: Disk and Memory) **while the list benchmark runs**; you can open Task Manager again after you start it, and do nothing else on the machine.

**B2. The thumbnail benchmark at 1, 2 and 4 workers** (the numbers behind the "4 workers" decision):

```
mkdir C:\pm-bench\large
set PM_BENCH_DIR=C:\pm-bench\large
cargo test --manifest-path src-tauri\Cargo.toml --release bench_generate_large_jpegs -- --ignored --nocapture > windows\gen-large.txt 2>&1
cargo test --manifest-path src-tauri\Cargo.toml --release bench_thumbnail_throughput -- --ignored --nocapture > windows\bench-2B.txt 2>&1
findstr "BENCH" windows\gen-large.txt windows\bench-2B.txt
```

If `mkdir` says the folder exists and the generator refuses (it needs an empty folder), run `rmdir /s /q C:\pm-bench\large`, then `mkdir C:\pm-bench\large`, and repeat. Expected: one `BENCH ... min_file_bytes=...` line (between 2 and 6 million) and six `BENCH thumb_grid workers=... mutex=V0/V1 ...` lines. **Bring `windows\bench-2B.txt` and `windows\gen-large.txt`.** While the benchmark runs, watch Task Manager's Memory once and write the highest figure you see (no need to be exact).

**B3. The laptop's full gate on the final code** (this is the gate that includes the HEIC test; CI does not run it):

```
set REQUIRE_HEIC=1
pnpm install
pnpm verify > windows\verify-2B.txt 2>&1
type windows\verify-2B.txt | more
git status --short
```

Expected: no red at the end of the output; near the end the Rust line `test result: ok. ... passed; 0 failed; N ignored`, then the frontend count, then `AGENTS.md` 7,439 characters. `git status --short` prints nothing. **Bring `windows\verify-2B.txt` (the last 60 lines are enough if the file is huge: run `powershell -c "Get-Content windows\verify-2B.txt -Tail 60"`).**

**B4. The 30-run loops** (two timing tests, each 30 times; one command line each; takes several minutes):

```
del windows\loop-concurrent.txt windows\loop-parallel.txt 2>nul
for /L %i in (1,1,30) do cargo test --manifest-path src-tauri\Cargo.toml concurrent_requests_for_one_asset_generate_once >> windows\loop-concurrent.txt 2>&1
for /L %i in (1,1,30) do cargo test --manifest-path src-tauri\Cargo.toml parallel_failing_and_succeeding_decodes_report_their_own_outcome >> windows\loop-parallel.txt 2>&1
find /c "1 passed" windows\loop-concurrent.txt windows\loop-parallel.txt
```

Expected: the last command prints `30` after each file name (one `1 passed` line per run, counting only the unit-test binary: if it prints a different number, send me the number and the file). **Bring the two counts.**

## Part C: the manual checks for A2, B, C and D (both machines, about 45 minutes each)

The five new features have never been seen working by anyone. Do these with `pnpm tauri dev` on the **Mac** and on the **laptop** (laptop: after Part B, in the same Command Prompt; the four `set` lines must be active). The generated folders `cat-10k` and `cat-100k` should still be in the app from the last check; the big root is your **Research Project** (62,874 files).

**What must be cold, and how to make it cold (check 1):** the thumbnail cache. Close the app first (Cmd+Q on the Mac; close the window on the laptop). Then **look before you delete** (from Tauri's path rules and the code, not run by me: the cache lives in the app's cache folder, in a `derivatives` subfolder):

Mac:

```bash
ls ~/Library/Caches/com.narayanwaraich.photosmanager
du -sh ~/Library/Caches/com.narayanwaraich.photosmanager/derivatives
```

Laptop:

```
dir %LOCALAPPDATA%\com.narayanwaraich.photosmanager
```

Expected: you see a folder named `derivatives` (on the Mac `du` prints a size). **If you see something else, stop and send me what you see.** If it is there, delete only that folder:

Mac: `rm -rf ~/Library/Caches/com.narayanwaraich.photosmanager/derivatives`
Laptop: `rmdir /s /q %LOCALAPPDATA%\com.narayanwaraich.photosmanager\derivatives`

This is safe: it holds thumbnails only (they are made again on demand), never your photos. The catalogue rows stay and the app regenerates the files.

Start the app (`pnpm tauri dev`) and do the six checks:

1. **Cold fast scroll (A2).** Choose **Research Project** in the tree on the left. Tick **Frame meter** and look at the strip's thumbnail line (it starts with `Queue:` and shows numbers: requested, started, dropped and so on). Drag the scrollbar thumb from the top to the bottom in about 2 seconds, then go back up to the middle and **stop**. Count slowly to five. Do the tile you stopped on and its neighbours show pictures within a few seconds? Wait until nothing is loading, then take a screenshot with the strip visible and write its numbers.
2. **10,000 and 100,000, again, with the new code** (a short repeat of the last check on the final build): choose `cat-100k`, drag the thumb to the middle and to the end: the total is 100,000, grey squares then pictures. Write whether anything is worse than last time.
3. **Cache cap (B).** In the dev build, under Library Folders, find the line `Thumbnail cache: ... of 5 GB`. Browse a few thousand tiles (drag through `cat-100k` and Research Project), write the figure. Choose the **50 MB** preset in the drop-down next to it. Wait about half a minute (the cleaning is not instant: it runs after the next thumbnail is made, at most every 10 seconds, and when you change the size). The figure should fall to about 45 MB or less, and tiles should still show (scroll to a place you saw earlier: pictures come back, maybe after a moment). Then choose **5 GB** again. Screenshot at the lowest figure.
4. **Folder tree (C).** Expand Research Project, then a sub-folder. Do the counts look sensible (a folder's number should be at least the sum of what its sub-folders show)? Click a folder: the grid shows only its photos, including those in folders below it. Click **All photos**. **Then, if you have a USB disk root in the app:** unplug the USB disk: its row should be greyed and say it is not available while offline, and nothing should say deleted or missing. (If you have no USB disk root, write "no USB".)
5. **Arrow keys (D48).** Click once on empty space above the grid, press Tab until a photo has the focus ring (one Tab press into the grid, not many). Use all four arrows, Home, End; the ring should move and the page should scroll to keep it visible. Press Enter: the viewer opens. Press Esc: you return to the same tile. Press Tab once: focus should leave the grid.
6. **RAW (D).** On the Mac: copy your DNG files first so the originals are never touched: `cp -R ~/Desktop/pm-raw-sample ~/pm-raw-copy`. Add `~/pm-raw-copy` as a library folder (picker: Cmd+Shift+G), Scan, find the three DNG photos (select the folder in the tree). Look at the tile, then open the viewer: upright, not red, not blank. Write what you see (including whether the picture is sharp or blocky). On the laptop: only if you have a RAW file there; copy it into a new folder `C:\pm-raw-copy` first (never add the original folder), add and scan it. If there is no RAW file on the laptop, write "no RAW".

**Memory:** with `cat-100k` chosen and the thumb in the middle, read the same lines as last time (Mac: four lines in Activity Monitor; laptop: the whole group in Task Manager; name the column).

Answer sheet (copy it into a text file, fill it in, with "Mac" or "laptop" at the top; screenshots `c36-1`, `c36-3`, `c36-4` per machine):

```
Q1 pictures at the stopping place within 5 s (yes/no, seconds):
Q1 strip numbers after settling (requested / started / completed / dropped / failed / queued max):
Q2 anything worse than last time at 100k:
Q3 cache figure before / after the 50 MB preset / tiles still show (yes/no):
Q4 tree counts look right (yes/no), folder click filters (yes/no), offline row text:
Q5 Tab enters once and leaves once (yes/no), arrows/Home/End/Enter/Esc work (yes/no):
Q6 RAW tile and viewer (upright? sharp? red?):
Memory (lines, column):
Anything else wrong or odd:
```

**If Q1 shows pictures that never appear, Q3 shows a figure that does not fall, Q5 shows a focus that gets lost, or anything freezes,** write exactly what happened and when: that goes to the agent too.

## Part D: the "Changes detected" text (optional, about 15 minutes, Mac)

After a first scan, your sheets show the card text `Changes detected ...` on both machines (Mac 2 to 5 s after the scan; the laptop sheet says "immediately", but its screenshot shows the text 37 minutes after the scan: these are not the same observation). I do not know the cause. Two candidates: the scan or the thumbnail making itself looks like a change to the watcher, or events from the scan arrive after the scan clears the mark. This control tells the two apart (risk 100). **It is not part of TASK-2B and the agent will not touch it.** Skip it if you are tired.

```bash
cd ~/Desktop/Projects/photos-manager
PHOTOS_DEV_HOMEBREW=1 PM_BENCH_DIR=$HOME/pm-bench/ctl-a PM_BENCH_COUNT=300 cargo test --manifest-path src-tauri/Cargo.toml --release bench_generate_catalogue_files -- --ignored --nocapture
PHOTOS_DEV_HOMEBREW=1 PM_BENCH_DIR=$HOME/pm-bench/ctl-b PM_BENCH_COUNT=300 cargo test --manifest-path src-tauri/Cargo.toml --release bench_generate_catalogue_files -- --ignored --nocapture
pnpm tauri dev
```

In the app: add `ctl-a` and Scan it. **While it scans and afterwards, keep the tree on `cat-10k`** (so ctl-a's pictures are never shown). Write the clock time the scan finished (the card shows it) and then watch the card for 3 minutes without touching anything: does `Changes detected` appear, and at what clock time? Then add `ctl-b`, Scan it, **choose `ctl-b` in the tree** (so its 300 thumbnails are made) and watch for 3 minutes the same way. Answer: `ctl-a: appeared yes/no, at ...; ctl-b: appeared yes/no, at ...`. Quit with Cmd+Q and remove `ctl-a` and `ctl-b` from the app (keep `cat-10k` and `cat-100k`).

## Part E: restart the agent (Mac, only after B and C)

1. Open Antigravity on `~/Desktop/Projects/photos-manager` and start a **new conversation**. Check the branch: `git branch --show-current` must print `task/2B`.
2. Model **Gemini 4 Hydrogen**, effort **High**.
3. Paste exactly this, replacing the line in angle brackets with what you wrote under "Anything else wrong or odd" and Q1 to Q6 where something was wrong, on **both** machines (write `none` if there was nothing):

```
Read AGENTS.md, tasks/TASK-2B-scale-queue-cache-tree-raw.md, tasks/TASK-2B-amendment-35.md, tasks/TASK-2B-amendment-36.md, reports/REPORT-2B.md, reports/REVIEW-2B-35.md and reports/REVIEW-2B-36.md.
Continue TASK-2B on the existing branch task/2B (do not create a branch). Do the parts A, B and C of tasks/TASK-2B-amendment-36.md in that order, one commit per part, and start each commit only after CI is green on both OSes for the previous one. The amendment wins where it disagrees with the task. Do not start any other task.
Effort setting (set by the owner in the picker): high.
When finished, rewrite reports/REPORT-2B.md so that it covers the whole task, and stop.

The owner's manual checks of A2 to D found: <paste here, or "none">
The laptop's list numbers are quoted in reports/REVIEW-2B-36.md (F1); the owner brings the other laptop runs to the orchestrator, not to you.
```

4. **Questions box rule:** if Antigravity asks you something you do not fully understand, copy it into a chat with me before you answer.
5. The amendment is small (about 400 lines of code and tests plus the report); expect one to two hours. Watch progress with `gh run list --branch task/2B --limit 8`.
6. When it says it is done, run on the Mac:

```bash
cd ~/Desktop/Projects/photos-manager
git fetch
git checkout task/2B
git pull
pnpm install
pnpm verify
git status --short
git log --oneline -10
gh run list --branch task/2B --limit 8 --json databaseId,conclusion,displayTitle,headSha
```

Keep the last 30 lines of the `pnpm verify` output, the `git log` lines and the `gh run list` output.

## Part F: the next session

Open a new session in this Project titled **"TASK-2B check results"** and bring, **before** you restart the agent if anything in B or C is red or odd: the answer sheets for both machines, the screenshots, `windows\bench-2B-lists-quiet.txt`, `windows\bench-2B-folders.txt`, `windows\bench-2B.txt`, `windows\verify-2B.txt` (tail), the two loop counts, the Part A `git log` and `gh run list --json` outputs, and the Part D answer if you did it. If everything is fine you may restart the agent first and bring all of that later; **but the agent's Part A experiment needs the laptop's quiet list numbers, so send them to me before the final review** (the review will be named **"TASK-2B review (round 2)"**). After the agent finishes, I will give you the laptop commands for the Part A variants (they are produced by the agent's report and checked by me), and then the merge commands.

**Reminder:** the read-only token behind `DEPS_TOKEN` expires on **2027-02-07**. Renew it in January 2027, or every CI run goes red on purpose.

## Concept of the day (lesson 23): a limit is only as good as the machine it was measured on

Read `docs/LEARNING-lesson23-36.md` after Part A (5 minutes, nothing to run). It puts the Mac's and the laptop's numbers side by side and explains why counting is expensive and where the laptop loses time.
