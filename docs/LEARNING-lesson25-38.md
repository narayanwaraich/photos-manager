# Lesson 25: a measurement is only as good as the thing it measures

**Read after Part A of NEXT_STEPS-38 (about 8 minutes, nothing to run).**

## First, a correction to lesson 24

Lesson 24 said one photo row costs 11 microseconds on your laptop and 0.28 on the Mac, "a factor of 40". **That was wrong, and the mistake is instructive.** The laptop's 1,104 ms came from the benchmark as it was before the amendment. The Mac's 27.7 ms came from the benchmark after the amendment. The two programs did not measure the same thing (see below). On the same version the numbers are 186 ms (laptop) and 27.7 ms (Mac): a factor of **6.7**, which is about what two different computers can differ by. The explanation I built on the factor of 40 ("Windows system calls are expensive") has lost its main support. I should have compared only runs of the same version, and I had even written that rule down one paragraph earlier.

## What changed inside the benchmark

Your laptop's variant runs came back with a strange picture: with SQLite's own settings, the shapes that took 1.2 s and 1.7 s last time now take 0.19 s and 0.15 s, and the shape that took 0.29 s now takes **3.6 s**. Nothing in the app changed. I read the benchmark's code and found why. Look at it in `src-tauri/src/bench/mod.rs`, in `run_list_pages_bench_for_size`:

```rust
let setup_pool = init_bench_pool(&db_path, SqliteBenchVariant::Default).await;
// ... insert 100,000 rows through setup_pool ...
tx.commit().await.expect("commit rows");
setup_pool.close().await;
// later: a NEW pool, opened on the same file
let plan_pool = init_bench_pool(&db_path, variant).await;
```

Before the amendment there was one pool: the benchmark wrote the rows and then measured through the **same** pool. SQLite keeps the pages it has just touched in a small memory (the page cache, about 2 MB by default). Right after writing 100,000 rows, the pool's cache held the last pages written, so queries that needed those pages were fast, and the others were slow. The new version writes, **closes the pool, and opens a new one**, like the app does when it starts: the cache is empty and the first queries pay for loading pages. Which queries are fast and which slow flipped. Both are "default SQLite". They are different experiments.

**The rule to keep:** before you trust a number, ask "what exactly was in memory when this ran?" A benchmark that measures through the pool that wrote the data measures a warm cache; an app that has just been started has a cold one; an app that has been running for an hour has something in between. A setting that makes **every** case fast (all of today's candidates did that: no shape above 0.43 s) is worth more than a setting that makes the case you happened to measure fast.

## Why a bigger cache or a memory map helps at all

Think of the database file as a long book and each query as someone who must read many pages. SQLite's page cache is the desk: a few pages at a time. With a small desk, a query that sweeps the whole book keeps swapping pages in and out. Three ways to fix it:

- **`cache_size`**: a bigger desk. The pages it holds belong to **one connection**. The app has a pool of 5 connections, so five desks.
- **`mmap_size`**: instead of a desk, the app asks Windows or macOS to show the file as if it were already in memory. The system's own file cache does the work and **shares** it with every connection, and gives the memory back when something else needs it.
- **Doing nothing**: the default, which is a very small desk.

You can see the choice in `init_bench_pool` (line 71 and after): `options = options.pragma("mmap_size", mmap_size);`. A `pragma` is a SQLite setting you can change per connection. `SqliteConnectOptions` collects the settings, and the pool applies them to **every** connection it opens. That is why amendment 37's test opens five connections at once and asks each one for `PRAGMA mmap_size`: a setting that only the first connection has would pass a test that checks one.

## A rule written first is still only half the job

D53 was written before the numbers: under 600 ms everywhere, the Mac not more than 10 percent slower, under 300 MB extra. Three candidates passed, so the rule did its job and kept me from choosing a number I liked. But the rule did **not** say what to do about something it had not thought of: on the laptop, the settings that rescue the 3.6 s shape make two other shapes a little **slower** than SQLite's defaults (13 to 21 percent for `mmap256`, up to 42 percent for `cache64`), and the one with the best numbers (`cache256`) can build up to five separate 256 MB caches, one per connection. A rule is a promise about what you looked at; it cannot cover what you did not think to look at. So after applying it as written I told you what it left out, and I left the decision with you (the veto in D54), instead of quietly changing the rule.

## Try it yourself (optional, 10 minutes, Mac)

In the repo, `grep -n "mmap_size" src-tauri/src/bench/mod.rs` and read the four hits. Then in Terminal: `sqlite3 :memory: "PRAGMA mmap_size; PRAGMA cache_size;"`. SQLite's own defaults are `0` and `-2000` (the SQLite documentation says so); the copy that ships with macOS may be built with other defaults, so what it prints is a small experiment in itself. A negative `cache_size` means kilobytes: -2000 is 2,000 KB, the "2 MB desk".
