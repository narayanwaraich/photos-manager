import test from "node:test";
import assert from "node:assert/strict";
import { thumbUrl } from "./thumbUrl.ts";

test("thumbUrl builds both macOS and Windows protocol URL shapes with optional version", () => {
  const assetId = "01937b1a-2233-7000-8000-112233445566";

  assert.equal(
    thumbUrl(assetId, "thumb_grid", 1732900000000, "macos"),
    `asset-thumb://localhost/${assetId}/thumb_grid?v=1732900000000`,
  );
  assert.equal(
    thumbUrl(assetId, "preview", 1732900000000, "windows"),
    `http://asset-thumb.localhost/${assetId}/preview?v=1732900000000`,
  );
  assert.equal(
    thumbUrl(assetId, "thumb_grid", null, "macos"),
    `asset-thumb://localhost/${assetId}/thumb_grid`,
  );
  assert.equal(
    thumbUrl(assetId, "preview", undefined, "windows"),
    `http://asset-thumb.localhost/${assetId}/preview`,
  );
});
