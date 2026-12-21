import assert from "node:assert/strict";
import { test } from "node:test";
import { recordOf, samePlace, takeOut, tableName, usedLine, useWords, type Used, type UsedPlace, type UsedTable } from "../../src/components/usedRules.ts";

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

test("taking an item out empties its slot and writes no other", () => {
  assert.deepEqual(takeOut(place(["npcs", 4, "shop_items", 2, "type_id"])), {
    list: "npcs",
    row: 4,
    edits: [{ path: ["shop_items", 2, "type"], text: "0" }, { path: ["shop_items", 2, "type_id"], text: "0" }],
  });
  assert.equal(takeOut(place(["quests", 2, "results", 0, "reward_items", 0, "type_id"])), null);
  assert.equal(takeOut(place(["products", 24, "items", 2, "item_id"])), null);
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
