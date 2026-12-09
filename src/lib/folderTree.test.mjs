import test from "node:test";
import assert from "node:assert/strict";
import { buildTree, visibleRows, treeKey } from "./folderTree.ts";

test("orphan_folder_goes_to_the_top_level", () => {
  const flat = [
    { folderId: "child", parentId: "missing-parent", name: "Orphan", assetCount: 3, subtreeCount: 3 },
    { folderId: "self", parentId: "self", name: "SelfCycle", assetCount: 1, subtreeCount: 1 },
    { folderId: "normal", parentId: null, name: "Normal", assetCount: 2, subtreeCount: 2 },
  ];
  const tree = buildTree(flat);
  assert.deepEqual(
    tree.map((n) => n.folderId),
    ["child", "self", "normal"],
  );
  const rows = visibleRows(tree, new Set());
  assert.deepEqual(
    rows.map((r) => ({ id: r.id, depth: r.depth, parentId: r.parentId })),
    [
      { id: "child", depth: 0, parentId: null },
      { id: "self", depth: 0, parentId: null },
      { id: "normal", depth: 0, parentId: null },
    ],
  );
});

test("visible_rows_respect_collapsed_nodes", () => {
  const flat = [
    { folderId: "a", parentId: null, name: "A", assetCount: 1, subtreeCount: 5 },
    { folderId: "b", parentId: "a", name: "B", assetCount: 2, subtreeCount: 4 },
    { folderId: "c", parentId: "b", name: "C", assetCount: 2, subtreeCount: 2 },
    { folderId: "d", parentId: null, name: "D", assetCount: 1, subtreeCount: 1 },
  ];
  const tree = buildTree(flat);

  assert.deepEqual(
    visibleRows(tree, new Set()).map((r) => r.id),
    ["a", "d"],
  );
  assert.deepEqual(
    visibleRows(tree, new Set(["a"])).map((r) => ({ id: r.id, depth: r.depth })),
    [
      { id: "a", depth: 0 },
      { id: "b", depth: 1 },
      { id: "d", depth: 0 },
    ],
  );
  assert.deepEqual(
    visibleRows(tree, new Set(["a", "b"])).map((r) => ({ id: r.id, depth: r.depth })),
    [
      { id: "a", depth: 0 },
      { id: "b", depth: 1 },
      { id: "c", depth: 2 },
      { id: "d", depth: 0 },
    ],
  );
});

test("right_expands_left_collapses_up_down_moves", () => {
  const flat = [
    { folderId: "a", parentId: null, name: "A", assetCount: 1, subtreeCount: 3 },
    { folderId: "b", parentId: "a", name: "B", assetCount: 2, subtreeCount: 2 },
    { folderId: "d", parentId: null, name: "D", assetCount: 1, subtreeCount: 1 },
  ];
  const tree = buildTree(flat);

  let expanded = new Set();
  let rows = visibleRows(tree, expanded);
  // ArrowRight on collapsed 'a' requests expand
  const expandRes = treeKey({ key: "ArrowRight", rows, index: 0, expanded });
  assert.equal(expandRes.toggleExpandId, "a");
  assert.equal(expandRes.nextIndex, 0);

  expanded = new Set(["a"]);
  rows = visibleRows(tree, expanded);
  // ArrowRight on expanded 'a' moves to first child 'b'
  const childRes = treeKey({ key: "ArrowRight", rows, index: 0, expanded });
  assert.equal(childRes.toggleExpandId, undefined);
  assert.equal(childRes.nextIndex, 1);

  // ArrowDown moves from 'b' (1) to 'd' (2), clamping at end
  assert.equal(treeKey({ key: "ArrowDown", rows, index: 1, expanded }).nextIndex, 2);
  assert.equal(treeKey({ key: "ArrowDown", rows, index: 2, expanded }).nextIndex, 2);
  // ArrowUp moves back, clamping at 0
  assert.equal(treeKey({ key: "ArrowUp", rows, index: 2, expanded }).nextIndex, 1);
  assert.equal(treeKey({ key: "ArrowUp", rows, index: 0, expanded }).nextIndex, 0);

  // ArrowLeft on expanded 'a' requests collapse
  const collapseRes = treeKey({ key: "ArrowLeft", rows, index: 0, expanded });
  assert.equal(collapseRes.toggleExpandId, "a");
  assert.equal(collapseRes.nextIndex, 0);
});

test("enter_selects", () => {
  const flat = [
    { folderId: "a", parentId: null, name: "A", assetCount: 1, subtreeCount: 1 },
    { folderId: "b", parentId: null, name: "B", assetCount: 2, subtreeCount: 2 },
  ];
  const rows = visibleRows(buildTree(flat), new Set());
  const res = treeKey({ key: "Enter", rows, index: 1 });
  assert.equal(res.handled, true);
  assert.equal(res.selectId, "b");
  assert.equal(res.nextIndex, 1);
});

test("left_on_a_collapsed_child_moves_to_its_parent", () => {
  const flat = [
    { folderId: "a", parentId: null, name: "A", assetCount: 1, subtreeCount: 4 },
    { folderId: "b", parentId: "a", name: "B", assetCount: 1, subtreeCount: 3 },
    { folderId: "c", parentId: "b", name: "C", assetCount: 2, subtreeCount: 2 },
  ];
  // 'a' is expanded, 'b' is collapsed so 'b' has children but is NOT expanded
  const expanded = new Set(["a"]);
  const rows = visibleRows(buildTree(flat), expanded);
  assert.deepEqual(
    rows.map((r) => r.id),
    ["a", "b"],
  );
  const res = treeKey({ key: "ArrowLeft", rows, index: 1, expanded });
  assert.equal(res.toggleExpandId, undefined);
  assert.equal(res.nextIndex, 0);
});
