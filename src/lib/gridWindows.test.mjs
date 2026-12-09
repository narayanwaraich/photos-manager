import assert from "node:assert/strict";
import test from "node:test";
import { isStale, windowsForRange, windowsToKeep } from "./gridWindows.ts";

test("windows_for_range_at_top", () => {
  assert.deepEqual(
    windowsForRange({ firstIndex: 0, lastIndex: 49, total: 1000, windowSize: 200 }),
    [0],
  );
  assert.deepEqual(
    windowsForRange({ firstIndex: 0, lastIndex: 250, total: 1000, windowSize: 200 }),
    [0, 1],
  );
});

test("windows_for_range_at_end_clamped_to_total", () => {
  assert.deepEqual(
    windowsForRange({ firstIndex: 950, lastIndex: 1200, total: 1000, windowSize: 200 }),
    [4],
  );
  assert.deepEqual(
    windowsForRange({ firstIndex: 790, lastIndex: 1200, total: 1000, windowSize: 200 }),
    [3, 4],
  );
  assert.deepEqual(
    windowsForRange({ firstIndex: 1050, lastIndex: 1200, total: 1000, windowSize: 200 }),
    [],
  );
});

test("windows_to_keep_keeps_nearest", () => {
  const kept = windowsToKeep({
    loadedWindowIds: [0, 5, 19, 20, 21, 99, 100],
    viewportCenterWindow: 20,
    maxWindows: 3,
  });
  assert.deepEqual(kept, [19, 20, 21]);

  // Verify 40-window memory cap keeps nearest 40 out of 60 loaded windows
  const sixty = Array.from({ length: 60 }, (_, i) => i);
  const kept40 = windowsToKeep({
    loadedWindowIds: sixty,
    viewportCenterWindow: 50,
    maxWindows: 40,
  });
  assert.equal(kept40.length, 40);
  assert.ok(kept40.includes(50));
  assert.ok(!kept40.includes(0));
});

test("stale_generation_is_discarded", () => {
  assert.equal(isStale(1, 2), true);
  assert.equal(isStale(2, 2), false);
});

test("zero_total", () => {
  assert.deepEqual(
    windowsForRange({ firstIndex: 0, lastIndex: 50, total: 0, windowSize: 200 }),
    [],
  );
});
