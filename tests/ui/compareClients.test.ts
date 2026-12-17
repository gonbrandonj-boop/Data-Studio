// Compare with another client: its words.
import assert from "node:assert/strict";
import { test } from "node:test";
import { HOWS, clientSums, filesOf, opens, type Compared } from "../../src/features/legacy/compareWords.ts";

const found: Compared = {
  same: 1200, changed: 2, otherForm: 1, onlyHere: 1, onlyThere: 0, unread: [], twins: [], index: ["a1", "b2"],
  files: [
    { path: "Item\\Item.SData", how: "changed", table: true, here: 3, there: 5 },
    { path: "Item\\01.ITM", how: "onlyHere", table: true, here: 4, there: null },
  ],
};

test("the sums count every file, also those past the list", () => {
  assert.equal(clientSums(found), "1,200 files are the same, 4 are not");
  assert.equal(clientSums({ ...found, changed: 0, otherForm: 0, onlyHere: 0 }), "All 1,200 files are the same");
  assert.deepEqual(HOWS.map((h) => [h.how, h.count(found), filesOf(found, h.how).length]), [["changed", 2, 1], ["otherForm", 1, 0], ["onlyHere", 1, 1], ["onlyThere", 0, 0]]);
});

test("a table opens only where both files of a pair are in their clients", () => {
  const [pair, own] = found.files as [Compared["files"][0], Compared["files"][0]];
  assert.ok(opens(pair) && opens(own) && opens({ ...pair, how: "otherForm" }));
  assert.ok(!opens({ ...pair, there: null }) && !opens({ ...pair, here: null }), "added and not saved yet");
  assert.ok(!opens({ ...own, table: false }) && opens({ ...own, how: "onlyThere", here: null, there: 9 }));
});
