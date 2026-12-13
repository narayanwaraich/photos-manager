# Lesson 29: what "there is no reactor running" means

**The message.** Rust's async code does nothing by itself. A *runtime* (here Tokio) is the engine that runs async work and its timers. `tokio::spawn(...)` says "run this on the Tokio engine that is running right now", and panics if there is none on the current thread: "no reactor running".

**Where the engine is.** `#[tokio::test]` starts a Tokio engine for the test, so any test of async code has one. A Tauri app is different: its window lives in a native event loop on the main thread, and Tauri keeps its **own** engine in the background. The `setup` function runs on the main thread, before anything async has been entered, so a bare `tokio::spawn` there has no engine. `tauri::async_runtime::spawn(...)` says "run this on Tauri's own engine", which exists everywhere.

**Why the tests were green.** The test helper gives a test an engine for free. The bug lives exactly in the place where the engine is missing, so only starting the real app (or a test that deliberately has no engine, a plain `#[test]`) can see it. That is why the app's first launch is always the first manual check.

**What to remember.** Green tests prove the pieces work when the engine is there; only a launch proves the wiring puts them there.
