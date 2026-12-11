import test from "node:test";
import assert from "node:assert/strict";
import { backgroundStatusText } from "./backgroundText.ts";

test("idle_and_complete", () => {
  assert.equal(
    backgroundStatusText({
      enabled: true,
      running: "none",
      metadata: { done: 500, total: 500 },
    }),
    "All photo details are ready",
  );
});

test("running_shows_counts_with_separators", () => {
  assert.equal(
    backgroundStatusText({
      enabled: true,
      running: "metadata",
      metadata: { done: 12300, total: 62874 },
    }),
    "Photo details: 12,300 of 62,874 ready",
  );
});

test("paused_when_disabled", () => {
  assert.equal(
    backgroundStatusText({
      enabled: false,
      running: "none",
      metadata: { done: 100, total: 500 },
    }),
    "Paused (background work is off)",
  );
});

test("waiting_for_scan", () => {
  assert.equal(
    backgroundStatusText(
      {
        enabled: true,
        running: "none",
        metadata: { done: 0, total: 100 },
      },
      true,
    ),
    "Waiting for the scan to finish",
  );
});

test("exiftool_unavailable_offers_try_again", () => {
  assert.equal(
    backgroundStatusText({
      enabled: true,
      running: "none",
      metadata: { done: 0, total: 100 },
      lastErrorCode: "exiftool_unavailable",
    }),
    "Photo details could not be read (ExifTool is not available). Try again",
  );
});

test("zero_total", () => {
  assert.equal(
    backgroundStatusText({
      enabled: true,
      running: "none",
      metadata: { done: 0, total: 0 },
    }),
    "No photos scanned yet.",
  );
});
