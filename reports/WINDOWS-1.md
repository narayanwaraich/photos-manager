# WINDOWS-1: Windows manual pass for Phase 1 (2026-11-29)

**Verdict: PASS with findings.** The Phase 1 gate has three parts: two roots scanned, restart mid-scan leaves no wrong "missing", Windows manual pass. All three hold. Nothing was marked missing wrongly, nothing crashed, nothing was lost. Five findings are recorded (F1 to F5); none blocks the gate. One of them (F1, a locked file counted as "changed") is not understood yet and becomes the first part of TASK-2A.

**Machine and build.** Acer Swift SF314-43 (Ryzen 7 5700U, 8 GB), Windows 11 build 10.0.26300.10075, repo on `main` at `fc96b59` (sync-29), `pnpm tauri dev` (a development build, not the packaged app). `LongPathsEnabled` = `0x1`. 182,677,377,024 bytes free on C:. Evidence: the owner's answer sheet, 13 screenshots, two Command Prompt pastes. I ran nothing. Anything I say about the code is labelled "from source, not run".

## 1. Step results

| Step | Result | Evidence |
|---|---|---|
| Part A (Mac) | Pass | `git log --oneline -3` shows `fc96b59`, `b017213`, `af583ec`; the `git status --short` before the commit shows exactly the five expected lines (owner paste). |
| B0 (laptop) | Pass | Status empty, fast-forward `b017213..fc96b59`, same three commits, `LongPathsEnabled 0x1`, bytes free above (paste). |
| B1 test folders | Pass | `Test-Path` True/True, long path length 374, `60000` files in `big` (paste). |
| B2 start | Note | The first `pnpm tauri dev` ended with `process didn't exit successfully ... (exit code: 1)` after the compile; the second run's last line is cut off. Whether a window opened on the first run is not stated (question Q1). |
| W1 start screen | Pass | Screenshot: heading "Library Folders", two earlier roots (Narayan, Research Project), no raw error text. "Checking..." not seen (owner: maybe too slow to notice). Data point for risk 71: not seen, not proven absent. |
| W2 add and first scan of `paths` | Pass | Owner: `3 new`, 3 files, 13 folders, no warnings. 13 folders is what the tree built in B1 holds (plain, the Unicode folder, `long` plus its 10 nested folders), so the long-path file (374 characters) and the emoji file name were found. No screenshot of the line. |
| W3 rescan | Pass | Owner answer. |
| W3 locked file | **Finding F1** | Screenshot `w3step3`: with `a.jpg` held open exclusively (the lock command is the last line in the terminal) the line says `0 new, 1 changed, 2 unchanged, 0 moved, 0 marked missing, 0 warnings`. I expected `3 unchanged`. Nothing missing, no warning, no crash. |
| W3 after unlock | Pass, with a doubt | Screenshot `w3step4`: `0 changed, 3 unchanged`. The line differs from the `1 changed` line, so a scan did run. See F1 for why I expected `1 changed` here. |
| W4 step 1 badge | Pass | 3.6 s (owner); screenshot `w4step1`: orange "Changes detected since the last scan" and an orange Scan button. |
| W4 step 3 automatic scan | Pass (timing not measurable) | Screenshot `w4step3`: three automatic scans in a row, "Started automatically at 15:36:38" (Narayan), "at 15:39:31" (Research Project), "at 15:39:31" (paths, now 5 files). The box was ticked only once, so the first two scans are the 24-hour reconciliation of two old roots (F3). The owner's "15.39 seconds" is the clock time 15:39, not a duration. |
| W4 step 4 box unticked | Pass | Owner: nothing started. Consistent with screenshot `w5step3`: the `paths` line there ("1 new, 0 changed, 5 unchanged") has no "Started automatically", so it was a manual scan of the sixth file. |
| W5 rename of the watched root | Pass, answers risk 74 | `ren` printed nothing: **Windows allows renaming a watched root** (paste). Screenshot `w5step3`: red "Not available", the sentence about a drive or a moved folder, Check again, Find folder..., Scan disabled, 6 files still shown. Owner: no scan started; after Find folder... the scan said `6 unchanged`. The 90 s wait is the owner's word, not a screenshot. |
| W5b two spellings of "café" | Pass | Screenshots `w5b`, `w6`: warning "plain/café.jpg: A file or folder with an equivalent comparison key already exists in this folder.", 7 files. This is the D26 behaviour (one spelling kept, the other skipped with a warning). The line reads `0 new, 7 unchanged`, so an earlier scan had already added the 7th file (Q2). |
| W6 second root, 60,000 files | Pass | Screenshot `w6`: `60000 new, 0 changed, 0 unchanged, 0 moved, 0 marked missing, 0 skipped by rule, 0 warnings`, card "60000 files · 60 folders". Owner's stopwatch: 1 min 36 s 83 ms, that is 60,000 / 96.083 s = **624 files/s**. Spec §15 asks at least 300 files/s on SSD (metadata only): met on this synthetic set of small PNGs. |
| W7 kill in the middle of a scan | Pass | `del` of `folder_1\img_1.png` first; one `taskkill /F /IM photos-manager.exe`: `SUCCESS ... PID 3212` (paste); so 1 try. Screenshot `w7step5` after restart: card still **60000 files** (the count before) and the yellow text "The last scan did not finish (the app closed). Press Scan to run it again." Screenshot `w7step6` after Scan: `0 new, 0 changed, 59999 unchanged, 0 moved, 1 marked missing` with the "Missing means..." sentence, card 59999. Owner: the next scan said `0 marked missing` (no screenshot). The progress number at the moment of the kill was not recorded; the "did not finish" text only appears if a scan row was running, so the kill did land mid-scan. |
| W8 USB drive | Partly shown, finding F2 | Screenshot `w8`: `pm-usb-test` with the red "Not available" badge, Check again and Find folder..., Scan disabled, "3 files · 0 folders", old line "3 new" still shown. That is the important half (offline, not "missing", no crash). Not reported: plugging it back in, Check again, `3 unchanged` (Q3). The cleanup `rmdir /s /q E:\pm-usb-test` ran without an error, so the stick was back. The card says "Internal · My Passport" for a USB drive. |
| W9 idle, scaling, theme | Pass, memory unclear | CPU 0 or 1 (owner). 125 %, 150 % and dark mode "ok" (owner words, no screenshots were asked). The memory answer ("usually 0, sometimes 4K, 8K, 22K") does not say which column or process (Q4). |
| W10 Remove at 60,000 files | Weak | Owner: "normal / within expected limits", number not saved. No stopwatch. The check is the Windows half of risk 68. |
| Cleanup | Pass | `dir C:\ \| findstr pm-win` printed nothing, `git status --short` printed nothing, `rmdir E:\pm-usb-test` silent (paste). |

## 2. Findings

**F1: a file locked by another program is counted as "changed" (new risk 75). Cause not understood.**
From source, not run: the Windows identity function (`platform/windows.rs`, `file_identity_windows`) opens the file with read access and share mode 7, and returns `None` if the open fails (`.ok()?`). Another program holding the file with share mode "None" makes that open fail. In `database/scan.rs` (the `identity_matches` match, about line 186) a `(None, Some)` pair falls into `_ => false`, so the file is "not unchanged" and the row is rewritten with identity `NULL`. That explains `1 changed` under the lock. It also predicts that the first scan after the unlock sees `(Some, None)`, which is again `_ => false`, so I expected `1 changed` there too. The owner's screenshot says `0 changed`. So the theory explains half of what was seen. I will not call it the cause. TASK-2A Part 0 reproduces it in a Windows test, shows the raw outcomes, and fixes it only if the identity is proven the cause. Impact now: only the label (no hashing or metadata work exists yet). Later it would make a locked file look new and trigger rework, and could break move detection (identity-based) while a file is locked.

**F2: a USB hard disk is labelled "Internal" (new risk 76, low).** From source: `parse_drive_type` maps `DRIVE_FIXED` (3) to `Internal`, and many USB hard disks report themselves as fixed. The owner's "My Passport" (NTFS, USB) shows "Internal · My Passport". Harmless today; Phase 5 must not use this label to decide whether a Recycle Bin or a "safe to delete here" rule applies. A real fix needs the storage bus type (a Windows API that may need a `windows-sys` feature, which is a stop condition in every task so far). Parked to Phase 5 design.

**F3: ticking "Automatically scan changed folders" immediately scans every root whose last scan is older than 24 hours (risk 78, UX watch).** This is rule D35 (the 24 h reconciliation), working as written: Narayan, then Research Project (62,874 files), then `paths` (start times 15:36:38, 15:39:31 and 15:39:31; only start times are shown, so which scan used the nearly three minutes between the first two lines is not known), one at a time, no scan marked anything missing. The owner's explanation ("it ran folder after folder, and the second folder was big") is right. Surprising for a person, not wrong. Decision for later: keep, or ask before the first reconciliation.

**F4: first `pnpm tauri dev` after the pull exited with code 1 (risk 77, watch).** Closing the window normally also ends the dev command with a message, so this may be nothing. It could also be a start-up failure that showed the native error dialog. Q1 decides.

**F5: manual scans show no time on their result line (process, fixed in TASK-2A).** Two screenshots (`w3step4`, `w4step1`) show an identical line, so a reader cannot tell whether a scan ran in between. This is the same evidence gap as O5 in 1G. Automatic scans already show "Started automatically at HH:MM:SS"; manual scans will show the finish time too (D44).

**Also recorded (not from a step).** Risk 79: long paths were tried only with `LongPathsEnabled = 0x1`. Risk 80 (found 2026-11-30 while writing TASK-2A): the frontend unit tests are not run by `pnpm verify` or CI.

**Closed by this pass.** Risk 74 (does Windows allow renaming a watched root, and does the card say "Not available"): yes to both. Risk 68 (Windows half): only weakly evidenced, see W10; the code and the Mac scale test are the same, so I close it with that note. Risk 16 was closed earlier.

## 3. Gate decision

**Phase 1 gate: ACCEPT.** (1) Two roots scanned: four roots scanned on the laptop, including a 60,000-file root. (2) Restart mid-scan leaves no wrong "missing": W7. (3) Windows manual pass: done, with the findings above. The Windows-specific items the gate mentions (Unicode and 374-character paths, a second drive going away and coming back, a locked file, a crash in the middle of a scan) were all tried; the one unexpected result (F1) is a wrong "changed", not a wrong "missing", and nothing is lost.
Tag `phase-1-complete` after sync-30 is committed (NEXT_STEPS Part A).

## 4. Not covered (not applicable yet)

Thumbnails, HEIC/AVIF/WebP/TIFF decoding in the app, reading metadata, Recycle Bin, moving a locked file, a path above 260 characters on a machine with `LongPathsEnabled = 0` (this laptop has it on; the packaged app on a clean machine is Phase 7), the packaged build (everything above is `pnpm tauri dev`).

## 5. What I read, and what I did not

Read: the owner's answer sheet, both pastes and all 13 screenshots; from the repository at `fc96b59`: `database/scan.rs` (change test and update), `scanner/walk.rs` and `platform/windows.rs` (identity, drive type), the spec sections for Phase 2 and the existing derivatives schema. Not run: the app, any test, any probe. The F1 theory is from source only.

## 6. Open questions (none blocks the gate)

Q1 First `pnpm tauri dev` after the pull: did a window open, was an error dialog shown, did you close it yourself? Q2 W5b: how many times did you press Scan, and what did the first line say? Q3 W8: after plugging the stick back in, did Check again restore the card, and did Scan say `3 unchanged`? Q4 W9: in Task Manager, which tab and column showed "4K, 8K, 22K", and which process? What does the Processes tab show for Photos Manager in MB while idle? Q5 W10: roughly how long did Remove of `big` take (instant, a few seconds, more than 10 seconds)?
