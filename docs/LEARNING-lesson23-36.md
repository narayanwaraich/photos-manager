# Lesson 23: a limit is only as good as the machine it was measured on

**Read after Part A of NEXT_STEPS-36 (5 minutes, nothing to run).**

## The numbers

Same query, same 100,000 photos, same code:

| | Mac M4 | Laptop (Ryzen 7 5700U, 8 GB) |
|---|---|---|
| count all photos | 103 ms | 1,196 ms |
| window starting at photo 50,000 | 138 ms | 2,102 ms |
| window starting at photo 99,800 | 47 ms | 271 ms |
| first 200 photos | 0.4 ms | 2.9 ms |

The Mac is about 8 to 15 times faster on the slow shapes and about 7 times on the fast one. The laptop answers the fast shape in 3 ms, so it is not "slow" in general; it is the shapes that **walk through many rows** that suffer.

## Why walking costs more than jumping

A database file is stored in pages. To count rows or to skip 50,000 rows, SQLite must read the pages that hold all those rows. If the pages are in memory (SQLite's page cache, or the operating system's file cache), that is fast. If they are not, each page is a trip to the disk. A first-page query touches a handful of pages. A count touches all of them.

So the real question is **where the pages are**. SQLite's default cache is small (about 2 MB). Your catalogue at 100,000 photos is much bigger than that, so SQLite leans on the operating system's cache. The Mac has 16 GB and a very fast disk, so the operating system keeps everything and a miss is cheap. The laptop has 8 GB, and in your screenshots memory was at 90 percent and the disk at 98 to 99 percent busy: the operating system had little room to keep the file, and every miss waited in a queue behind other work.

That also hints at why a window at 99,800 can be faster than one at 50,000: which pages happen to be in memory depends on what ran just before. This is a guess, not a proof; that is why the amendment measures instead of changing code on a hunch.

## What we do about it

Two settings of SQLite (`cache_size`: how many pages it keeps itself; `mmap_size`: let the file be read straight from memory) change where the pages live. We measure them, on both machines, and adopt one only if the laptop gets under the line and the Mac does not get worse. If nothing helps, the next ideas (a stored counter, a covering index) cost schema work, and that is a decision for you and me, not for the agent.

## The lesson for limits

In lesson 22 a limit needed a reason written beside it. Here is the second half: **a limit that gates a decision needs a number from every machine that decision affects, before the review, not at it.** The agent could not have known the laptop figure; I wrote the limit and did not ask for the measurement until the end. Next time the task says "run this on the laptop first and bring it with the report".

## Questions to think about (no answers needed)

1. Why would the first page stay fast even when the cache is cold?
2. If the catalogue had 1,000,000 photos, which of the four operations in the table would you worry about first?
3. What would you give up with a stored counter?
