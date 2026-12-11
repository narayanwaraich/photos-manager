import test from "node:test";
import assert from "node:assert/strict";
import {
  formatCamera,
  formatCoordinates,
  formatDateTaken,
  formatDimensions,
  formatFileSize,
} from "./metadataText.ts";

test("date_shows_source_hint_for_file_dates", () => {
  const ms = Date.UTC(2024, 2, 14, 10, 15, 0);
  assert.equal(formatDateTaken(ms, "exif_original"), "2024-03-14 10:15");
  assert.equal(formatDateTaken(ms, "filename"), "2024-03-14 10:15 (from the file name)");
  assert.equal(formatDateTaken(ms, "file_mtime"), "2024-03-14 10:15 (from the file's date)");
});

test("south_west_show_letters", () => {
  assert.equal(formatCoordinates(28.6139, 77.209), "28.61390° N, 77.20900° E");
  assert.equal(formatCoordinates(-33.8688, -123.1207), "33.86880° S, 123.12070° W");
});

test("missing_values_show_a_dash", () => {
  assert.equal(formatDateTaken(null, null), "—");
  assert.equal(formatCoordinates(null, 77.2), "—");
  assert.equal(formatCamera(null, null, null), "—");
  assert.equal(formatDimensions(null, 480), "—");
  assert.equal(formatFileSize(null), "—");
});

test("file_size_units", () => {
  assert.equal(formatFileSize(512), "512 B");
  assert.equal(formatFileSize(2048), "2.0 KB");
  assert.equal(formatFileSize(3 * 1024 * 1024), "3.0 MB");
  assert.equal(formatFileSize(2 * 1024 * 1024 * 1024), "2.00 GB");
});
