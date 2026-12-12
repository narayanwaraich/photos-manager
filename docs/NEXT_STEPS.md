# Next steps (sync-42, written 2026-12-12: TASK-3A Part 0, A and B accepted with findings; your manual checks come before the merge)

**This file is `NEXT_STEPS-42.md`. The identical live copy is `NEXT_STEPS.md`. Older ones: `NEXT_STEPS-29.md` to `-38.md`, `-40.md`, `-41.md` (there is no `-39`), and `git log --oneline -- docs/NEXT_STEPS.md`.**

**Shells.** Blocks marked `bash` are for the **Mac Terminal** (prompt ends in `%` or `$`). Blocks marked `cmd` are for the **laptop's Command Prompt** (prompt like `C:\Users\apsar\...>`). If a laptop prompt starts with `PS`, you are in PowerShell: close it and open `cmd` (lesson 26). Where a `cmd` line starts the word `powershell`, it runs one PowerShell command from inside `cmd`; you stay in `cmd`.

**Where we are, in six lines.**
1. The agent's work on `task/3A` (Part 0, metadata, search and filters) is **accepted with findings** (`reports/REVIEW-3A-42.md`), after two rounds. Not merged yet.
2. **Not built:** favourites and tags (C1), albums and the left column (C2), thumbnail pre-generation (D). They become **TASK-3B**, written after the merge. Until then the app has metadata, a search box and filters, but no star, tags or albums.
3. The laptop's red probe and benchmark were **my** mistake (a release build needs `PHOTOS_DEV_ALLOW_SYSTEM_EXIFTOOL=1`); with it, both ran. Lesson 28 explains it.
4. **You do four things:** Part A (Mac: commit sync-42), Part B (both machines: three manual checks), Part C (optional, laptop: one read-only control), Part D (Mac: merge, tag; both machines: verify `main`).
5. **Until the merge, run the app only from the branch `task/3A`.** The first start with this branch adds two tables to your catalogue database. The old `main` does not know them and (from my knowledge of the database library, not tested here) refuses to start on that database with a migration error. If that ever happens, send me the message; nothing is lost, the originals are never touched.
6. **Privacy as before:** numbers, counts and words only. No screenshot that shows a map, an address or coordinates.

## Part A: commit sync-42 (Mac, about 10 minutes)

Save `sync-42.zip` to `~/Downloads/`. It has 10 files: `tasks/TASK-3A-amendment-42.md`, `reports/REVIEW-3A-42.md`, `IMPLEMENTATION_SPEC.md`, `docs/STATUS.md`, `docs/STATUS-42.md`, `docs/NEXT_STEPS.md`, `docs/NEXT_STEPS-42.md`, `docs/AGENT_PROFILE.md`, `docs/AGENT_PROFILE-42.md`, `docs/LEARNING-lesson28-42.md`. (If the download fails, the live `STATUS.md`, `NEXT_STEPS.md`, `AGENT_PROFILE.md`, the review, the amendment and the lesson are in the Photo Manager Project; the `-42` copies are word for word the same as the live ones. The spec file is only in the zip: tell me and I will paste it.)

**A1. Check the zip is there before anything else** (`bash`).

```bash
cd ~/Desktop/Projects/photos-manager
git checkout main
git pull
git status --short
ls -l ~/Downloads/sync-42.zip
```

Expected: `git pull` prints `Already up to date.`; `git status --short` prints nothing; `ls` prints one line with `sync-42.zip`. **If `ls` says "No such file or directory", stop and tell me.** If `git status --short` prints anything, stop and send me the output.

**A2. Unpack and copy** (`bash`).

```bash
rm -rf ~/Desktop/sync-42-unpacked
unzip -o ~/Downloads/sync-42.zip -d ~/Desktop/sync-42-unpacked
find ~/Desktop/sync-42-unpacked -type f | sort
```

Expected: exactly the 10 paths above, each under `~/Desktop/sync-42-unpacked/`. Then:

```bash
cp ~/Desktop/sync-42-unpacked/tasks/TASK-3A-amendment-42.md tasks/TASK-3A-amendment-42.md
cp ~/Desktop/sync-42-unpacked/reports/REVIEW-3A-42.md reports/REVIEW-3A-42.md
cp ~/Desktop/sync-42-unpacked/IMPLEMENTATION_SPEC.md IMPLEMENTATION_SPEC.md
cp ~/Desktop/sync-42-unpacked/docs/STATUS.md docs/STATUS.md
cp ~/Desktop/sync-42-unpacked/docs/STATUS-42.md docs/STATUS-42.md
cp ~/Desktop/sync-42-unpacked/docs/NEXT_STEPS.md docs/NEXT_STEPS.md
cp ~/Desktop/sync-42-unpacked/docs/NEXT_STEPS-42.md docs/NEXT_STEPS-42.md
cp ~/Desktop/sync-42-unpacked/docs/AGENT_PROFILE.md docs/AGENT_PROFILE.md
cp ~/Desktop/sync-42-unpacked/docs/AGENT_PROFILE-42.md docs/AGENT_PROFILE-42.md
cp ~/Desktop/sync-42-unpacked/docs/LEARNING-lesson28-42.md docs/LEARNING-lesson28-42.md
git status --short
```

Expected (order may differ). **If any line mentions `src`, `src-tauri`, `.github` or `Cargo`, stop and send me the output.**

```
 M IMPLEMENTATION_SPEC.md
 M docs/AGENT_PROFILE.md
 M docs/NEXT_STEPS.md
 M docs/STATUS.md
?? docs/AGENT_PROFILE-42.md
?? docs/LEARNING-lesson28-42.md
?? docs/NEXT_STEPS-42.md
?? docs/STATUS-42.md
?? reports/REVIEW-3A-42.md
?? tasks/TASK-3A-amendment-42.md
```

**A3. Commit and push** (`bash`).

```bash
git add IMPLEMENTATION_SPEC.md docs/STATUS.md docs/STATUS-42.md docs/NEXT_STEPS.md docs/NEXT_STEPS-42.md docs/AGENT_PROFILE.md docs/AGENT_PROFILE-42.md docs/LEARNING-lesson28-42.md reports/REVIEW-3A-42.md tasks/TASK-3A-amendment-42.md
git commit -m "docs: sync-42, review of TASK-3A (Part 0, A and B accepted with findings), amendment 42, D65, risks 115 to 118, lesson 28, spec v2.1.9 [skip ci]"
git push origin main
git log --oneline -3
git status --short
```

Expected: `10 files changed`; the push succeeds (no CI run starts); `git log --oneline -3` shows the new `docs: sync-42` commit, then `ebab322`, then `b195b4c`; `git status --short` prints nothing. **Keep the `git log` output.**

## Part B: three manual checks (both machines; the Mac first)

**B0. Get the branch** (`bash`, Mac).

```bash
cd ~/Desktop/Projects/photos-manager
git fetch
git checkout task/3A
git pull
git log --oneline -1
git status --short
pnpm install
```

Expected: `git log --oneline -1` starts with `171045b`; `git status --short` prints nothing. **Laptop** (`cmd`; the four `set` lines first, every time you open a new window):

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
git log --oneline -1
git status --short
pnpm install
```

Same expectation. Start the app with `pnpm tauri dev` (Mac `bash`, laptop `cmd` window with the `set` lines). **The app runs ExifTool from your PATH in this mode (a debug build), so no extra variable is needed here; it is only the `--release` test runs that need one.**

**Check 2: background work (Mac and laptop).** What it shows: the status line counts photo details by itself, the grid stays smooth, quitting and starting again resumes, the checkbox stops it.
1. Start the app (`pnpm tauri dev`). Open the **Library Folders** card. Under the cache line there is a checkbox "Prepare photo details and thumbnails in the background" and one text line, like "Photo details: 12,300 of 62,874 ready".
2. The app works one folder at a time, the oldest folder first, so the big synthetic folders (`cat-10k`, `cat-100k`) may go first. On the Mac I expect about 200 real photos per second (62,874 take about 5 minutes) and about 600 generated files per second; on the laptop about 15 to 25 real photos per second and about 55 generated files per second (the 100,000-file synthetic folder can take half an hour there; that is expected, not a fault).
3. Write down the status line **three times** with the clock time: right after the start, after about 30 seconds, after about 60 seconds.
4. While it counts, do the **same drag test as 2B C2** (drag the scrollbar through the grid for about 20 seconds) and read the frame meter. Say if the grid stayed smooth and give the fps and the worst frame time.
5. **Quit and restart:** close the app window while the count is in the middle (write down the number), start the app again with `pnpm tauri dev`. The count should continue from about where it was, not from zero. Write down both numbers.
6. **Off:** untick the checkbox. The count must stop within about 5 seconds. Read the line twice, 10 seconds apart; the number must not move. Tick it again; the count should move again within a few seconds.
7. When a folder finishes, the line says "All photo details are ready" (when every folder is done). Write down how long it took from the first start, if you waited for it (you do not have to wait for the whole laptop run: say how far it got).
8. Send me: the three status lines with times, the fps and worst frame, the two restart numbers, and yes or no for "stops within 5 seconds" and "starts again". On the laptop also say which power mode and whether it was plugged in.

**Check 3: search and filters (Mac and laptop; use `cat-100k`, then your real folder).**
1. Click the grid, press **Cmd+F** (Mac) or **Ctrl+F** (laptop): the search box above the grid gets the cursor. Type `img`: a long list appears. Type a longer name, for example `img_0001`: the list shrinks. Press **Esc** inside the box: the text clears.
2. Press the **Filters** button. Set a date range (one year), then a camera, then "has location", then "favourites only" (there are no favourites yet: you should see "No photos match these filters." and a "Clear filters" button, never the empty-library text). Each filter adds a **chip** under the box; remove them one by one with the chip's cross; after each removal the list changes.
3. **The banner:** untick the background checkbox while details are only partly done (check 2, step 6), then type a name in the search box: a banner says "Photo details are still being prepared (12,300 of 62,874 done), so these results may be incomplete." Tick the checkbox again and wait until the details finish: the banner goes away. (Filters on file size alone do not show the banner.)
4. For each of text search, date, camera, has location say how it felt: **instant, about a second, or slow**. Do the 2B drag test once with a filter on and give the fps and worst frame.
5. Search the real folder: type a part of a file name you know. Say if the right photos come up.
6. **Viewer details:** open one photo that has a location (Enter on a tile). The info overlay should show date, camera, lens, size, and the location **as numbers**. Say only yes or no for each of: date, camera, lens, size, location present; if the date came from the file name or the file's date, a short hint says so. **Do not send a screenshot of this overlay.**
7. Send me the words (instant, about a second, slow), the fps figures, and yes or no for each step. Screenshots are welcome of the search box with chips and of the banner; **not** of the viewer overlay.

**Check 8: originals untouched (both machines, a copy only).** What it shows: after the app has scanned a folder, read its details and made thumbnails, no photo changed by one byte, no modified time changed and no new file appeared.

Mac (`bash`): make a small copy outside the repo, record it, let the app work on it, record it again.

```bash
mkdir -p ~/Desktop/pm-check8
find ~/Desktop/pm-photo-sample -type f -iname '*.jpg' | head -40 | while read -r f; do cp -p "$f" ~/Desktop/pm-check8/; done
ls -a ~/Desktop/pm-check8 | wc -l
cd ~/Desktop/pm-check8
ls -a > ~/Desktop/list-before-mac.txt
shasum -a 256 * > ~/Desktop/sums-before-mac.txt
stat -f "%m %N" * > ~/Desktop/times-before-mac.txt
cd ~/Desktop/Projects/photos-manager
```

Expected: the count is 42 for 40 files (`.` and `..` count); if the number is much smaller, tell me. Now in the app (`pnpm tauri dev`): **Add folder** `~/Desktop/pm-check8` (not `pm-photo-sample`), press **Scan**, wait until its details are ready, scroll through it so thumbnails are made, open two photos in the viewer. Quit the app. Then:

```bash
cd ~/Desktop/pm-check8
ls -a > ~/Desktop/list-after-mac.txt
shasum -a 256 * > ~/Desktop/sums-after-mac.txt
stat -f "%m %N" * > ~/Desktop/times-after-mac.txt
diff ~/Desktop/list-before-mac.txt ~/Desktop/list-after-mac.txt && echo LIST-SAME
diff ~/Desktop/sums-before-mac.txt ~/Desktop/sums-after-mac.txt && echo SUMS-SAME
diff ~/Desktop/times-before-mac.txt ~/Desktop/times-after-mac.txt && echo TIMES-SAME
cd ~/Desktop/Projects/photos-manager
```

Expected: `LIST-SAME`, `SUMS-SAME`, `TIMES-SAME` (if Finder was open on the folder, a `.DS_Store` file may appear in the list: say so). Send me the three lines (or the diff output). Afterwards remove the folder from the app (**Remove** on its card: this never deletes files).

Laptop (`cmd`, the four `set` lines active): about 19 photos.

```
mkdir C:\pm-check8
xcopy "C:\pm-photo-sample\IMG_059*.JPG" C:\pm-check8\ /Y
xcopy "C:\pm-photo-sample\IMG_060*.JPG" C:\pm-check8\ /Y
dir C:\pm-check8 /b | find /c /v ""
dir C:\pm-check8 /b /a > windows\list-before-3A.txt
powershell -NoProfile -Command "Get-ChildItem C:\pm-check8 -File -Force | Sort-Object Name | ForEach-Object { (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash + ' ' + $_.LastWriteTimeUtc.Ticks + ' ' + $_.Length + ' ' + $_.Name }" > windows\sums-before-3A.txt
type windows\sums-before-3A.txt
```

Expected: a count of about 19 and a text file with one line per photo (hash, time, size, name). (I could not run the PowerShell line here; if it prints an error, send me the error and I will change it.) Now in the app: **Add folder** `C:\pm-check8`, **Scan**, wait for its details, scroll, open two photos, quit the app. Then:

```
dir C:\pm-check8 /b /a > windows\list-after-3A.txt
powershell -NoProfile -Command "Get-ChildItem C:\pm-check8 -File -Force | Sort-Object Name | ForEach-Object { (Get-FileHash -LiteralPath $_.FullName -Algorithm SHA256).Hash + ' ' + $_.LastWriteTimeUtc.Ticks + ' ' + $_.Length + ' ' + $_.Name }" > windows\sums-after-3A.txt
fc windows\list-before-3A.txt windows\list-after-3A.txt
fc windows\sums-before-3A.txt windows\sums-after-3A.txt
```

Expected: both `fc` commands print `FC: no differences encountered`. Send me both outputs. Afterwards remove `C:\pm-check8` from the app (**Remove**).

## Part C (optional): one read-only control for the laptop's slow reading (risk 115)

Why: the probe read 294 photos at 25.6 files per second, then 15.4 on a second run, against 198.6 on the Mac. A cold disk cache would make the second run faster, so it is not that. This part only **watches**; it changes nothing on the laptop.

`cmd`, the four `set` lines, `REQUIRE_HEIC=1` and the two variables below active; plug in, power mode Performance:

```
set PHOTOS_DEV_ALLOW_SYSTEM_EXIFTOOL=1
set PM_PHOTO_SAMPLE=C:\pm-photo-sample
cargo test --manifest-path src-tauri\Cargo.toml --release metadata_sample_probe -- --ignored --nocapture > windows\probe-3A-control1.txt 2>&1
type windows\probe-3A-control1.txt
```

**While it runs** (it takes 12 to 20 seconds, so open Task Manager first: Ctrl+Shift+Esc, tab **Details**, click the **CPU** column twice so the busiest program is on top): read the CPU percentage of **MsMpEng.exe** (Antimalware Service Executable) and of **exiftool.exe** at two or three moments. Run it again once (`control2`). Send me: both `files_per_sec` values and the MsMpEng.exe and exiftool.exe percentages you saw. If MsMpEng.exe is high while the probe runs, the antivirus is the likely cause; **do not change any antivirus setting now**: we decide that together.

## Part D: merge and close (after Part B passes on both machines)

Only when checks 2, 3 and 8 passed on both machines, or you have told me what failed and I have said to go on.

**D1. Squash-merge on the Mac** (`bash`).

```bash
cd ~/Desktop/Projects/photos-manager
git checkout main
git pull
git status --short
git merge --squash task/3A
git status --short
git diff --cached --stat | tail -3
```

Expected: `git status --short` (the first one) prints nothing; the second lists files in `docs/`, `scripts/`, `src/`, `src-tauri/` and `reports/REPORT-3A.md`, and the stat ends with `35 files changed`. **If any path starts with `.github`, `capabilities`, `Cargo`, `package` or `pnpm-lock`, or the number is not 35, stop and send me the output.** Then:

```bash
git commit -m "feat(3A): Part 0, metadata ingestion, search and filters (TASK-3A commits 0 to 2, squash of task/3A at 171045b)"
git push origin main
git log --oneline -3
gh run list --branch main --limit 3
```

CI takes 10 to 20 minutes. Repeat `gh run list --branch main --limit 3` until the top line shows a check mark and the three jobs are green. **If it turns red, send me the first red line and do not tag.** Then:

```bash
git tag accepted/3A-part1
git push origin accepted/3A-part1
git tag --list "accepted/3A*"
```

**D2. `pnpm verify` on `main`, both machines.** Mac (`bash`):

```bash
cd ~/Desktop/Projects/photos-manager
git checkout main
git pull
pnpm install
pnpm verify 2>&1 | tee ~/Desktop/verify-3A-main-mac.txt | tail -40
git status --short
grep -n -i warning ~/Desktop/verify-3A-main-mac.txt
```

Laptop (`cmd`, the four `set` lines and `REQUIRE_HEIC=1` first):

```
cd C:\Users\apsar\Projects\photos-manager
git checkout main
git pull
pnpm install
pnpm verify > windows\verify-3A-main.txt 2>&1
git status --short
findstr /i /n "warning" windows\verify-3A-main.txt
```

Send me the last 40 lines of each and whatever the warning search printed (libvips lines are known noise, risk 88; I look for a compiler warning). Do not delete `task/3A`, `task/2B`, `C:\pm-3a-bench` or the sample folders yet.

## Part E: the next session

Open a new session in this Project titled **"TASK-3B: write"**, after Part D is done. Bring only the answers below. I read the code at `main` first (the left column, the queue, the selection and the grid), then write the task for favourites, tags, albums, the left column and thumbnail pre-generation, with estimates that include the tests (about 1.7 times what I estimated for 3A).

## Four short questions (defaults in brackets; "defaults" is a valid answer)

1. **Laptop power mode and plugged in or on battery** during the probe and benchmark runs? [unknown; Part C uses plugged in, Performance]
2. **How did you run the Mac's release probe and benchmark**: with `PHOTOS_DEV_ALLOW_SYSTEM_EXIFTOOL=1`, or did the command just work? [I do not remember]
3. **Roughly how many photos are in `C:\Users\apsar\Pictures` now?** [2,469]
4. **Do you veto D65** (merge Part 0, A and B now, and make C1, C2 and D the next task, TASK-3B)? [no veto]

## Keep as they are

- The synthetic roots `cat-10k` and `cat-100k` stay in the app. **Never add the original DNG folder, `pm-photo-sample` or `C:\pm-photo-sample`** (copies for the probe only).
- The branches `task/2B` and `task/3A` stay on GitHub for now. Do not run `git branch -D` on them.
- **Reminder:** the read-only token behind `DEPS_TOKEN` expires on **2027-02-07**. Renew it in January 2027, or every CI run goes red on purpose.

## Concept of the day (lesson 28)

Read `docs/LEARNING-lesson28-42.md` while the apps count up (about 10 minutes). It explains why a release build ignores the ExifTool on your PATH, why a green test can guard nothing, why one more run beats a good guess, and why ExifTool is run on many files at once. It has one optional one-minute experiment on the Mac that reads copies only.
