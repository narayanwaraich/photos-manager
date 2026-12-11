# Next steps (sync-41, written 2026-12-11: TASK-3A is written, the agent starts next)

**This file is `NEXT_STEPS-41.md`. The identical live copy is `NEXT_STEPS.md`. Older ones: `NEXT_STEPS-29.md` to `-38.md`, `NEXT_STEPS-40.md` (there is no `-39`), and `git log --oneline -- docs/NEXT_STEPS.md`.**

**Shells.** Blocks marked `bash` are for the **Mac Terminal** (prompt ends in `%` or `$`). Blocks marked `cmd` are for the **laptop's Command Prompt** (prompt like `C:\Users\apsar\...>`). If a laptop prompt starts with `PS`, you are in PowerShell: close it and open `cmd` (lesson 26).

**Where we are, in six lines.**
1. **TASK-3A is written** (`tasks/TASK-3A-metadata-search-tags-pregen-41.md`): the whole of Phase 3 as one task, about 12,000 lines, six commits (Part 0, then metadata, search and filters, favourites and tags, albums and the left column, thumbnail pre-generation last).
2. Everything you decided is in it, in your words: a star for favourites; tags you type, with an emoji and one of 8 colours; albums you fill by hand; a search box with removable chips; the details panel **on the left under the folder tree**; location as numbers; place names later as their own task; thumbnails made in the background by themselves at the lowest priority, on disk, not in RAM.
3. **Five places where the task deliberately differs from the written spec** (the date convention, a split metadata table, no folder path in search, no AI columns on tags, the left panel). They are listed in the task and in `STATUS.md` D57 to D64; **I update the spec at the review**. You may veto any decision D57 to D64 by saying so before you start the agent.
4. **Privacy rule for this task:** the agent is a cloud model. It gets **no photo library and no photo with location**. It builds everything from generated test files (and, if you want, your three DNG copies). **You** run the real-photo probe on your own copies and send me only counts and numbers.
5. **You do three things:** Part A (Mac, 10 minutes: commit sync-41), Part B (Mac: start the agent), Part D (after the agent finishes: both machines, the numbers I need *before* the review).
6. **No manual check yet**; I give the exact commands for it in the review session.

## Part A: commit sync-41 (Mac, about 10 minutes)

Save `sync-41.zip` to `~/Downloads/`. It has 8 files: `tasks/TASK-3A-metadata-search-tags-pregen-41.md`, `docs/STATUS.md`, `docs/STATUS-41.md`, `docs/NEXT_STEPS.md`, `docs/NEXT_STEPS-41.md`, `docs/AGENT_PROFILE.md`, `docs/AGENT_PROFILE-41.md`, `docs/LEARNING-lesson27-41.md`. (If the download fails, the task file, `STATUS.md`, `NEXT_STEPS.md`, `AGENT_PROFILE.md` and the lesson are also in the Photo Manager Project. The `-41` copies of STATUS, NEXT_STEPS and AGENT_PROFILE are word-for-word the same as those live files, so you can save the live ones under both names.)

**A1. Check the zip is there before anything else.**

```bash
cd ~/Desktop/Projects/photos-manager
git checkout main
git pull
git status --short
ls -l ~/Downloads/sync-41.zip
```

Expected: `git pull` prints `Already up to date.`; `git status --short` prints nothing; `ls` prints one line with `sync-41.zip`. **If `ls` says "No such file or directory", stop and tell me** (do not run the rest). If `git status --short` prints anything, stop and send me the output.

**A2. Unpack and copy.**

```bash
rm -rf ~/Desktop/sync-41-unpacked
unzip -o ~/Downloads/sync-41.zip -d ~/Desktop/sync-41-unpacked
find ~/Desktop/sync-41-unpacked -type f | sort
```

Expected: exactly the 8 paths above, each under `~/Desktop/sync-41-unpacked/`. If the list differs, send it to me. Then:

```bash
cp ~/Desktop/sync-41-unpacked/tasks/TASK-3A-metadata-search-tags-pregen-41.md tasks/TASK-3A-metadata-search-tags-pregen-41.md
cp ~/Desktop/sync-41-unpacked/docs/STATUS.md docs/STATUS.md
cp ~/Desktop/sync-41-unpacked/docs/STATUS-41.md docs/STATUS-41.md
cp ~/Desktop/sync-41-unpacked/docs/NEXT_STEPS.md docs/NEXT_STEPS.md
cp ~/Desktop/sync-41-unpacked/docs/NEXT_STEPS-41.md docs/NEXT_STEPS-41.md
cp ~/Desktop/sync-41-unpacked/docs/AGENT_PROFILE.md docs/AGENT_PROFILE.md
cp ~/Desktop/sync-41-unpacked/docs/AGENT_PROFILE-41.md docs/AGENT_PROFILE-41.md
cp ~/Desktop/sync-41-unpacked/docs/LEARNING-lesson27-41.md docs/LEARNING-lesson27-41.md
git status --short
```

Expected: the last command prints exactly these 8 lines (order may differ). **If any line mentions `src`, `src-tauri`, `.github` or `Cargo`, stop and send me the output.**

```
 M docs/AGENT_PROFILE.md
 M docs/NEXT_STEPS.md
 M docs/STATUS.md
?? docs/AGENT_PROFILE-41.md
?? docs/LEARNING-lesson27-41.md
?? docs/NEXT_STEPS-41.md
?? docs/STATUS-41.md
?? tasks/TASK-3A-metadata-search-tags-pregen-41.md
```

**A3. Commit and push.**

```bash
git add tasks/TASK-3A-metadata-search-tags-pregen-41.md docs/STATUS.md docs/STATUS-41.md docs/NEXT_STEPS.md docs/NEXT_STEPS-41.md docs/AGENT_PROFILE.md docs/AGENT_PROFILE-41.md docs/LEARNING-lesson27-41.md
git commit -m "docs: sync-41, TASK-3A written (D56 accepted, D57 to D64 proposed), risks 109 to 114, lesson 27 [skip ci]"
git push origin main
git log --oneline -3
git status --short
```

Expected: `8 files changed`; the push succeeds (no CI run starts); `git log --oneline -3` shows the new `docs: sync-41` commit, then `b195b4c`, then `5be4b70`; `git status --short` prints nothing. **Keep the `git log` output.**

## Part B: start TASK-3A (Mac, then Antigravity)

**B1. Check the DNG copies (optional, 10 seconds).** In 2B you put three DNG copies in `~/Desktop/pm-raw-sample/`. The agent may read them (read-only) for the metadata probe. Nothing else is given to it.

```bash
ls -l ~/Desktop/pm-raw-sample
```

If the folder is gone, that is fine: delete the last paragraph of the prompt in B3.

**B2. Branch.**

```bash
cd ~/Desktop/Projects/photos-manager
git checkout main
git pull
git status --short
git checkout -b task/3A
git push -u origin task/3A
git branch --show-current
```

Expected: `git status --short` prints nothing; the last command prints `task/3A`.

**B3. Agent.**

1. Open Antigravity on the folder `~/Desktop/Projects/photos-manager` and start a **new conversation**.
2. In the model picker choose **Gemini 4 Hydrogen** and effort **High**.
3. Paste exactly this:

```
Read AGENTS.md and tasks/TASK-3A-metadata-search-tags-pregen-41.md. Do exactly that task on branch task/3A.
Effort setting (set by the owner in the picker): high.
Build it as the six commits the task lists (commit 0 is Part 0). Each commit must pass pnpm verify, be pushed, and have CI green on BOTH operating systems before you start the next one (check with: gh run list --branch task/3A --limit 12). If you must stop, stop after a green commit and say what is left.
Do not start any other task. When finished (or stopped at a green commit), write reports/REPORT-3A.md and stop.

You are given no photo library and no photo with location. Use generated fixtures. If the folder ~/Desktop/pm-raw-sample/ exists, it holds three DNG copies: you may read them, read-only, through the environment variable PM_PHOTO_SAMPLE for the metadata_sample_probe test. Never copy a photo into the repository, and never put a path, file name, coordinate or caption in the report.
```

4. **Questions box rule (from 1G):** if Antigravity asks you something you do not fully understand, copy the question into a chat with me and I will explain it before you answer. Do not pick "recommended" without understanding it.
5. This task is long (six commits, about 12,000 lines). The agent may take many hours, and it may stop on purpose at a stop condition (for example if a search shape is slower than 300 ms). That is the task working as designed. Watch progress any time with:

```bash
cd ~/Desktop/Projects/photos-manager
gh run list --branch task/3A --limit 12
```

## Part C: the real-photo probe (your copies, your machines; do this while the agent works)

The probe reads photos and prints **only counts**, no path, no file name and **no coordinates**. It runs only after the agent has written it, so this part only prepares the copies now.

**C1. Mac.** Make a folder **outside the repo** and put **copies** (not the originals, not a link) of: a few hundred photos from your iPhone with location, ten to fifty photos from other folders, and, if you know of any, a few damaged or odd files. Drag the source folder into Terminal to get its path:

```bash
mkdir -p ~/Desktop/pm-photo-sample
cp -R "/PATH/TO/A/FOLDER/OF/COPIES" ~/Desktop/pm-photo-sample/
find ~/Desktop/pm-photo-sample -type f | wc -l
```

Replace `/PATH/TO/A/FOLDER/OF/COPIES` with the real path. The last command prints how many files you now have; keep it between 100 and 2,000.

**C2. Laptop** (Command Prompt, `cmd`):

```
mkdir C:\pm-photo-sample
xcopy "C:\PATH\TO\A\FOLDER\OF\PHOTOS" C:\pm-photo-sample\ /E /I /Y
dir C:\pm-photo-sample /s | find "File(s)"
```

Replace `C:\PATH\TO\A\FOLDER\OF\PHOTOS` with a real folder (iPhone photos with location, if the laptop has them). `xcopy` copies; it never moves.

**Never add these sample folders to the app as library folders.** They are only for the probe. **Do not send me screenshots of anything that shows where you live**; I will ask for the probe's numbers.

## Part D: when the agent says it is done (both machines, before the review)

I need the laptop's numbers **before** the review session (lesson 23), not during it. The test names below come from the task; if a command says `running 0 tests`, tell me and do not guess another name.

**D1. Mac: verify and the log** (`bash`).

```bash
cd ~/Desktop/Projects/photos-manager
git fetch
git checkout task/3A
git pull
pnpm install
pnpm verify 2>&1 | tee ~/Desktop/verify-3A-mac.txt | tail -40
git status --short
git log --oneline -12
gh run list --branch task/3A --limit 12
```

Keep the last 40 lines of `pnpm verify`, the `git log` lines and the `gh run list` output. **Read the output for the word "warning"**: `grep -n -i warning ~/Desktop/verify-3A-mac.txt` prints nothing if there is none (send me what it prints).

**D2. Mac: search timings, the one benchmark I want from your own terminal** (`bash`).

```bash
cd ~/Desktop/Projects/photos-manager
cargo test --manifest-path src-tauri/Cargo.toml --release bench_search_shapes -- --ignored --nocapture 2>&1 | tee ~/Desktop/bench-3A-search-mac.txt | tail -60
```

**D3. Mac: the probe on your copies** (`bash`). It prints counts only.

```bash
cd ~/Desktop/Projects/photos-manager
PM_PHOTO_SAMPLE=~/Desktop/pm-photo-sample cargo test --manifest-path src-tauri/Cargo.toml --release metadata_sample_probe -- --ignored --nocapture 2>&1 | tee ~/Desktop/probe-3A-mac.txt | tail -20
```

**D4. Laptop: verify** (`cmd`; the four `set` lines first, every time you open a new window):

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
pnpm install
pnpm verify > windows\verify-3A.txt 2>&1
git status --short
findstr /i /n "warning" windows\verify-3A.txt
```

Keep `windows\verify-3A.txt` (the file is your evidence; send me the file, or its last 40 lines, and whatever `findstr` printed; `findstr` prints nothing if there is no warning). **Warnings only the laptop prints were the lesson of 2B (risk 106); I read them this time.** Plug the laptop in and set power mode to **Performance** for D5 to D7, and tell me which you used.

**D5. Laptop: search timings** (`cmd`, same window, the four `set` lines still active):

```
cargo test --manifest-path src-tauri\Cargo.toml --release bench_search_shapes -- --ignored --nocapture > windows\bench-3A-search.txt 2>&1
```

**D6. Laptop: the other benchmarks** (`cmd`). First make the generated files (this writes about 100 MB; the folder must not exist yet):

```
set PM_BENCH_DIR=C:\pm-3a-bench\files
set PM_BENCH_COUNT=2000
cargo test --manifest-path src-tauri\Cargo.toml --release bench_generate_catalogue_files -- --ignored --nocapture > windows\bench-3A-generate.txt 2>&1
cargo test --manifest-path src-tauri\Cargo.toml --release bench_exiftool_batch_sizes -- --ignored --nocapture > windows\bench-3A-batch.txt 2>&1
cargo test --manifest-path src-tauri\Cargo.toml --release bench_metadata_queue_query -- --ignored --nocapture > windows\bench-3A-queue.txt 2>&1
set PM_BENCH_DIR=C:\pm-3a-bench\large
cargo test --manifest-path src-tauri\Cargo.toml --release bench_generate_large_jpegs -- --ignored --nocapture > windows\bench-3A-large.txt 2>&1
cargo test --manifest-path src-tauri\Cargo.toml --release bench_pregen_bytes_per_thumbnail -- --ignored --nocapture > windows\bench-3A-pregen.txt 2>&1
```

If a command prints `running 0 tests` in its file, or an error about `PM_BENCH_DIR`, send me the first lines of that file.

**D7. Laptop: the probe on your copies** (`cmd`). It prints counts only.

```
set PM_PHOTO_SAMPLE=C:\pm-photo-sample
cargo test --manifest-path src-tauri\Cargo.toml --release metadata_sample_probe -- --ignored --nocapture > windows\probe-3A.txt 2>&1
type windows\probe-3A.txt
```

Send me the files in `windows\` that start with `bench-3A-`, `probe-3A` and `verify-3A` (or paste their contents). **Do not delete `C:\pm-3a-bench`** until I say so.

## Part E: the review session

Open a new session in this Project titled **"TASK-3A review"** and bring: `reports/REPORT-3A.md`, the outputs from Part D, any Antigravity questions with your answers, and, if the agent stopped early at a green commit, say so (which commit it stopped at). The review is about 12,000 lines, so it goes in two sessions (code first, then tests and report); I will say so at the start. The manual check (search, tags, albums, background work, the cold cache test, a checksum check of a copy) comes after the review, with exact commands for both machines.

## Three short questions for the review session (defaults in brackets; "defaults" is a valid answer)

1. **Phase 3 laptop power:** which power mode and plugged in or battery during D5 to D7? [Performance, plugged in]
2. **How many photos with location** are in the copies on each machine, roughly? [I do not know]
3. **Do you want the "Try again" button text and the "Off" checkbox wording changed?** [no]

## Keep as they are

- The synthetic roots `cat-10k` and `cat-100k` stay in the app (Phase 3's search is checked on them). **Never add the folder with the original DNG files, nor the sample folders of Part C** (copies for the probe only).
- The branch `task/2B` stays on GitHub for now. Do not run `git branch -D task/2B`.
- **Reminder:** the read-only token behind `DEPS_TOKEN` expires on **2027-02-07**. Renew it in January 2027, or every CI run goes red on purpose.

## Concept of the day (lesson 27): what a photo knows about itself, why "10:15" is not a moment in time, and why search needs an index

Read `docs/LEARNING-lesson27-41.md` while the agent works (about 10 minutes, nothing to run). It explains EXIF and ExifTool in plain words, why the task stores a photo's date as the clock time written in the file, what a full-text index is and why the app searches with one, and why the task splits the metadata into two tables.
