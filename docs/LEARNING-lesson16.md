# Lesson 16 (Git): every commit is a snapshot, so an old version is never lost

Written 2026-11-29, after you asked to be able to look back at older versions of `NEXT_STEPS.md`. One idea, three commands, all on your own repo. Nothing here changes any file.

## The idea

When you run `git commit`, Git does not store "what changed". It stores a **snapshot of every tracked file** at that moment, and gives it an id (the short code such as `b017213`). Every later commit points back to the one before it. So a file that is committed many times has many saved versions, and you can open any of them.

React comparison: it is like having every earlier version of a component still on disk, each one labelled, without keeping copies called `Card_old2_final.tsx`.

This is why `NEXT_STEPS.md` now goes into the sync zip and into a commit. Before, each session overwrote the file in the Project and the old text was gone. From sync-29 on, each version has a commit.

## Try it (Mac, 2 minutes)

```bash
cd ~/Desktop/Projects/photos-manager
git log --oneline -- docs/STATUS.md
```

This lists only the commits that changed `docs/STATUS.md`, newest first. The `--` means "everything after this is a file path".

```bash
git show 4d067b5:docs/STATUS.md | head -5
```

`git show <commit>:<path>` prints that file as it was in that commit. `4d067b5` is the sync-27 commit, so you see the first five lines of the old, long STATUS. Nothing on disk changes: Git only prints it.

```bash
git diff 4d067b5 b017213 --stat -- docs/STATUS.md
```

This says how many lines of `docs/STATUS.md` changed between sync-27 and sync-28 (the compact rewrite).

After you commit sync-29, the same works for the file you care about:

```bash
git log --oneline -- docs/NEXT_STEPS.md
git show <an id from the list>:docs/NEXT_STEPS.md | less
```

(`less` lets you scroll; press `q` to leave.)

## The habit

If you want to be able to look back at something, commit it. A file that was never committed has no history, and Git cannot bring it back.

Safe to remember: `git show` and `git log` only read. They cannot break anything. `git checkout <id>` on a whole repo is different (it moves your working folder to an old state), so for "I just want to look at the old file" use `git show`.
