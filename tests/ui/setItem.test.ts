import assert from "node:assert/strict";
import test from "node:test";
import type { Step } from "../../src/lib/api.ts";
import { keyOf as pathKey, type Get, type Write } from "../../src/features/record/form.ts";
import { emptySlot, goodsEvent, ITEM_ID_AND_COUNT, itemSource, keyOf, moveItem, PAIR, putItem, sameItem, slotsOf, type Shape } from "../../src/features/record/goods.ts";
import { BONUSES, closeGaps, givenBy, numbersOf, PIECES, pieceNote, piecesRead, setSummary, tierNote, tiersOf, tiersShown, withNumber } from "../../src/features/record/setItem.ts";

/** A row's values by their path, as the editor's draft gives them. */
const row = (values: Record<string, string>): Get => (path) => values[pathKey(path)];
const none = () => false;
/** A list of `count` rows at `path`: each row's fields from `at(i)`. */
const list = (path: Step[], count: number, at: (i: number) => Record<string, string | number>): Record<string, string> =>
  Object.fromEntries(Array.from({ length: count }, (_, i) => Object.entries(at(i)).map(([field, v]) => [pathKey([...path, i, field]), String(v)])).flat());
const steps = (n: number): Step[] => Array.from({ length: n }, (_, i) => i);
const said = (writes: Write[]) => writes.map((w) => `${w.path.slice(-2).join(".")}=${w.text}`);

/** A set's 13 pieces: `items` first, the rest 0, 0. */
const pieces = (items: [number, number][]) => slotsOf(PIECES, steps(13), row(list(PIECES, 13, (i) => ({ first: items[i]?.[0] ?? 0, second: items[i]?.[1] ?? 0 }))), none, PAIR);

// ---- slots of another shape than a merchant's --------------------------------------------------------------------------

test("a set's piece is read from its pair of words and written back to them", () => {
  const slots = pieces([[37, 1], [97, 2]]);
  assert.deepEqual(slots.slice(0, 3).map((s) => [s.type, s.id]), [[37, 1], [97, 2], [0, 0]]);
  const p = putItem(PIECES, slots, null, { type: 96, id: 1 }, 0, PAIR);
  assert.ok("writes" in p);
  assert.equal(p.slot, 2);
  assert.deepEqual(said(p.writes), ["2.first=96", "2.second=1"]);
  assert.deepEqual(said(emptySlot(PIECES, slots, 0, PAIR)), ["0.first=0", "0.second=0"]);
});

test("a full list of pieces says how many a set has, not what a merchant keeps", () => {
  const slots = pieces(Array.from({ length: 13 }, (_, i): [number, number] => [1, i + 1]));
  const done = goodsEvent({ path: PIECES, slots, hidden: 0, shape: PAIR, full: ": a set has 13 pieces" }, null, { kind: "add", item: { type: 2, id: 2 }, at: null });
  assert.deepEqual(done.writes, []);
  assert.equal(done.words, "Every slot holds an item: empty one: a set has 13 pieces");
});

test("a product's item is one number, type x 1000 + id, and its count goes with it", () => {
  const ITEMS: Step[] = ["items"];
  const get = row(list(ITEMS, 4, (i) => [{ item_id: 25069, count: 3 }, { item_id: 0, count: 0 }, { item_id: 0, count: 7 }, { item_id: 100001, count: 1 }][i]!));
  const slots = slotsOf(ITEMS, steps(4), get, none, ITEM_ID_AND_COUNT);
  assert.deepEqual(slots.map((s) => [s.type, s.id, s.along]), [[25, 69, ["3"]], [0, 0, ["0"]], [0, 0, ["7"]], [100, 1, ["1"]]]);
  // Into an empty place whose count is 0: the count becomes 1. A count already typed there stays.
  const first = putItem(ITEMS, slots, 1, { type: 1, id: 11 }, 0, ITEM_ID_AND_COUNT);
  assert.deepEqual("writes" in first && said(first.writes), ["1.item_id=1011", "1.count=1"]);
  const kept = putItem(ITEMS, slots, 2, { type: 1, id: 11 }, 0, ITEM_ID_AND_COUNT);
  assert.deepEqual("writes" in kept && said(kept.writes), ["2.item_id=1011"]);
  // Emptied: the item and its count. Moved: the count goes with the item, and the place it leaves holds neither.
  assert.deepEqual(said(emptySlot(ITEMS, slots, 0, ITEM_ID_AND_COUNT)), ["0.item_id=0", "0.count=0"]);
  const moved = moveItem(ITEMS, slots, 0, 1, ITEM_ID_AND_COUNT);
  assert.deepEqual(Array.isArray(moved) && said(moved), ["1.item_id=25069", "1.count=3", "0.item_id=0", "0.count=0"]);
});

test("a count being typed makes its slot taken, as a type or an id being typed does", () => {
  const ITEMS: Step[] = ["items"];
  const get = row(list(ITEMS, 2, () => ({ item_id: 0, count: 0 })));
  const typing = (p: Step[]) => pathKey(p) === pathKey([...ITEMS, 0, "count"]);
  const slots = slotsOf(ITEMS, steps(2), get, typing, ITEM_ID_AND_COUNT);
  const p = putItem(ITEMS, slots, null, { type: 1, id: 1 }, 0, ITEM_ID_AND_COUNT);
  assert.equal("slot" in p && p.slot, 1);
});

test("a merchant's slots are read and written as before when no shape is named", () => {
  const GOODS: Step[] = ["shop_items"];
  const slots = slotsOf(GOODS, steps(2), row(list(GOODS, 2, (i) => ({ type: i === 0 ? 5 : 0, type_id: i === 0 ? 9 : 0 }))), none);
  assert.deepEqual(slots, [{ step: 0, type: 5, id: 9, typed: false }, { step: 1, type: 0, id: 0, typed: false }]);
  const p = putItem(GOODS, slots, null, { type: 1, id: 2 });
  assert.deepEqual("writes" in p && said(p.writes), ["1.type=1", "1.type_id=2"]);
  const shape: Shape = PAIR; // a shape is a value: the default is the merchant's
  assert.notEqual(shape.item[0], "type");
});

test("the item table of a file in an Item folder is the Item.SData beside it; a file elsewhere has none", () => {
  assert.deepEqual(itemSource({ file: null, archiveId: 4 }, true), { archive: 4 });
  assert.deepEqual(itemSource({ file: "D:\\data\\Item\\SetItem.SData", archiveId: 0 }, true), { file: "D:\\data\\Item\\Item.SData" });
  assert.deepEqual(itemSource({ file: "D:/data/item/Cash.SData", archiveId: 0 }, true), { file: "D:/data/item/Item.SData" });
  const lost = itemSource({ file: "D:\\loose\\SetItem.SData", archiveId: 0 }, true);
  assert.ok("why" in lost && /in no Item folder/.test(lost.why));
  // A merchant's table is found as before.
  assert.deepEqual(itemSource({ file: "D:\\data\\Npc\\NpcQuest.SData", archiveId: 0 }), { file: "D:\\data\\Item\\Item.SData" });
});

// ---- a set's pieces ----------------------------------------------------------------------------------------------------

test("the pieces end at the first empty place: what comes after is not read, and is said so", () => {
  const slots = pieces([[37, 1], [37, 2], [0, 0], [97, 1]]);
  assert.equal(piecesRead(slots), 2);
  assert.equal(pieceNote(slots[0]!, 0, slots), undefined);
  assert.equal(pieceNote(slots[2]!, 2, slots), undefined); // an empty place says nothing
  assert.match(pieceNote(slots[3]!, 3, slots) ?? "", /^Not read/);
  assert.equal(piecesRead(pieces([])), 0);
  assert.equal(piecesRead(pieces(Array.from({ length: 13 }, (): [number, number] => [1, 1]))), 13);
});

test("the same item twice is named by the piece that has it first", () => {
  const slots = pieces([[37, 1], [97, 1], [37, 1]]);
  assert.equal(pieceNote(slots[2]!, 2, slots), "The same item as piece 1");
  assert.equal(pieceNote(slots[0]!, 0, slots), undefined);
});

test("moving the pieces up keeps their order, writes only the places that change, and waits for typed text", () => {
  const slots = pieces([[37, 1], [0, 0], [97, 1], [0, 0], [96, 1]]);
  const done = closeGaps(PIECES, slots);
  assert.ok(Array.isArray(done));
  assert.deepEqual(said(done), ["1.first=97", "1.second=1", "2.first=96", "2.second=1", "4.first=0", "4.second=0"]);
  assert.deepEqual(closeGaps(PIECES, pieces([[37, 1], [97, 1]])), []); // nothing to move: nothing written
  const typing = slotsOf(PIECES, steps(13), row(list(PIECES, 13, (i) => ({ first: i === 2 ? 5 : 0, second: i === 2 ? 5 : 0 }))), (p) => pathKey(p) === pathKey([...PIECES, 0, "first"]), PAIR);
  assert.deepEqual(closeGaps(PIECES, typing), { why: "Piece 1 has text that is not a number yet: finish it first" });
});

test("numbers above 255: the game reads their low bytes, and no piece is lost for sharing those with another", () => {
  // 1, 300 is read as 1, 44 (tables/labels.rs `key_of`), which is the key of 1, 44 and not of 2, 44.
  assert.equal(keyOf({ type: 1, id: 300 }), keyOf({ type: 1, id: 44 }));
  assert.notEqual(keyOf({ type: 1, id: 300 }), keyOf({ type: 2, id: 44 }));
  assert.equal(sameItem({ type: 1, id: 300 }, { type: 1, id: 44 }), false);
  const slots = pieces([[0, 0], [1, 44], [1, 300]]);
  const done = closeGaps(PIECES, slots);
  assert.ok(Array.isArray(done));
  // Both pieces move up, each with its own numbers (a place that changes is written whole; the draft drops what is as stored).
  assert.deepEqual(said(done), ["0.first=1", "0.second=44", "1.first=1", "1.second=300", "2.first=0", "2.second=0"]);
  const kept = pieces([[1, 44], [1, 300]]);
  assert.equal(pieceNote(kept[1]!, 1, kept), "The same item as piece 1"); // as the game reads it
  const alone = pieces([[1, 300]]);
  assert.equal(pieceNote(alone[0]!, 0, alone), "Above 255: the game reads the low byte of each, 1, 44");
});

// ---- a set's bonuses ---------------------------------------------------------------------------------------------------

/** 13 places: `on` by its place (0 first) with its text. */
const tiers = (on: Record<number, string>, off: Record<number, string> = {}) =>
  tiersOf(BONUSES, steps(13), row(list(BONUSES, 13, (i) => ({ present: i in on ? "true" : "false", text: on[i] ?? off[i] ?? "" }))));

test("a place is on by its flag, and what is wrong with it is said by the pieces the set has", () => {
  const t = tiers({ 1: "[2] Synergy:\n- LUC +20", 4: "[5] Synergy", 6: "", 7: "0", 8: " 0.0 " }, { 2: "left behind" });
  assert.deepEqual([t[0]!.present, t[1]!.present, t[1]!.text], [false, true, "[2] Synergy:\n- LUC +20"]);
  assert.equal(tierNote(t[0]!, 0, 5), undefined);
  assert.equal(tierNote(t[1]!, 1, 5), undefined);
  assert.equal(tierNote(t[4]!, 4, 5), undefined); // 5 pieces, place 5: reached
  assert.equal(tierNote(t[4]!, 4, 4), "Never reached: the set has 4 pieces");
  assert.equal(tierNote(t[4]!, 4, 1), "Never reached: the set has 1 piece");
  assert.match(tierNote(t[2]!, 2, 5) ?? "", /^Switched off: its text is not saved/);
  assert.equal(tierNote(t[6]!, 6, 13), "On, but it says nothing");
  assert.match(tierNote(t[7]!, 7, 13) ?? "", /^The game reads 0 as no bonus/);
  assert.match(tierNote(t[8]!, 8, 13) ?? "", /^The game reads 0 as no bonus/);
});

test("the places shown reach the last one in use and at least the pieces read; the rest are asked for", () => {
  assert.equal(tiersShown(tiers({ 1: "a", 4: "b" }), 5), 5);
  assert.equal(tiersShown(tiers({ 1: "a", 8: "b" }), 5), 9);
  assert.equal(tiersShown(tiers({}, { 10: "off, with text" }), 2), 11);
  assert.equal(tiersShown(tiers({}), 0), 0);
  assert.equal(tiersShown(tiers({}), 13), 13);
});

test("a bonus of whole numbers with commas is a server's form; anything else is a text", () => {
  assert.deepEqual(numbersOf("100,0,100,0,0,0,1000,0,0,0,0,0"), [100, 0, 100, 0, 0, 0, 1000, 0, 0, 0, 0, 0]);
  assert.deepEqual(numbersOf(" 5 , -3 "), [5, -3]);
  assert.equal(numbersOf("[2] Synergy:\n- LUC +20"), null);
  assert.equal(numbersOf("100"), null); // one number alone may be a text
  assert.equal(numbersOf("1,2,"), null);
  assert.equal(numbersOf("1.5,2"), null);
  assert.equal(numbersOf(""), null);
});

test("one number of a server's bonus changes and the rest stays as written", () => {
  assert.equal(withNumber("100, 0,100", 1, 25), "100, 25,100");
  assert.equal(withNumber("100,0,100", 2, -7), "100,0,-7");
  assert.equal(withNumber("100,0,100", 3, 1), "100,0,100"); // no such number: nothing changes
  assert.deepEqual(numbersOf(withNumber("1,2,3", 0, 9)), [9, 2, 3]);
});

test("the numbers of each count of pieces: its place alone, and the places up to it added up, exactly", () => {
  const { rows, uneven } = givenBy(tiers({ 1: "100,0,100", 2: "500,0,500", 3: "text", 4: "1,2", 5: "1,1,1" }, { 6: "9,9,9" }));
  assert.deepEqual(rows, [
    { pieces: 2, alone: [100, 0, 100], summed: [100, 0, 100] },
    { pieces: 3, alone: [500, 0, 500], summed: [600, 0, 600] },
    { pieces: 6, alone: [1, 1, 1], summed: [601, 1, 601] },
  ]);
  assert.deepEqual(uneven, [5]); // two numbers where the others have three; the text and the place switched off are no numbers
  assert.deepEqual(givenBy(tiers({ 1: "a text" })), { rows: [], uneven: [] });
});

test("the set in one line", () => {
  assert.equal(setSummary(pieces([[37, 1], [37, 2]]), tiers({ 1: "x" })), "2 pieces read, 1 bonus on");
  assert.equal(setSummary(pieces([[37, 1]]), tiers({})), "1 piece read, 0 bonuses on");
});
