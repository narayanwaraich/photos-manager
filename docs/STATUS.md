# Project Status (compact, rewritten 2026-11-28)

Last updated: 2026-11-28, after the TASK-1G review (round 3: **ACCEPT**, merge pending). Updated by the orchestrator after each review.

**The full history is not lost.** The long STATUS (154 KB: every task's review story, every closed risk, the whole log) is `docs/STATUS.md` in the GitHub repo as of commit `52a615e`/`4d067b5`, and moves to `docs/archive/STATUS-full-2026-11-27.md` with sync-28 (commands in NEXT_STEPS). Past reviews are in `reports/REVIEW-*.md`, tasks in `tasks/`, the spec in `IMPLEMENTATION_SPEC.md` (repo root; decisions in §3.5). Repo: `github.com/narayanwaraich/photos-manager` (public). Get any of them with a shallow clone in a session that has a shell.

## Standing facts

- Loop: orchestrator (Claude) writes `tasks/TASK-<id>-*.md`; the agent (Gemini 4 Hydrogen in Antigravity, effort High, D31) works on branch `task/<id>` and writes `reports/REPORT-<id>.md`; the owner brings raw evidence; verdict ACCEPT / FIX / REJECT in `reports/REVIEW-<id>.md`; the owner squash-merges to `main` and tags `accepted/<id>`; docs sync commits use `[skip ci]`.
- Owner: self-taught in React, new to Rust and Git. **Every command written out in full in `docs/NEXT_STEPS.md`, rewritten each session** (he cannot look back). Windows laptop commands use Command Prompt, the four lines `set VIPS_DIR=C:\vips`, `set VIPS_LIB_DIR=C:\vips\lib`, `set EXIFTOOL_DIR=C:\tools\exiftool`, `set PATH=C:\vips\bin;C:\tools\exiftool;%PATH%`, and save outputs in the repo's `windows\` folder.
- Machines: Mac M4 16 GB, repo `~/Desktop/Projects/photos-manager`; Windows laptop Acer Swift SF314-43 (Ryzen 7 5700U, 8 GB), repo `C:\Users\apsar\Projects\photos-manager`. Code moves through GitHub, never Syncthing.
- Rules that stay: raw evidence only (a Claims table, mutations shown failing then reverted, ids from the owner's terminal); no production `unwrap`/`expect`/`panic!`/`unsafe` without SAFETY text; test hooks only under `#[cfg(test)]`; tests wait for the thing, not the clock (timing tests run 30 times on both machines); D17 (agent never touches secrets, tokens, repos, releases, settings); a license/CI-config/capability change is a stop condition. **New (lesson of 1G): every destructive or bulk operation gets one scale test with a real-size root (tens of thousands of rows) before acceptance; every `ON DELETE CASCADE` foreign key gets an index on its child column (guard test, D38); a manual check that compares two screenshots needs something on screen that differs (a time, a count); a task that adds a UI state says what the state is before the first scan.**
- Owner decisions on record: D34 go big first (tasks sized to find Hydrogen's limits; shrink on hurdles); RAW Tier 1 (embedded previews) confirmed; cloud AI not a priority; personal use first.

## Phase gates

| Phase | State |
|---|---|
| 0 Feasibility | **Complete 2026-11-15** (0A to 0F, 0B2; HEIC decoded on real iPhone files on both OSes) |
| 1 Catalogue and scanning | **In progress.** 1A to 1F merged; **1G (watcher hints, ExifTool hardening, start-up window) ACCEPTED in round 3, squash-merge pending (owner)**; then the Windows manual pass (gate: two roots scanned; restart mid-scan leaves no wrong "missing"; Windows manual pass) |
| 2 Grid and viewer | Blocked by Phase 1 |
| 3 Metadata and search | Blocked |
| 4 Duplicates / 4B semantic search | Blocked (0B2 accepted; embedding checklist in `docs/embedding-runtime.md` §8) |
| 5 Safe file operations | Blocked |
| 6 Cloud AI / 7 Release | Blocked; 6 may follow 7 |

## Tasks

| ID | What | Merged | Tag |
|---|---|---|---|
| 0A | Scaffold, DB, libvips/ExifTool, protocol spikes | 2026-11-06 | accepted/0A |
| 0B | Embedding runtime spike (ONNX Runtime Q8, 256 d, budget 140) | 2026-11-06 | accepted/0B |
| 0C | CI matrix and clean-machine packaging | `7f4c31b` | accepted/0C |
| 0D | HEIC investigation | `ce55d2a` | accepted/0D |
| 0E | Windows own HEVC-decode libvips build, private deps repo | `56b36b3` | accepted/0E |
| 0F | macOS own libvips build | `1b9e32b` | accepted/0F |
| 0B2 | Rust tokenisation and preprocessing parity | `4a3d474` | accepted/0B2 |
| 1A | Catalogue core, path model, schema | `9c1bae7` | accepted/1A |
| 1B | App shell, start-up errors, libvips init | `09f6573` | accepted/1B |
| 1C | Roots and volumes (backend) | `0edc778` | accepted/1C |
| 1C2 | Roots in the app, folder picker in Rust | `60137e5` | accepted/1C2 |
| 1D | Scanner core | `605664c` | accepted/1D |
| 1E | Jobs and progress, Scan button | `c61dad7` | accepted/1E |
| 1F | Offline roots, `relocate_root`, honest jobs | `52a615e` (squash of task/1F; main CI `45927187495` green); sync-27 `4d067b5` | accepted/1F |
| 1G | Start-up window, ExifTool hardening, watcher hints (3 themes) + round-3 fixes (FK indexes, counts, never-scanned, labels) | **Accepted in round 3** (HEAD `7647552`, CI `46144882039` green); merge pending | accepted/1G (after the merge) |

### 1G status (2026-11-28)

Branch `task/1G`, HEAD `7647552` (round-3 commits R4 `5c6612d`, R3 `52d4cea`, R1 `d5e6a43`, R2 `a7084ec`, R5 `1f3e2a0`, R6 `33c6e9d`; reports `c8763b4`, `7647552`). CI `46144882039` green. Verify: Mac 212 tests (208 passed, 4 ignored), laptop 208 (204 passed, 4 ignored); 30/30 loops on both; laptop clean, `task/1G-m4test` gone.
**Round 1:** FIX (small): cargo-deny BSL-1.0 (D36), Windows kill test never shown failing, report slips. **Round 2:** FIX: your manual checks found O1 to O5. **Round 3: ACCEPT.** O1 Remove of 62,874 files: under 2 s (was 10+ minutes; scale test 55.8 s to 0.26 s with the migration). O3 counts agree on card and dialog (62874/907/62874; 5 after a delete, not 6). O5 second automatic scan visible by its time (21:55:26 then 21:57:22). O2 never-scanned folder shows no label. O4 "Checking…" shows; the cause of the slow first check is not known (StrictMode hypothesis, risk 71).
**Not proven, not blocking:** the raw event of O2 (probe saw zero events twice); the 5b cause; the first 5d wait was 38 s not 60 s; no Remove stopwatch screenshot; no `date` outputs; 5d step 6 cleanup not reported; "owner clarification" about the guard scope in the report could not be traced (asked).
Reviewer read this round: the migration, counts and delete queries, list/relocate paths, manager tick, scheduler, `scan.rs:619`, availability, `scanText.ts` with tests, `LibraryFolders.tsx` 80 to 150, `main.tsx`, path lists; ran no Rust test or UI; did not read `watcher/tests.rs` and `library/roots.rs` test bodies line by line.
**Calibration (AGENT_PROFILE §4):** 3 rounds, so shrink trigger 1 fires (rounds 1 and 2 each had a finding that was the agent's: B2, B3, O2). Next task: at most two themes, about 6,000 lines. H4 (two rounds or fewer) not supported by 1G; H1 supported in rounds 2 and 3 with one untraceable attribution; H3 supported. Fold this into AGENT_PROFILE §4 "Results so far" next session.

## Decisions (full text: spec §3.5 and the task files)

D1 Tauri 2 + Rust + React/TS. D2 libvips + ExifTool (ladder §3.3). D3 local embeddings first (runtime chosen 0B, parity 0B2). D4 IPC types: generator tried in 1B and failed its proof; hand-written DTOs + Zod. D5 EmbeddingGemma 2 is Apache 2.0. D6 weights downloaded on consent, never bundled. D7 English UI v1. D8 identifier `com.narayanwaraich.photosmanager`. D9 HEIC on both OSes in Phase 0. D10 libvips the only image engine. D11 own pinned HEVC-decode libvips. D12 CI hygiene. D13 public repo rules, private deps repo behind a read-only token. D14 pinned base images and tarballs. D15 RAW Tier 1 now, Tier 2 later (owner confirmed). D16 no-reply commit address. D17 agent boundaries. D18 macOS build on a manual runner workflow. D19 gate scripts: no early-exit pipe readers under `pipefail`. D20 macOS libvips: no GIF write, target macOS 15. D21 to D25 Rust embedding path (tokenizer crate, preprocessing, ORT 1.31.1 via `load-dynamic`, CPU provider, one ORT environment). D26 path model (native BLOB, NFC everywhere, platform guard). D27 schema corrections (cascades, root-folder row, folders marked `missing` never deleted). D28 start-up/IPC error policy, fixed message text. D29 roots and volumes (canonical roots, overlap, protected folders, whole non-system drives allowed, `BEGIN IMMEDIATE`). D30 scanning rules (nothing `missing` unless the walk completed, identity-only one-to-one moves, `.photoslibrary` skipped). D31 coding agent is Gemini 4 Hydrogen, effort High. D32 jobs and progress (one job kind, no resume, Channel progress). D33 offline roots (no row writes on offline/return, same-volume guard, `relocate_root`, `recorded` flag) **accepted with 1F**. D34 go big first. D35 watcher hints: events only set an in-memory mark; pure debouncer (2 s quiet, 30 s max); `auto_scan` setting default off; pure scheduler (60 s gap, one automatic scan at a time, 24 h reconcile); watcher failures never fail `add_root` (**Accepted with 1G (review round 3); in force on the merge**). D36 BSL-1.0 (Boost) allowed for the crate `xxhash-rust` only, as a per-crate exception in `deny.toml` (**in force; owner decision 2026-11-27**). **D37 (Accepted, review round 3):** the five defects found in 1G's manual checks are fixed inside 1G as round 3, not in a new task (owner: "do what you think is right"). The squash commit says it also holds a catalogue migration and a count change. **D38 (Accepted, amended):** every `ON DELETE CASCADE` foreign key has an index whose leftmost column is the child column; `test_cascading_foreign_keys_have_leftmost_index` enforces it for all tables, present and future; a non-cascade foreign key needs none, and the test names `library_roots.volume_id` as the single allowed exception and fails on any other. **D39 (Accepted, owner concurs):** a root that has never completed a scan shows no "changes detected" and is never chosen by the automatic scheduler (the first scan is always the owner's Scan button; the watcher keeps running); the card and the Remove dialog count files, folders and assets not marked `missing`; removal deletes every row.
Spec is v2.1.7 in `main`; **v2.1.8 is in the sync-28 zip** (D33 Accepted, D34 to D39 added, §5.2 index note, §6.3 watching, change log).

## Open risks (closed ones are in the archived STATUS)

- **1** Packaging libvips, ExifTool (Perl) and ONNX Runtime self-contained on both OSes: Phase 0 proved the packaged HEIC path; ONNX bundling and signing is Phase 4B.
- **3** Agent knowledge cutoff (March 2026): verify-before-use stays.
- **4** Windows is validated by CI plus the owner's manual pass at each platform-sensitive gate (spec §17.2).
- **6, 14, 43 to 46** Embedding cost and memory (about 24 h per 100k photos on the Mac, 52 to 68 h on the laptop), vision-encoder unload unproven, preview fidelity, no GPU path on Windows: all Phase 4B work.
- **13** Windows libvips binding is a single-maintainer git fork (revisit once own-build zips are stable).
- **16** Windows kill-on-timeout for ExifTool: **closed 2026-11-28** (test shown failing on the laptop when the kill lines are removed; passes with them).
- **17** HEVC patent pools and LGPL notices: legal check before any distribution (Phase 7).
- **22, 41** Own libvips builds float when rebuilt; the stored release asset and its SHA-256 are the real artifact.
- **26** Report reliability: pattern of plausible text where a command was not run. 1F: no invented output; 1G round 1: sandbox-only source paths, condensed loops, "Met" beside unrun manual checks; 1G round 2: clean; **1G round 3: no invented output seen, but one statement ("owner clarification 2026-11-28" about the guard scope) could not be traced to anything the owner wrote; asked.**
- **30** RAW: Tier 1 only; stock Windows zip has no LibRaw.
- **31, 35** `DEPS_TOKEN` expires **2027-02-07**; CI goes red on purpose when it does. Renew in January 2027.
- **36** `paths-ignore` skips CI for `docs/**`, but the dylib table check reads a doc.
- **42** macOS coverage gaps (Intel not built, fork-PR fallback unverified).
- **52** The libvips error buffer is process-wide, so thumbnails run one at a time; Phase 2 must revisit.
- **53** Volumes only partly testable in CI; network shares and exFAT never tested.
- **54** A scan's walk cannot be cancelled inside one blocking filesystem call (the scan-start check is fixed in 1F).
- **55** Start-up window visible behind the error dialog: fixed in 1G Theme C in code; manual check done once, clean (weak evidence for a rare race).
- **59** Advisories turn CI red without code changes: read the first red line, fix with the smallest `cargo update -p`, never an `ignore` without reason, date and re-check.
- **64** A root whose volume has no `fs_uuid` skips the same-volume guard and cannot be relocated (low).
- **65** Node `DEP0190` warning in `scripts/verify.mjs`: fixed in 1G; **closes with the merge.**
- **66 (low watch)** The Mac "Research Project" root once showed "16326 changed" on a rescan; two back-to-back scans on 2026-11-27 showed 0 changed. Cause of the earlier number unexplained.
- **67 (low)** `wait_after_stdout_close_is_inside_the_timeout` is `#[cfg(unix)]`: no Windows coverage of that behaviour (also why the two machines count 4 tests apart: 212 and 208).
- **68** Missing foreign-key indexes made root removal quadratic: **closed with the merge** (migration 5, guard test, scale test 55.8 s to 0.26 s, owner's Remove under 2 s on 62,874 files). Still to check when they are written: any other bulk delete or update by parent (scan marking of folders, Phase 5 operations).
- **69 (watch)** Never-scanned roots got "changes detected": **fixed by R1** (no label, never auto-scanned). The raw filesystem event that fired in round 2 was never seen (probe: 0 events, twice); classification unchanged on purpose.
- **70** Counts included `missing` rows: **closed with the merge** (R3).
- **71 (watch)** "Not reachable" at start was an unknown check (2 s timeout): the label is now "Checking…" (R6). Why the first check is slow is unknown; the slow-stage log never printed. Hypothesis: `React.StrictMode` starts two checks in development and the in-flight guard answers the second `Unknown` until the next 5 s poll. If so it is a development artefact; look at a packaged build in Phase 7.
- **72 (low)** Remove has no cancel and no timeout; acceptable now that removal takes well under a second; revisit with a general cancel design for long jobs.
- **73 (new, low)** A root whose availability check keeps returning `Unknown` shows "Checking…" with Scan disabled and no way out. Design with the Phase 2 UI or network-share support (risk 53).

## Pending owner items

- Run NEXT_STEPS: squash-merge `task/1G` into `main`, tag `accepted/1G`, check main CI; then sync-28 (zip with REVIEW-1G, this STATUS, spec v2.1.8; archive of the long STATUS).
- Answer the questions in NEXT_STEPS "Questions for you" (the guard-scope "owner clarification", the 5d step 6 cleanup, the modified STATUS in the Mac tree, the 5b labels per start).
- Next: the Windows manual pass that closes Phase 1, then Phase 2 (thumbnails, grid, viewer; libvips error buffer, risk 52). The first task after the pass is sized one step down (shrink trigger 1).

## Recent log

- 2026-11-26 — Review of 1F: ACCEPT in round 1. D34 (go big) recorded; TASK-1G written with three themes; AGENT_PROFILE §6; lesson 15.
- 2026-11-27 — Owner's 1F offline manual check passed on Mac and laptop. sync-27 committed (`4d067b5`); 1F squash-merged (`52a615e`, tag `accepted/1F`, main CI green). The agent finished 1G (`f034d23`) and stopped at the cargo-deny BSL-1.0 failure, as the task required. Review of 1G round 1: FIX (small). Project shrunk to seven docs ("yes, shrink").
- 2026-11-27/28 — Round 2 came back: `deny.toml` exception `eab2e4e`, report `85be172`, CI `46034567663` green. Owner evidence: Windows kill test fails without the kill lines; 30/30 loops on both machines; Research Project double scan 0 changed; Check A normal. Check B and a Remove of the 62k-file root exposed five defects (O1 to O5). Review of 1G round 2: FIX (round 3), D37 to D39 proposed.
- 2026-11-28 — Round 3 came back (`7647552`, CI `46144882039` green). Owner evidence: Mac and laptop verify green, 30/30 loops on both, Remove of 62,874 files under 2 s, counts agree, never-scanned folder shows no label, automatic scans told apart by time. Review of 1G round 3: **ACCEPT**. D37 stands, D38 amended, D39 accepted (owner concurs). Risks 65, 68, 70 close with the merge; 71 and 73 open as watch items.
