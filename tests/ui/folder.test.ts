import { test } from "node:test";
import assert from "node:assert/strict";
import { keptAt, leftOutText, cutOffText } from "../../src/lib/folderText.ts";
import { savesByHand } from "../../src/features/table/autoSave.ts";
test("files that are not shown are counted and the first ones named", () => {
  assert.equal(leftOutText({ leftOut: 0, leftOutNames: [] }), null);
  assert.match(leftOutText({ leftOut: 1, leftOutNames: ["x.dds"] })!, /^1 file or link is not shown.*it is a key file: x\.dds$/);
  assert.match(leftOutText({ leftOut: 1200, leftOutNames: ["x.dds", "y.dds"] })!, /^1,200 files or links are not shown.*they are key files: x\.dds, y\.dds, …$/);
});

test("a table file on disk is never auto-saved", () => {
  assert.equal(savesByHand({ file: null }), false);
  assert.equal(savesByHand({ file: "C:\\x\\Item.SData" }), true);
});
test("a kept file's time is read from its folder's name", () => {
  const at = Date.UTC(2026, 11, 8, 10, 15, 3);
  assert.equal(keptAt("2026-12-08 10-15-03 UTC"), at);
  assert.equal(keptAt("2026-12-08 10-15-03 UTC 2"), at);
  assert.equal(keptAt("my folder"), null);
});

test("a save that was cut off names the file and the time, and says what was done", () => {
  const c = { name: "tables\item.SData", left: "tables\.data-studio-1-old-item.SData.tmp" };
  const back = { ...c, missing: true, back: true, whole: true };
  assert.match(cutOffText(back, "8 Dec 2026, 14:03:22"), /^tables\item\.SData was being written .*\(8 Dec 2026, 14:03:22\).*is back/);
  assert.match(cutOffText(back, ""), /is back in your folder\. The new version is in “Kept files…”\.$/);
  assert.match(cutOffText({ ...back, whole: null }, ""), /is back in your folder\.$/);
  assert.match(cutOffText({ ...back, missing: false, whole: false }, ""), /does not have the new version\. .*“Kept files…”: it may be incomplete\.$/);
  assert.match(cutOffText({ ...back, back: false, whole: null }, "8 Dec 2026"), /is missing.*Nothing was changed.*-old-item\.SData\.tmp: rename it/);
});
