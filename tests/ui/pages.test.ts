import { test } from "node:test";
import assert from "node:assert/strict";
import { shareRows } from "../../src/features/table/pages.ts";

test("shareRows keeps the old object for an unchanged row", () => {
  const a = { k: 1 }, b = { k: 2 };
  const out = shareRows([a, b], [{ k: 1 }, { k: 3 }], (x, y) => x.k === y.k);
  assert.equal(out[0], a);
  assert.deepEqual(out[1], { k: 3 });
  assert.notEqual(out[1], b);
  assert.deepEqual(shareRows(undefined, [{ k: 1 }], (x, y) => x.k === y.k), [{ k: 1 }]);
});

import { namesShown, pageOutcome } from "../../src/features/table/pages.ts";

test("an act by places goes by the names of the rows shown, not by those of the page read last", () => {
  assert.equal(namesShown(["a", "a"], "a"), "a");
  assert.equal(namesShown(["a", "b"], "b"), "a", "a page still shown by the names before");
  assert.equal(namesShown([], undefined), undefined);
  assert.equal(namesShown([undefined, undefined], undefined), undefined, "no word in the filter");
});

test("pageOutcome: an older request never replaces or errors over a newer stored page", () => {
  // newer (2) stored, then older (1) arrives
  assert.equal(pageOutcome(2, 1, true, true), "drop");
  // older (1) stored, then newer (2) arrives
  assert.equal(pageOutcome(1, 2, true, true), "store");
  assert.equal(pageOutcome(undefined, 1, true, true), "store");
  // fetched before a newer edit: shown, but refetched
  assert.equal(pageOutcome(undefined, 1, true, false), "stale");
  // failures
  assert.equal(pageOutcome(2, 1, false, true), "ignore");
  assert.equal(pageOutcome(1, 2, false, true), "error");
  assert.equal(pageOutcome(undefined, 1, false, true), "error");
});
