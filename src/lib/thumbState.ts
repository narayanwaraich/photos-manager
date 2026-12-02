export interface ThumbItemState {
  assetId: string;
  version: number;
  available: boolean;
}

export interface RootAvailabilitySource {
  id: string;
  status: string;
}

export interface RootItemLike {
  rootId: string;
  available: boolean;
}

export function buildRootAvailabilityMap(
  roots: ReadonlyArray<RootAvailabilitySource>,
): Record<string, boolean> {
  const map: Record<string, boolean> = {};
  for (const root of roots) {
    map[root.id] = root.status === "Active";
  }
  return map;
}

/**
 * Updates `item.available` from live root availability without replacing the array
 * reference when nothing changed (preserving loaded items and scroll position).
 */
export function applyRootAvailability<T extends RootItemLike>(
  items: T[],
  availabilityByRoot: Readonly<Record<string, boolean>>,
): T[] {
  let changed = false;
  const next = items.map((item) => {
    if (!Object.prototype.hasOwnProperty.call(availabilityByRoot, item.rootId)) {
      return item;
    }
    const nextAvailable = availabilityByRoot[item.rootId];
    if (item.available === nextAvailable) {
      return item;
    }
    changed = true;
    return { ...item, available: nextAvailable };
  });
  return changed ? next : items;
}

export interface FailedThumbRecord {
  availableAtFailure: boolean;
}

export type FailedThumbMap = Record<string, FailedThumbRecord>;

export interface ViewerPreviewFailure {
  assetId: string;
  version: number;
  availableAtFailure: boolean;
}

export function thumbStateKey(assetId: string, version: number): string {
  return `${assetId}:${version}`;
}

export function recordTileFailure(
  failed: FailedThumbMap,
  item: ThumbItemState,
): FailedThumbMap {
  const key = thumbStateKey(item.assetId, item.version);
  const existing = failed[key];
  if (existing && existing.availableAtFailure === item.available) {
    return failed;
  }
  return {
    ...failed,
    [key]: { availableAtFailure: item.available },
  };
}

export function clearTileFailure(
  failed: FailedThumbMap,
  item: ThumbItemState,
): FailedThumbMap {
  const key = thumbStateKey(item.assetId, item.version);
  if (!Object.prototype.hasOwnProperty.call(failed, key)) {
    return failed;
  }
  const next: FailedThumbMap = { ...failed };
  delete next[key];
  return next;
}

/**
 * Reconciles failed tile flags against the current items and visible window:
 * (a) clears a tile's failure when its root transitions from offline (`false`) to `available` (`true`);
 * (b) transitions failures recorded right before a poll notices offline (`true` -> `false`) so
 *     subsequent recovery to `true` clears them;
 * (c) clears failures for tiles outside the visible window so scrolling back tries them once more.
 */
export function reconcileTileFailures(
  failed: FailedThumbMap,
  items: ReadonlyArray<ThumbItemState>,
  firstVisibleIndex: number,
  lastVisibleIndex: number,
): FailedThumbMap {
  const existingKeys = Object.keys(failed);
  if (existingKeys.length === 0) {
    return failed;
  }

  const windowed = new Map<string, ThumbItemState>();
  if (items.length > 0 && lastVisibleIndex >= firstVisibleIndex) {
    const start = Math.max(0, firstVisibleIndex);
    const end = Math.min(items.length - 1, lastVisibleIndex);
    for (let i = start; i <= end; i += 1) {
      const item = items[i];
      windowed.set(thumbStateKey(item.assetId, item.version), item);
    }
  }

  const next: FailedThumbMap = {};
  let changed = false;
  for (const key of existingKeys) {
    const entry = failed[key];
    const current = windowed.get(key);
    if (!current) {
      changed = true;
      continue;
    }
    if (!entry.availableAtFailure && current.available) {
      changed = true;
      continue;
    }
    if (entry.availableAtFailure && !current.available) {
      next[key] = { availableAtFailure: false };
      changed = true;
      continue;
    }
    next[key] = entry;
  }

  return changed ? next : failed;
}

export function isTileFailed(
  failed: FailedThumbMap,
  item: ThumbItemState,
): boolean {
  const entry = failed[thumbStateKey(item.assetId, item.version)];
  if (!entry) {
    return false;
  }
  if (!entry.availableAtFailure && item.available) {
    return false;
  }
  return true;
}

export function recordViewerPreviewFailure(
  item: ThumbItemState,
): ViewerPreviewFailure {
  return {
    assetId: item.assetId,
    version: item.version,
    availableAtFailure: item.available,
  };
}

/**
 * Reconciles the viewer's preview failure flag: clears on close (`null`),
 * asset/version change, or root recovery from offline (`false`) to `available` (`true`).
 */
export function reconcileViewerPreviewFailure(
  failure: ViewerPreviewFailure | null,
  currentItem: ThumbItemState | null,
): ViewerPreviewFailure | null {
  if (!failure || !currentItem) {
    return null;
  }
  if (
    failure.assetId !== currentItem.assetId ||
    failure.version !== currentItem.version
  ) {
    return null;
  }
  if (!failure.availableAtFailure && currentItem.available) {
    return null;
  }
  if (failure.availableAtFailure && !currentItem.available) {
    return { ...failure, availableAtFailure: false };
  }
  return failure;
}
