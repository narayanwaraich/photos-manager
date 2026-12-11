import test from "node:test";
import assert from "node:assert/strict";
import {
  chipsFromFilters,
  dateInputToUtcBounds,
  filtersToRequest,
  incompleteBannerText,
  listIdentityKey,
  removeChip,
} from "./filterChips.ts";

test("chips_for_every_filter", () => {
  const chips = chipsFromFilters({
    text: "sunset",
    dateFrom: "2024-03-01",
    dateTo: "2024-03-31",
    sizePreset: "over10mb",
    megapixelsMin: 12,
    orientation: "portrait",
    camera: "Canon EOS R5",
    lens: "RF 50mm",
    hasLocation: true,
    favouriteOnly: true,
  });
  assert.deepEqual(
    chips.map((c) => c.key),
    [
      "text",
      "dateFrom",
      "dateTo",
      "sizePreset",
      "megapixelsMin",
      "orientation",
      "camera",
      "lens",
      "hasLocation",
      "favouriteOnly",
    ],
  );
});

test("removing_a_chip_removes_only_that_filter", () => {
  const initial = {
    text: "canon",
    dateFrom: "2024-01-01",
    orientation: "landscape",
    hasLocation: true,
    favouriteOnly: true,
  };
  const next = removeChip(initial, "orientation");
  assert.equal(next.orientation, undefined);
  assert.equal(next.text, "canon");
  assert.equal(next.dateFrom, "2024-01-01");
  assert.equal(next.hasLocation, true);
  assert.equal(next.favouriteOnly, true);
});

test("identity_changes_when_any_filter_changes", () => {
  const scope = { kind: "all" };
  const baseKey = listIdentityKey(scope, {});
  const keys = [
    listIdentityKey(scope, { text: "beach" }),
    listIdentityKey(scope, { dateFrom: "2024-01-01" }),
    listIdentityKey(scope, { dateTo: "2024-12-31" }),
    listIdentityKey(scope, { sizePreset: "over10mb" }),
    listIdentityKey(scope, { megapixelsMin: 12 }),
    listIdentityKey(scope, { orientation: "portrait" }),
    listIdentityKey(scope, { camera: "Canon EOS R5" }),
    listIdentityKey(scope, { lens: "RF 50mm" }),
    listIdentityKey(scope, { hasLocation: true }),
    listIdentityKey(scope, { favouriteOnly: true }),
    listIdentityKey({ kind: "root", rootId: "r1" }, {}),
  ];
  assert.equal(new Set([baseKey, ...keys]).size, keys.length + 1);

  const req = filtersToRequest({ kind: "folder", folderId: "fld1" }, { orientation: "square" });
  assert.equal(req.folderId, "fld1");
  assert.equal(req.filters?.orientation, "square");
});

test("date_inputs_become_wallclock_utc_bounds", () => {
  const bounds = dateInputToUtcBounds("2024-03-14", "2024-03-14");
  assert.equal(bounds.dateFrom, Date.UTC(2024, 2, 14, 0, 0, 0, 0));
  assert.equal(bounds.dateTo, Date.UTC(2024, 2, 14, 23, 59, 59, 999));
});

test("banner_only_for_detail_filters", () => {
  const running = { metadata: { done: 12300, total: 62874 } };
  assert.equal(incompleteBannerText({}, running), null);
  assert.equal(incompleteBannerText({ favouriteOnly: true }, running), null);
  assert.equal(incompleteBannerText({ sizePreset: "over10mb" }, running), null);
  assert.equal(
    incompleteBannerText({ camera: "Canon EOS R5" }, running),
    "Photo details are still being prepared (12,300 of 62,874 done), so these results may be incomplete.",
  );
  assert.equal(
    incompleteBannerText({ text: "sunset" }, running),
    "Photo details are still being prepared (12,300 of 62,874 done), so these results may be incomplete.",
  );
});

test("banner_hidden_when_complete", () => {
  const complete = { metadata: { done: 62874, total: 62874 } };
  assert.equal(incompleteBannerText({ camera: "Canon EOS R5" }, complete), null);
  assert.equal(incompleteBannerText({ text: "sunset" }, { metadata: { done: 0, total: 0 } }), null);
});
