import test from "node:test";
import assert from "node:assert/strict";
import { buildWantedList, MAX_WANTED_IDS } from "./wantedList.ts";

test("visible_first_in_reading_order", () => {
  const items = Array.from({ length: 12 }, (_, i) => ({ assetId: `a${i}` }));
  const got = buildWantedList({
    visibleRange: { firstIndex: 4, lastIndex: 7 },
    overscanRange: { firstIndex: 0, lastIndex: 11 },
    items,
  });
  assert.deepEqual(got.slice(0, 4), ["a4", "a5", "a6", "a7"]);
  assert.equal(got.length, 12);
});

test("overscan_nearest_first", () => {
  const items = Array.from({ length: 12 }, (_, i) => ({ assetId: `a${i}` }));
  const got = buildWantedList({
    visibleRange: { firstIndex: 4, lastIndex: 7 },
    overscanRange: { firstIndex: 0, lastIndex: 11 },
    items,
  });
  // Visible: 4, 5, 6, 7
  // Distance 1: 8, 3; Distance 2: 9, 2; Distance 3: 10, 1; Distance 4: 11, 0
  assert.deepEqual(got, ["a4", "a5", "a6", "a7", "a8", "a3", "a9", "a2", "a10", "a1", "a11", "a0"]);
});

test("unloaded_rows_are_skipped", () => {
  const sparse = {
    2: { assetId: "a2" },
    5: { assetId: "a5" },
    6: undefined,
    8: { assetId: "a8" },
  };
  const got = buildWantedList({
    visibleRange: { firstIndex: 4, lastIndex: 7 },
    overscanRange: { firstIndex: 0, lastIndex: 11 },
    items: sparse,
  });
  assert.deepEqual(got, ["a5", "a8", "a2"]);
});

test("capped_at_600", () => {
  const items = Array.from({ length: 800 }, (_, i) => ({ assetId: `id-${i}` }));
  const got = buildWantedList({
    visibleRange: { firstIndex: 100, lastIndex: 499 },
    overscanRange: { firstIndex: 0, lastIndex: 799 },
    items,
  });
  assert.equal(MAX_WANTED_IDS, 600);
  assert.equal(got.length, 600);
  assert.equal(got[0], "id-100");
  assert.equal(got[399], "id-499");
  // Next item must be nearest overscan (500 or 99)
  assert.equal(got[400], "id-500");
  assert.equal(got[401], "id-99");
});
