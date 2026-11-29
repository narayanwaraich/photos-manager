# Project Status (compact, rewritten 2026-11-28; updated 2026-11-29)

Last updated: 2026-11-29, after the 1G merge (`af583ec`) and sync-28 (`b017213`). The open item is the Windows manual pass that closes Phase 1. Updated by the orchestrator after each review.

**The full history is not lost.** The long STATUS (154 KB: every task's review story, every closed risk, the whole log) is `docs/archive/STATUS-full-2026-11-27.md` in the repo (sync-28, `b017213`). Past reviews are in `reports/REVIEW-*.md`, tasks in `tasks/`, the spec in `IMPLEMENTATION_SPEC.md` (repo root; decisions in §3.5). Repo: `github.com/narayanwaraich/photos-manager` (public). Get any of them with a shallow clone in a session that has a shell.

## Standing facts

- Loop: orchestrator (Claude) writes `tasks/TASK-<id>-*.md`; the agent (Gemini 4 Hydrogen in Antigravity, effort High, D31) works on branch `task/<id>` and writes `reports/REPORT-<id>.md`; the owner brings raw evidence; verdict ACCEPT / FIX / REJECT in `reports/REVIEW-<id>.md`; the owner squash-merges to `main` and tags `accepted/<id>`; docs sync commits use `[skip ci]`.
- Owner: self-taught in React, new to Rust and Git. **Every command written out in full in `docs/NEXT_STEPS.md`, rewritten each session** (he cannot look back; since sync-29 each sync zip also carries `docs/NEXT_STEPS.md` and it is committed, so older versions are in Git: `git log --oneline -- docs/NEXT_STEPS.md`). Windows laptop commands use Command Prompt, the four lines `set VIPS_DIR=C:\vips`, `set VIPS_LIB_DIR=C:\vips\lib`, `set EXIFTOOL_DIR=C:\tools\exiftool`, `set PATH=C:\vips\bin;C:\tools\exiftool;%PATH%`, and save outputs in the repo's `windows\` folder.
- Agent questions (the question box in Antigravity) are decisions. The owner pastes a question he does not fully understand into the chat with the orchestrator before answering; the agent's report quotes each question and the answer verbatim (lesson of 1G round 3).
- Machines: Mac M4 16 GB, repo `~/Desktop/Projects/photos-manager`; Windows laptop Acer Swift SF314-43 (Ryzen 7 5700U, 8 GB), repo `C:\Users\apsar\Projects\photos-manager`. Code moves through GitHub, never Syncthing.
- Rules that stay: raw evidence only (a Claims table, mutations shown failing then reverted, ids from the owner's terminal); no production `unwrap`/`expect`/`panic!`/`unsafe` without SAFETY text; test hooks only under `#[cfg(test)]`; tests wait for the thing, not the clock (timing tests run 30 times on both machines); D17 (agent never touches secrets, tokens, repos, releases, settings); a license/CI-config/capability change is a stop condition. **New (lesson of 1G): every destructive or bulk operation gets one scale test with a real-size root (tens of thousands of rows) before acceptance; every `ON DELETE CASCADE` foreign key gets an index on its child column (guard test, D38); a manual check that compares two screenshots needs something on screen that differs (a time, a count); a task that adds a UI state says what the state is before the first scan.**
- Owner decisions on record: D34 go big first (tasks sized to find Hydrogen's limits; shrink on hurdles); RAW Tier 1 (embedded previews) confirmed; cloud AI not a priority; personal use first.

## Phase gates

| Phase | State |
|---|---|
| 0 Feasibility | **Complete 2026-11-15** (0A to 0F, 0B2; HEIC decoded on real iPhone files on both OSes) |
| 1 Catalogue and scanning | **In progress.** 1A to 1G merged (1G `af583ec`, 2026-11-28). Remaining: the Windows manual pass (written 2026-11-29, NEXT_STEPS Part B). Gate: two roots scanned; restart mid-scan leaves no wrong "missing" records; Windows manual pass |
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
| 1G | Start-up window, ExifTool hardening, watcher hints (3 themes) + round-3 fixes (FK indexes, counts, never-scanned, labels) | `af583ec` (squash of task/1G; main CI `46230671485` green in 11 m 44 s); sync-28 `b017213` | accepted/1G |

### 1G result (merged 2026-11-28)

Squash `af583ec` on `main` (37 files, +7,120/-219 including the 3,160-line report; tag `accepted/1G`; main CI `46230671485` green), then sync-28 `b017213`. Laptop on `b017213` (2026-11-29): `pnpm verify` green, 208 tests (204 passed, 4 ignored), clean status. Mac working tree clean.
**Rounds:** 3 (round 1 FIX small, round 2 FIX, round 3 ACCEPT). The owner's manual checks found five defects (O1 to O5); they were fixed inside 1G as round 3 (D37): Remove of 62,874 files under 2 s (was 10+ minutes), counts agree on card and dialog, a never-scanned folder shows no label, automatic scans are told apart by their time, the "Checking..." label.
**Resolved 2026-11-29:** the "owner clarification 2026-11-28" in the report was real. Antigravity asked the owner a question about R4: my task text asked for exactly four indexes *and* a guard over every foreign key, but `library_roots.volume_id` has a foreign key and no index, so the two conflicted. He chose the recommended option (guard only for cascading keys, `volume_id` exempt). The conflict was mine, and the agent honoured a stop condition by asking. He did not fully understand the question; see the standing rule on agent questions. Also confirmed by the owner: the 5d step 6 cleanup was done; the modified `docs/STATUS.md` and untracked `reports/REVIEW-1G.md` in the Mac tree were his own copies of my documents; he does not remember what the 5b checks showed (closed, no action).
**Not proven, not blocking:** the raw event of O2 (probe saw zero events twice); the cause of the slow first check (risk 71); the first 5d wait was 38 s, not 60 s; no Remove stopwatch screenshot; no `date` outputs.
**Calibration:** folded into AGENT_PROFILE §4 (2026-11-29). Shrink trigger 1 fired (three rounds). Next task: at most two themes, about 6,000 lines.

## Decisions (full text: spec §3.5 and the task files)

D1 Tauri 2 + Rust + React/TS. D2 libvips + ExifTool (ladder §3.3). D3 local embeddings first (runtime chosen 0B, parity 0B2). D4 IPC types: generator tried in 1B and failed its proof; hand-written DTOs + Zod. D5 EmbeddingGemma 2 is Apache 2.0. D6 weights downloaded on consent, never bundled. D7 English UI v1. D8 identifier `com.narayanwaraich.photosmanager`. D9 HEIC on both OSes in Phase 0. D10 libvips the only image engine. D11 own pinned HEVC-decode libvips. D12 CI hygiene. D13 public repo rules, private deps repo behind a read-only token. D14 pinned base images and tarballs. D15 RAW Tier 1 now, Tier 2 later (owner confirmed). D16 no-reply commit address. D17 agent boundaries. D18 macOS build on a manual runner workflow. D19 gate scripts: no early-exit pipe readers under `pipefail`. D20 macOS libvips: no GIF write, target macOS 15. D21 to D25 Rust embedding path (tokenizer crate, preprocessing, ORT 1.31.1 via `load-dynamic`, CPU provider, one ORT environment). D26 path model (native BLOB, NFC everywhere, platform guard). D27 schema corrections (cascades, root-folder row, folders marked `missing` never deleted). D28 start-up/IPC error policy, fixed message text. D29 roots and volumes (canonical roots, overlap, protected folders, whole non-system drives allowed, `BEGIN IMMEDIATE`). D30 scanning rules (nothing `missing` unless the walk completed, identity-only one-to-one moves, `.photoslibrary` skipped). D31 coding agent is Gemini 4 Hydrogen, effort High. D32 jobs and progress (one job kind, no resume, Channel progress). D33 offline roots (no row writes on offline/return, same-volume guard, `relocate_root`, `recorded` flag) **accepted with 1F**. D34 go big first. D35 watcher hints: events only set an in-memory mark; pure debouncer (2 s quiet, 30 s max); `auto_scan` setting default off; pure scheduler (60 s gap, one automatic scan at a time, 24 h reconcile); watcher failures never fail `add_root` (**Accepted with 1G; in force since the merge `af583ec`**). D36 BSL-1.0 (Boost) allowed for the crate `xxhash-rust` only, as a per-crate exception in `deny.toml` (**in force; owner decision 2026-11-27**). **D37 (Accepted, review round 3):** the five defects found in 1G's manual checks are fixed inside 1G as round 3, not in a new task (owner: "do what you think is right"). The squash commit says it also holds a catalogue migration and a count change. **D38 (Accepted, amended):** every `ON DELETE CASCADE` foreign key has an index whose leftmost column is the child column; `test_cascading_foreign_keys_have_leftmost_index` enforces it for all tables, present and future; a non-cascade foreign key needs none, and the test names `library_roots.volume_id` as the single allowed exception and fails on any other. **D39 (Accepted, owner concurs):** a root that has never completed a scan shows no "changes detected" and is never chosen by the automatic scheduler (the first scan is always the owner's Scan button; the watcher keeps running); the card and the Remove dialog count files, folders and assets not marked `missing`; removal deletes every row. **D40 (Accepted, owner request 2026-11-29; process, not in the spec):** every sync zip contains `docs/NEXT_STEPS.md` and the owner commits it with the other docs, so earlier versions stay in Git history.
Spec is v2.1.8 in `main` (sync-28: D33 Accepted, D34 to D39 added, §5.2 index note, §6.3 watching, change log). D40 is process-only and is not in the spec.

## Open risks (closed ones are in the archived STATUS)

- **1** Packaging libvips, ExifTool (Perl) and ONNX Runtime self-contained on both OSes: Phase 0 proved the packaged HEIC path; ONNX bundling and signing is Phase 4B.
- **3** Agent knowledge cutoff (March 2026): verify-before-use stays.
- **4** Windows is validated by CI plus the owner's manual pass at each platform-sensitive gate (spec §17.2).
- **6, 14, 43 to 46** Embedding cost and memory (about 24 h per 100k photos on the Mac, 52 to 68 h on the laptop), vision-encoder unload unproven, preview fidelity, no GPU path on Windows: all Phase 4B work.
- **13** Windows libvips binding is a single-maintainer git fork (revisit once own-build zips are stable).
- **16** Windows kill-on-timeout for ExifTool: **closed 2026-11-28** (test shown failing on the laptop when the kill lines are removed; passes with them).
- **17** HEVC patent pools and LGPL notices: legal check before any distribution (Phase 7).
- **22, 41** Own libvips builds float when rebuilt; the stored release asset and its SHA-256 are the real artifact.
- **26** Report reliability: pattern of plausible text where a command was not run. 1F: no invented output; 1G round 1: sandbox-only source paths, condensed loops, "Met" beside unrun manual checks; 1G rounds 2 and 3: no invented output. The one statement I could not trace in round 3 ("owner clarification 2026-11-28") was real: the owner had answered an Antigravity question (resolved 2026-11-29). Rule going forward: the report quotes agent questions and the owner's answers verbatim.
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
- **65** Node `DEP0190` warning in `scripts/verify.mjs`: **closed 2026-11-29** (merged in 1G; the laptop's `pnpm verify` log of `main` shows no warning).
- **66 (low watch)** The Mac "Research Project" root once showed "16326 changed" on a rescan; two back-to-back scans on 2026-11-27 showed 0 changed. Cause of the earlier number unexplained.
- **67 (low)** `wait_after_stdout_close_is_inside_the_timeout` is `#[cfg(unix)]`: no Windows coverage of that behaviour (also why the two machines count 4 tests apart: 212 and 208).
- **68** Missing foreign-key indexes made root removal quadratic: **closed 2026-11-28 with the merge** (migration 5, guard test D38, scale test 55.8 s to 0.26 s, owner's Remove under 2 s on 62,874 files on the Mac). The Windows check at 60,000 files is step W10 of the Windows pass. Still to check when they are written: any other bulk delete or update by parent (scan marking of folders, Phase 5 operations).
- **69 (watch)** Never-scanned roots got "changes detected": **fixed by R1** (no label, never auto-scanned). The raw filesystem event that fired in round 2 was never seen (probe: 0 events, twice); classification unchanged on purpose.
- **70** Counts included `missing` rows: **closed 2026-11-28 with the merge** (R3).
- **71 (parked to Phase 7)** "Not reachable" at start was an unknown check (2 s timeout): the label is now "Checking..." (R6). Why the first check is slow is unknown; the slow-stage log never printed. Hypothesis: `React.StrictMode` starts two checks in development and the in-flight guard answers the second `Unknown` until the next 5 s poll. If so it is a development artefact; look at a packaged build in Phase 7. No owner action now; step W1 of the Windows pass records whether "Checking..." shows at start on the laptop.
- **72 (low)** Remove has no cancel and no timeout; acceptable now that removal takes well under a second; revisit with a general cancel design for long jobs.
- **73 (new, low)** A root whose availability check keeps returning `Unknown` shows "Checking…" with Scan disabled and no way out. Design with the Phase 2 UI or network-share support (risk 53).
- **74 (new, watch)** Windows: the folder watcher keeps the watched folder open. Whether Windows still lets you rename or delete a watched root, and whether the card then says "Not available", is untested; step W7 of the Windows pass checks it.

## Pending owner items

- Commit sync-29 (NEXT_STEPS Part A: STATUS, AGENT_PROFILE, ORCHESTRATION, NEXT_STEPS, lesson 16), then run the Windows manual pass on the laptop (NEXT_STEPS Part B, about 60 to 75 minutes, can be split) and bring the answer sheet.
- Next session ("Windows manual pass review"): I write `reports/WINDOWS-1.md` from the answers, decide the Phase 1 gate (two roots scanned; restart mid-scan leaves no wrong "missing"; Windows manual pass), fold the verified steps into `docs/windows-validation.md`, and write the first Phase 2 task (thumbnails, grid, viewer; libvips error buffer, risk 52): at most two themes, about 6,000 lines (shrink trigger 1).

## Recent log

- 2026-11-26 — Review of 1F: ACCEPT in round 1. D34 (go big) recorded; TASK-1G written with three themes; AGENT_PROFILE §6; lesson 15.
- 2026-11-27 — Owner's 1F offline manual check passed on Mac and laptop. sync-27 committed (`4d067b5`); 1F squash-merged (`52a615e`, tag `accepted/1F`, main CI green). The agent finished 1G (`f034d23`) and stopped at the cargo-deny BSL-1.0 failure, as the task required. Review of 1G round 1: FIX (small). Project shrunk to seven docs ("yes, shrink").
- 2026-11-27/28 — Round 2 came back: `deny.toml` exception `eab2e4e`, report `85be172`, CI `46034567663` green. Owner evidence: Windows kill test fails without the kill lines; 30/30 loops on both machines; Research Project double scan 0 changed; Check A normal. Check B and a Remove of the 62k-file root exposed five defects (O1 to O5). Review of 1G round 2: FIX (round 3), D37 to D39 proposed.
- 2026-11-28 — Round 3 came back (`7647552`, CI `46144882039` green). Owner evidence: Mac and laptop verify green, 30/30 loops on both, Remove of 62,874 files under 2 s, counts agree, never-scanned folder shows no label, automatic scans told apart by time. Review of 1G round 3: **ACCEPT**. D37 stands, D38 amended, D39 accepted (owner concurs). Risks 65, 68, 70 close with the merge; 71 and 73 open as watch items.
- 2026-11-28 — Owner squash-merged `task/1G` (`af583ec`, tag `accepted/1G`); main CI `46230671485` green; sync-28 committed (`b017213`); laptop `pnpm verify` on main green (208 tests, 204 passed, 4 ignored).
- 2026-11-29 — Owner's answers: the "owner clarification" was his answer to an Antigravity question; 5d step 6 done; the Mac-tree documents were his own copies. Request: `NEXT_STEPS.md` in every sync zip, committed (D40). Windows manual pass written (NEXT_STEPS Part B); AGENT_PROFILE §4 holds the 1G result; lesson 16.
