# Lesson 18 (capability checks): "it is installed" is not "it works"

Written 2026-12-01, from the red test on your laptop. Nothing here changes any file.

## What happened

The new test asked libvips: "can you load HEIC files?" (the loader is called `heifload`). On your laptop the answer was yes, so the test went on and asked it to open the sample HEIC photo. That failed. On GitHub's Windows machine the same test passed.

## The idea

A **loader** is a door. A **codec** is the key that opens a particular room behind it. HEIC is a container; inside it the pictures are usually stored with a video codec called HEVC. A libvips can have the HEIC door (it opens the container, it even reads AVIF pictures) and still have no HEVC key (it cannot unpack the pixels). So "is the door there?" and "does the key turn?" are two different questions, and only the second one tells you whether a photo will show.

The honest way to ask the second question is to try it on a tiny known file. That is called a **probe**. A test then has three outcomes, not two: it passes, it fails, or it says "skipped, because this machine cannot do X" in plain words. A skip is fine on a developer machine and not fine in CI, where the pinned libvips must be able to do X. That is what the setting `REQUIRE_HEIC=1` means: "here, a skip is a failure".

## Why it matters for your app

If the app is told "this photo cannot be decoded", it writes `error` next to the photo and stops trying (so a bad file does not keep eating time). If the real reason is "this copy of libvips has no HEVC key", the app has marked a perfectly good photo. Installing the right libvips later does not clear the mark, because nothing about the photo changed. This is decision D46: how should the app tell "bad photo" from "my tool cannot read this kind"?

## Try it (optional, 5 minutes, Command Prompt on the laptop, nothing is changed)

After NEXT_STEPS Part B you will have a file `windows\vips-facts-2A.txt`. Open it and look for the words `heif`, `de265` or `x265`. If `de265` is missing, that is the missing key.
