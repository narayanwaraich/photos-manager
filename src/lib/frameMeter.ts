export interface FrameSummary {
  sampleCount: number;
  avgFps: number;
  worstFrameMs: number;
  longFrames: number;
}

/**
 * Summarises a sequence of `requestAnimationFrame` timestamps (in ms) from a scroll burst.
 * Counts frames whose interval exceeds 20 ms (`> 20 ms`, i.e., missed a 60 Hz frame budget).
 */
export function summariseFrames(timestamps: ReadonlyArray<number>): FrameSummary {
  if (timestamps.length < 2) {
    return {
      sampleCount: timestamps.length,
      avgFps: 0,
      worstFrameMs: 0,
      longFrames: 0,
    };
  }

  let totalMs = 0;
  let worstFrameMs = 0;
  let longFrames = 0;
  let validIntervals = 0;

  for (let i = 1; i < timestamps.length; i += 1) {
    const dt = timestamps[i] - timestamps[i - 1];
    if (!Number.isFinite(dt) || dt < 0) {
      continue;
    }
    validIntervals += 1;
    totalMs += dt;
    if (dt > worstFrameMs) {
      worstFrameMs = dt;
    }
    if (dt > 20) {
      longFrames += 1;
    }
  }

  const avgFps = totalMs > 0 && validIntervals > 0 ? (validIntervals * 1000) / totalMs : 0;

  return {
    sampleCount: timestamps.length,
    avgFps,
    worstFrameMs,
    longFrames,
  };
}
