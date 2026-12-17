import { test } from "node:test";
import assert from "node:assert/strict";
import { losses } from "../../src/stores/losses.ts";

test("closing names what it loses, or nothing", () => {
  assert.equal(losses(1), "1 table has edits that are not saved. Closing discards them; save first to keep them.");
  assert.equal(losses(2, 1), "2 tables have edits that are not saved; 1 editor holds work that is not saved or staged. Closing discards them; save first to keep them.");
  assert.equal(losses(0), null);
});
