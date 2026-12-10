# Next steps (sync-40, written 2026-12-10: TASK-2B closed, Phase 2 gate ticked, Phase 3 next)

**This file is `NEXT_STEPS-40.md`. The identical live copy is `NEXT_STEPS.md`. Older ones: `NEXT_STEPS-29.md` to `-38.md` (there is no `-39`: those files never reached the repo), and `git log --oneline -- docs/NEXT_STEPS.md`.**

**Where we are, in six lines.**
1. **TASK-2B is closed.** It is merged as `5be4b70`, tagged `accepted/2B`, main CI is green, and `pnpm verify` is green on `main` on both machines (Mac 295 passed, laptop 292 passed, 11 ignored each). You did all of that yourself; the only thing missing in the repo is the documents (this sync).
2. **Amendment 37 (the memory map) is reviewed: ACCEPT.** Your C2 check says the grid works at 100,000 photos on both machines: nothing grey for 10 seconds, no frame over 20 ms, memory after two minutes idle 212 MB (Mac) and 85 MB (laptop), both far under the spec's 500 MB.
3. **An honest limit:** the laptop's grey time is "1 to 2 seconds" now and was "about 2 seconds" before; your estimates are too coarse to say it shrank. My reading is that the grey on the laptop is the thumbnails (it makes about 29 per second), not the list. The cure would be a background job that makes thumbnails ahead of time (question Q6 below), not more SQLite settings.
4. **Phase 2 gate: ACCEPT with findings** (D55). One half of "originals untouched" is shown from source only; the first thing the next task builds is a test that proves it with file checksums.
5. **The sync-39 files never reached you.** Sync-40 replaces them; nothing in them is lost (REVIEW-2B-40 holds the review).
6. **You do three things:** Part A (Mac, about 10 minutes), Part B (laptop, optional, 2 minutes), Part C (a new session where you answer seven short questions and I write TASK-3A). **No agent run and no manual check this time.**

## Part A: commit sync-40 and tag Phase 2 (Mac, about 10 minutes)

Save `sync-40.zip` to `~/Downloads/`. It has 8 files: `docs/STATUS.md`, `docs/STATUS-40.md`, `docs/NEXT_STEPS.md`, `docs/NEXT_STEPS-40.md`, `docs/AGENT_PROFILE.md`, `docs/AGENT_PROFILE-40.md`, `docs/LEARNING-lesson26-40.md`, `reports/REVIEW-2B-40.md`. (The same files are also in the Photo Manager Project, so you can open them there if the download fails.)

**A1. Check the zip is there before you do anything else.**

```bash
cd ~/Desktop/Projects/photos-manager
git checkout main
git pull
git status --short
ls -l ~/Downloads/sync-40.zip
```

Expected: `git pull` prints `Already up to date.`; `git status --short` prints nothing; `ls` prints one line with `sync-40.zip`. **If `ls` says "No such file or directory", stop here and tell me** (do not run the rest). If `git status --short` prints anything, stop and send me the output.

**A2. Unpack and copy.**

```bash
rm -rf ~/Desktop/sync-40-unpacked
unzip -o ~/Downloads/sync-40.zip -d ~/Desktop/sync-40-unpacked
find ~/Desktop/sync-40-unpacked -type f | sort
```

Expected: exactly the 8 paths above, each under `~/Desktop/sync-40-unpacked/`. If the list differs, send it to me. Then:

```bash
cp ~/Desktop/sync-40-unpacked/docs/STATUS.md docs/STATUS.md
cp ~/Desktop/sync-40-unpacked/docs/STATUS-40.md docs/STATUS-40.md
cp ~/Desktop/sync-40-unpacked/docs/NEXT_STEPS.md docs/NEXT_STEPS.md
cp ~/Desktop/sync-40-unpacked/docs/NEXT_STEPS-40.md docs/NEXT_STEPS-40.md
cp ~/Desktop/sync-40-unpacked/docs/AGENT_PROFILE.md docs/AGENT_PROFILE.md
cp ~/Desktop/sync-40-unpacked/docs/AGENT_PROFILE-40.md docs/AGENT_PROFILE-40.md
cp ~/Desktop/sync-40-unpacked/docs/LEARNING-lesson26-40.md docs/LEARNING-lesson26-40.md
cp ~/Desktop/sync-40-unpacked/reports/REVIEW-2B-40.md reports/REVIEW-2B-40.md
git status --short
```

Expected: the last command prints exactly these 8 lines (order may differ). **If any line mentions `src`, `src-tauri`, `.github` or `Cargo`, stop and send me the output.**

```
 M docs/AGENT_PROFILE.md
 M docs/NEXT_STEPS.md
 M docs/STATUS.md
?? docs/AGENT_PROFILE-40.md
?? docs/LEARNING-lesson26-40.md
?? docs/NEXT_STEPS-40.md
?? docs/STATUS-40.md
?? reports/REVIEW-2B-40.md
```

**A3. Commit, push, tag.**

```bash
git add docs/STATUS.md docs/STATUS-40.md docs/NEXT_STEPS.md docs/NEXT_STEPS-40.md docs/AGENT_PROFILE.md docs/AGENT_PROFILE-40.md docs/LEARNING-lesson26-40.md reports/REVIEW-2B-40.md
git commit -m "docs: sync-40, TASK-2B closed (5be4b70), review of amendment 37, Phase 2 gate, D54 accepted, D55 and D56, lesson 26 [skip ci]"
git push origin main
git tag phase-2-complete
git push origin phase-2-complete
git log --oneline -3
git status --short
git ls-remote --tags origin
```

Expected: the commit prints `8 files changed`; the push to `main` succeeds (no CI run starts, because of `[skip ci]`); the tag push prints `* [new tag] phase-2-complete -> phase-2-complete`; `git log --oneline -3` shows the new `docs: sync-40` commit, then `5be4b70`, then `3545d8f`; `git status --short` prints nothing; the last command lists, among others, `refs/tags/accepted/2B`, `refs/tags/phase-1-complete` and `refs/tags/phase-2-complete`. **Keep the `git log` and `git ls-remote` output** in case I ask for it.

## Part B: the laptop (optional, 2 minutes)

This only brings the laptop's copy of `main` up to date with the new documents; nothing is built or run. Open **Command Prompt** (the prompt must look like `C:\Users\apsar\...>`; if it starts with `PS`, close it and open `cmd`, see lesson 26):

```
cd C:\Users\apsar\Projects\photos-manager
git status --short
git checkout main
git pull
git log --oneline -3
git status --short
```

Expected: both `git status --short` print nothing; `git pull` brings in only the 8 documents; the top line of `git log` is the `docs: sync-40` commit.

## Part C: a new session, "TASK-3A: write"

Open a new session in this Project titled **"TASK-3A: write"** and answer the seven questions below. **Writing "defaults" under all of them is a valid answer.** You do not need to read anything first except these two paragraphs.

**What Phase 3 is** (spec §18, §7.3, §14.3): the app learns to read the photos' own information (ExifTool: date taken, camera, lens, size, orientation, location) and to search and organise by it. My draft of the task, which the questions are about:
- **Part 0 (small, first):** a test that proves the app never changes your original files (checksums before and after a scan plus every kind of thumbnail and RAW preview); the one-line fix for the Windows-only warning (risk 106); measure whether `pnpm verify` should also check the test code with clippy.
- **Theme A, metadata ingestion:** a background job after the scan reads each photo's metadata with ExifTool, fills the new columns, stores the full tag dump with a size cap, and marks damaged or odd files `partial` or `failed` without ever stopping a scan or a thumbnail (this is the phase gate: "malformed metadata never crashes a scan").
- **Theme B, search and filters:** a search box over names and text (SQLite FTS5) plus filters (date range, size, dimensions, orientation, camera, lens, favourite, has location), always paginated and parameterised, and fast at 100,000 photos on both machines.
- **Theme C, favourites, tags, albums and the right panel:** a star (key `F`), tags, albums, sidebar entries, and a panel that shows the selected photo's metadata.
- **Theme D, thumbnail pre-generation (first to drop):** a background job that makes thumbnails ahead of time so the grid is not grey (risk 103).
Size: four themes plus Part 0, up to about 12,000 changed lines, one commit per theme, effort High (D56; the grow rule of AGENT_PROFILE §6 allows more than 2B had, and I take a step, not the whole step).

**Your questions** (each has a default in brackets):
1. **Scope.** One task for all of this [default], or split it (metadata and search first, favourites and tags later)?
2. **What tags and albums are.** [Default: a favourite is a star; a tag is a name you type, no hierarchy; an album is a named list you add photos to by hand, no automatic albums; no star ratings or colour labels, they are not in the spec.] Anything else you want?
3. **Where things go on screen.** [Default: a search box above the grid with removable filter chips; the metadata panel on the right for the selected photo; a timeline scrubber later.]
4. **Real photos for the check.** Which real folders may I ask you to use? [Default: Mac: the "Research Project" root (62,874 files) and your three DNG files (copied first, never the originals' folder); laptop: `C:\Users\apsar\Pictures` (2,469 files).] Do you have iPhone photos **with location** on each machine, and a few damaged or odd files? **Do not send screenshots that show your home or other private locations**; I will ask for numbers, not for pictures of the panel.
5. **Location (GPS) in the panel.** [Default: shown as numbers, no map (maps are a later version, spec §13.2); never sent anywhere.] Or hidden until you click?
6. **Thumbnail pre-generation (Theme D).** Include it? [Default: yes. It would make about 29 thumbnails a second on the laptop (about an hour for 100,000), and I estimate 2 to 3 GB of cache for 100,000 photos against the 5 GB cap; not measured.]
7. **For the record only (three lines).** During the C2 check on the laptop: plugged in or on battery, and which power mode? On the Mac, was the memory column in Activity Monitor "Memory"? Which commit was `pnpm tauri dev` running (`git log --oneline -1` in the repo, if you remember)?

**What I do in that session:** write `tasks/TASK-3A-*.md` (after reading the scanner, the metadata adapter and the schema first: the lesson-20 rule) and the next NEXT_STEPS (commit, create `task/3A`, run the agent at High). Date taken follows the spec (`DateTimeOriginal`, then `CreateDate`, `ModifyDate`, a date in the file name, the file's modification time) unless you say otherwise.

## Keep as they are

- The synthetic roots `cat-10k` and `cat-100k` stay in the app (Phase 3's search is checked on them). **Never add the folder with the original DNG files** (use a copy).
- The branch `task/2B` stays on GitHub for now (it holds the agent's step-by-step history). Do not run `git branch -D task/2B`.
- **Reminder:** the read-only token behind `DEPS_TOKEN` expires on **2027-02-07**. Renew it in January 2027, or every CI run goes red on purpose.

## Concept of the day (lesson 26): what a squash merge leaves behind, which shell you are in, and code for one OS only

Read `docs/LEARNING-lesson26-40.md` after Part A (about 10 minutes, nothing to run, one optional two-minute look). It explains the three lines of your merge log, why the first laptop paste failed (`PS` or not `PS`), and why the laptop printed a warning the Mac never shows (`#[cfg(target_os = "macos")]` in `bench/mod.rs`).
