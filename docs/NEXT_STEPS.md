# Next steps (sync-37, written 2026-12-08: amendment 36 reviewed, B and C accepted, laptop variants pending)

**This file is `NEXT_STEPS-37.md`. The identical live copy is `NEXT_STEPS.md`. Older ones: `NEXT_STEPS-29.md` to `-36.md`, and `git log --oneline -- docs/NEXT_STEPS.md`.**

**Where we are, in five lines.**
1. The agent finished amendment 36 (the SQLite experiment, the libvips comment, the RAW test names). Parts B and C are accepted. Part A did what it should: it measured, and it changed nothing in the app.
2. All your manual checks passed on both machines (queue, cache cap, tree, arrow keys, RAW). The "Changes detected" text did not come back. The laptop thumbnail speed agrees with the Mac, so the 4-worker decision stands.
3. **One thing is still open: your laptop needs 1.1 to 1.2 seconds to count 100,000 photos and 1.5 to 1.7 seconds to jump to the middle.** Your own Task Manager screenshot shows the laptop was quiet (disk 1 percent) and that the program used one core at full speed. So it is not a busy machine; it is the work itself, and on Windows reading pages from SQLite's file seems to be expensive. The Mac's runs say that giving SQLite a bigger page cache (or a memory map) makes the Mac's slowest shape 6 times faster. **I do not know if it helps the laptop. Only the laptop can tell us.**
4. **The rule that decides is written (D53), before the numbers exist:** a setting is adopted if the laptop gets under 0.6 s on every shape in every run, the Mac does not get more than 10 percent slower, and the extra memory is under 300 MB. If none passes, we stop and you and I choose a bigger change.
5. **You do three things, in this order: Part A (Mac, 10 minutes), Part B (laptop, about 1 to 1.5 hours, mostly waiting), Part C (bring the results to a new session). Do not restart the agent. Do not repeat any manual check.**

## Part A: commit sync-37 (Mac, about 10 minutes)

Save `sync-37.zip` to `~/Downloads/`. It has 8 files: `docs/STATUS.md`, `docs/STATUS-37.md`, `docs/NEXT_STEPS.md`, `docs/NEXT_STEPS-37.md`, `docs/AGENT_PROFILE.md`, `docs/AGENT_PROFILE-37.md`, `docs/LEARNING-lesson24-37.md`, `reports/REVIEW-2B-37.md`.

**A1.**

```bash
cd ~/Desktop/Projects/photos-manager
git status --short
git checkout main
git pull
git log --oneline -3
unzip -o ~/Downloads/sync-37.zip -d ~/Desktop/sync-37-unpacked
cp ~/Desktop/sync-37-unpacked/docs/STATUS.md docs/STATUS.md
cp ~/Desktop/sync-37-unpacked/docs/STATUS-37.md docs/STATUS-37.md
cp ~/Desktop/sync-37-unpacked/docs/NEXT_STEPS.md docs/NEXT_STEPS.md
cp ~/Desktop/sync-37-unpacked/docs/NEXT_STEPS-37.md docs/NEXT_STEPS-37.md
cp ~/Desktop/sync-37-unpacked/docs/AGENT_PROFILE.md docs/AGENT_PROFILE.md
cp ~/Desktop/sync-37-unpacked/docs/AGENT_PROFILE-37.md docs/AGENT_PROFILE-37.md
cp ~/Desktop/sync-37-unpacked/docs/LEARNING-lesson24-37.md docs/LEARNING-lesson24-37.md
cp ~/Desktop/sync-37-unpacked/reports/REVIEW-2B-37.md reports/REVIEW-2B-37.md
git status --short
```

Expected: the first `git status --short` prints nothing; `git log` starts with `docs: sync-36` (if it shows something else, send me the three lines); the last `git status --short` prints exactly these 8 lines (order may differ):

```
 M docs/AGENT_PROFILE.md
 M docs/NEXT_STEPS.md
 M docs/STATUS.md
?? docs/AGENT_PROFILE-37.md
?? docs/LEARNING-lesson24-37.md
?? docs/NEXT_STEPS-37.md
?? docs/STATUS-37.md
?? reports/REVIEW-2B-37.md
```

If the unzip folder is laid out differently, run `find ~/Desktop/sync-37-unpacked -type f` and send me the output. Then:

**A2.**

```bash
git add docs/STATUS.md docs/STATUS-37.md docs/NEXT_STEPS.md docs/NEXT_STEPS-37.md docs/AGENT_PROFILE.md docs/AGENT_PROFILE-37.md docs/LEARNING-lesson24-37.md reports/REVIEW-2B-37.md
git commit -m "docs: sync-37, review of 2B amendment 36 (B and C accepted, laptop variants pending), D53, lesson 24 [skip ci]"
git push origin main
git checkout task/2B
git status --short
git log --oneline -1
```

Expected: the push succeeds; `git status --short` prints nothing; the last line is `64809cf docs(2B): record report commit hash 5790cae in header [skip ci]`. **Do not merge `main` into `task/2B` now:** the laptop must test exactly `64809cf`, and docs reach the branch later.

## Part B: the laptop (Command Prompt, about 1 to 1.5 hours, mostly waiting)

**Make the laptop fair first (this is the only preparation).**
1. Plug it in. Open Settings, System, Power & battery, and set **Power mode** to **Best performance**. Under Screen and sleep, set sleep **when plugged in** to **Never** for today.
2. Close the browser, the app, Spotify and everything that is not Command Prompt. Open Task Manager and wait until **Disk shows under 10 percent and Memory under 70 percent** for a minute, then close Task Manager.
3. **Do not use the laptop while Part B runs.** (A mouse move is fine; a video, a download or a build is not.)

**B1. Get exactly the final code** (nothing is built yet):

```
cd C:\Users\apsar\Projects\photos-manager
git status --short
git fetch
git checkout task/2B
git pull
git log --oneline -2
```

Expected: `git status --short` prints nothing (if it lists files, send me the list and stop); the top of `git log` is `64809cf docs(2B): record report commit hash 5790cae in header [skip ci]`, then `5790cae`. **If the top line is different, send me the two lines and stop.**

**B2. The full gate on the final code** (the first run builds for several minutes; about 15 to 25 minutes in all):

```
set VIPS_DIR=C:\vips
set VIPS_LIB_DIR=C:\vips\lib
set EXIFTOOL_DIR=C:\tools\exiftool
set PATH=C:\vips\bin;C:\tools\exiftool;%PATH%
set REQUIRE_HEIC=1
pnpm install
pnpm verify > windows\verify-2B-final.txt 2>&1
powershell -c "Get-Content windows\verify-2B-final.txt -Tail 40"
git status --short
```

Expected: no red at the end; near the end the Rust line `test result: ok. ... passed; 0 failed; 11 ignored` (the Mac prints 294 passed; the laptop may differ by a few, as before), then the frontend count (50), then `AGENTS.md` 7439 characters; `git status --short` prints nothing. **Keep the 40 lines.**

**B3. The five variants, one after the other.** Each variant has two commands (the list benchmark about 3 to 4 minutes, the folder benchmark a few more). The first one also builds the release program (a few minutes). **Copy and paste one block at a time and wait for the prompt to come back before the next block.** The four `set` lines from B2 are still active in the same window; **if you closed the window, run them again first.** The order is on purpose: the variants I expect to help come first.

```
set PM_BENCH_SQLITE=mmap256
cargo test --manifest-path src-tauri\Cargo.toml --release bench_list_pages -- --ignored --nocapture > windows\bench-list-mmap256.txt 2>&1
cargo test --manifest-path src-tauri\Cargo.toml --release bench_folder_pages -- --ignored --nocapture > windows\bench-folder-mmap256.txt 2>&1
```

```
set PM_BENCH_SQLITE=cache64
cargo test --manifest-path src-tauri\Cargo.toml --release bench_list_pages -- --ignored --nocapture > windows\bench-list-cache64.txt 2>&1
cargo test --manifest-path src-tauri\Cargo.toml --release bench_folder_pages -- --ignored --nocapture > windows\bench-folder-cache64.txt 2>&1
```

```
set PM_BENCH_SQLITE=cache256
cargo test --manifest-path src-tauri\Cargo.toml --release bench_list_pages -- --ignored --nocapture > windows\bench-list-cache256.txt 2>&1
cargo test --manifest-path src-tauri\Cargo.toml --release bench_folder_pages -- --ignored --nocapture > windows\bench-folder-cache256.txt 2>&1
```

```
set PM_BENCH_SQLITE=default
cargo test --manifest-path src-tauri\Cargo.toml --release bench_list_pages -- --ignored --nocapture > windows\bench-list-default.txt 2>&1
cargo test --manifest-path src-tauri\Cargo.toml --release bench_folder_pages -- --ignored --nocapture > windows\bench-folder-default.txt 2>&1
```

```
set PM_BENCH_SQLITE=nojoin
cargo test --manifest-path src-tauri\Cargo.toml --release bench_list_pages -- --ignored --nocapture > windows\bench-list-nojoin.txt 2>&1
cargo test --manifest-path src-tauri\Cargo.toml --release bench_folder_pages -- --ignored --nocapture > windows\bench-folder-nojoin.txt 2>&1
```

Time: the `default` variant is the slowest (about 10 minutes for the two benchmarks if the laptop behaves as in your earlier runs); the variants that help should be faster. In all, about 35 to 45 minutes if the settings help, up to about 70 if they do not. Nothing prints on the screen while a command runs (the output goes to the files): that is normal.

**B4. Collect the results** (copy and paste the three commands together):

```
set PM_BENCH_SQLITE=
findstr /C:"BENCH sqlite_variant" /C:"BENCH list_pages" /C:"BENCH folder_pages" /C:"BENCH memory" windows\bench-list-mmap256.txt windows\bench-list-cache64.txt windows\bench-list-cache256.txt windows\bench-list-default.txt windows\bench-list-nojoin.txt windows\bench-folder-mmap256.txt windows\bench-folder-cache64.txt windows\bench-folder-cache256.txt windows\bench-folder-default.txt windows\bench-folder-nojoin.txt > windows\variants-summary.txt
findstr /C:"1 passed" windows\bench-list-mmap256.txt windows\bench-list-cache64.txt windows\bench-list-cache256.txt windows\bench-list-default.txt windows\bench-list-nojoin.txt windows\bench-folder-mmap256.txt windows\bench-folder-cache64.txt windows\bench-folder-cache256.txt windows\bench-folder-default.txt windows\bench-folder-nojoin.txt
```

Expected: the second command prints **ten lines**, one per file, each saying `test result: ok. 1 passed; 0 failed ...`. **If a file is missing from that list, or says `failed`, send me the last 30 lines of that file** (`powershell -c "Get-Content windows\bench-list-cache64.txt -Tail 30"`, with the right file name). `windows\variants-summary.txt` is the file I need most. The `BENCH memory` line on Windows asks PowerShell for the program's memory (`WorkingSet64`); the agent wrote that from the Windows documentation and **nobody has run it on Windows**: if `variants-summary.txt` has no `BENCH memory` lines, that is a finding, not your mistake; tell me and open Task Manager's Details tab during one variant next time. (Note: this figure counts memory-mapped file pages, which Task Manager's Memory column does not, so the two numbers will differ.)

**Answer sheet** (copy it into a text file and fill it in):

```
Power: plugged in (yes/no); power mode:
Anything running in the background that I could not close (antivirus scan, Windows Update, indexer):
B2 verify: result line, frontend count, AGENTS.md count:
B3: did all ten commands finish without an error message on the screen (yes/no):
Anything odd:
```

## Part C: bring it to me (a new session)

Open a new session in this Project titled **"TASK-2B decision (variants)"** and bring: `windows\variants-summary.txt`, the 40 lines of `windows\verify-2B-final.txt`, the two `git log` lines from B1, the answer sheet, and (if easy) `windows\bench-2B-lists-quiet.txt` and `windows\bench-2B-folders.txt` from last time (I read their numbers from your terminal log, not from the files). **If anything in B1 to B4 is red or odd, bring it too, even if the rest is fine.**

**What happens after that (you do nothing until then):** I apply D53 to your numbers and tell you in one page which setting is adopted, or that none is and what we choose next. If one is adopted I write a very small amendment 37 (one setting in `init_pool`, a test that the setting is really on, one test-breaking experiment, nothing else), and you restart the agent with a pasted prompt that I give you then. After the agent: both machines run `pnpm verify`, CI must be green, you squash-merge, tag `accepted/2B`, and I write the sync that closes the task. **Do not restart the agent before then: it would change the files under you.**

**Reminder:** the read-only token behind `DEPS_TOKEN` expires on **2027-02-07**. Renew it in January 2027, or every CI run goes red on purpose.

## Concept of the day (lesson 24): kill a guess with a measurement

Read `docs/LEARNING-lesson24-37.md` after Part A (about 7 minutes, nothing to run). It shows how three explanations of the laptop's slowness were checked against evidence (two died, one stays a guess), what "6.2 percent CPU" in Task Manager really means, why one query costs 11 microseconds a row on the laptop and 0.28 on the Mac, and the Rust code that lets a benchmark try SQLite settings without changing the app.
