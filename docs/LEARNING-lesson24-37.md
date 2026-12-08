# Lesson 24: kill a guess with a measurement

**Read after Part A of NEXT_STEPS-37 (about 7 minutes, nothing to run).**

## Last time I gave you an explanation. Half of it was wrong.

Lesson 23 said the laptop was slow because it was busy: disk at 98 to 99 percent, memory at 90 percent. You ran it again on a quiet machine, and here are the counts at 100,000 photos:

| | Busy (lesson 23) | Quiet, run 1 / 2 / 3 |
|---|---|---|
| count all photos | 1,196 ms | 1,104 / 1,241 / 1,199 ms |
| window from photo 50,000 | 2,102 ms | 1,528 / 1,713 / 1,656 ms |

The quiet machine is a little faster on the deep window and the same on the count. **The busy-machine explanation is dead.** It sounded right, and nothing in lesson 23 was a lie, because I called it a guess. But a guess that sounds right is the most dangerous kind: the only thing that separated it from a fact was one more run.

## What "6.2 percent CPU" means

Your Task Manager screenshot shows the benchmark program at 6.2 percent CPU. That looks like "barely working". It is not. Your Ryzen 7 5700U has 8 cores and 16 threads, and Task Manager shows a percentage of **all 16**. 100 divided by 16 is 6.25. So 6.2 percent is **one thread running flat out**. The same screenshot shows disk at 1 percent. So the program is not waiting for the disk or for memory. It is busy computing, on one core, for more than a second.

## Two ways to kill a guess

**A control.** Change one thing and keep everything else. The amendment added a **reverse run**: the same queries in the opposite order. We had guessed that the order of the loop made the deep window look cheap (the pages it needs happened to be in memory from the run before). On the Mac the reverse run gave 272 ms for the deepest window and 22.9 ms for the middle one, the same as going forward. **The loop-order guess is dead.**

**A variant.** Change the thing you suspect and see if the symptom moves. SQLite keeps recently used pages of the database in a page cache; the default is small (as far as I know, about 2 MB). The agent let the benchmark change that cache without touching the app. The Mac's slowest shape (the window from photo 99,800) fell from about 270 ms to about 42 ms with a bigger cache. A guess that has made a number move six times is no longer just a guess about the Mac. For the laptop it is still only a guess, and that is why the laptop must run the same five variants.

## Why one row costs 11 microseconds here and 0.28 there

The count in the plan the agent printed is: walk all the `assets` rows (`SCAN a`), and for each one look up its file (`SEARCH f USING INDEX sqlite_autoindex_files_1`) and its root. So 100,000 photos mean about 100,000 lookups.

My arithmetic: the laptop takes 1,104 ms, so 1,104,000 microseconds divided by 100,000 rows is about **11 microseconds per row**. The Mac takes 27.7 ms, which is **0.28 microseconds per row**. The Mac is **40 times** cheaper per row, and the two CPUs are not 40 times apart (my estimate: the laptop is 2 to 3 times slower). Something in each lookup costs far more on the laptop. My best guess: when the page is not in SQLite's small cache, SQLite asks Windows to read it (a system call), and on Windows that call costs much more than on macOS. Remember what that is: a guess that fits the numbers. The variants measure it.

## The Rust that makes the experiment safe

Open `src-tauri/src/bench/mod.rs`, line 18. This is the whole idea:

```rust
enum SqliteBenchVariant { Default, Cache64, Cache256, Mmap256, NoJoin }

impl SqliteBenchVariant {
    fn from_env() -> Self {
        match std::env::var("PM_BENCH_SQLITE").unwrap_or_default()
            .trim().to_ascii_lowercase().as_str()
        {
            "" | "default" => Self::Default,
            "cache64" => Self::Cache64,
            // ...
            other => panic!("Unsupported PM_BENCH_SQLITE={other:?}; ..."),
        }
    }
}
```

An `enum` is a type that can be exactly one of a fixed list of values; here it is the list of experiments. `match` must handle every case or the code does not compile: if someone adds a sixth variant and forgets to say what its settings are, Rust refuses to build. The `panic!` on an unknown word is allowed here because this file only exists in tests (`#[cfg(test)]` in `lib.rs`); in the app itself, the project rule is no `panic!`. The environment variable is the same `set PM_BENCH_SQLITE=cache64` you type in Command Prompt: `std::env::var` reads it.

Then the settings are given to every connection of the pool through `SqliteConnectOptions::pragma("cache_size", "-65536")`. A negative number means kilobytes (65,536 KB is 64 MB). **The app's own `init_pool` (`database/mod.rs`, line 224) is unchanged**: the experiment measures, and a later, tiny amendment changes the app only if the rule says so.

## The rule written before the numbers (D53)

If I wait for your numbers and then decide what "good enough" is, I will find a reason to like them. So the rule is in STATUS and the review now: under 600 ms in all four runs on the five shapes, the Mac no more than 10 percent slower, under 300 MB of extra memory. A rule you write after the result is a story. A rule you write before is a test.

## Questions to think about (no answers needed)

1. The folder-filtered count on the laptop (276 to 314 ms) is four times cheaper than the all-photos count (1,104 to 1,241 ms) on the same 100,000 rows. On the Mac they are about equal. What would you look at first?
2. If a bigger cache fixes the laptop, why not set it to 8 GB "to be safe"? (Think of your laptop's memory at 65 percent.)
3. Why is "it ran in the reverse order too" stronger evidence than "I ran it three times"?
