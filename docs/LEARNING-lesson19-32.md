# Lesson 19 (state that expires): remember why something failed, and forget it when the reason is gone

Written 2026-12-02, from the red tile that stayed red in your laptop screenshot `c53`. Nothing here changes any file and there is nothing to run.

## What happened

You pulled the stick, tiles said "Not available while the folder is offline", you plugged it back, and almost everything loaded again. One tile stayed red: "Cannot be displayed". It had failed in the seconds before the app noticed the stick was gone, so the app wrote down "this tile failed" without writing down *why*. When the stick came back, the app only knew how to forget failures that had happened *while it already knew the folder was offline*. This one did not fit, so it stayed.

## The idea

A note that says "this failed" is only useful together with **the reason** and a way to notice **the reason has gone**. Two kinds of failure look the same on screen and are not the same:

- the photo is damaged (the reason never goes away; remember it);
- the stick was pulled, the drive was asleep, the decoder was missing (the reason goes away by itself; forget it as soon as it does).

The app stored `availableAtFailure` (what it believed about the folder at that moment), which was a good start, but it never learned that the belief changed, because the list on screen is a photograph taken when it was fetched. A photograph does not update itself. So the fix has two halves: keep the reason, and make sure the news that the reason is gone reaches the place that holds the note.

## The same mistake in a bigger place

The app also stores `error` next to a photo in the database when decoding fails, and never tries again until the file itself changes. If the real reason was "my libvips on this laptop has no HEVC key" or "the drive vanished while reading", the photo is fine and the note is wrong, and it stays wrong forever. Round 3 fixes both: check again before writing `error` (is the file still there? is the folder still there?), and write down which decoder made the verdict, so a better decoder clears the notes once.

## A rule you can use in any app

Whenever you store a "this failed" flag, ask two questions: **what would make it true again?** and **who will tell the flag?** If nobody can answer the second one, the flag will outlive its reason.
