# Lesson 28: why a release build ignores the ExifTool on your PATH, why a test can pass and still guard nothing, and why one more run is a better argument than a good guess

**Read while you do the manual checks (about 10 minutes; one optional one-minute experiment at the end, Mac only, nothing that touches your photos).** Every part comes from something that happened in the TASK-3A review.

## 1. Debug and release builds can behave differently on purpose

On the laptop, `pnpm verify` found ExifTool and the real-photo probe did not. Same machine, same window, same `PATH`. The difference: `pnpm verify` compiles the Rust tests as a **debug** build, the benchmark and the probe were run with `--release`.

In Rust you can write code that exists only in debug builds: `cfg!(debug_assertions)`. In JavaScript the nearest thing is `process.env.NODE_ENV !== "production"` or `import.meta.env.DEV` in Vite (the app already uses that for the frame meter). The app's ExifTool finder works like this:

1. Look for the ExifTool that is **bundled** next to the app (what a user of the packaged app has).
2. Only in a debug build, or when the variable `PHOTOS_DEV_ALLOW_SYSTEM_EXIFTOOL` is set, also look on the `PATH` and in places such as `/opt/homebrew/bin`.

The reason (risk 92, 2B): a release build that quietly uses whatever ExifTool the user happens to have installed is a build you cannot reason about. So a release run needs one extra line, `set PHOTOS_DEV_ALLOW_SYSTEM_EXIFTOOL=1`. The first command I gave you did not have it. That was my mistake: I wrote the command from the task, not from the finder's source. When the line was added, the same probe and the same benchmark worked. That is a **control**: one change, same everything else.

The failure also showed something good. The background job did not mark any photo `failed` when ExifTool was missing; it stopped with the code `exiftool_unavailable` and left every photo queued (decision D46: a problem with the environment is never blamed on a photo).

## 2. A test can be green and guard nothing

The review found one log line that printed ExifTool's error text (which can contain a file path). The agent fixed it and added a test. Look at what the test does, in React terms:

```js
const line = formatLog(3, 42);            // the test chooses the input
expect(line).not.toContain("SECRET");     // "SECRET" was never an input
```

It checks the helper function, but it never checks that the real code **calls** the helper. If someone changes the real call back to the old line, this test stays green. A test is worth something only if you can make it fail by breaking the thing it protects. That is what a **mutation demo** is: break the code on purpose, watch a test in the repo go red, undo the break. Here the demo was a `grep` typed by hand, which proves nothing about what the repo will catch next month. TASK-3B adds a three-line check that does fail (risk 117).

## 3. A flaky test is a clue, not an annoyance

One Windows CI job failed with `InvalidSavePointStatement` in an old scanner test, then passed when it was run again. The agent re-ran it, which is fair, but a re-run that turns green does not mean nothing happened. The report must say "first attempt failed with X, second passed". Nothing in the new code touches that part (the diff shows it), so it is probably an old, rare race: a database transaction that was dropped when a scan was cancelled and is then mistaken for a nested one. "Probably" is not "proved", so it is risk 116: next time a Windows job is red, we read the first red line before we press re-run.

## 4. Why batches pay: a cost you pay once per ExifTool start

The batch benchmark on the laptop printed 1.84, 15.5, 29.6, 43.3 and 55.1 files per second for 1, 10, 25, 50 and 100 files per ExifTool start. A straight line fits those five numbers well:

> time for one run ≈ 0.53 s (starting ExifTool, loading Perl) + 0.013 s per file

With one file per start, the 0.53 s dominates (about 2 files a second). With 100 per start, the start costs 5 ms per file. This is the same idea as sending one request with 100 ids instead of 100 requests. The fit is my arithmetic from five points, not a measurement of the start cost.

## 5. Why "the disk was cold" had to be tested, and what the test said

The probe read 294 real photos at 25.6 files per second on the laptop (the Mac read 301 at 198.6). A natural guess: the first read is slow because the disk cache is empty. That guess predicts the **second** run is faster. The second run was **slower** (15.4). So the guess is dead, and we do not know the cause yet. Candidates are the antivirus scanning each file when ExifTool opens it, the power mode, and the cost of starting a process on Windows. Task Manager shows the antivirus CPU while the probe runs; that is the cheap, read-only control in NEXT_STEPS-42 (Part C). Lesson 24's rule again: kill an explanation with a same-run comparison, not with how plausible it sounds.

## Try it yourself (optional, 1 minute, Mac Terminal; reads copies only)

```bash
find ~/Desktop/pm-photo-sample -type f -iname '*.jpg' | head -20 > /tmp/pm-list20.txt
wc -l /tmp/pm-list20.txt
time (while read -r f; do exiftool -s3 -DateTimeOriginal "$f" > /dev/null; done < /tmp/pm-list20.txt)
time (exiftool -s3 -DateTimeOriginal -@ /tmp/pm-list20.txt > /dev/null)
rm /tmp/pm-list20.txt
```

Expected: `wc -l` prints 20. The first `time` (twenty ExifTool starts) is several times slower than the second (one start, twenty files). If `wc -l` prints 0, your copies have another extension: tell me and I will change the filter.
