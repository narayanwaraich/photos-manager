# REVIEW-3A (sync-43): the sync-42 verdict is withdrawn; round 3 is needed

**Verdict now: FIX (small), round 3 (amendment 43).** The sync-42 verdict "ACCEPT with findings" (`reports/REVIEW-3A-42.md`) is **withdrawn** for Part 0, A and B as a working app. What stays: the code and benchmark findings of that review (search shapes, probe numbers, batch size, tests present by name). What changes: nobody had started the app, and it does not start.

## Evidence
The owner started `pnpm tauri dev` on the Mac, branch `task/3A` at `171045b`, three times (once with `RUST_BACKTRACE=1`). Each time: `panicked at src/jobs/background.rs:607:9: there is no reactor running, must be called from the context of a Tokio 1.x runtime`, then `libc++abi: terminating due to uncaught foreign exception`. The window never opened.

## Cause (from source, not run)
`lib.rs:318` calls `background_coordinator.spawn_loop()` inside Tauri's `setup` closure. The backtrace frames show `tauri::app::setup` called from tao's `did_finish_launching`: the main thread's event loop, with no Tokio runtime entered. `spawn_loop` uses bare `tokio::spawn`. The other start-up spawns use `tauri::async_runtime::spawn` (`lib.rs`, `database/search.rs:267`, `watcher/manager.rs:414`), which carries its own runtime. One word is the fix.

## Why nothing caught it
- No test calls `spawn_loop` (grep: the definition and `lib.rs:318` only).
- `#[tokio::test]` always supplies a runtime, so a test of the same call would have passed.
- `pnpm verify` and CI do not start the app. The report does not say the app was ever started (I searched it for "tauri dev", "launch", "startup", "runtime", "spawn_loop": nothing about a start).
- **My review:** I read the pure scheduler function (`next_background_task`) and the `jobs/mod.rs` diff. I did not read `spawn_loop` or the `lib.rs` wiring, and session 1 listed `jobs/background.rs` logic as not read; session 2 did not carry that gap into the verdict. A verdict about "works in the app" needed that read or a start. The owner's manual check did its job: it found this in the first minute.

## What this means
- Theme A's background job, the status line, search and filters have **never been seen running**. Manual checks 2, 3 and 8 cannot start until the fix.
- Not known: whether anything fails after this line (a panic hides every later fault), and whether the laptop behaves the same (I expect it, since the cause does not depend on the OS).
- The merge, tag and TASK-3B wait.

## Calibration (AGENT_PROFILE §4)
Rounds so far: three. **Shrink trigger 1 fires on my reading** (three rounds; the defect is the agent's; the miss at review is mine and is recorded as mine, not subtracted). The owner may overrule. Real code defect: one (start-up wiring outside a runtime), found only by the owner's first launch. The task had no "the app starts" gate before review, and I did not add one: mine.

## Lesson 29 (rules for later task texts and reviews)
1. A task that adds start-up wiring lists each call made from `setup` with the runtime it runs in, and requires a test that runs the wiring from a plain thread (no `#[tokio::test]`).
2. A review of anything that changes start-up reads every call in `setup` itself, and the verdict says whether the app was started and by whom.
3. The owner's first launch of a branch comes before any other manual check, and is the first line of the checks.
4. `tokio::spawn` is never called from `setup` or another non-async place; use `tauri::async_runtime::spawn`.

## Amendment 43
`tasks/TASK-3A-amendment-43.md`: the one-line fix, an audit of `setup`, a plain-thread test with a mutation, an honest start-up statement, at most 60 lines. Risk 119 (no test starts the real `setup` path) goes to TASK-3B.
