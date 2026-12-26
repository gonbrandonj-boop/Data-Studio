import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { beingMade, changeHeld, changed, dropHeld, held, heldOnce, whileMade } from "../../src/lib/held.ts";

test("a document's change being made is waited for by the studio's closing, until it is made or refused", async () => {
  assert.deepEqual(beingMade(), []);
  let make!: () => void, refuse!: (why: Error) => void;
  const made = whileMade(new Promise<void>((done) => (make = done)));
  const refused = whileMade(new Promise<void>((_, no) => (refuse = no)));
  assert.deepEqual(beingMade(), [made, refused]);
  make();
  await made;
  assert.deepEqual(beingMade(), [refused]);
  refuse(new Error("no"));
  await refused.catch(() => undefined);
  assert.deepEqual(beingMade(), []);
  // A scene's step is one, and the window's closing waits for them after it took the keyboard from a name's box.
  assert.match(readFileSync("src/features/legacy/scene/SceneTab.tsx", "utf8"), /line\.current = made;\s+\/\/[^\n]*\n\s+return whileMade\(made\);/);
  assert.match(readFileSync("src/App.tsx", "utf8"), /\(document\.activeElement as HTMLElement \| null\)\?\.blur\(\);[\s\S]*?const changing = \[\.\.\.stillWorking\(Object\.values\(tables\)\), \.\.\.writes, \.\.\.beingMade\(\)\];/);
});

test("a closed tab's held entries go, no other tab's do, and a late answer does not bring them back", () => {
  held.clear();
  held.set("scene:1:names", "a");
  held.set("scene:1:numbers", [1]);
  held.set("scene:12:names", "b");
  // A step made while the tab is not shown changes what it comes back with.
  changeHeld<string>("scene:1:names", (was) => `${was}!`);
  changeHeld("scene:1:numbers", null);
  assert.deepEqual([held.get("scene:1:names"), held.get("scene:1:numbers")], ["a!", null]);
  dropHeld("scene:1");
  assert.deepEqual([...held.keys()], ["scene:12:names"]);
  changeHeld("scene:1:names", "late");
  assert.deepEqual([...held.keys()], ["scene:12:names"]);
  // Made once: a tab shown again gets the same one, and a closed tab's goes with the rest.
  const first = heldOnce("scene:12:turn", () => ({ working: true }));
  assert.equal(heldOnce("scene:12:turn", () => ({ working: false })), first);
  dropHeld("scene:12");
  assert.equal(held.size, 0);
});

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
