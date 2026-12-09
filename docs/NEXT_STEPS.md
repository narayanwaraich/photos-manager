# Next steps (sync-38, written 2026-12-09: the laptop's variants decided, amendment 37 written)

**This file is `NEXT_STEPS-38.md`. The identical live copy is `NEXT_STEPS.md`. Older ones: `NEXT_STEPS-29.md` to `-37.md`, and `git log --oneline -- docs/NEXT_STEPS.md`.**

**Where we are, in six lines.**
1. Your laptop runs are in and they were clean (plugged in, Best performance, nothing else running, `REQUIRE_HEIC=1 pnpm verify` green: 291 passed, 11 ignored). **You do not repeat any of them.**
2. The rule I wrote before the numbers (D53) says: with SQLite's own settings the laptop needs **3.5 seconds** for the window near the end of 100,000 photos (the limit is 0.6 s); three settings bring every measured shape under **0.43 seconds**. By the rule's order, the winner is a **memory map of 256 MB** (`mmap_size`). That is decision **D54**.
3. A correction of mine: last time I said the laptop was "40 times" slower per row. That compared two different versions of the benchmark. The right figure is about 7 times. The benchmark now measures like a freshly started app (an empty cache); before, it measured with a cache that had just been filled. Lesson 25 explains it.
4. **What this does not prove:** that your 2 seconds of grey on the laptop will shrink (it may be thumbnails, not the list). **Your own check after the agent finishes answers that** (Part C).
5. **You can veto D54.** If you would rather have the other setting (a 256 MB page cache: about 25 percent faster in the laptop numbers, but its memory can grow with each of the app's five database connections, and it was not measured that way), write me `cache256` **before Part B**. If you say nothing, the agent does the memory map. The reasons are in `reports/REVIEW-2B-38.md`, section G3.
6. **You do four things, in this order: Part A (Mac, 10 minutes), Part B (the agent, about 1 hour, mostly waiting), Part C (both machines, about 30 minutes each), Part D (bring the results).** Nothing else is open. Do not repeat the manual checks 1 to 6 of last week.

## Part A: commit sync-38 and merge it into the branch (Mac, about 10 minutes)

Save `sync-38.zip` to `~/Downloads/`. It has 7 files: `docs/STATUS.md`, `docs/STATUS-38.md`, `docs/NEXT_STEPS.md`, `docs/NEXT_STEPS-38.md`, `docs/LEARNING-lesson25-38.md`, `reports/REVIEW-2B-38.md`, `tasks/TASK-2B-amendment-37.md`. (There is no `AGENT_PROFILE` this time: nothing about the agent changed. The amendment is number 37 and the sync is 38 on purpose: the amendment's number is the one `REVIEW-2B-37` already promised.)

**A1.**

```bash
cd ~/Desktop/Projects/photos-manager
git status --short
git checkout main
git pull
git log --oneline -3
unzip -o ~/Downloads/sync-38.zip -d ~/Desktop/sync-38-unpacked
cp ~/Desktop/sync-38-unpacked/docs/STATUS.md docs/STATUS.md
cp ~/Desktop/sync-38-unpacked/docs/STATUS-38.md docs/STATUS-38.md
cp ~/Desktop/sync-38-unpacked/docs/NEXT_STEPS.md docs/NEXT_STEPS.md
cp ~/Desktop/sync-38-unpacked/docs/NEXT_STEPS-38.md docs/NEXT_STEPS-38.md
cp ~/Desktop/sync-38-unpacked/docs/LEARNING-lesson25-38.md docs/LEARNING-lesson25-38.md
cp ~/Desktop/sync-38-unpacked/reports/REVIEW-2B-38.md reports/REVIEW-2B-38.md
cp ~/Desktop/sync-38-unpacked/tasks/TASK-2B-amendment-37.md tasks/TASK-2B-amendment-37.md
git status --short
```

Expected: the first `git status --short` prints nothing; `git log` starts with `docs: sync-37, review of 2B amendment 36 ...` (`4772e9c`); the last `git status --short` prints exactly these 7 lines (order may differ):

```
 M docs/NEXT_STEPS.md
 M docs/STATUS.md
?? docs/LEARNING-lesson25-38.md
?? docs/NEXT_STEPS-38.md
?? docs/STATUS-38.md
?? reports/REVIEW-2B-38.md
?? tasks/TASK-2B-amendment-37.md
```

If the unzip folder is laid out differently, run `find ~/Desktop/sync-38-unpacked -type f` and send me the output. Then:

**A2.**

```bash
git add docs/STATUS.md docs/STATUS-38.md docs/NEXT_STEPS.md docs/NEXT_STEPS-38.md docs/LEARNING-lesson25-38.md reports/REVIEW-2B-38.md tasks/TASK-2B-amendment-37.md
git commit -m "docs: sync-38, decision on the laptop SQLite variants (D53 applied, D54 mmap256), amendment 37, lesson 25 [skip ci]"
git push origin main
git checkout task/2B
git pull
git merge main -m "merge main (sync-37 and sync-38 docs) into task/2B [skip ci]"
git push origin task/2B
git log --oneline -4
git status --short
ls tasks/TASK-2B-amendment-37.md reports/REVIEW-2B-38.md
```

Expected: the push to `main` succeeds; `git pull` on the branch prints `Already up to date.` (or brings in `64809cf` if the Mac did not have it yet); the merge prints `Merge made by the 'ort' strategy.` and lists about 13 files, **all under `docs/`, `reports/` or `tasks/` (no source file; if you see a `src` or `src-tauri` path in the list, stop and send me the output)**; the top line of `git log --oneline -4` is the merge commit; the three below it are `docs: sync-38`, `docs: sync-37` and `docs(2B): record report commit hash 5790cae in header [skip ci]` (`64809cf`), in some order; `git status --short` prints nothing; the last command prints the two file names. If the merge stops with a conflict, do not fix it: send me the output.

## Part B: the agent (Mac, about 1 hour, mostly waiting)

1. **Optional veto, before anything else:** if you want `cache256` instead of the memory map, stop here and tell me in this session's chat; I send one replacement file. If you want the memory map (or have no preference), go on.
2. Open Antigravity on `~/Desktop/Projects/photos-manager` and start a **new conversation**. Check the branch: `git branch --show-current` must print `task/2B`.
3. Model **Gemini 4 Hydrogen**, effort **High**.
4. Paste exactly this:

```
Read AGENTS.md, tasks/TASK-2B-amendment-37.md, reports/REVIEW-2B-38.md (sections G1 to G3 and decision D54) and reports/REPORT-2B.md.
Continue TASK-2B on the existing branch task/2B (do not create a branch). Do commit E1 and then commit E2 of tasks/TASK-2B-amendment-37.md, in that order, and start E2 only after CI is green on both OSes for E1. The amendment wins where it disagrees with the earlier task texts. Change no file other than the ones the amendment names. Do not start any other task.
Effort setting (set by the owner in the picker): high.
When finished, append the section "Amendment 37" to reports/REPORT-2B.md as the amendment says (do not rewrite the rest of the report), and stop.
```

5. **Questions box rule:** if Antigravity asks you something you do not fully understand, copy it into a chat with me before you answer.
6. The amendment is small (about 60 lines of code in one file); the waiting is mostly CI (two runs, about 15 to 20 minutes each). Watch progress with `gh run list --branch task/2B --limit 6`. When the agent says it is done, run on the Mac:

```bash
cd ~/Desktop/Projects/photos-manager
git fetch
git checkout task/2B
git pull
pnpm install
pnpm verify
git status --short
git log --oneline -6
gh run list --branch task/2B --limit 6 --json databaseId,conclusion,displayTitle,headSha
```

Expected: `pnpm verify` ends with `ALL VERIFICATION CHECKS PASSED SUCCESSFULLY!`; the Rust test count is the Mac's earlier 294 plus one new test, so about **295 passed, 11 ignored** (a different number is not a failure; tell me what you see); `git status --short` prints nothing; the newest `gh run list` entries are `success`. **Keep the last 30 lines of the `pnpm verify` output, the `git log` lines and the `gh run list` output.**

## Part C: both machines, after the agent (about 30 minutes each)

**C1. The laptop's gate on the final code** (Command Prompt; the first build takes several minutes):

```
cd C:\Users\apsar\Projects\photos-manager
git status --short
git fetch
git checkout task/2B
git pull
git log --oneline -3
set VIPS_DIR=C:\vips
set VIPS_LIB_DIR=C:\vips\lib
set EXIFTOOL_DIR=C:\tools\exiftool
set PATH=C:\vips\bin;C:\tools\exiftool;%PATH%
set REQUIRE_HEIC=1
pnpm install
pnpm verify > windows\verify-2B-38.txt 2>&1
powershell -c "Get-Content windows\verify-2B-38.txt -Tail 40"
git status --short
```

Expected: the first `git status --short` prints nothing; the top of `git log` is the agent's report commit; the last lines of the tail say `ALL VERIFICATION CHECKS PASSED SUCCESSFULLY!`; the Rust count is the laptop's earlier 291 plus one new test, about **292 passed, 11 ignored**; frontend 50; `AGENTS.md` 7439; the last `git status --short` prints nothing. **Keep the 40 lines.**

**C2. The 100,000-photo check, on the Mac and on the laptop** (the same protocol as your M3 of 2026-12-06, so the numbers can be compared). Start `pnpm tauri dev` (laptop: in the same Command Prompt, the four `set` lines still active; if you closed the window, run the four `set` lines again first). Note: this is a **debug** build, so its absolute speed is not the benchmark's (I did not check how SQLite is compiled in it); compare only with your earlier numbers: **laptop about 2 seconds of grey, Mac none noted** (2026-12-06).

1. Choose the `cat-100k` folder. Read the total (it should be 100,000).
2. Drag the scrollbar thumb to the **middle**, then to the **end**, then back to the top; do the whole round **three times**. Each time, guess the seconds the squares stay grey before pictures show. Note any square that stays grey for more than 10 seconds.
3. Tick **Frame meter** and read it after the three rounds (average fps, worst frame in ms, frames over 20 ms).
4. Leave the thumb in the middle and **do nothing for two minutes**. Then write the memory of the four lines (Mac: Activity Monitor, column **Memory**: `photos-manager`, `Graphics and Media`, `Networking`, `http://localhost:1420`; laptop: Task Manager, Processes, the Memory column of the app's group) and name the column you read.
5. Close the app (Cmd+Q on the Mac; close the window on the laptop).

**Answer sheet** (copy it into a text file and fill it in, one for each machine):

```
Machine (Mac or laptop):
Laptop only: plugged in (yes/no); power mode:
C1 (laptop) verify: Rust result line, frontend count, AGENTS.md count, status clean (yes/no):
C2 total shown for cat-100k:
C2 seconds grey, middle, rounds 1 / 2 / 3:
C2 seconds grey, end, rounds 1 / 2 / 3:
C2 any square grey for more than 10 seconds (yes/no):
C2 frame meter after three rounds (average fps / worst frame ms / frames over 20 ms):
C2 memory after two minutes idle (four lines or the group, column name):
Anything odd:
```

**If something is clearly broken** (the app crashes, the total is wrong, pictures never appear, the app freezes): do not repeat anything, bring it to me as it is. If the laptop's grey time is **not** shorter than 2 seconds, that is also a result, not a failure of yours: it will tell us the grey was the thumbnails, not the list.

## Part D: bring it to me (a new session)

Open a new session in this Project titled **"TASK-2B final check (amendment 37)"** and bring: the Mac's Part B step 6 output (the `pnpm verify` tail, `git log`, `gh run list`), the laptop's 40 lines from C1, the two answer sheets, and any question Antigravity asked you with your answer. I will read the agent's diff (it is small), compare your numbers with the earlier ones, and give you the merge commands (one squash merge, the tag `accepted/2B`, the sync that closes the task). **Do not merge before that session.**

**Reminder:** the read-only token behind `DEPS_TOKEN` expires on **2027-02-07**. Renew it in January 2027, or every CI run goes red on purpose.

## Concept of the day (lesson 25): a measurement is only as good as the thing it measures

Read `docs/LEARNING-lesson25-38.md` after Part A (about 8 minutes, nothing to run, one optional experiment). It corrects lesson 24 (the factor of 40), shows the five lines of the benchmark's code that changed what "default" means, and explains the three ways to give SQLite more room (a bigger page cache per connection, a memory map shared through the operating system, or nothing) and why a test that opens five connections at once is the right test.
