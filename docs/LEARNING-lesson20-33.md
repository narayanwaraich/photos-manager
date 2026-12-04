# Lesson 20 (cancellation): a "stop" needs someone to send it

Written 2026-12-04, from the one finding of round 3 that is not closed. Nothing here changes any file and there is nothing to run.

## What happened

When you drag the scrollbar through a huge folder, the grid throws away the tiles you scrolled past. Round 3 added code that says: "if nobody is waiting for this thumbnail any more, do not make it". The agent's test proves the code works. But in the real app the code never runs, because **nobody ever tells the Rust side that the tile was thrown away**.

## The idea

In async Rust there is no "cancel" button. A piece of work is cancelled in exactly one way: **its future is dropped** (the value that represents the unfinished work is thrown away). Our code watches for that: when the last waiter is dropped, the queued generation stops.

That only helps if something drops the waiter. Look at how the `asset-thumb` request is handled: the app does `spawn(async move { ... })`. A spawned task is **detached**: it lives on its own, and it is dropped only when it finishes. The WebView (the browser part of the app) does cancel its image request when you scroll away, but the Rust side is never told. I read the code of `wry`, the crate that connects Tauri to the WebView: on the Mac it forgets its own record of the request, on Windows there is no callback at all. So the Rust task waits its turn and makes a thumbnail nobody will see.

The test aborted the task by hand (`handle.abort()`). The app has no hand to do that.

## The rule

Whenever a fix says "stop doing X when Y happens", ask three questions: **who notices Y? who sends the stop? how do I know the message can arrive?** If the answer to the third is "I assumed", read the code of the layer that would send it before you write the fix. (Same family as lesson 19: a flag needs someone to tell it the reason has gone.)

## What happens next

Round 3 is accepted anyway, because the cost is speed, not correctness. In 2B the real fix will not wait for a cancel that cannot come: serve the **newest** request first (so the tile you stopped on is not behind hundreds of old ones), and let the grid tell the backend which tiles are visible right now.
