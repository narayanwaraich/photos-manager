import test from "node:test";
import assert from "node:assert/strict";
import { cacheText } from "./cacheText.ts";

test("zero_bytes", () => {
  assert.equal(cacheText(0, 5_000_000_000), "0 MB of 5 GB");
});

test("under_a_gb_in_mb", () => {
  assert.equal(cacheText(45_200_000, 50_000_000), "45 MB of 50 MB");
  assert.equal(cacheText(500_000_000, 5_000_000_000), "500 MB of 5 GB");
});

test("exactly_cap", () => {
  assert.equal(cacheText(5_000_000_000, 5_000_000_000), "5 GB of 5 GB");
  assert.equal(cacheText(1_200_000_000, 5_000_000_000), "1.2 GB of 5 GB");
});

test("over_cap_still_reads_sensibly", () => {
  assert.equal(cacheText(6_400_000_000, 5_000_000_000), "6.4 GB of 5 GB");
  assert.equal(cacheText(120_000_000, 50_000_000), "120 MB of 50 MB");
});
