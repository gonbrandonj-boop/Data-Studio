import assert from "node:assert/strict";
import { test } from "node:test";
import { cashId, countOf, freePlace, recordOf, samePlace, takeOut, tableName, usedLine, useWords, whyKept, type Used, type UsedPlace, type UsedTable } from "../../src/components/usedRules.ts";

const place = (path: (string | number)[], key: string | null = "65537", more: Partial<UsedPlace> = {}): UsedPlace => ({ table: 0, path, key, held: null, name: "Erina", ...more });
const table = (entry = 7): UsedTable => ({ title: "Data\\Npc\\NpcQuest.SData", tableId: null, archiveId: 1, entry, found: 1 });

test("a place is said by what its row does with the item", () => {
  assert.deepEqual(useWords(place(["npcs", 4, "shop_items", 0, "type_id"])), { kind: "merchant", what: "sells it, slot 1", slot: 0 });
  assert.equal(useWords(place(["quests", 3935, "results", 0, "reward_items", 0, "type_id"])).what, "gives it as a reward");
  assert.equal(useWords(place(["quests", 2, "start_item_type_id"])).what, "is started with it");
  assert.equal(useWords(place(["quests", 2, "required_items", 1, "type_id"])).what, "asks for it");
  assert.deepEqual(useWords(place(["products", 24, "items", 2, "item_id"])), { kind: "cash", what: "holds it, place 3", slot: null });
  assert.equal(useWords(place(["item_links", 3, "key"])).kind, "link");
  assert.equal(useWords(place(["things", 3, "a", "b"])).what, "names it (a / b)");
});

test("an NPC and a quest are records to go to; a product found by its code is not", () => {
  assert.deepEqual(recordOf(place(["npcs", 4, "shop_items", 0, "type_id"], "65541")), { target: "npc", key: 65541 });
  assert.deepEqual(recordOf(place(["quests", 3935, "results", 0, "reward_items", 0, "type_id"], "3936")), { target: "quest", key: 3936 });
  assert.equal(recordOf(place(["products", 24, "items", 2, "item_id"], null, { held: "ab" })), null);
  assert.equal(recordOf(place(["npcs", 4, "shop_items", 0, "type_id"], "x")), null);
});

test("taking an item out empties its place and writes no other", () => {
  assert.deepEqual(takeOut(place(["npcs", 4, "shop_items", 2, "type_id"])), {
    list: "npcs",
    row: 4,
    edits: [{ path: ["shop_items", 2, "type"], text: "0" }, { path: ["shop_items", 2, "type_id"], text: "0" }],
    where: "Erina's goods (slot 3; the slot stays, empty)",
  });
  // A quest's reward: the item's type, id and count of that one place, in that reward.
  assert.deepEqual(takeOut(place(["quests", 2, "results", 1, "reward_items", 0, "type_id"], "3", { name: "Wolf hunt" })), {
    list: "quests",
    row: 2,
    edits: ["type", "type_id", "count"].map((f) => ({ path: ["results", 1, "reward_items", 0, f], text: "0" })),
    where: "the rewards of Wolf hunt (reward 2, item 1; the place stays, empty)",
  });
  assert.deepEqual(takeOut(place(["quests", 2, "start_items", 2, "type"], "3", { name: null }))?.edits.map((e) => e.path.join("/")), ["start_items/2/type", "start_items/2/type_id", "start_items/2/count"]);
  // A product's item: its id and its count.
  assert.deepEqual(takeOut(place(["products", 24, "items", 2, "item_id"], null, { name: "Box" })), {
    list: "products",
    row: 24,
    edits: [{ path: ["items", 2, "item_id"], text: "0" }, { path: ["items", 2, "count"], text: "0" }],
    where: "Box (place 3 of its items; the place stays, empty)",
  });
});

test("what more of a quest hangs on is not emptied from here, and why is said", () => {
  const farm = place(["quests", 2, "required_items", 1, "type_id"]);
  assert.equal(takeOut(farm), null);
  assert.match(whyKept(farm) ?? "", /count this item by its place/);
  const starts = place(["quests", 2, "start_item_type_id"]);
  assert.equal(takeOut(starts), null);
  assert.match(whyKept(starts) ?? "", /starts the quest/);
  // A place that is emptied, and one that is no quest's, have no such reason.
  assert.equal(whyKept(place(["quests", 2, "results", 0, "reward_items", 0, "type_id"])), null);
  assert.equal(whyKept(place(["sets", 2, "members", 0, "second"])), null);
  assert.equal(takeOut(place(["sets", 2, "members", 0, "second"])), null);
  assert.equal(takeOut(place(["item_links", 3, "key"])), null);
});

test("an item goes into the first empty place, never twice, and a full list is not made longer", () => {
  const at = (empty: boolean, same = false) => ({ step: empty ? "e" : "h", empty, same });
  assert.deepEqual(freePlace([at(false), { step: 7, empty: true, same: false }, at(true)]), { step: 7, at: 1 });
  assert.deepEqual(freePlace([at(true), at(false, true)]), { has: 1 });
  assert.deepEqual(freePlace([at(false), at(false), at(false)]), { full: 3 });
  assert.deepEqual(freePlace([]), { full: 0 });
});

test("a count is a whole number of one byte, and the cash shop numbers an item by thousands", () => {
  assert.deepEqual(["1", " 20 ", "255"].map(countOf), [1, 20, 255]);
  assert.deepEqual(["0", "256", "1.5", "-1", "", "1e2", "0x10", "1000"].map(countOf), Array(8).fill(null));
  assert.equal(cashId((25 << 8) | 7), 25007);
  assert.equal(cashId((100 << 8) | 255), 100255);
});

test("a place is the same only in the same file, row and field", () => {
  const a = place(["npcs", 4, "shop_items", 2, "type_id"]);
  assert.ok(samePlace(a, table(), place(["npcs", 4, "shop_items", 2, "type_id"]), table()));
  assert.ok(!samePlace(a, table(), place(["npcs", 4, "shop_items", 3, "type_id"]), table()));
  assert.ok(!samePlace(a, table(), place(["npcs", 4, "shop_items", 2, "type_id"], "65538"), table()));
  assert.ok(!samePlace(a, table(), place(["npcs", 4, "shop_items", 2, "type_id"]), table(8)));
});

test("the line counts by kind and says when more were found than are shown", () => {
  const used: Used = { tables: [table()], found: 3, places: [place(["npcs", 0, "shop_items", 0, "type_id"]), place(["npcs", 4, "shop_items", 0, "type_id"]), place(["products", 1, "items", 0, "item_id"], null)], unread: [] };
  assert.equal(usedLine(used), "Named in 2 merchants' slots, 1 cash shop product.");
  assert.equal(usedLine({ ...used, found: 900 }), "Named in 2 merchants' slots, 1 cash shop product. The first 3 of 900 are shown.");
  assert.equal(usedLine({ tables: [], found: 0, places: [], unread: [] }), "No table of this client names this item.");
  assert.equal(tableName("Data\\Npc\\NpcQuest.SData"), "NpcQuest.SData");
});
