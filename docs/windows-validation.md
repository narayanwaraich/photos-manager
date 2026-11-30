# Windows Validation Guide & Manual Checklist

**Target Platform:** Windows 10/11 x64 (MSVC ABI `x86_64-pc-windows-msvc`)  
**Reference Low-End Machine:** Acer Swift SF314-43, Ryzen 7 5700U, 8 GB RAM, Radeon graphics, Windows 11  
**Applicability:** Phase 0 feasibility gate and platform-sensitive release milestones (Phases 1, 2, 5, 7 per spec §17.2).

> [!IMPORTANT]
> **Cross-Platform Validation Invariant (Spec §17.2):**
> CI is the first line of defence on both operating systems, but it cannot test real hardware, real USB drives, filesystem unplugging, OS Recycle Bin transitions, or native WebView2 runtime quirks. A phase with platform-sensitive features does not pass its gate on macOS evidence alone.

---

## 1. Prerequisites Setup (Developer Machine)

Run the following in PowerShell (Administrator where noted):

1. **Install Node.js & pnpm:**
   ```powershell
   winget install OpenJS.NodeJS.LTS
   npm install -g pnpm@12.8.1
   ```
2. **Install Rust Toolchain (MSVC):**
   ```powershell
   winget install Rustlang.Rustup
   rustup component add clippy rustfmt
   ```
   *(Note: Do not run `rustup default stable`; `rust-toolchain.toml` in the repository root automatically selects the pinned `1.99.1` toolchain).*

3. **Install Visual Studio 2022 C++ Build Tools:**
   Ensure the "Desktop development with C++" workload is selected.

4. **Install Custom Development libvips & ExifTool (Dev Only):**
   Download the custom HEVC libvips build from the private dependency repository `narayanwaraich/photos-manager-deps` (Release `win64-vips-8.18.6-hevc1`):
   ```powershell
   # Via GitHub CLI (authenticated with access to private deps repository):
   gh release download win64-vips-8.18.6-hevc1 --repo narayanwaraich/photos-manager-deps --pattern '*.zip' --dir .
   
   # Or download vips-dev-x64-web-8.18.6-hevc.zip directly from the GitHub release page.

   # Verify the pinned SHA-256 checksum:
   $vipsHash = (Get-FileHash vips-dev-x64-web-8.18.6-hevc.zip -Algorithm SHA256).Hash
   if ($vipsHash -ne "72591A6BDF775618BC154E83990C86919ECB18F6E9D72FADE5BAEF9B4F343991") {
       throw "Checksum mismatch: expected 72591A6BDF775618BC154E83990C86919ECB18F6E9D72FADE5BAEF9B4F343991, got $vipsHash"
   }
   echo "✓ Custom libvips checksum verified."

   # Unpack to C:\vips:
   New-Item -ItemType Directory -Path "C:\vips" -Force
   tar.exe -xf vips-dev-x64-web-8.18.6-hevc.zip -C "C:\vips" --strip-components=1
   ```

   Download `exiftool-13.61_64.zip` from `https://exiftool.org/` and unpack to `C:\tools\exiftool` (ensure `exiftool.exe` and `exiftool_files\` are directly in `C:\tools\exiftool`).

   Configure developer environment variables:
   ```powershell
   [System.Environment]::SetEnvironmentVariable("VIPS_DIR", "C:\vips", "User")
   [System.Environment]::SetEnvironmentVariable("VIPS_LIB_DIR", "C:\vips\lib", "User")
   [System.Environment]::SetEnvironmentVariable("EXIFTOOL_DIR", "C:\tools\exiftool", "User")
   [System.Environment]::SetEnvironmentVariable("PKG_CONFIG_PATH", "C:\vips\lib\pkgconfig", "User")
   [System.Environment]::SetEnvironmentVariable("LIB", "C:\vips\lib;$env:LIB", "User")
   $env:Path += ";C:\vips\bin;C:\tools\exiftool"
   [System.Environment]::SetEnvironmentVariable("Path", $env:Path, "User")
   ```
   *(Note: `src-tauri/build.rs` automatically adds `cargo:rustc-link-search=native` for `VIPS_LIB_DIR`, `VIPS_DIR\lib`, and `C:\vips\lib` if present).*

5. **Memory Constraint Limit for 8 GB Laptops:**
   On machines with 8 GB RAM, running `cargo clippy` and `cargo test` with unbounded parallelism can cause memory exhaustion. Limit build concurrency in PowerShell:
   ```powershell
   $env:CARGO_BUILD_JOBS = "2"
   ```

---

## 2. Developer Workflow Validation

On the owner's Windows PC:

```powershell
# 1. Pull latest code on the active branch
git pull

# 2. Install dependencies
pnpm install --frozen-lockfile

# 3. Generate synthetic test fixtures
python scripts/generate-fixtures.py

# 4. Run the full cross-platform verification suite
pnpm verify
```
*Expected Result:* All steps (`cargo fmt`, `clippy`, `cargo test`, `tsc`, `eslint`, `vite build`, `AGENTS.md` length check) must pass with 0 warnings and 0 errors.

```powershell
# 5. Launch Tauri development mode
pnpm tauri dev
```
*Expected Result:* The desktop window opens displaying the Photos Manager interface with WebView2; thumbnails load over the custom URI scheme without CSP violations.

---

## 3. Clean-Machine Smoke Test (From CI Artifact)

To ensure native dependencies are truly self-contained in the built package, validate the packaged release build on a clean machine or fresh user profile without developer tools.

### Step 3.1: Download & Unpack CI Artifact
1. Navigate to the GitHub repository **Actions** tab.
2. Select the latest successful run on the branch you are testing.
3. Download the `photos-manager-windows-x64` artifact.
4. Extract the zip to a clean local directory: e.g. `C:\DownloadArtifact\`.
5. Unblock downloaded files in PowerShell:
   ```powershell
   Get-ChildItem -Path "C:\DownloadArtifact" -Recurse | Unblock-File
   ```

### Step 3.2: Check Host System Prerequisites
Before testing, record whether Visual C++ runtime and LongPaths are present:
```powershell
# 1. Check if LongPathsEnabled is set in Windows Registry
reg query "HKLM\SYSTEM\CurrentControlSet\Control\FileSystem" /v LongPathsEnabled

# 2. Check if VC++ runtime DLL exists in System32
Test-Path "C:\Windows\System32\vcruntime140.dll"
```
*(Note: A pass on a machine that already has Visual Studio or the VC++ redistributable installed does not prove the app runs without them. For production release testing in Phase 7, test on a virgin VM or ensure the installer bundles the redistributable).*

### Step 3.3: Install Package Silently
The NSIS installer produced by Tauri must be installed into a fresh target folder:
```powershell
$installer = (Get-ChildItem -Path "C:\DownloadArtifact\bundle\nsis\*.exe").FullName | Select-Object -First 1

# Note: SmartScreen may warn about the unsigned installer. Select "More info" -> "Run anyway" if running interactively.
# NSIS silent installation requires /D= to be the last argument and unquoted:
Start-Process -FilePath $installer -ArgumentList "/S /D=C:\pm-test" -Wait

# Verify installation directory
Get-ChildItem -Path "C:\pm-test"
```

### Step 3.4: Run Hermetic Smoke Test under Stripped PATH
The release executable is a Windows GUI-subsystem binary (`subsystem = "windows"`), so PowerShell will not wait for it or display console stdout unless invoked with `Start-Process -Wait -PassThru`:

```powershell
# 1. Strip PATH of developer tools (simulate a clean machine)
$origPath = $env:PATH
$env:PATH = "C:\Windows\System32;C:\Windows;C:\Windows\System32\Wbem"

# 2. Execute packaged smoke test binary with output file
$proc = Start-Process -FilePath "C:\pm-test\photos-manager.exe" -ArgumentList @("--smoke-test", "--out", "C:\pm-test\smoke-laptop.json") -Wait -NoNewWindow -PassThru
$env:PATH = $origPath

# 3. Print exit code and JSON result
echo "Smoke test ExitCode: $($proc.ExitCode)"
Get-Content "C:\pm-test\smoke-laptop.json"
```

*Verification Points:*
- [ ] Process exits with code `0`.
- [ ] `libvips.loaded_library_path` indicates `libvips-42.dll` was loaded from `C:\pm-test\libvips-42.dll`, **not** from a global path.
- [ ] `exiftool.is_bundled` is `true`, resolving to `C:\pm-test\resources\exiftool\exiftool.exe`.
- [ ] `libvips.disallowed_loaders_absent` is `true` (`magickload: false`, `svgload: false`, `blocked_untrusted_svg_load_verified: true`).
- [ ] Thumbnail generation creates `photos_manager_smoke_thumb.webp` (240x320) with non-zero size.
- [ ] `heic_decode_verified` is `true` with `heic_note: "HEVC decode and upright 240x320 thumbnail verified"`.

### Step 3.5: Owner Step — Real iPhone HEIC File Validation
Test decoding a real iPhone HEIC file from personal photos. **The installer does not contain the command-line tools** (`vipsthumbnail.exe`, `vipsheader.exe`): it holds only the app and its DLLs. For this check, download the same libvips zip that CI uses from the private deps repo; it has the command-line tools in `bin\` next to the DLLs.

> [!IMPORTANT]
> **Privacy Invariant:** Decode one of your own iPhone HEIC files (work on a copy, not the original); prefer a **portrait** photo. **Do not commit personal photos to git.**

```powershell
# 1. Download the pinned zip (needs `gh auth status` to be logged in as the repo owner).
#    No gh on this machine? Open the release page in the browser while signed in and download the .zip by hand into C:\vips-hevc.
New-Item -ItemType Directory -Force C:\vips-hevc | Out-Null
gh release download win64-vips-8.18.6-hevc1 --repo narayanwaraich/photos-manager-deps --pattern "*.zip" --dir C:\vips-hevc
Expand-Archive -Path (Get-ChildItem C:\vips-hevc\*.zip | Select-Object -First 1).FullName -DestinationPath C:\vips-hevc\x -Force
$vt = (Get-ChildItem C:\vips-hevc\x -Recurse -Filter vipsthumbnail.exe | Select-Object -First 1).FullName
$vh = (Get-ChildItem C:\vips-hevc\x -Recurse -Filter vipsheader.exe | Select-Object -First 1).FullName
$vt; $vh    # both must print a path; if one is empty, paste the output of: Get-ChildItem C:\vips-hevc\x -Recurse -Filter *.exe | Select-Object FullName

# 2. Work on a COPY of one of your own iPhone HEIC files:
Copy-Item "C:\path\to\your\IMG_xxxx.HEIC" C:\temp\heic_copy.heic    # create C:\temp first if needed

# 3. Decode with only the Windows system folders on PATH (clean-environment test):
$origPath = $env:PATH
$env:PATH = "C:\Windows\System32;C:\Windows"
& $vh -f width  C:\temp\heic_copy.heic
& $vh -f height C:\temp\heic_copy.heic
& $vh -f orientation C:\temp\heic_copy.heic      # prints a number (1 to 8) or an error if the field is absent
& $vt C:\temp\heic_copy.heic -s 320 -o C:\temp\heic_thumb.webp
$code = $LASTEXITCODE
& $vh C:\temp\heic_thumb.webp
$env:PATH = $origPath
"vipsthumbnail exit code: $code"
if ($code -eq 0 -and (Test-Path C:\temp\heic_thumb.webp)) { "PASS: file written" } else { "FAIL" }

# 4. Open the thumbnail and compare it with the original in the Photos app: upright? same colours?
Start-Process C:\temp\heic_thumb.webp

# 5. Clean up the generated files (keep the copy until you have reported the result):
Remove-Item -Force C:\temp\heic_thumb.webp -ErrorAction SilentlyContinue
```

Seen on the owner's laptop 2026-11-15 (portrait iPhone 12 Pro HEIC, 3024x4032): `width 3024`, `height 4032`, `vips_image_get: field "orientation" not found` (the loader applied the rotation and consumed the tag: expected), a few `bad seek to <number>` lines from `vipsheader` (libheif probing for the end of the file; harmless when the thumbnail command exits 0), `vipsthumbnail exit code: 0`, `heic_thumb.webp: 240x320 uchar, 3 bands, srgb, webpload`, picture upright with the right colours.

Expected: `vipsthumbnail exit code: 0`, a `vipsheader` line for the thumbnail such as `heic_thumb.webp: 240x320 uchar, 3 bands, srgb, webpload` (portrait source) or `320x240 ...` (landscape source), and an upright picture with the original's colours. Report the five `vipsheader` lines, the exit code and what the picture looks like. Delete `C:\vips-hevc` and `C:\temp\heic_copy.heic` afterwards.

### Step 3.6: Clean Up / Uninstall
```powershell
Start-Process -FilePath "C:\pm-test\uninstall.exe" -ArgumentList "/S" -Wait
Remove-Item -Recurse -Force "C:\pm-test" -ErrorAction SilentlyContinue
```

---

## 4. Platform-Sensitive Edge Cases Checklist

Run these manual tests to verify Windows filesystem specifics:

### 4.1 Non-ASCII Folder & Filename Test
1. Create a folder with Unicode and accented characters:
   ```powershell
   New-Item -ItemType Directory -Path "C:\Photos\写真_2026_café_тест"
   Copy-Item "tests\fixtures\generated\image_orientation_6.jpg" "C:\Photos\写真_2026_café_тест\foto_ümlaut_📸.jpg"
   ```
2. Verify ExifTool reads metadata cleanly without mojibake or errors.

### 4.2 Long Path Test (> 260 Characters)
1. Windows NTFS traditionally limits path strings to 260 characters (`MAX_PATH`).
2. Create a deeply nested path exceeding 280 characters:
   ```powershell
   $deepPath = "C:\Photos\" + ("nested_folder_name_segment_12345\" * 10)
   New-Item -ItemType Directory -Path $deepPath -Force
   Copy-Item "tests\fixtures\generated\image_orientation_6.jpg" (Join-Path $deepPath "test_image.jpg")
   ```
3. Verify the app and ExifTool (`-api WindowsLongPath=1`) extract metadata and create thumbnails without `ERROR_PATH_NOT_FOUND` (3) or `ERROR_BUFFER_OVERFLOW` (111).

### 4.3 External USB Drive & Disconnect Handling *(Needed from Phase 1)*
1. Connect an external USB flash drive or portable SSD (e.g. `E:\`).
2. Add a folder on `E:\` as a library source.
3. Observe library scanning behavior.
4. Safely unmount/eject the external drive:
   - Ensure the app marks assets as `offline` or `unavailable` without crashing.
   - Verify SQLite database does not record false deletions.
   - Reconnect the drive and ensure availability is restored.

---

## 5. Phase 1 pass: roots, scans, watcher, crash (verified 2026-11-29, `reports/WINDOWS-1.md`)

Run on the laptop with `pnpm tauri dev` (about 60 to 75 minutes). Use plain Command Prompt unless a step says `powershell`. Every step below was run once; "Seen" is what the laptop showed. Repeat at the end of any phase that touches roots, scanning, paths, drives, thumbnails or file operations; add the new steps for that phase at the end of this section.

**Environment (Command Prompt, one window; write all four lines every time):**

```
cd /d C:\Users\apsar\Projects\photos-manager
set VIPS_DIR=C:\vips
set VIPS_LIB_DIR=C:\vips\lib
set EXIFTOOL_DIR=C:\tools\exiftool
set PATH=C:\vips\bin;C:\tools\exiftool;%PATH%
```

**Test folders (type `powershell`, then paste block 1, 2 and 3 one after the other; the characters are built from code numbers so pasting cannot damage them):**

```
$root = "C:\pm-win-test"
$jpg  = "C:\Users\apsar\Projects\photos-manager\tests\fixtures\generated\image_orientation_1.jpg"
$png  = "C:\Users\apsar\Projects\photos-manager\tests\fixtures\generated\image_plain.png"
Test-Path $jpg, $png
```

Expect `True` and `True`. Block 2 (root `paths`, 3 photos):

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

Expect `374`. Block 3 (root `big`, 60,000 files; wait for the prompt to come back):

```
foreach ($f in 1..60) {
  $d = "$root\big\folder_$f"
  New-Item -ItemType Directory -Path $d -Force | Out-Null
  foreach ($i in 1..1000) { [System.IO.File]::Copy($png, "$d\img_$i.png") }
}
(Get-ChildItem "$root\big" -Recurse -File | Measure-Object).Count
```

Expect `60000`. Then `exit`, open a second Command Prompt (window #2) and run `pnpm tauri dev` in the first.

| # | Do | Expect (seen on 2026-11-29) |
|---|---|---|
| W1 | Start the app. | One window, heading "Library Folders", no raw error text, no window behind a dialog. "Checking..." may flash on a root at start (risk 71). |
| W2 | Add `C:\pm-win-test\paths` (Add folder..., type the path in the address bar). Scan. | Card shows 0 files, no badge, until the scan. Then `3 new, 0 changed, 0 unchanged, 0 moved, 0 marked missing`, 0 warnings, 3 files, 13 folders. |
| W3 | Scan again. Then in PowerShell open `a.jpg` exclusively: `$fs = [System.IO.File]::Open("C:\pm-win-test\paths\plain\a.jpg", "Open", "ReadWrite", "None")`, Scan, then `$fs.Close()`, Scan. | Rescan `3 unchanged`. Locked scan: **probe**. Seen `1 changed, 2 unchanged` (finding F1, risk 75; TASK-2A Part 0). Never acceptable: missing, a crash. After unlock expect `3 unchanged`. |
| W4 | `copy` a.jpg to b.jpg in `paths\plain`. | Within about 10 s an orange "Changes detected since the last scan" and an orange Scan button (seen 3.6 s). Scan clears it. |
| W4b | Tick "Automatically scan changed folders", copy another file. | Ticking scans old roots first (24 h reconciliation, one at a time), then the changed one; lines read "Started automatically at HH:MM:SS". Unticked: nothing starts by itself (wait 3 minutes). |
| W5 | `ren C:\pm-win-test\paths paths-renamed` (box ticked). | Windows renames silently (the watcher does not block it). Within about 10 s a red "Not available" badge, Check again, Find folder..., Scan disabled, the old count kept, no automatic scan. Find folder... to the new name: normal card, `unchanged`. |
| W5b | In PowerShell copy `a.jpg` to `café.jpg` written as one character (0xE9) and as "e" plus 0x301. Scan. | One file added, the second spelling skipped: warning "A file or folder with an equivalent comparison key already exists in this folder." |
| W6 | Add `C:\pm-win-test\big`. Stopwatch. Scan. | `60000 new`, 0 warnings, 60000 files, 60 folders. Seen 1 min 36 s (624 files/s; spec target at least 300). |
| W7 | `del C:\pm-win-test\big\folder_1\img_1.png`. In window #2 type `taskkill /F /IM photos-manager.exe` without Enter. Scan; at 5,000 to 40,000 files press Enter. Start the app again. | `SUCCESS ... terminated`. After restart: count unchanged (60000), yellow "The last scan did not finish (the app closed). Press Scan to run it again." Scan: `1 marked missing`, count 59999, "Missing means..." sentence. Scan again: `0 marked missing`. Write down the number of tries and the progress number at the kill. |
| W8 | USB stick (`E:`): add `E:\pm-usb-test` with 3 files, Scan. Eject. Check again. Plug back in, Check again, Scan. | Eject: red "Not available" within about 10 s, Scan disabled, count kept, no crash. Back: normal card; `3 unchanged`. The card says "Internal" for a USB hard disk (risk 76, known). |
| W9 | Idle: Task Manager, Details tab, `photos-manager.exe` and `msedgewebview2.exe`. Display scale 125 % and 150 %. Dark theme. | CPU 0 to 1 %. Note which column the memory figure is. Nothing cut off at either scale; text readable in dark mode. |
| W10 | Remove `big` (stopwatch), then `paths` and the USB root. Close the app. `rmdir /s /q "\\?\C:\pm-win-test"` (paste it alone, on an empty prompt), `rmdir /s /q E:\pm-usb-test`, `dir C:\ \| findstr pm-win`, `git status --short`. | Remove well under 5 seconds (more than 30 is a FAIL; write the number down). The last two commands print nothing. |

**Lessons for the next pass.** (1) Put a time on every result line a step compares (done for automatic scans; manual scans in TASK-2A). (2) Write numbers down at the moment (the Remove time was lost). (3) Paste long commands alone on an empty prompt: a half-typed line makes the output unreadable.
