// Drop grades: the bags shown and their words.
import assert from "node:assert/strict";
import { test } from "node:test";
import { bagsOf, countWords, gradeTyped, heldBy, itemId, type ItemGrades } from "../../src/features/table/gradeBags.ts";

const item = (key: string) => ({ key, name: `Item ${key}`, icon: null });
const grades: ItemGrades = { bags: [{ grade: 6, items: [item("1001"), item("1002")] }, { grade: 206, items: [item("2001")] }], free: 1 };

test("the bags are in the order of their numbers, and the open new one is an empty bag", () => {
  assert.deepEqual(bagsOf(grades, 1).map((b) => [b.grade, countWords(b.items.length)]), [[1, "empty"], [6, "2 items"], [206, "1 item"]]);
  assert.deepEqual(bagsOf(grades, 6).map((b) => b.grade), [6, 206]);
  assert.deepEqual(bagsOf(grades, null).map((b) => b.grade), [6, 206]);
});

test("an item's grade is the one of its bag", () => {
  assert.deepEqual([...heldBy(grades)], [["1001", 6], ["1002", 6], ["2001", 206]]);
  assert.equal(heldBy(null).size, 0);
});
test("an item's row key is its ID, and a grade is 1 to 65535", () => {
  assert.equal(itemId(17 * 256 + 3), "17003");
  assert.deepEqual(["7", " 65535 ", "0", "65536", "x", ""].map(gradeTyped), [7, 65535, null, null, null, null]);
});
