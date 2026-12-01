# Next steps (sync-31, written 2026-12-01, after the TASK-2A review, round 1)

**This file is `NEXT_STEPS-31.md`. The identical live copy is `NEXT_STEPS.md`. Older ones: `NEXT_STEPS-29.md`, `NEXT_STEPS-30.md` (backfilled from Git), and `git log --oneline -- docs/NEXT_STEPS.md`. From now on every file in a sync has its sync number in its name.**

**Where we are.** TASK-2A is reviewed: **FIX (small to medium)**, details in `reports/REVIEW-2A-31.md`. The code design is sound and the scope is clean. Three things need work: (1) your laptop's `pnpm verify` is red on one HEIC test, and I do not yet know why; (2) the grid never retries a tile that failed once (I found this by reading the code, not by running it); (3) the report's evidence has the same slips as 1G round 1. The agent's round-2 list is short (R1 to R8 in the review).

**Order:** Part A (Mac, about 10 minutes: commit sync-31 and give the branch the review), Part B (laptop, about 20 minutes: the facts I need about the HEIC failure, plus the 30-run loop), Part C (both machines: the manual checks with an answer sheet; can be done while the agent works), Part D (Antigravity: round 2), Part E (what to bring next).

## What I need to know that you have not told me

1. **Which libvips is in `C:\vips` on the laptop?** (the stock zip, or the pinned HEVC one). Part B collects the facts; you do not have to know.
2. **Does a root on the laptop (Narayan, Research Project) contain HEIC photos?** If the stock libvips is in use, I predict those photos are now marked `error` in the laptop's catalogue (risk 82).
3. **Per manual check on Windows: what happened?** Your earlier answers said "all run", with no result per check and no screenshots. I cannot use them yet. Part C has an answer sheet.
4. **Did the Mac `pnpm verify` on the final code pass?** I have not seen its tail or the `gh run list` output. Part A asks for them.
5. **Is the `phase-1-complete` tag on the remote?** Part A prints it.

## Your answers, and what I did with them

- **Q1 (first `pnpm tauri dev` exit code 1):** you closed the window yourself. Risk 77 closed.
- **Q2 (W5b scan count):** not remembered. No action.
- **Q3 (W8):** Check again made the red badge go away. Closed.
- **Q4 (memory):** the idle Task Manager screenshot shows the `photos-manager` group of 7 processes at 47.8 MB, 0 % CPU. That is an idle number; the task wanted the number while scrolling. Part C asks for it.
- **Q5 (Remove of `big`):** "a few seconds, longer than on the Mac". Weak evidence; accepted.
- **Versioning request:** done as D45. Every file in this zip has `-31` in its name (the live STATUS, NEXT_STEPS and AGENT_PROFILE also exist unnumbered because the agent reads those names). The sync-29 and sync-30 copies of STATUS and NEXT_STEPS are in the zip, taken from Git. To open any version later: `git show <commit>:docs/NEXT_STEPS.md`, or open `docs/NEXT_STEPS-30.md` in the repo.
- **Files from the repo:** I cloned `task/2A` myself this time and read the code, so you do not need to attach source files.

## Part A: sync-31 (Mac, about 10 minutes)

Save `sync-31.zip` to `~/Downloads/`. It has 12 files in `docs/` and `reports/`:
`docs/STATUS.md`, `docs/STATUS-31.md`, `docs/STATUS-29.md`, `docs/STATUS-30.md`, `docs/NEXT_STEPS.md`, `docs/NEXT_STEPS-31.md`, `docs/NEXT_STEPS-29.md`, `docs/NEXT_STEPS-30.md`, `docs/AGENT_PROFILE.md`, `docs/AGENT_PROFILE-31.md`, `docs/LEARNING-lesson18-31.md`, `reports/REVIEW-2A-31.md`.

```bash
cd ~/Desktop/Projects/photos-manager
git checkout main
git pull
git status --short
```

Expected: `Already up to date.` (or a fast-forward) and nothing printed by `git status --short`. If something is printed, stop and send me the output.

```bash
unzip -o ~/Downloads/sync-31.zip -d ~/Desktop/sync-31-unpacked
cp ~/Desktop/sync-31-unpacked/docs/STATUS.md docs/STATUS.md
cp ~/Desktop/sync-31-unpacked/docs/STATUS-31.md docs/STATUS-31.md
cp ~/Desktop/sync-31-unpacked/docs/STATUS-30.md docs/STATUS-30.md
cp ~/Desktop/sync-31-unpacked/docs/STATUS-29.md docs/STATUS-29.md
cp ~/Desktop/sync-31-unpacked/docs/NEXT_STEPS.md docs/NEXT_STEPS.md
cp ~/Desktop/sync-31-unpacked/docs/NEXT_STEPS-31.md docs/NEXT_STEPS-31.md
cp ~/Desktop/sync-31-unpacked/docs/NEXT_STEPS-30.md docs/NEXT_STEPS-30.md
cp ~/Desktop/sync-31-unpacked/docs/NEXT_STEPS-29.md docs/NEXT_STEPS-29.md
cp ~/Desktop/sync-31-unpacked/docs/AGENT_PROFILE.md docs/AGENT_PROFILE.md
cp ~/Desktop/sync-31-unpacked/docs/AGENT_PROFILE-31.md docs/AGENT_PROFILE-31.md
cp ~/Desktop/sync-31-unpacked/docs/LEARNING-lesson18-31.md docs/LEARNING-lesson18-31.md
cp ~/Desktop/sync-31-unpacked/reports/REVIEW-2A-31.md reports/REVIEW-2A-31.md
git status --short
```

Expected, exactly these 12 lines (the order may differ):

```
 M docs/AGENT_PROFILE.md
 M docs/NEXT_STEPS.md
 M docs/STATUS.md
?? docs/AGENT_PROFILE-31.md
?? docs/LEARNING-lesson18-31.md
?? docs/NEXT_STEPS-29.md
?? docs/NEXT_STEPS-30.md
?? docs/NEXT_STEPS-31.md
?? docs/STATUS-29.md
?? docs/STATUS-30.md
?? docs/STATUS-31.md
?? reports/REVIEW-2A-31.md
```

If the unzip folder is laid out differently, run `find ~/Desktop/sync-31-unpacked -type f` and send me the output. If any other file name appears, stop and ask. Then:

```bash
git add docs/STATUS.md docs/STATUS-31.md docs/STATUS-30.md docs/STATUS-29.md docs/NEXT_STEPS.md docs/NEXT_STEPS-31.md docs/NEXT_STEPS-30.md docs/NEXT_STEPS-29.md docs/AGENT_PROFILE.md docs/AGENT_PROFILE-31.md docs/LEARNING-lesson18-31.md reports/REVIEW-2A-31.md
git status --short
git commit -m "docs: sync-31, review 2A round 1 (FIX), every file versioned, lesson 18 [skip ci]"
git push origin main
git log --oneline -3
git tag --list phase-1-complete
git ls-remote --tags origin phase-1-complete
```

Expected: the second `git status --short` shows the same 12 files with `M` or `A` in the first column; `git log` top line says `docs: sync-31`, the next is `0e38c79` (sync-30); `git tag --list` prints `phase-1-complete`; `git ls-remote` prints one line ending in `refs/tags/phase-1-complete`. If either tag line prints nothing, run `git tag phase-1-complete 0e38c79` and `git push origin phase-1-complete`, and tell me.

Now give the branch the review, and run the Mac `pnpm verify` on the final code (I have not seen it):

```bash
git checkout task/2A
git pull
git merge main -m "merge main (sync-31 docs) into task/2A [skip ci]"
git push origin task/2A
git log --oneline -4
pnpm install
pnpm verify > ~/Desktop/verify-2A-mac.txt 2>&1
echo "exit code: $?"
tail -30 ~/Desktop/verify-2A-mac.txt
git status --short
gh run list --branch task/2A --limit 10
```

Expected: the merge adds only docs and the review (no conflicts; if Git reports a conflict, stop and send me the output); `exit code: 0`; `git status --short` prints nothing. Keep `~/Desktop/verify-2A-mac.txt` and the `gh run list` output (the full ids, please; do not shorten them).

## Part B: the laptop facts and the 30-run loop (Command Prompt, about 20 minutes)

These commands change nothing in the repo (the `windows\` folder is where your outputs go).

```
cd C:\Users\apsar\Projects\photos-manager
git fetch
git checkout task/2A
git pull
git log --oneline -4
set VIPS_DIR=C:\vips
set VIPS_LIB_DIR=C:\vips\lib
set EXIFTOOL_DIR=C:\tools\exiftool
set PATH=C:\vips\bin;C:\tools\exiftool;%PATH%
if not exist windows mkdir windows
```

Expected: the top `git log` line is the merge commit from Part A (`merge main (sync-31 docs) into task/2A`), then `db2762e`.

**B1. Facts about the laptop's libvips.** Run these lines one after another:

```
echo === vips version > windows\vips-facts-2A.txt
C:\vips\bin\vips.exe --version >> windows\vips-facts-2A.txt 2>&1
echo === vips config >> windows\vips-facts-2A.txt
C:\vips\bin\vips.exe --vips-config >> windows\vips-facts-2A.txt 2>&1
echo === DLL names that mention heif, de265, x265 or aom >> windows\vips-facts-2A.txt
dir /b C:\vips\bin | findstr /i "heif de265 x265 aom" >> windows\vips-facts-2A.txt
echo === direct decode of the fixture >> windows\vips-facts-2A.txt
C:\vips\bin\vips.exe copy tests\fixtures\generated\image_orientation_6.heic windows\heic-direct-2A.png >> windows\vips-facts-2A.txt 2>&1
echo exit code %ERRORLEVEL% >> windows\vips-facts-2A.txt
echo === REQUIRE_HEIC is [%REQUIRE_HEIC%] >> windows\vips-facts-2A.txt
type windows\vips-facts-2A.txt
```

If `--vips-config` prints an error instead of a list, that is fine; keep the file and tell me. If a line says "is not recognized", send me the screen.

**B2. The failing test alone, with all its output** (the two other tests no longer mix their warnings into it):

```
cargo test --manifest-path src-tauri\Cargo.toml thumbnail_of_orientation_6 -- --nocapture --test-threads=1 > windows\heic-test-2A.txt 2>&1
echo exit code %ERRORLEVEL%
```

Expected: `exit code 101` if the failure repeats (that is what I expect), `0` if it passes alone (that would also be information).

**B3. The 30-run loop of the concurrency test** (the task asked for this test, not the timing test you ran before):

```
if exist windows\loop-concurrency-2A.txt del windows\loop-concurrency-2A.txt
for /L %i in (1,1,30) do @cargo test --manifest-path src-tauri\Cargo.toml concurrent_requests_for_one_asset_generate_once >> windows\loop-concurrency-2A.txt 2>&1
findstr /c:"test result: ok. 1 passed" windows\loop-concurrency-2A.txt | find /c /v ""
git status --short
```

Expected: the count printed is `30`; `git status --short` prints nothing. It takes a few minutes.

Keep `windows\vips-facts-2A.txt`, `windows\heic-test-2A.txt`, `windows\loop-concurrency-2A.txt`. **Do not install or replace any libvips yet**; once I see the facts I will tell you which one to use and how.

## Part C: the manual checks (Mac and laptop, about 45 minutes each)

You can do these while the agent works in Part D. They test the app on the current code; the round-2 code will differ only in the HEIC test, the retry of failed tiles, and the report. **Check 6 (locked file) is dropped**: the probe test and the no-evidence test pass on your laptop and in Windows CI.

**Set up the test folder.**

Mac:

```bash
mkdir -p ~/Desktop/pm-2a-check/real
cp ~/Desktop/Projects/photos-manager/tests/fixtures/generated/corrupt_truncated.jpg ~/Desktop/pm-2a-check/real/zz-truncated.jpg
```

Laptop (Command Prompt, after the Part B lines):

```
mkdir C:\pm-2a-check\real
copy tests\fixtures\generated\corrupt_truncated.jpg C:\pm-2a-check\real\zz-truncated.jpg
```

Then, in Finder or Explorer, **copy** (not move) 20 to 50 of your real photos into that `real` folder, **including at least one iPhone HEIC**. Note the HEIC file name.

**Start the app.** Mac: `cd ~/Desktop/Projects/photos-manager`, then `pnpm tauri dev`. Laptop: the same command in the Command Prompt window where the four `set` lines were run, inside `C:\Users\apsar\Projects\photos-manager`.

**The checks** (do them in this order; after each, fill the answer sheet below; take the screenshots named):

- **C1.** Add the folder `pm-2a-check\real` and press Scan. Tiles appear. Are they upright? Is the first view slower than a second view (scroll away and back)? **What does the HEIC tile show: the picture, or "Cannot be displayed"?** Screenshot `c1-<machine>`.
- **C2.** Scroll the large root (Research Project, 62,874 files): drag the scrollbar slowly from top to bottom and back, about one minute in all. Does it move smoothly? Does any tile stay blank for more than 3 seconds? At the bottom, read the memory figure of Photos Manager (Mac: Activity Monitor, column "Memory", the Photos Manager line and its WebKit lines; laptop: Task Manager, Processes tab, the `photos-manager` group total, column "Memory") **and write down which column and which line**. Screenshot of the memory view.
- **C3.** Click a tile to open the viewer. Move with the Left and Right arrow keys. Press Esc. Does the viewer close and does focus return to the tile you opened (a visible outline on it)? Screenshot of the viewer.
- **C4.** In `pm-2a-check\real` the file `zz-truncated.jpg` is there already. After the scan, its tile should say "Cannot be displayed" and the others should be fine. Screenshot `c4-<machine>`.
- **C5.** Put 5 photos into a new folder on your USB stick, add that folder, press Scan, scroll so their tiles show, then unplug the stick. Do the tiles stay? (cached ones should; uncached ones say "Not available while the folder is offline"; nothing may say deleted or missing.) Plug the stick back in, press **Check again**. **Do the tiles load again?** (I predict they stay "Cannot be displayed": risk 83, from reading the code. Write what you really see.) Screenshots before and after.

**Answer sheet** (copy this into a message, one block per machine):

```
Machine: Mac | Laptop        (date, time)
C1: PASS / FAIL / NOT SEEN. Tiles upright: yes/no. First view slower than second: yes/no. HEIC tile shows: picture / "Cannot be displayed". Seconds until the first tiles appeared (rough): . Screenshot:
C2: PASS / FAIL / NOT SEEN. Smooth: yes/no. Blank tile longer than 3 s: yes/no. Memory figure: ___ MB, line: ___, column: ___. Screenshot:
C3: PASS / FAIL / NOT SEEN. Arrow keys work: yes/no. Esc closes: yes/no. Focus back on the tile: yes/no. Screenshot:
C4: PASS / FAIL / NOT SEEN. Truncated tile says "Cannot be displayed": yes/no. Others fine: yes/no. Screenshot:
C5: PASS / FAIL / NOT SEEN. While unplugged: cached tiles stay: yes/no; uncached say "Not available...": yes/no; anything says deleted or missing: yes/no. After plugging in and Check again: tiles load: yes/no. Screenshots:
Anything odd (a crash, a freeze, a sentence you did not expect):
```

When finished: close the app, and clean up. Mac:

```bash
rm -rf ~/Desktop/pm-2a-check
```

Laptop (this removes only the test folder you made; the next line should print nothing):

```
rmdir /s /q C:\pm-2a-check
dir C:\ | findstr pm-2a-check
```

Remove the two roots from the app first (the Remove button on each card); otherwise they show "Not available". Do **not** remove Research Project.

## Part D: round 2 for the agent (Antigravity)

Do this **after** Part B (you need the three laptop files).

1. Open Antigravity on `~/Desktop/Projects/photos-manager`, branch `task/2A` (check with `git branch --show-current` in a terminal there), and start a **new conversation**.
2. Choose **Gemini 4 Hydrogen**, effort **High**.
3. Paste exactly this, then, under the last line, paste the full text of `windows\vips-facts-2A.txt` and then of `windows\heic-test-2A.txt` (open each in Notepad, select all, copy):

```
Read AGENTS.md, tasks/TASK-2A-thumbnails-and-grid.md and reports/REVIEW-2A-31.md. Do round 2 of TASK-2A on branch task/2A: only the numbered fixes R1 to R8 in the review, nothing else.
Effort setting (set by the owner in the picker): high.
Update reports/REPORT-2A.md in place (keep the round-1 text, add a "Round 2" section). Do not start any other task. When finished, stop.
Quote every question you ask the owner and his answer verbatim in the report.
LAPTOP FILES (raw output from the owner's Windows laptop):
```

4. **Questions box rule:** if Antigravity asks you something you do not fully understand, copy the question into a chat with me before you answer.
5. When the agent says it is done, run on the Mac:

```bash
cd ~/Desktop/Projects/photos-manager
git fetch
git checkout task/2A
git pull
pnpm install
pnpm verify > ~/Desktop/verify-2A-round2-mac.txt 2>&1
echo "exit code: $?"
tail -30 ~/Desktop/verify-2A-round2-mac.txt
git status --short
git log --oneline -8
gh run list --branch task/2A --limit 10
```

And on the laptop (the four `set` lines first, in the same window):

```
cd C:\Users\apsar\Projects\photos-manager
git fetch
git checkout task/2A
git pull
set VIPS_DIR=C:\vips
set VIPS_LIB_DIR=C:\vips\lib
set EXIFTOOL_DIR=C:\tools\exiftool
set PATH=C:\vips\bin;C:\tools\exiftool;%PATH%
if not exist windows mkdir windows
pnpm verify > windows\verify-2A-round2.txt 2>&1
echo exit code %ERRORLEVEL%
git status --short
```

Expected on both: `exit code` 0 and an empty `git status --short`. If the laptop is red again, keep the file and send it; that is the information I need.

## Part E: the next session

Open a new session in this Project titled **"TASK-2A review, round 2"** and bring: `reports/REPORT-2A.md` (the updated one), the three laptop files from Part B, the two Mac files (`verify-2A-mac.txt`, `verify-2A-round2-mac.txt`), the laptop's `verify-2A-round2.txt`, the `gh run list` outputs, the filled answer sheets with screenshots (Part C), and any Antigravity questions with your answers. Your answers to the five questions at the top are enough, even short ones ("don't know" is an answer).

**Reminder:** the read-only token behind `DEPS_TOKEN` expires on **2027-02-07**. Renew it in January 2027, or every CI run goes red on purpose.

## Concept of the day (lesson 18, capability checks): "it is installed" is not "it works"

Read `docs/LEARNING-lesson18-31.md` (5 minutes, nothing to run). It explains your red HEIC test in the app's own terms: a loader is a door, a codec is the key.
