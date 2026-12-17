import { test } from "node:test";
import assert from "node:assert/strict";
import { nextSort } from "../../src/features/table/sort.ts";

test("plain click cycles one column and replaces other keys", () => {
  const a = nextSort([], "a", false);
  assert.deepEqual(a, [{ key: "a", descending: false }]);
  const d = nextSort(a, "a", false);
  assert.deepEqual(d, [{ key: "a", descending: true }]);
  assert.deepEqual(nextSort(d, "a", false), []);
  assert.deepEqual(nextSort([{ key: "a", descending: true }, { key: "b", descending: false }], "a", false), [{ key: "a", descending: false }]);
});
test("shift+click adds, flips, then removes a key", () => {
  const ab = nextSort([{ key: "a", descending: false }], "b", true);
  assert.deepEqual(ab.map((k) => k.key), ["a", "b"]);
  const flipped = nextSort(ab, "a", true);
  assert.deepEqual(flipped[0], { key: "a", descending: true });
  assert.deepEqual(nextSort(flipped, "a", true), [{ key: "b", descending: false }]);
});
