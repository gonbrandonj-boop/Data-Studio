import { test } from "node:test";
import assert from "node:assert/strict";
import { changed, held } from "../../src/lib/held.ts";

test("an old client's list goes to the top for a new folder or index, not when its hidden tab is shown again", () => {
  held.clear();
  // First shown: its folder is listed from the top.
  assert.equal(changed("7:listed", "12|aa"), true);
  // A picture is opened in another tab and the user comes back: same folder, same index, so the place and selection stay.
  assert.equal(changed("7:listed", "12|aa"), false);
  assert.equal(changed("7:listed", "12|aa"), false);
  // Another folder, or a save that rewrote data.sah (a new index): from the top again.
  assert.equal(changed("7:listed", "13|aa"), true);
  assert.equal(changed("7:listed", "13|bb"), true);
  // Another client's tab keeps its own.
  assert.equal(changed("8:listed", "13|bb"), true);
  assert.equal(changed("7:listed", "13|bb"), false);
  // A find, filter or order is the same rule.
  const shown = (find: string, type: string | null, key: string | null, descending: boolean) => JSON.stringify([find, type, { key, descending }]);
  assert.equal(changed("7:shown", shown("", null, null, false)), true);
  assert.equal(changed("7:shown", shown("", null, null, false)), false);
  assert.equal(changed("7:shown", shown("", null, "size", false)), true);
  assert.equal(changed("7:shown", shown("", null, "size", true)), true);
});
