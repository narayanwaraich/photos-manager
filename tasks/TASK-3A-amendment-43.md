# TASK-3A amendment 43 (round 3 on `task/3A`): the app panics at start-up

**Branch:** `task/3A`, from `171045b`. **Effort:** high (owner reports it). **Size limit:** 60 changed lines in total, excluding the report. Do not start C1, C2 or D.

## What happened (owner's Mac, `pnpm tauri dev`, three runs, same result)
```
thread 'main' panicked at src/jobs/background.rs:607:9:
there is no reactor running, must be called from the context of a Tokio 1.x runtime
  5: <photos_manager_lib::jobs::background::BackgroundCoordinator>::spawn_loop   at ./src/jobs/background.rs:607:9
  6: photos_manager_lib::run::{closure#1}                                       at ./src/lib.rs:318:44
  8..10: tauri::app::setup ...
  17..18: tao ... AppState::launched / did_finish_launching
libc++abi: terminating due to uncaught foreign exception
```
The app never opens. Cause, from source (I read it, I did not run it): `lib.rs:318` calls `background_coordinator.spawn_loop()` inside Tauri's `setup` closure, which runs on the main thread inside the window event loop, where no Tokio runtime is entered. `spawn_loop` (`jobs/background.rs:606`) uses bare `tokio::spawn`. The other start-up spawns use `tauri::async_runtime::spawn` (`lib.rs` 181, 257, 293; `database/search.rs:267`; `watcher/manager.rs:414`). No test calls `spawn_loop` (`grep -rn spawn_loop src-tauri/src` shows only the definition and `lib.rs:318`), and `#[tokio::test]` always supplies a runtime, so no test could see this. Nothing in `reports/REPORT-3A.md` says the app was started.

## 1. Fix
In `spawn_loop`, use `tauri::async_runtime::spawn` (the call is made from `setup`, as the existing start-up spawns already do). One line. Do not change anything else in the loop.

## 2. Audit the `setup` closure
List every call made from the `setup` closure in `lib.rs` (and any function it calls synchronously) that needs a Tokio context: `tokio::spawn`, `tokio::time::*`, `Handle::current`, anything that creates a timer or `Notify` and uses it outside an `async` block. For each: file and line, "needs a runtime: yes/no", "how it gets one". Paste the grep you used, raw. Change a call only if it would panic the same way; say so for each change.

## 3. A test that can fail for this reason
A plain `#[test]` (not `#[tokio::test]`) that builds a `BackgroundCoordinator` (use `tauri::async_runtime::block_on` for the pool if you need async setup) and calls `spawn_loop()` from the test thread, which has no Tokio runtime. It must prove the loop actually started (wait for a state change with a bounded wait, not a fixed sleep; a `#[cfg(test)]` hook is allowed). Show the mutation: put `tokio::spawn` back, the test fails with the message "there is no reactor running"; revert; paste both outputs raw. Loop the test 30 times on the Mac.

## 4. Start-up proof
If your environment can start the app (a headless run counts), start it and say what you saw (the window or the first log lines) with the raw output. If it cannot, write "app not started by the agent" in the report. Do not claim a start-up you did not do. The owner will start it on both machines.

## 5. Report and gate
Append one section to `reports/REPORT-3A.md`: the three owner log lines above quoted, the audit table, the two test outputs, the grep, the commit ids from `git log`, `gh run list --branch task/3A --limit 12` raw with full ids. `pnpm verify` green, `git status --short` empty, CI green on both OSes, then stop.

## Stop conditions
A fix that needs more than 60 lines, a change outside `jobs/background.rs`, `lib.rs` (only for an audit hit), the test code and `reports/`, or a second start-up failure that is not the same panic: stop and report, do not guess.
