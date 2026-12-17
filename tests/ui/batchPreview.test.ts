import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { previewKey, previewLine } from "../../src/features/table/batchPreview.ts";

const sample = (n: number) => Array.from({ length: n }, (_, row) => ({ row, old: "1", new: "2" }));

test("Batch edit says how many values change, and when none does", () => {
  assert.equal(previewLine({ rows: 3, changes: 0, sample: [] }), "No value changes: all 3 rows hold it already.");
  assert.equal(previewLine({ rows: 3, changes: 2, sample: sample(2) }), "2 of 3 values change.");
  assert.equal(previewLine({ rows: 1500, changes: 1200, sample: sample(20) }), "1,200 of 1,500 values change. The first 20:");
});

test("Apply waits for the preview of the column and operation on screen", () => {
  assert.notEqual(previewKey("level", "=1"), previewKey("level", "=10"));
  assert.notEqual(previewKey("level", "=1"), previewKey("hp", "=1"));
  const dialog = readFileSync("src/features/table/BatchDialog.tsx", "utf8");
  assert.ok(dialog.includes("plan?.choice === choice ? plan.said : null"));
  assert.ok(dialog.includes("disabled={busy || (also.length ? !parts || !ready(parts) : !preview?.changes)}"));
});
