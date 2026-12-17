import { test } from "node:test";
import assert from "node:assert/strict";
import { withKept } from "../../src/features/table/virtual.ts";

test("withKept adds kept indexes once, in order, and drops ones past the end", () => {
  assert.deepEqual(withKept([3, 4, 5], [40, 40], 100), [3, 4, 5, 40]);
  assert.deepEqual(withKept([3, 4, 5], [4, undefined], 100), [3, 4, 5]);
  assert.deepEqual(withKept([3, 4], [1, 200], 100), [1, 3, 4]);
  assert.deepEqual(withKept([3, 4], [-1], 100), [3, 4]);
});
test("withKept returns the same array when nothing is added", () => {
  const shown = [1, 2];
  assert.equal(withKept(shown, [2], 10), shown);
});
