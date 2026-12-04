import test from "node:test";
import assert from "node:assert/strict";
import { columnsFor, computeVisibleRange } from "./gridLayout.ts";

test("range_at_top", () => {
  const res = computeVisibleRange({
    scrollTop: 0,
    viewportHeight: 336, // 2 rows of 168 px
    rowHeight: 168,
    columns: 4,
    total: 100,
    overscanRows: 1,
  });
  assert.deepEqual(res, { firstIndex: 0, lastIndex: 11 });
});

test("range_in_middle", () => {
  const res = computeVisibleRange({
    scrollTop: 840, // starts at row 5
    viewportHeight: 336, // rows 5..6
    rowHeight: 168,
    columns: 4,
    total: 100,
    overscanRows: 1,
  });
  // rows 4..7 -> indices 16..31
  assert.deepEqual(res, { firstIndex: 16, lastIndex: 31 });
});

test("range_at_end_does_not_exceed_total", () => {
  const res = computeVisibleRange({
    scrollTop: 336,
    viewportHeight: 336,
    rowHeight: 168,
    columns: 4,
    total: 10, // 3 rows (0..3, 4..7, 8..9)
    overscanRows: 2,
  });
  assert.deepEqual(res, { firstIndex: 0, lastIndex: 9 });
});

test("zero_items", () => {
  const res = computeVisibleRange({
    scrollTop: 0,
    viewportHeight: 500,
    rowHeight: 168,
    columns: 4,
    total: 0,
    overscanRows: 2,
  });
  assert.deepEqual(res, { firstIndex: 0, lastIndex: -1 });
});

test("tiny_viewport", () => {
  const res = computeVisibleRange({
    scrollTop: 0,
    viewportHeight: 10, // smaller than one rowHeight
    rowHeight: 168,
    columns: 4,
    total: 20,
    overscanRows: 0,
  });
  assert.deepEqual(res, { firstIndex: 0, lastIndex: 3 });
});

test("overscan_is_clamped", () => {
  const res = computeVisibleRange({
    scrollTop: 0,
    viewportHeight: 168,
    rowHeight: 168,
    columns: 4,
    total: 10,
    overscanRows: 10,
  });
  assert.deepEqual(res, { firstIndex: 0, lastIndex: 9 });
});

test("columns_never_below_one", () => {
  assert.equal(columnsFor(0, 160, 8), 1);
  assert.equal(columnsFor(-50, 160, 8), 1);
  assert.equal(columnsFor(100, 160, 8), 1);
  assert.equal(columnsFor(160, 160, 8), 1);
  assert.equal(columnsFor(327, 160, 8), 1);
  assert.equal(columnsFor(328, 160, 8), 2);
  assert.equal(columnsFor(664, 160, 8), 4);
});
