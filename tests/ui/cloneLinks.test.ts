import assert from "node:assert/strict";
import { test } from "node:test";
import { follows, holds, isEmpty, MOST_GOODS, noneTaken, notFollowed, notListed, othersLine, partFor, slotEdits, type Slot } from "../../src/components/cloneLinks.ts";
import { columnWords, copiedLine, extraEdits, extraFields, looksWords, replacedLine, sameNameLine } from "../../src/components/cloneRules.ts";
import type { Used, UsedPlace } from "../../src/components/usedRules.ts";

const SWORD = (1 << 8) | 1;
const COPY = (1 << 8) | 4;
const place = (table: number, path: (string | number)[], name: string | null = null): UsedPlace => ({ table, path, key: "7", held: null, name });
const used = (places: UsedPlace[], found = places.length): Used => ({
  tables: [{ title: "data/NpcQuest.SData", tableId: null, archiveId: 1, entry: 5, found: 1 }, { title: "data/Cash.SData", tableId: null, archiveId: 1, entry: 6, found: 1 }],
  found,
  places,
  unread: [],
});
const good = (step: number, type: number, id: number): Slot => ({ step, values: { type: String(type), type_id: String(id) } });
const item = (step: number, type: number, id: number, count: number): Slot => ({ step, values: { type: String(type), type_id: String(id), count: String(count) } });
const product = (step: number, id: number, count: number): Slot => ({ step, values: { item_id: String(id), count: String(count) } });

test("a merchant's goods, a quest's rewards and handed-out items and a product are followed; a set, a requirement and a quest link are not", () => {
  const u = used([
    place(0, ["npcs", 3, "shop_items", 5, "type_id"], "Smith"),
    place(0, ["quests", 9, "results", 1, "reward_items", 2, "type_id"], "Wolf Hunt"),
    place(0, ["quests", 9, "start_items", 0, "type_id"], "Wolf Hunt"),
    place(0, ["quests", 9, "required_items", 0, "type_id"], "Wolf Hunt"),
    place(1, ["products", 4, "items", 1, "item_id"], "Starter Pack"),
    place(0, ["sets", 2, "pieces", 0, "type_id"], "Wolf Set"),
  ]);
  const found = follows(u);
  assert.deepEqual(found.map((f) => [f.at, f.kind, f.list, f.slot]), [
    [0, "merchant", ["npcs", 3, "shop_items"], 5],
    [1, "reward", ["quests", 9, "results", 1, "reward_items"], 2],
    [2, "start", ["quests", 9, "start_items"], 0],
    [4, "cash", ["products", 4, "items"], 1],
  ]);
  assert.deepEqual(found.map((f) => f.words), ["Smith's goods (slot 6)", "a reward of Wolf Hunt (quest 7, reward 2, item 3)", "what Wolf Hunt hands out when it starts (quest 7, item 1)", "Starter Pack (item 2)"]);
  assert.equal(notFollowed(u), 2);
  assert.match(othersLine(u)!, /^2 other places name the original/);
  assert.equal(othersLine(used([u.places[0]!])), null);
  // More places were found than are listed (the list is cut): what they are is not known, and that is said, not
  // told as "a set or a requirement".
  const cut = used([u.places[0]!], 40);
  assert.deepEqual([notFollowed(cut), notListed(cut)], [0, 39]);
  assert.match(othersLine(cut)!, /^39 more places were found than are listed here/);
  assert.match(othersLine(used(u.places, 7))!, /^2 other places name the original.*1 more place was found than are listed here/);
});

test("a slot holds an item by type and id, a product's by the cash shop's own number", () => {
  assert.ok(holds("merchant", good(0, 1, 1), SWORD) && !holds("merchant", good(0, 1, 4), SWORD));
  assert.ok(holds("cash", product(0, 1001, 1), SWORD) && !holds("cash", product(0, 1004, 1), SWORD));
  assert.ok(isEmpty("merchant", good(0, 0, 0)) && !isEmpty("merchant", good(0, 0, 3)) && isEmpty("cash", product(0, 0, 5)));
  assert.deepEqual(slotEdits("merchant", COPY, good(0, 1, 1)), [{ path: ["type"], text: "1" }, { path: ["type_id"], text: "4" }]);
  assert.deepEqual(slotEdits("reward", COPY, item(0, 1, 1, 3)).at(-1), { path: ["count"], text: "3" });
  assert.deepEqual(slotEdits("cash", COPY, product(0, 1001, 0)), [{ path: ["item_id"], text: "1004" }, { path: ["count"], text: "1" }]);
});

test("the copy takes an empty slot, else a new one at a merchant with room; a list takes it once", () => {
  const [smith] = follows(used([place(0, ["npcs", 3, "shop_items", 0, "type_id"], "Smith")]));
  const slots = [good(0, 1, 1), good(1, 0, 0), good(2, 2, 2)];
  const taken = noneTaken();
  const first = partFor(smith!, slots, 3, taken, SWORD, COPY);
  const edits = [{ path: ["shop_items", 1, "type"], text: "1" }, { path: ["shop_items", 1, "type_id"], text: "4" }];
  assert.deepEqual(first, { part: { kind: "set", row: ["npcs", 3], edits }, text: "into the empty slot 2" });
  // The original is in this list a second time, ticked too: the copy is there already.
  const second = partFor(smith!, slots, 3, taken, SWORD, COPY);
  assert.match("why" in second ? second.why : "", /goes into this list already/);
  // No empty slot: a new one after the last.
  const full = [good(0, 1, 1), good(1, 2, 2)];
  assert.deepEqual(partFor(smith!, full, 2, noneTaken(), SWORD, COPY), { part: { kind: "add", list: ["npcs", 3, "shop_items"], duplicate: null, edits: slotEdits("merchant", COPY, full[0]!) }, text: "into a new slot 3" });
});

test("a place that cannot take the copy says why and gets no part", () => {
  const [smith, , reward] = follows(used([
    place(0, ["npcs", 3, "shop_items", 0, "type_id"], "Smith"),
    place(0, ["npcs", 4, "shop_items", 0, "type_id"], "Trader"),
    place(0, ["quests", 9, "results", 0, "reward_items", 0, "type_id"], "Wolf Hunt"),
  ]));
  const why = (found: ReturnType<typeof partFor>) => ("why" in found ? found.why : "");
  // The original is no longer there.
  assert.match(why(partFor(smith!, [good(0, 2, 2)], 1, noneTaken(), SWORD, COPY)), /no longer holds the original/);
  // The copy's number is in the list already (a row of that number was there before).
  assert.match(why(partFor(smith!, [good(0, 1, 1), good(1, 1, 4), good(2, 0, 0)], 3, noneTaken(), SWORD, COPY)), /copy's number already/);
  // A full merchant, and one whose slots were not all read.
  const full = Array.from({ length: MOST_GOODS }, (_, i) => good(i, 1, 1));
  assert.match(why(partFor(smith!, full, MOST_GOODS, noneTaken(), SWORD, COPY)), /has 100 goods already/);
  assert.match(why(partFor(smith!, full, MOST_GOODS + 20, noneTaken(), SWORD, COPY)), /Not every slot/);
  // A quest's rewards are a fixed number of places: none is added.
  assert.match(why(partFor(reward!, [item(0, 1, 1, 1), item(1, 2, 2, 1)], 2, noneTaken(), SWORD, COPY)), /All 2 places of this list are taken/);
});

test("the values typed for the copy: none without a field, never one twice, never the name", () => {
  const fields = [{ key: "name", step: "name", title: "Name" }, { key: "icon", step: "icon", title: "Icon" }, { key: "model", step: "model", title: "Model" }];
  assert.deepEqual(extraFields(fields).map((f) => f.key), ["icon", "model"]);
  assert.deepEqual(extraEdits([{ key: "", text: "9" }, { key: "icon", text: "12" }], fields), { edits: [{ path: ["icon"], text: "12" }] });
  assert.deepEqual(extraEdits([{ key: "icon", text: "12" }, { key: "icon", text: "13" }], fields), { why: "Icon is given twice." });
  // A field the row no longer has is not written.
  assert.deepEqual(extraEdits([{ key: "gone", text: "1" }], fields), { edits: [] });
});

test("the copy is told in the table's words: a level's values by its level, the rest counted, a taken name said", () => {
  const columns = [{ key: "required_level", title: "Required level" }, { key: "word24" }];
  assert.equal(columnWords(columns, { column: "required_level", inside: null }), "Required level");
  assert.equal(columnWords(columns, { column: "name", inside: "Level 3" }), "Level 3 · name");
  // A byte of an item's record that no column holds is named as that, not as a row inside the item.
  assert.equal(columnWords(columns, { column: "fixed_record", inside: "byte 126" }, "item"), "Record byte 126, in no column");
  // The table labels a row inside a row by its place from 0: a skill's is its level.
  assert.equal(columnWords(columns, { column: "name", inside: "2" }, "skill"), "Level 3 · name");
  assert.equal(columnWords(columns, { column: "name", inside: "0" }), "Row 1 · name");
  assert.match(looksWords("item"), /^Its icon and its model are values of the row/);
  assert.match(looksWords("monster"), /^Its model is a value of the row.*give it another/);
  assert.match(looksWords("skill"), /^Its icon is a value/);
  assert.equal(columnWords(columns, { column: "attack_range", inside: null }), "attack range");
  assert.match(copiedLine({ copied: 1 }), /^1 other value is the original's, copied as it is\.$/);
  assert.match(copiedLine({ copied: 1234 }), /^1,234 other values are/);
  assert.equal(sameNameLine("item", { sameName: [], namedSo: 0 }), null);
  // A copy written over a row says what that row loses; a new row has no such line.
  assert.equal(replacedLine({ replaced: null }, "17:53 · ???053"), null);
  assert.match(replacedLine({ replaced: 31 }, "17:53 · ???053")!, /^17:53 · \?\?\?053 is written over: 31 of its own values go\. It keeps its number/);
  assert.match(replacedLine({ replaced: 1 }, "The row")!, /1 of its own values goes\./);
  assert.match(sameNameLine("item", { sameName: [{ row: 0, key: SWORD, name: "Sword" }], namedSo: 1 })!, /^Another item has this name already \(1:1 \(key 257\)\)\. The game tells them apart by number/);
  assert.match(sameNameLine("monster", { sameName: [{ row: 0, key: 7, name: "Wolf" }], namedSo: 9 })!, /^9 other monsters have this name already \(7 and 8 more\)/);
});
