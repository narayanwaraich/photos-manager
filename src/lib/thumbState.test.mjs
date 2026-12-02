import test from "node:test";
import assert from "node:assert/strict";
import {
  applyRootAvailability,
  buildRootAvailabilityMap,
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

test("R9a probe: failure recorded just before poll notices offline clears when folder returns", () => {
  const before = { assetId: "x", rootId: "r1", version: 1, available: true };
  const offline = { ...before, available: false };
  const back = { ...before, available: true };

  let failed = recordTileFailure({}, before);
  assert.equal(isTileFailed(failed, before), true);

  failed = reconcileTileFailures(failed, [offline], 0, 0);
  assert.equal(isTileFailed(failed, offline), true);

  failed = reconcileTileFailures(failed, [back], 0, 0);
  assert.equal(isTileFailed(failed, back), false);
});

test("R9b root availability logic updates only affected root items without dropping list reference", () => {
  const initialItems = [
    { assetId: "a1", rootId: "r1", version: 1, available: true },
    { assetId: "a2", rootId: "r2", version: 1, available: true },
  ];

  // Unchanged availability returns exact same array reference
  const allActive = buildRootAvailabilityMap([
    { id: "r1", status: "Active" },
    { id: "r2", status: "Active" },
  ]);
  assert.equal(applyRootAvailability(initialItems, allActive), initialItems);

  // r1 goes offline -> only r1 items become available: false
  const r1OfflineMap = buildRootAvailabilityMap([
    { id: "r1", status: "Offline" },
    { id: "r2", status: "Active" },
  ]);
  const afterUnplug = applyRootAvailability(initialItems, r1OfflineMap);
  assert.equal(afterUnplug[0].available, false);
  assert.equal(afterUnplug[1].available, true);

  // r1 returns -> r1 items become available: true again
  const afterReplug = applyRootAvailability(afterUnplug, allActive);
  assert.equal(afterReplug[0].available, true);
  assert.equal(afterReplug[1].available, true);
});

test("R9c failures in a folder that stays available are not cleared by another folder recovery", () => {
  const itemR1 = { assetId: "a1", rootId: "r1", version: 1, available: true };
  const itemR2 = { assetId: "a2", rootId: "r2", version: 1, available: true };

  // Both tiles fail while their roots look available (r2 stays Active the whole time)
  let failed = recordTileFailure({}, itemR1);
  failed = recordTileFailure(failed, itemR2);

  // Poll sees r1 is Offline while r2 stays Active
  let items = applyRootAvailability(
    [itemR1, itemR2],
    buildRootAvailabilityMap([
      { id: "r1", status: "Offline" },
      { id: "r2", status: "Active" },
    ]),
  );
  failed = reconcileTileFailures(failed, items, 0, 1);
  assert.equal(isTileFailed(failed, items[0]), true);
  assert.equal(isTileFailed(failed, items[1]), true);

  // Poll sees r1 came back Active; r1 failure clears, r2 failure stays
  items = applyRootAvailability(
    items,
    buildRootAvailabilityMap([
      { id: "r1", status: "Active" },
      { id: "r2", status: "Active" },
    ]),
  );
  failed = reconcileTileFailures(failed, items, 0, 1);
  assert.equal(isTileFailed(failed, items[0]), false);
  assert.equal(isTileFailed(failed, items[1]), true);
});
