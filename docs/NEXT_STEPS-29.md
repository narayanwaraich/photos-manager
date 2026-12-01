# Next steps (written 2026-11-29, after the TASK-1G merge)

**Where we are.** TASK-1G is merged (`af583ec`, tag `accepted/1G`), main CI is green, sync-28 is committed (`b017213`), and your laptop's `pnpm verify` on `main` is green (208 tests: 204 passed, 4 ignored; clean status). Phase 1 has one thing left: the **Windows manual pass** below. It is a manual pass, not an agent task. Nothing in it changes the repo.

**Order:** Part A (Mac, 5 minutes: commit the new documents), Part B (laptop, 60 to 75 minutes, you may stop after any step and send what you have), then Part C (the next session).

## Your answers, and what I did with them

1. **The "owner clarification".** Thank you, now it makes sense. Antigravity asked you a question about R4 and you picked the recommended answer. The conflict in that question was **my mistake**: my R4 text asked for exactly four indexes *and* a test over every foreign key, but one foreign key (`library_roots.volume_id`) has no index, so both could not be true. The agent noticed, stopped and asked, which is exactly what the stop conditions tell it to do. The report was right. I have recorded this in STATUS (risk 26 is resolved) and in AGENT_PROFILE.
   **New rule:** when Antigravity asks you a question you do not fully understand, copy the question into the chat with me and I will explain it before you answer. "Recommended" happened to be right here; I cannot promise it always is. The agent's report must quote each question and your answer word for word.
2. **5d step 6 cleanup:** done, thank you.
3. **The two documents in the Mac tree:** yes, they were your copies of my documents. That was a sensible thing to do. It only left the folder not clean, so my commands had to tidy it first. From now on every document copy comes from the zip, with the `cp` lines below.
4. **5b:** forget it. It is closed and needs no answer.
5. **"Packaged build" (the question you did not understand).** When you run `pnpm tauri dev`, the app runs in a developer mode that is slower and does some things twice on purpose, to catch mistakes. The "Checking…" label at start-up may be slow only because of that. The finished, installable app (the "packaged build", made in Phase 7) does not do that. **Nothing for you to do.** I only added one yes/no question to step W1 below, so we get one data point from the laptop.
6. **`NEXT_STEPS.md` in the zip:** done. It is now in `sync-29.zip` and goes into a Git commit, so every version stays available. How to read an old one is in lesson 16 at the bottom.

## Part A: sync-29 (Mac, about 5 minutes)

Save `sync-29.zip` to `~/Downloads/`. It has five files: `docs/STATUS.md`, `docs/AGENT_PROFILE.md`, `docs/ORCHESTRATION.md`, `docs/NEXT_STEPS.md` (this file) and `docs/LEARNING-lesson16.md`.

```bash
cd ~/Desktop/Projects/photos-manager
git checkout main
git pull
git status --short
```

Expected: `Already up to date.` and nothing printed by `git status --short`. If something is printed, stop and send me the output.

```bash
unzip -o ~/Downloads/sync-29.zip -d ~/Desktop/sync-29-unpacked
cp ~/Desktop/sync-29-unpacked/docs/STATUS.md docs/STATUS.md
cp ~/Desktop/sync-29-unpacked/docs/AGENT_PROFILE.md docs/AGENT_PROFILE.md
cp ~/Desktop/sync-29-unpacked/docs/ORCHESTRATION.md docs/ORCHESTRATION.md
cp ~/Desktop/sync-29-unpacked/docs/NEXT_STEPS.md docs/NEXT_STEPS.md
cp ~/Desktop/sync-29-unpacked/docs/LEARNING-lesson16.md docs/LEARNING-lesson16.md
git status --short
```

Expected, exactly these five lines (the order may differ):

```
 M docs/AGENT_PROFILE.md
 M docs/ORCHESTRATION.md
 M docs/STATUS.md
?? docs/LEARNING-lesson16.md
?? docs/NEXT_STEPS.md
```

If the unzip folder is laid out differently, run `find ~/Desktop/sync-29-unpacked -type f` and send me the output. If any other file name appears in `git status --short`, stop and ask. Then:

```bash
git add docs/AGENT_PROFILE.md docs/ORCHESTRATION.md docs/STATUS.md docs/NEXT_STEPS.md docs/LEARNING-lesson16.md
git status --short
git commit -m "docs: sync-29, 1G merged, NEXT_STEPS now committed, lesson 16 [skip ci]"
git push origin main
git log --oneline -3
```

Expected: the second `git status --short` shows the same five files with `M` or `A` in the first column; the last command's top line starts with a new id and says `docs: sync-29`, the next one is `b017213`.

## Part B: the Windows manual pass (laptop)

**What this tests.** Scanning, the folder watcher, the automatic scan, "Not available" and "Find folder…", and a crash in the middle of a scan, all on Windows and on a folder of 60,000 files. This is the last thing the Phase 1 gate asks for (two roots scanned; restart mid-scan leaves no wrong "missing"; Windows manual pass). Thumbnails, reading photo metadata, HEIC, the Recycle Bin and moving locked files do not exist in the app yet: those are Phases 2, 3 and 5, so they are "not applicable yet" here.

**What you need.** The laptop on `main`; two Command Prompt windows (I call them **#1** and **#2**); a stopwatch (your phone); about 1 GB of free disk; optionally a USB stick (step W8). Use plain Command Prompt, not PowerShell, unless a step says "type `powershell`".

**Rules.**
- If a step does not give what is written, write **FAIL**, copy the exact text or take a screenshot, and go on to the next step (unless the step says the next one depends on it). Do not try to fix anything.
- The "Expected" lines come from reading the app's code and texts. I have not run the app. If your screen differs in a harmless way (a different wording), just write down what you see.
- Take the screenshots listed in the answer sheet at the end. A screenshot of the whole app window is enough.

### B0. Prepare (Command Prompt #1)

```
cd /d C:\Users\apsar\Projects\photos-manager
git status --short
git checkout main
git pull
git log --oneline -3
set VIPS_DIR=C:\vips
set VIPS_LIB_DIR=C:\vips\lib
set EXIFTOOL_DIR=C:\tools\exiftool
set PATH=C:\vips\bin;C:\tools\exiftool;%PATH%
reg query "HKLM\SYSTEM\CurrentControlSet\Control\FileSystem" /v LongPathsEnabled
dir C:\ | findstr /C:"bytes free"
```

Expected: `git status --short` prints nothing; the top commit is `docs: sync-29` (or `b017213` if you have not done Part A yet, that is fine); the `reg` line shows `LongPathsEnabled    REG_DWORD    0x0` or `0x1` (write down which one; both are fine); the last line shows more than 1,000,000,000 bytes free.

### B1. Create the test folders (about 3 minutes)

In window #1 type `powershell` and press Enter. The prompt changes to `PS C:\...>`. Paste the blocks one after the other.

Block 1 (names and a check that the sample photos exist):

```
$root = "C:\pm-win-test"
$jpg  = "C:\Users\apsar\Projects\photos-manager\tests\fixtures\generated\image_orientation_1.jpg"
$png  = "C:\Users\apsar\Projects\photos-manager\tests\fixtures\generated\image_plain.png"
Test-Path $jpg, $png
```

Expected: two lines, `True` and `True`. If `False`, stop and tell me.

Block 2 (the small root `paths`: a plain folder, a folder with Japanese, accented, Cyrillic and emoji characters, and a folder path longer than 260 characters; the characters are built from code numbers so nothing can go wrong when pasting):

```
New-Item -ItemType Directory -Path "$root\paths\plain" -Force | Out-Null
Copy-Item $jpg "$root\paths\plain\a.jpg"

$jp    = [string][char]0x5199 + [string][char]0x771F
$cafe  = "caf" + [char]0xE9
$ru    = -join ([char]0x0442, [char]0x0435, [char]0x0441, [char]0x0442)
$uni   = $jp + "_2026_" + $cafe + "_" + $ru
$emoji = [char]::ConvertFromUtf32(0x1F4F8)
$uml   = "foto_" + [char]0xFC + "mlaut_" + $emoji + ".jpg"
New-Item -ItemType Directory -Path "$root\paths\$uni" -Force | Out-Null
Copy-Item $jpg "$root\paths\$uni\$uml"

$deep = "\\?\C:\pm-win-test\paths\long"
for ($i = 1; $i -le 10; $i++) { $deep = $deep + "\nested_folder_name_segment_12345" }
[System.IO.Directory]::CreateDirectory($deep) | Out-Null
[System.IO.File]::Copy($jpg, "$deep\test_image.jpg")
($deep + "\test_image.jpg").Length
```

Expected: the last line prints `374` (that counts the 4 characters of the `\\?\` prefix; the real path has 370 characters, far above Windows' old 260 limit). `paths` now holds exactly **3 photos**.

Block 3 (the big root `big`: 60 folders with 1,000 small PNG files each, so 60,000 files; this takes 1 to 4 minutes, Windows Defender may slow it down; wait for the prompt to come back):

```
foreach ($f in 1..60) {
  $d = "$root\big\folder_$f"
  New-Item -ItemType Directory -Path $d -Force | Out-Null
  foreach ($i in 1..1000) { [System.IO.File]::Copy($png, "$d\img_$i.png") }
}
(Get-ChildItem "$root\big" -Recurse -File | Measure-Object).Count
```

Expected: the last line prints `60000`. Then type `exit` and press Enter to go back to the normal Command Prompt. Open a second Command Prompt window and call it **#2**.

### B2. Start the app (window #1)

```
pnpm tauri dev
```

Wait until the app window opens (the first start after a pull can take a few minutes while Rust compiles).

### W1. Start screen

Look at the first 3 seconds after the window appears, then at the whole window.
- Expected: the window appears once; the heading **Library Folders**; no raw error text; no window flashing behind a dialog.
- Write down: any folders already in the list from earlier checks (names only; they do not disturb the test as long as none is `C:\pm-win-test`); and **did any card say "Checking…" at the start, yes or no?** (This is the one data point for risk 71.) Screenshot.

### W2. Add `paths` and scan it for the first time

1. Click **Add folder…**. A Windows folder dialog opens. Click the address bar, type `C:\pm-win-test\paths`, press Enter, then click **Select Folder**.
2. Expected: a card named `paths` with the path `C:\pm-win-test\paths`, **0 files** (nothing has been scanned yet), and **no** orange "Changes detected" badge.
3. Click **Scan**. Expected: the line under the card starts with `Scan completed: 3 new, 0 changed, 0 unchanged, 0 moved, 0 marked missing,` and ends with `0 warnings.` The card now says 3 files.
4. Write down the whole line and the number of folders on the card (it must not change in later scans). Screenshot.
5. If the numbers differ (for example fewer than 3 new, or any warning), that is a FAIL. Copy the warning text exactly.

### W3. Scan again, then scan while a file is locked

1. Click **Scan** again. Expected: `0 new, 0 changed, 3 unchanged, 0 moved, 0 marked missing`.
2. In window #2 type `powershell`, press Enter, and paste:

```
$fs = [System.IO.File]::Open("C:\pm-win-test\paths\plain\a.jpg", "Open", "ReadWrite", "None")
```

   This opens `a.jpg` exclusively, like another program that has locked it. Leave window #2 as it is. In the app click **Scan**.
3. This one is a **probe**, not a pass/fail: write down the whole result line. Acceptable results are `3 unchanged, 0 warnings`, or `3 unchanged` with 1 warning about a file that could not be accessed. Not acceptable: anything marked missing, or the app crashing.
4. In window #2 type `$fs.Close()` and press Enter, then `exit`. Click **Scan** once more. Expected: `3 unchanged`, `0 warnings`.

### W4. The folder watcher and the automatic scan

Use window #2 (Command Prompt) for the `copy` lines.

1. `copy C:\pm-win-test\paths\plain\a.jpg C:\pm-win-test\paths\plain\b.jpg`
   Expected within about 10 seconds: an orange badge **Changes detected since the last scan** and an orange **Scan** button. Write down how many seconds it took. Screenshot.
2. Click **Scan**. Expected: the badge goes away; the line says `1 new, 0 changed, 3 unchanged`; 4 files.
3. Tick the checkbox **Automatically scan changed folders** (above the list). Then at once, in window #2:
   `copy C:\pm-win-test\paths\plain\a.jpg C:\pm-win-test\paths\plain\c.jpg`
   Expected: the badge appears; then, at least 60 seconds after the previous scan ended (so about 60 to 70 seconds), a scan starts by itself ("Automatic scan is running…"), and the line becomes `Started automatically at HH:MM:SS: scan completed.` followed by `1 new`; 5 files. Write down the seconds from the copy to the start. If nothing starts within 3 minutes: FAIL.
4. Untick the checkbox. In window #2:
   `copy C:\pm-win-test\paths\plain\a.jpg C:\pm-win-test\paths\plain\d.jpg`
   Expected: the badge appears and **no scan starts by itself**; wait 3 minutes to be sure. Then click **Scan**: `1 new`; 6 files.

### W5. "Not available", then "Find folder…"

1. Tick **Automatically scan changed folders** again. In window #2:
   `ren C:\pm-win-test\paths paths-renamed`
2. Two outcomes are possible, and both are useful to me.
   - **(a)** Windows renames it without a word. Continue below.
   - **(b)** Windows refuses ("The process cannot access the file because it is being used by another process", or "Access is denied"). Write down the **exact text** and skip to W5b. This is a finding (risk 74: the watcher keeps the folder open).
3. For (a): within about 10 seconds the card shows a red **Not available** badge, a sentence saying the drive may be unplugged or the folder moved or renamed, and the buttons **Check again** and **Find folder…**; the Scan button is disabled. Wait 90 seconds: **no scan may start** even though the automatic box is ticked. Screenshot.
4. Click **Find folder…**, go to `C:\pm-win-test\paths-renamed` and click **Select Folder**. Expected: the card is normal again and shows the new path; click **Scan**: `0 new, 0 changed, 6 unchanged, 0 moved, 0 marked missing`; 6 files.
5. Untick the checkbox.

### W5b. Optional probe: two spellings of the same name

This tests how Windows and the app treat "é" written as one character versus "e" plus an accent. In window #2 type `powershell`, press Enter, and paste (if step W5 ended in (b), use `C:\pm-win-test\paths` instead of `paths-renamed` in both places):

```
$d = "C:\pm-win-test\paths-renamed\plain"
Copy-Item "$d\a.jpg" ("$d\caf" + [char]0xE9 + ".jpg")
Copy-Item "$d\a.jpg" ("$d\cafe" + [char]0x301 + ".jpg")
exit
```

Click **Scan** and write down the whole result line and any warning text. Not pass/fail. My reading of the spec (D26, names are compared in one normal form) is `1 new, 1 warnings`: the second spelling is skipped with a "same name" warning. If you see something else, it is still data.

### W6. The second root: 60,000 files

1. **Add folder…** and choose `C:\pm-win-test\big`. Expected: a card named `big`, 0 files, no badge.
2. Start the stopwatch and click **Scan**. While it runs, the line shows `Scanning… N files in M folders`; try moving the window to check it stays responsive. Stop the stopwatch when the result appears.
3. Expected: `Scan completed: 60000 new, 0 changed, 0 unchanged, 0 moved, 0 marked missing,` ... `0 warnings.` and **60000 files** on the card. Write down the seconds, the folder count, and the whole line. Screenshot. (Two roots are now scanned, which is the first part of the gate.)

### W7. Kill the app in the middle of a scan (the main gate check)

**Why we kill it instead of closing it.** Closing the window politely lets the app tidy up. A crash, a power cut or a forced stop gives it no chance. A safe program must be correct after the second kind too.

1. In window #2 (Command Prompt, type `exit` first if it is still in PowerShell): `del C:\pm-win-test\big\folder_1\img_1.png`. The `big` card should still say **60000 files**. Write down that number (your "count before").
2. In window #2 type this line but **do not press Enter yet**: `taskkill /F /IM photos-manager.exe`
3. In the app click **Scan**. Watch the line `Scanning… N files`. When N is between about 5,000 and 40,000, switch to window #2 and press **Enter**.
   Expected: `SUCCESS: The process "photos-manager.exe" with PID ... has been terminated.` and the app window disappears. If `taskkill` says the process was not found, open Task Manager (Ctrl+Shift+Esc), click the **Details** tab, find the app (it should be `photos-manager.exe`) and tell me the name.
   If the scan finishes before you can press Enter, that scan counted the deleted file as missing (that is correct). Write down the new count, delete one more file (`del C:\pm-win-test\big\folder_1\img_2.png`), type the `taskkill` line again and retry. Write down how many tries you needed.
4. In window #1: if `pnpm tauri dev` is still running, press Ctrl+C (twice if needed). Then run `pnpm tauri dev` again.
5. When the window is back, look at the `big` card **before pressing anything**.
   - **Expected:** the file count equals your "count before" (for example 60000), and the card says the last scan did not finish (something like "The last scan did not finish (the app closed). Press Scan to run it again."). Screenshot.
   - **FAIL** if the count is lower than your "count before". That would mean the crash made photos look gone.
6. Click **Scan**. Expected: `0 new, 0 changed, ... unchanged, 0 moved, 1 marked missing` (exactly the one file you deleted), the explanation sentence "Missing means: not found on disk during this scan; the files are not deleted by the app.", and the card count is one lower than before. Screenshot.
7. Click **Scan** once more. Expected: `0 marked missing` and the same count.

### W8. USB drive (skip if you have none; write "skipped")

Replace `E:` with your drive's letter. In window #2:

```
mkdir E:\pm-usb-test
copy C:\Users\apsar\Projects\photos-manager\tests\fixtures\generated\image_plain.png E:\pm-usb-test\u1.png
copy C:\Users\apsar\Projects\photos-manager\tests\fixtures\generated\image_orientation_1.jpg E:\pm-usb-test\u2.jpg
copy C:\Users\apsar\Projects\photos-manager\tests\fixtures\generated\image_orientation_6.jpg E:\pm-usb-test\u3.jpg
```

1. In the app add `E:\pm-usb-test` and click **Scan**. Expected: `3 new`; 3 files.
2. Eject the stick the normal way (the "Safely Remove Hardware and Eject Media" icon in the taskbar's hidden icons). Expected within about 10 seconds: the card shows the red **Not available** badge, Scan is disabled, nothing crashes, and the card still says 3 files. Click **Check again**: still Not available. Screenshot.
3. Plug the stick back in. Click **Check again** (or wait 10 seconds). Expected: the card is normal again. Click **Scan**: `0 new, 0 changed, 3 unchanged, 0 moved, 0 marked missing`.

### W9. Idle CPU, display scaling, dark mode (about 10 minutes)

1. Make sure no scan is running. Wait one minute. Open Task Manager (Ctrl+Shift+Esc), **Details** tab. Find `photos-manager.exe` and the `msedgewebview2.exe` lines. Watch the **CPU** column for 30 seconds. Expected: 0 or 1 for each. Write down the typical CPU value and the **Memory** value of `photos-manager.exe` (in MB).
2. Windows Settings, System, Display, **Scale**: set 125%, look at the app; set 150%, look again. Expected: nothing cut off or overlapping (buttons, badges, checkbox readable). Put the scale back to your normal value afterwards.
3. Windows Settings, Personalisation, Colours: switch to **Dark** and look at the app. Expected: text still readable (the cards use light colours on purpose). Switch back.

### W10. Remove at scale, clean up

1. On the `big` card click **Remove**. A confirmation shows the numbers of files and folders (about 59,999 files). Start the stopwatch when you confirm, stop it when the card disappears. **Expected: under 5 seconds** (your Mac took under 2 seconds for 62,874 files). More than 30 seconds is a FAIL; tell me.
2. Remove the other roots the same way (`paths`, and the USB one if you added it). Remove only forgets the folder in the app; it never deletes photos.
3. Close the app window and press Ctrl+C in window #1.
4. In window #2 (Command Prompt):

```
rmdir /s /q "\\?\C:\pm-win-test"
dir C:\ | findstr pm-win
git -C C:\Users\apsar\Projects\photos-manager status --short
```

Expected: the last two commands print nothing. If `rmdir` complains, run it a second time; if it still fails, send me the output. For the USB stick: `rmdir /s /q E:\pm-usb-test`.

### Answer sheet (copy into the chat and fill in)

```
Part A: git log --oneline -3 (Mac):
B0: git log --oneline -3 (laptop):  LongPathsEnabled: 0x_   bytes free: _
W1: pass/fail | existing folders: | "Checking…" seen at start: yes/no
W2: pass/fail | result line: | folder count: | warnings:
W3: rescan pass/fail | locked-file probe, result line:
W4: badge after about _ s | auto scan started after about _ s | nothing started with the box unticked: yes/no
W5: renamed silently / refused (exact text) | "Not available" shown: yes/no | no scan while Not available: yes/no | after Find folder, result line:
W5b: result line:
W6: first scan of big took _ s | result line: | folder count:
W7: tries needed: _ | count before: _ | count after restart: _ | "did not finish" text shown: yes/no | next Scan, result line: | scan after that, result line:
W8: skipped / pass/fail, notes:
W9: idle CPU: _ % | memory of photos-manager.exe: _ MB | 125%: ok/problem | 150%: ok/problem | dark mode: ok/problem
W10: Remove of big took _ s | cleanup printed nothing: yes/no
```

Screenshots to bring: W1 (start screen), W2 (after the first scan), W4 step 1 (the orange badge), W5 step 3 (Not available, if you got there), W6 (result line), W7 steps 5 and 6, and W8 step 2 if you did it. If anything crashes or the window goes blank, also copy the text printed in window #1.

## Part C: the next session

Open a new session in this Project titled **"Windows manual pass review"** and bring: the answer sheet, the screenshots, and the output of Part A and B0 (the two `git log --oneline -3` results). In that session I will write `reports/WINDOWS-1.md` from your answers, decide whether the Phase 1 gate is passed, fold the verified steps into `docs/windows-validation.md`, and write the first Phase 2 task (thumbnails, grid, viewer; the libvips error buffer, risk 52). That task is one size smaller than 1G: at most two themes, about 6,000 lines.

**Reminder:** the read-only token behind `DEPS_TOKEN` expires on **2027-02-07**. Renew it in January 2027, or every CI run goes red on purpose.

## Concept of the day (lesson 16, Git): every commit is a snapshot

Git does not store "what changed"; it stores a snapshot of every tracked file at each commit. So any committed file has all its older versions, and you can read them without changing anything. On the Mac, after Part A:

```bash
cd ~/Desktop/Projects/photos-manager
git log --oneline -- docs/NEXT_STEPS.md
git show <an id from the list>:docs/NEXT_STEPS.md | less
```

`git log -- <file>` lists the commits that touched one file; `git show <id>:<path>` prints that file as it was then (press `q` to leave `less`). Both only read, so they cannot break anything. A file that was never committed has no history, so if you want to be able to look back at something, commit it. Full lesson with an example you can try today: `docs/LEARNING-lesson16.md`.
