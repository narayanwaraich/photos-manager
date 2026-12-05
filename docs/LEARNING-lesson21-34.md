# Lesson 21 (paging): a scrollbar is a promise about the total

Written 2026-12-04, from a gap I found while reading the grid to write TASK-2B. Nothing here changes any file and there is nothing to run.

## What happens today

The grid you have now asks the database for 200 photos, then 200 more when you scroll near the end of what it has, and so on. It only ever knows **how many it has loaded**. The scrollbar is sized from that number. So in a folder of 100,000 photos:

- the scrollbar starts out as if the folder had 200 photos, and its thumb shrinks every time a new page arrives;
- you cannot drag the thumb to the middle, because the middle does not exist yet;
- "press End" would load page after page, one at a time, until it got there.

With 62,874 photos you did not notice much, because pages are fast. At 100,000 it is the difference between a grid and a list that keeps growing.

## The idea

A scrollbar makes a promise: "the whole thing is this long, and where you drop the thumb is where you will land". To keep it, the grid needs two things the old version did not have:

1. **The total**, asked for once (a cheap `COUNT`): `count_assets`.
2. **A way to jump**: ask for "200 photos starting at number 50,000" (an *offset window*), not "200 photos after this one".

The old way is called **keyset paging** (the cursor says "after this photo"). It is excellent for walking forward and it never skips or repeats a photo when new ones arrive, but it cannot jump. The new way is **offset paging**; it can jump, but it assumes the list does not change underneath it. Both stay in the app: the grid uses windows, and later the timeline and search use the cursor.

Rows that are not loaded yet are drawn as grey placeholder tiles and make **no** image requests. The grid loads only the windows around what you can see, throws away the ones far away (at most 40 windows are kept), and **ignores an answer that arrives for an older list** (for example when a scan finished meanwhile): that is the `generation` counter in the task.

## The rule

Whenever a control shows a position (a scrollbar, a progress bar, "page 3 of 9"), ask: **what is the whole, who knows it, and what happens when it changes?** If the answer to the first is "we find out as we go", the control is making a promise it cannot keep. (Same family as lessons 19 and 20: a thing that depends on information needs someone who has it and someone who sends it.)

## What happens next

TASK-2B, commit A1, adds the total, the windows and the placeholder rows, plus a small meter (only in `pnpm tauri dev`) that shows frames per second while you scroll, so that "60 fps at 100,000 photos" is a number you read, not a claim.
