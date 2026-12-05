# Lesson 22 (database paging): why jumping costs more than walking, and why a limit needs a reason

Written 2026-12-05, from the one number that stopped the agent. Nothing here changes any file and there is nothing to run.

## The numbers

At 100,000 photos on your Mac, one 200-photo page cost:

| What the grid asked for | Time |
|---|---|
| the first page | 0.4 ms |
| the page "after this photo", 50,000 photos deep (keyset) | 1.0 ms |
| the page "starting at number 50,000" (offset) | 137.8 ms |
| how many photos in total (count) | 103.1 ms |

The same 200 photos, 100 times slower, depending only on **how the question is asked**.

## Why

You know `array.slice(50000, 50200)`: instant, because an array knows where item 50,000 lives. A database list that has to skip things is not an array. "Photos newest first, skipping the 50,000 that are not shown, and skipping the ones marked missing" means the database walks the index from the top, and for every photo it passes it checks the photo's status in three tables. Only then can it say "this is number 50,000". More skipped photos means more checking. A keyset page says "start right after *this* photo" (the database jumps straight to it using the index), so nothing is skipped. A **count** is the same walk without a stopping point: it has to look at everyone.

So the two ways to ask are a trade: **keyset** is cheap but can only go forward from a place it knows; **offset** can jump anywhere but pays for the distance. A scrollbar that must land on "the middle" needs the jump, so we pay for it, once per jump, behind grey placeholder tiles.

## The rule: a limit needs a reason

I wrote "stop if this takes more than 100 ms" into the task. The agent stopped, correctly, and asked. When I looked for *why* 100, I had no reason: I had picked a round number. The number that matters is what a person feels. A grey tile that turns into a photo in a third of a second is not felt as waiting; one that takes two seconds is. So the new limit is 300 ms, and it comes with its reason ("below what you notice"), so that next time someone can tell whether a figure over it matters.

The habit: **whenever you write a limit, a threshold or a timeout, write next to it what it protects and who measured it.** If the answer is "nobody, it looked round", it is a guess, and a guess is allowed, but it should be labelled one. (Same family as lesson 20: a rule that says "stop when X" needs someone who knows X is real.)

## A second small lesson from the same report

The benchmark made test photos of 4000x3000 pixels that were 18 MB each. Real phone photos of that size are a few MB. The numbers measured were true for the test files and misleading for your photos. **Before you trust a measurement, compare its input with the thing it stands for.** The agent kept to my floor ("at least 1.5 MB"); I had only written a floor, never a ceiling. The next run uses files of 2 to 6 MB.

## What happens next

The agent carries on with the thumbnail queue, the cache size cap, the folder tree and RAW previews. Before that, you check the new grid yourself on 10,000 and 100,000 generated photos on both machines (NEXT_STEPS-35 Parts B and C): the tests prove the pieces; only you can say whether dragging the scrollbar feels right.
