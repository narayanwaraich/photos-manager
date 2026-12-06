export const MAX_WANTED_IDS = 600;

export interface IndexRange {
  firstIndex: number;
  lastIndex: number;
}

export type WantedItemLike = string | { assetId: string } | null | undefined;

export type WantedItemsSource =
  | readonly WantedItemLike[]
  | Record<number, WantedItemLike>
  | ReadonlyMap<number, WantedItemLike>;

export interface BuildWantedListInput {
  visibleRange: IndexRange;
  overscanRange: IndexRange;
  items: WantedItemsSource;
}

function readAssetId(items: WantedItemsSource, index: number): string | null {
  const entry = items instanceof Map ? items.get(index) : (items as Record<number, WantedItemLike>)[index];
  if (typeof entry === "string") {
    return entry.length > 0 ? entry : null;
  }
  if (entry && typeof entry === "object" && typeof entry.assetId === "string" && entry.assetId.length > 0) {
    return entry.assetId;
  }
  return null;
}

/**
 * Builds a priority-ordered list of up to 600 asset IDs for `set_wanted_thumbnails` (TASK-2B A2 i):
 * 1. Visible indices in reading order (`visibleRange.firstIndex ..= visibleRange.lastIndex`).
 * 2. Overscan indices outside `visibleRange`, nearest-first by distance from the visible edges.
 * Unloaded indices (`undefined` / `null`) are skipped without padding.
 */
export function buildWantedList({ visibleRange, overscanRange, items }: BuildWantedListInput): string[] {
  const result: string[] = [];
  const seen = new Set<string>();

  const pushIndex = (index: number) => {
    if (result.length >= MAX_WANTED_IDS || index < 0) {
      return;
    }
    const id = readAssetId(items, index);
    if (id !== null && !seen.has(id)) {
      seen.add(id);
      result.push(id);
    }
  };

  const visFirst = Number.isFinite(visibleRange.firstIndex) ? Math.max(0, Math.floor(visibleRange.firstIndex)) : 0;
  const visLast = Number.isFinite(visibleRange.lastIndex) ? Math.floor(visibleRange.lastIndex) : -1;
  const hasVisible = visLast >= visFirst;

  if (hasVisible) {
    for (let i = visFirst; i <= visLast && result.length < MAX_WANTED_IDS; i++) {
      pushIndex(i);
    }
  }

  const overFirst = Number.isFinite(overscanRange.firstIndex) ? Math.max(0, Math.floor(overscanRange.firstIndex)) : 0;
  const overLast = Number.isFinite(overscanRange.lastIndex) ? Math.floor(overscanRange.lastIndex) : -1;

  if (overLast < overFirst || result.length >= MAX_WANTED_IDS) {
    return result;
  }

  if (!hasVisible) {
    for (let i = overFirst; i <= overLast && result.length < MAX_WANTED_IDS; i++) {
      pushIndex(i);
    }
    return result;
  }

  const maxAboveDist = Math.max(0, visFirst - overFirst);
  const maxBelowDist = Math.max(0, overLast - visLast);
  const maxDist = Math.max(maxAboveDist, maxBelowDist);

  for (let d = 1; d <= maxDist && result.length < MAX_WANTED_IDS; d++) {
    const belowIdx = visLast + d;
    if (belowIdx <= overLast && belowIdx >= overFirst) {
      pushIndex(belowIdx);
    }
    const aboveIdx = visFirst - d;
    if (aboveIdx >= overFirst && aboveIdx <= overLast && result.length < MAX_WANTED_IDS) {
      pushIndex(aboveIdx);
    }
  }

  return result;
}
