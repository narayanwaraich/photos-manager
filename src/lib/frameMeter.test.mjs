import assert from "node:assert/strict";
import test from "node:test";
import { summariseFrames } from "./frameMeter.ts";

test("steady_60fps", () => {
  const step = 1000 / 60;
  const timestamps = Array.from({ length: 61 }, (_, i) => i * step);
  const summary = summariseFrames(timestamps);
  assert.equal(summary.sampleCount, 61);
  assert.ok(Math.abs(summary.avgFps - 60) < 0.01, `expected ~60 fps, got ${summary.avgFps}`);
  assert.ok(summary.worstFrameMs < 17, `expected worst < 17ms, got ${summary.worstFrameMs}`);
  assert.equal(summary.longFrames, 0);
});

test("one_long_frame_is_counted", () => {
  const timestamps = [0, 16.6, 33.2, 65.2, 81.8];
  const summary = summariseFrames(timestamps);
  assert.equal(summary.sampleCount, 5);
  assert.equal(summary.longFrames, 1);
  assert.ok(Math.abs(summary.worstFrameMs - 32.0) < 0.01);
});

test("empty_and_single_sample", () => {
  assert.deepEqual(summariseFrames([]), {
    sampleCount: 0,
    avgFps: 0,
    worstFrameMs: 0,
    longFrames: 0,
  });
  assert.deepEqual(summariseFrames([100]), {
    sampleCount: 1,
    avgFps: 0,
    worstFrameMs: 0,
    longFrames: 0,
  });
});
