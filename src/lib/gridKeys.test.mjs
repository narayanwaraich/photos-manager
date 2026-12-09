import test from "node:test";
import assert from "node:assert/strict";
import { nextIndex, scrollTopToReveal } from "./gridKeys.ts";

test("left_at_first_stays", () => {
  assert.equal(nextIndex({ key: "ArrowLeft", index: 0, columns: 4, total: 10 }), 0);
  assert.equal(nextIndex({ key: "ArrowLeft", index: 1, columns: 4, total: 10 }), 0);
});

test("right_at_last_stays", () => {
  assert.equal(nextIndex({ key: "ArrowRight", index: 9, columns: 4, total: 10 }), 9);
  assert.equal(nextIndex({ key: "ArrowRight", index: 8, columns: 4, total: 10 }), 9);
});

test("down_from_missing_column_goes_to_last", () => {
  // 6 items across 4 columns: row 0 = [0,1,2,3], row 1 = [4,5].
  // Index 3 sits above a missing column in row 1, so ArrowDown goes to last item (5).
  assert.equal(nextIndex({ key: "ArrowDown", index: 3, columns: 4, total: 6 }), 5);
  assert.equal(nextIndex({ key: "ArrowDown", index: 2, columns: 4, total: 6 }), 5);
  // Already on last row -> stays put.
  assert.equal(nextIndex({ key: "ArrowDown", index: 5, columns: 4, total: 6 }), 5);
  assert.equal(nextIndex({ key: "ArrowDown", index: 4, columns: 4, total: 6 }), 4);
  // ArrowUp from row 0 stays put; from row 1 goes to index - cols.
  assert.equal(nextIndex({ key: "ArrowUp", index: 2, columns: 4, total: 6 }), 2);
  assert.equal(nextIndex({ key: "ArrowUp", index: 5, columns: 4, total: 6 }), 1);
});

test("home_end_are_row_ends", () => {
  assert.equal(nextIndex({ key: "Home", index: 2, columns: 4, total: 6 }), 0);
  assert.equal(nextIndex({ key: "Home", index: 5, columns: 4, total: 6 }), 4);
  assert.equal(nextIndex({ key: "End", index: 1, columns: 4, total: 6 }), 3);
  assert.equal(nextIndex({ key: "End", index: 4, columns: 4, total: 6 }), 5);
});

test("one_column_grid", () => {
  assert.equal(nextIndex({ key: "ArrowDown", index: 0, columns: 1, total: 3 }), 1);
  assert.equal(nextIndex({ key: "ArrowDown", index: 2, columns: 1, total: 3 }), 2);
  assert.equal(nextIndex({ key: "ArrowUp", index: 2, columns: 1, total: 3 }), 1);
  assert.equal(nextIndex({ key: "Home", index: 1, columns: 1, total: 3 }), 1);
  assert.equal(nextIndex({ key: "End", index: 1, columns: 1, total: 3 }), 1);
});

test("zero_items", () => {
  for (const key of ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End"]) {
    assert.equal(nextIndex({ key, index: 0, columns: 4, total: 0 }), -1);
  }
});

test("reveal_when_above", () => {
  assert.equal(
    scrollTopToReveal({
      itemTop: 100,
      itemBottom: 250,
      scrollTop: 220,
      viewportHeight: 400,
      padding: 8,
    }),
    92,
  );
});

test("reveal_when_below", () => {
  assert.equal(
    scrollTopToReveal({
      itemTop: 500,
      itemBottom: 650,
      scrollTop: 200,
      viewportHeight: 400,
      padding: 8,
    }),
    258,
  );
});

test("reveal_when_visible_is_noop", () => {
  assert.equal(
    scrollTopToReveal({
      itemTop: 250,
      itemBottom: 400,
      scrollTop: 200,
      viewportHeight: 400,
    }),
    200,
  );
});
