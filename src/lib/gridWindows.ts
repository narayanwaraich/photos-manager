export interface WindowsForRangeInput {
  firstIndex: number;
  lastIndex: number;
  total: number;
  windowSize?: number;
}

export interface WindowsToKeepInput {
  loadedWindowIds: ReadonlyArray<number>;
  viewportCenterWindow: number;
  maxWindows: number;
}

/**
 * Computes aligned window indices covering `[firstIndex, lastIndex]` clamped to `[0, total - 1]`.
 * Orders windows nearest to the range midpoint first so visible/center blocks load first.
 */
export function windowsForRange({
  firstIndex,
  lastIndex,
  total,
  windowSize = 200,
}: WindowsForRangeInput): number[] {
  const safeTotal = Number.isFinite(total) ? Math.max(0, Math.floor(total)) : 0;
  const safeSize = Number.isFinite(windowSize) && windowSize > 0 ? Math.floor(windowSize) : 200;
  if (safeTotal === 0 || !Number.isFinite(firstIndex) || !Number.isFinite(lastIndex)) {
    return [];
  }

  const start = Math.max(0, Math.floor(firstIndex));
  const end = Math.min(safeTotal - 1, Math.floor(lastIndex));
  if (end < start) {
    return [];
  }

  const firstWin = Math.floor(start / safeSize);
  const lastWin = Math.floor(end / safeSize);
  const centerWin = (firstWin + lastWin) / 2;

  const out: number[] = [];
  for (let w = firstWin; w <= lastWin; w += 1) {
    out.push(w);
  }
  out.sort((a, b) => {
    const da = Math.abs(a - centerWin);
    const db = Math.abs(b - centerWin);
    return da !== db ? da - db : a - b;
  });
  return out;
}

/**
 * Retains at most `maxWindows` loaded window IDs nearest to `viewportCenterWindow`,
 * evicting the farthest windows first. Returned IDs are sorted ascending.
 */
export function windowsToKeep({
  loadedWindowIds,
  viewportCenterWindow,
  maxWindows,
}: WindowsToKeepInput): number[] {
  const safeMax = Number.isFinite(maxWindows) ? Math.max(0, Math.floor(maxWindows)) : 0;
  if (safeMax === 0 || loadedWindowIds.length === 0) {
    return [];
  }

  const unique = Array.from(new Set(loadedWindowIds));
  if (unique.length <= safeMax) {
    unique.sort((a, b) => a - b);
    return unique;
  }

  const center = Number.isFinite(viewportCenterWindow) ? viewportCenterWindow : 0;
  unique.sort((a, b) => {
    const da = Math.abs(a - center);
    const db = Math.abs(b - center);
    return da !== db ? da - db : a - b;
  });
  return unique.slice(0, safeMax).sort((a, b) => a - b);
}

/**
 * Returns true when an async window/count response belongs to an older generation
 * than the active list generation and must be discarded.
 */
export function isStale(requestGeneration: number, currentGeneration: number): boolean {
  return requestGeneration !== currentGeneration;
}
