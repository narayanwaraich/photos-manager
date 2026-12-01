import test from "node:test";
import assert from "node:assert/strict";
import {
  clearTileFailure,
  isTileFailed,
  reconcileTileFailures,
  reconcileViewerPreviewFailure,
  recordTileFailure,
  recordViewerPreviewFailure,
} from "./thumbState.ts";

test("failed flag is cleared when root goes from offline to available", () => {
  const offlineItem = { assetId: "a1", version: 100, available: false };
  const onlineItem = { assetId: "a1", version: 100, available: true };

  let failed = recordTileFailure({}, offlineItem);
  assert.equal(isTileFailed(failed, offlineItem), true);

  failed = reconcileTileFailures(failed, [onlineItem], 0, 0);
  assert.equal(isTileFailed(failed, onlineItem), false);
  assert.deepEqual(failed, {});
});

test("failed flag is cleared when tile scrolls out of window and back", () => {
  const items = [
    { assetId: "a0", version: 1, available: true },
    { assetId: "a1", version: 1, available: true },
    { assetId: "a2", version: 1, available: true },
    { assetId: "a3", version: 1, available: true },
  ];

  // Tile a0 fails while visible in window [0, 1]
  let failed = recordTileFailure({}, items[0]);
  assert.equal(isTileFailed(failed, items[0]), true);

  // Staying in window [0, 1] keeps failure flag
  failed = reconcileTileFailures(failed, items, 0, 1);
  assert.equal(isTileFailed(failed, items[0]), true);

  // Scroll down so visible window is [2, 3] -> a0 is pruned
  failed = reconcileTileFailures(failed, items, 2, 3);
  assert.equal(isTileFailed(failed, items[0]), false);
  assert.deepEqual(failed, {});

  // Scroll back to [0, 1] -> a0 is tried once more
  failed = reconcileTileFailures(failed, items, 0, 1);
  assert.equal(isTileFailed(failed, items[0]), false);
});

test("clearTileFailure removes failure on successful load", () => {
  const item = { assetId: "a1", version: 1, available: true };
  let failed = recordTileFailure({}, item);
  assert.equal(isTileFailed(failed, item), true);

  failed = clearTileFailure(failed, item);
  assert.equal(isTileFailed(failed, item), false);
});

test("viewer preview failure is cleared on close, navigation, and offline-to-available", () => {
  const offlineA = { assetId: "a1", version: 1, available: false };
  const onlineA = { assetId: "a1", version: 1, available: true };
  const itemB = { assetId: "a2", version: 1, available: true };

  const failedA = recordViewerPreviewFailure(offlineA);
  assert.notEqual(reconcileViewerPreviewFailure(failedA, offlineA), null);

  // (1) Root recovers from offline to available while viewer stays open on a1
  assert.equal(reconcileViewerPreviewFailure(failedA, onlineA), null);

  // (2) Closing viewer clears failure so reopening tries again
  assert.equal(reconcileViewerPreviewFailure(failedA, null), null);

  // (3) Navigating to another asset clears failure so navigating back tries again
  assert.equal(reconcileViewerPreviewFailure(failedA, itemB), null);
});
