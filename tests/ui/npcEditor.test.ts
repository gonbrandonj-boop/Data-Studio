import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import type { ColumnView, GridView, Step } from "../../src/lib/api.ts";
import { keyOf as pathKey, nameShown, put, smallList, writeField, type Field, type Get, type Write } from "../../src/features/record/form.ts";
import { formOf } from "../../src/features/record/forms.ts";
import { FACTIONS, NAME_COLORS, typesOf } from "../../src/features/record/item.ts";
import { faceList, pickFace } from "../../src/features/record/npcPick.ts";
import { modelLabel, searchModels, type ModelChoices } from "../../src/features/record/modelPick.ts";
import {
  COLORS, dropEvent, emptySlot, goodsEvent, goodsFilter, goodsKinds, goodsShown, isSet, itemSource, kindOf, listKey, menusOf, moveItem, NO_FIND, putItem, settled, slotsOf, sortOf, sourceWords, stepTo, withChoice, withKind, wordsFilter, type Find, type GoodsEvent, type Slot,
} from "../../src/features/record/goods.ts";
import { chosen, quickFilters } from "../../src/features/table/quick.ts";
import { builtinViews } from "../../src/features/table/views.ts";

/** Npc.MON as `table_model_choices` gives it: each record by its first part's mesh, its number its place. */
const npcModels = (names: string[]): ModelChoices => ({
  catalog: "Npc\\Npc.MON", archiveId: 1, entry: 2, list: "records", note: null, rows: "NPCs", models: names.map((name, model) => ({ model, row: model, name, uses: 0 })),
});

// ---- the face picker -------------------------------------------------------------------------------------------------

test("the face grid lists every face that exists once, in order, and only numbers the game loads", () => {
  // legacy_npc_faces: the numbers the pictures of interface\NpcFace are named by.
  assert.deepEqual(faceList([40, 38, 38, 7, 65535]), [7, 38, 40, 65535]);
  assert.deepEqual(faceList([]), []);
  assert.deepEqual(faceList([-1, 65536, 1.5, 12]), [12]);
});

test("the face picker's pick (RecordEditor's onPick) writes the face into the Portrait model field only, through the editor's write", () => {
  const npcGet: Get = (p) => (p.length === 1 ? (p[0] === "model" ? "38" : "0") : undefined);
  const wrote: [Field, string][] = [];
  const forgot: Field[] = [];
  pickFace(formOf("Npc", npcGet), (f, text) => wrote.push([f, text]), (f) => forgot.push(f))(12);
  assert.equal(wrote.length, 1);
  const [f, text] = wrote[0]!;
  assert.equal(f.label, "Portrait model");
  // What the editor's write puts in the draft for that field (RecordEditor.tsx `write`: writeField of it).
  assert.deepEqual(writeField(f, npcGet, text), [{ path: ["model"], text: "12" }]);
  // Text typed in the field before is replaced by the pick: the editor forgets it, as after any pick.
  assert.deepEqual(forgot, [f]);
});

// ---- the model by name -----------------------------------------------------------------------------------------------

test("the model picker lists the NPC model catalog's names, each with its number", () => {
  // table_model_choices: Npc.MON's records by their first part's mesh, as its grid names them; a record without one by number.
  const models = npcModels(["NPC_elf_wom1.3DC", "NPC_elf_wom2.3DC", ""]);
  assert.deepEqual(searchModels(models.models, "").map((c) => modelLabel(models, String(c.model))), ["NPC_elf_wom1.3DC (0)", "NPC_elf_wom2.3DC (1)", "Model 2 (2)"]);
});
// ---- the merchant's goods --------------------------------------------------------------------------------------------

const GOODS: Step[] = ["shop_items"];
const slots = (...pairs: [number, number][]): Slot[] => pairs.map(([type, id], step) => ({ step, type, id, typed: false }));
const touched = (writes: { path: Step[] }[]) => [...new Set(writes.map((w) => w.path[1]))];

/** A merchant's goods as MerchantGoods.tsx drives them: its slots read from the draft (`slotsOf`), each gesture one
 *  `goodsEvent`, whose words and selection it keeps and whose writes go into the draft as RecordEditor.tsx `fill` puts
 *  them (form.ts `put`, the typed text of each path written forgotten). `typed`: text being typed, by path. */
function merchant(stored: [number, number][], typed: [Step[], string][] = [], hidden = 0) {
  const kept = new Map<string, string>();
  stored.forEach(([type, id], i) => (kept.set(pathKey([...GOODS, i, "type"]), String(type)), kept.set(pathKey([...GOODS, i, "type_id"]), String(id))));
  const was: Get = (p) => kept.get(pathKey(p));
  let draft = new Map<string, Write>();
  const typing = new Map(typed.map(([p, text]) => [pathKey(p), text]));
  const get: Get = (p) => draft.get(pathKey(p))?.text ?? was(p);
  const m = {
    selected: null as number | null,
    words: null as string | null,
    typing,
    slots: () => slotsOf(GOODS, stored.map((_, i) => i), get, (p) => typing.has(pathKey(p))),
    act(e: GoodsEvent) {
      const d = goodsEvent({ path: GOODS, slots: m.slots(), hidden }, m.selected, e);
      m.words = d.words;
      m.selected = d.selected;
      if (d.writes.length === 0) return;
      draft = put(draft, was, d.writes);
      for (const w of d.writes) typing.delete(pathKey(w.path));
    },
    /** "<<" or a double click: into the selected slot, or the first empty one. */
    add: (type: number, id: number) => m.act({ kind: "add", item: { type, id }, at: m.selected }),
    pairs: () => m.slots().map((s) => [s.type, s.id]),
  };
  return m;
}

test("ten double-clicks fill ten empty slots, one item each, and the items already sold stay", () => {
  const m = merchant([[1, 1], ...Array.from({ length: 10 }, (): [number, number] => [0, 0]), [3, 2]]);
  for (let i = 1; i <= 10; i++) m.add(5, i);
  assert.deepEqual(m.pairs(), [[1, 1], ...Array.from({ length: 10 }, (_, i) => [5, i + 1]), [3, 2]]);
  assert.equal(m.words, null);
  // An eleventh finds no empty slot: refused in words, nothing written.
  m.add(5, 11);
  assert.match(m.words ?? "", /Every slot holds an item/);
  assert.deepEqual(m.pairs().at(-2), [5, 10]);
});

test("a slot chosen, then <<: the item goes there, and the next << goes to the next empty slot", () => {
  const m = merchant([[1, 1], [0, 0], [0, 0], [0, 0]]);
  m.selected = 3;
  m.add(5, 1);
  assert.equal(m.selected, null);
  m.add(5, 2);
  assert.deepEqual(m.pairs(), [[1, 1], [5, 2], [0, 0], [5, 1]]);
});

test("<< or a double click onto a slot that holds an item is refused in words; nothing is written", () => {
  const m = merchant([[1, 1], [0, 0], [1, 11], [0, 0]]);
  m.selected = 2;
  m.add(5, 3);
  assert.equal(m.words, "Slot 3 holds an item: empty it first, or pick an empty slot");
  assert.deepEqual(m.pairs(), [[1, 1], [0, 0], [1, 11], [0, 0]]);
  assert.equal(m.selected, 2);
  // The helper alone says the same.
  const put = putItem(GOODS, slots([1, 1], [0, 0], [1, 11]), 2, { type: 5, id: 3 });
  assert.ok("why" in put && put.why.startsWith("Slot 3 holds an item"), JSON.stringify(put));
});

test("an add onto a slot with typed text 1x changes nothing, and the typed text stays", () => {
  const typedPath: Step[] = [...GOODS, 1, "type_id"];
  for (const how of ["selected", "dropped", "first empty"] as const) {
    const m = merchant([[1, 1], [0, 0], [0, 0]], [[typedPath, "1x"]]);
    if (how === "selected") (m.selected = 1, m.add(5, 3));
    else if (how === "dropped") m.act({ kind: "add", item: { type: 5, id: 3 }, at: 1 });
    else m.add(5, 3);
    assert.equal(m.typing.get(pathKey(typedPath)), "1x", how);
    assert.deepEqual(m.pairs()[1], [0, 0], how);
    if (how === "first empty") assert.deepEqual(m.pairs()[2], [5, 3]);
    else assert.match(m.words ?? "", /Slot 2 has text typed in it/, how);
  }
});

test("a drop puts the item in the row dropped on when it is empty, and is refused on a row that holds one", () => {
  const m = merchant([[1, 1], [0, 0], [0, 0]]);
  m.act({ kind: "add", item: { type: 7, id: 2 }, at: 2 });
  assert.deepEqual(m.pairs(), [[1, 1], [0, 0], [7, 2]]);
  m.act({ kind: "add", item: { type: 8, id: 2 }, at: 0 });
  assert.match(m.words ?? "", /Slot 1 holds an item/);
  assert.deepEqual(m.pairs(), [[1, 1], [0, 0], [7, 2]]);
});

test("a sold item dragged to an empty slot moves there and leaves 0, 0; onto an item, or from typed text, nothing moves", () => {
  const m = merchant([[1, 1], [0, 0], [3, 3]]);
  m.act({ kind: "move", from: 0, to: 1 });
  assert.deepEqual(m.pairs(), [[0, 0], [1, 1], [3, 3]]);
  assert.equal(m.selected, 1);
  m.act({ kind: "move", from: 1, to: 2 });
  assert.match(m.words ?? "", /Slot 3 holds an item/);
  assert.deepEqual(m.pairs(), [[0, 0], [1, 1], [3, 3]]);
  // Its own row: nothing happens.
  m.act({ kind: "move", from: 1, to: 1 });
  assert.deepEqual(m.pairs(), [[0, 0], [1, 1], [3, 3]]);
  const t = merchant([[1, 1], [0, 0]], [[[...GOODS, 0, "type"], "x"]]);
  t.act({ kind: "move", from: 0, to: 1 });
  assert.match(t.words ?? "", /Slot 1 has text that is not a number yet/);
  assert.equal(t.typing.get(pathKey([...GOODS, 0, "type"])), "x");
  assert.deepEqual(t.pairs(), [[1, 1], [0, 0]]);
});

test("the X empties its own slot to 0, 0 and no other", () => {
  const m = merchant([[1, 1], [2, 2], [3, 3]]);
  m.act({ kind: "empty", at: 1 });
  assert.deepEqual(m.pairs(), [[1, 1], [0, 0], [3, 3]]);
  assert.deepEqual(emptySlot(GOODS, slots([1, 1], [2, 2]), 1), [{ path: ["shop_items", 1, "type"], text: "0" }, { path: ["shop_items", 1, "type_id"], text: "0" }]);
  assert.deepEqual(touched(emptySlot(GOODS, slots([1, 1], [2, 2]), 0)), [0]);
});

test("slots past the first 100 are said: a full first 100 says how many more are only in the table", () => {
  const m = merchant([[1, 1], [2, 2]], [], 30);
  m.add(5, 1);
  assert.match(m.words ?? "", /30 more slots are only in the table/);
});

test("moveItem alone: to an empty slot only, from a slot that holds an item", () => {
  const now = slots([1, 1], [0, 0], [3, 3]);
  assert.ok(Array.isArray(moveItem(GOODS, now, 0, 1)));
  for (const [from, to] of [[0, 2], [0, 7], [1, 0]] as const) assert.ok(!Array.isArray(moveItem(GOODS, now, from, to)), `${from} to ${to}`);
});

test("searching the record finds the goods by their own fields, as every list is found", () => {
  const f: Field = { label: "Goods", at: [GOODS], control: "list" };
  const col = (key: string): ColumnView => ({ key, step: key, ty: "ubyte", kind: "integer", editable: true, note: "", fixedLen: null });
  const view = { typeName: "ShopItem", columns: [col("type"), col("type_id")] } as GridView;
  assert.equal(goodsShown(f, view, "type id"), true);
  assert.equal(goodsShown(f, view, "goods"), true);
  assert.equal(goodsShown(f, view, ""), true);
  assert.equal(goodsShown(f, view, "greeting"), false);
  assert.equal(goodsShown(f, undefined, "type id"), false);
});

/** The filter grammar's `key@a..b|c`, `jobs[i]@a..b` and `a=n`, `a>=n`, `a<=n`, joined by commas (session.rs), over a few items. */
type Sample = { key: number; jobs?: number[]; family?: number; required_level?: number };
function kept(filter: string, items: Sample[]): number[] {
  const parts = filter.split(",").map((p) => p.trim()).filter(Boolean);
  const inRanges = (n: number, ranges: string) => ranges.split("|").some((r) => { const [lo, hi = lo] = r.split("..").map(Number); return n >= lo! && n <= hi!; });
  return items.filter((item) => parts.every((p) => {
    const [, col, op, value] = /^([\w[\]]+)(@|>=|<=|=)(.+)$/.exec(p) ?? assert.fail(`unexpected ${p}`);
    const job = /^jobs\[(\d)\]$/.exec(col!);
    const n = job ? (item.jobs ?? [])[Number(job[1])]! : col === "type" ? item.key >> 8 : col === "type_id" ? item.key & 255 : col === "item_id" ? (item.key >> 8) * 1000 + (item.key & 255) : item[col as "key"];
    return op === "@" ? inRanges(n, value!) : op === "=" ? n === Number(value) : op === ">=" ? n >= Number(value) : n <= Number(value);
  })).map((i) => i.key);
}
const kindNamed = (name: string) => goodsKinds().find((k) => k.name === name)!;
const finding = (name: string, f: Partial<Find> = {}): Find => withKind({ ...NO_FIND, ...f }, kindNamed(name));
const menu = (f: Find, id: string) => menusOf(f).find((q) => q.id === id)!;

test("the Type list names the item grid's kinds, whole and by their slots, and each lists the items of that kind", () => {
  const kinds = goodsKinds();
  // The quick filters' own kinds and names, in their order.
  const kind = quickFilters("ITEM:items", [])[0]!;
  // All first: every item, by no kind.
  assert.deepEqual(kinds[0], { id: "all", group: "", name: "All", chips: [] });
  assert.deepEqual([...new Set(kinds.slice(1).map((k) => k.group))], kind.choices.map((c) => c.name));
  assert.equal(new Set(kinds.map((k) => k.id)).size, kinds.length);
  assert.equal(kindNamed("One-handed sword").group, "Weapons");
  assert.ok(kinds.some((k) => k.group === "Armor" && k.name === "Helmets"));
  assert.ok(kinds.some((k) => k.group === "Cloaks" && k.name === "Cloaks"));
  const items = [1, 45, 181, 2, 16, 24].map((type) => ({ key: type * 256 + 7 }));
  const of = (name: string) => kept(goodsFilter(finding(name)), items).map((k) => k >> 8);
  assert.deepEqual(of("One-handed sword"), typesOf(1));
  assert.deepEqual(of("Two-handed sword"), [2]);
  assert.deepEqual(of("All weapons"), [1, 45, 181, 2]);
  assert.deepEqual(of("All"), [1, 45, 181, 2, 16, 24]);
  for (const k of kinds) assert.equal(kindOf(withKind(NO_FIND, k)), k.id);
});

test("class and faction are the item grid's, for every type at once too, where the lapis do not count", () => {
  const sword = finding("One-handed sword");
  const cls = menu(sword, "class");
  assert.deepEqual(cls.choices.map((c) => c.name), ["Fighter / Warrior", "Defender / Guardian", "Ranger / Assassin", "Archer / Hunter", "Mage / Pagan", "Priest / Oracle"]);
  const items = [
    { key: 256 + 1, jobs: [1, 0, 0, 0, 0, 0], family: 0 }, { key: 256 + 2, jobs: [0, 0, 0, 0, 1, 0], family: 2 }, { key: 256 + 3, jobs: [1, 1, 1, 1, 1, 1], family: 6 },
    { key: 16 * 256 + 1, jobs: [0, 0, 0, 0, 1, 0], family: 4 }, { key: 30 * 256 + 1, jobs: [1, 1, 1, 1, 1, 1], family: 1 },
  ];
  assert.deepEqual(kept(goodsFilter(withChoice(sword, cls, cls.choices[4]!.id)), items), [256 + 2, 256 + 3]);
  assert.deepEqual(kept(goodsFilter(withChoice(NO_FIND, cls, cls.choices[4]!.id)), items), [256 + 2, 256 + 3, 16 * 256 + 1], "no lapis");
  const faction = menu(NO_FIND, "faction");
  assert.deepEqual(faction.choices.map((c) => c.name), ["Light", "Fury"]);
  assert.deepEqual(kept(goodsFilter(withChoice(NO_FIND, faction, "light")), items), [257, 258, 259]);
  assert.deepEqual(kept(goodsFilter(withChoice(NO_FIND, faction, "fury")), items), [259, 16 * 256 + 1]);
  // The item grid itself still offers them only once a kind is chosen.
  assert.deepEqual(quickFilters("ITEM:items", []).map((q) => q.id), ["kind", "names"]);
});

test("another type keeps what else is set, but for what it does not have", () => {
  const mage = withChoice(finding("One-handed sword", { color: 3, words: "Blade" }), menu(finding("One-handed sword"), "class"), "4");
  assert.equal(chosen(withKind(mage, kindNamed("Helmets")).chips, "class"), "4");
  const lapis = withKind(mage, kindNamed("Lapis"));
  assert.equal(chosen(lapis.chips, "class"), null);
  assert.deepEqual([lapis.color, lapis.words], [3, "Blade"]);
  assert.deepEqual(menusOf(lapis).map((q) => q.id), ["fits", "names"]);
});

test("levels from and to, not asked of a lapis, whose level column says what it fits", () => {
  const items = [5, 10, 15, 20, 21].map((required_level, i) => ({ key: 256 + i, required_level })).concat({ key: 30 * 256, required_level: 12 });
  const at = (from: string, to: string, name = "All") => kept(goodsFilter(finding(name, { from, to })), items);
  assert.deepEqual(at("10", "20"), [257, 258, 259]);
  assert.deepEqual(at("20", ""), [259, 260]);
  assert.deepEqual(at("", "5"), [256]);
  assert.deepEqual(at("x", "-"), items.map((i) => i.key), "not a number: no condition");
  assert.equal(goodsFilter(finding("Lapis", { from: "10" })), goodsFilter(finding("Lapis")));
});

test("the Name color filter reads the color alone (`stroke`; record18 holds a second byte), beside the others", () => {
  assert.ok(goodsFilter(finding("One-handed sword", { color: 5, words: "Blade" })).endsWith(", stroke=5"));
  assert.equal(goodsFilter({ ...NO_FIND, color: 0 }), "stroke=0", "white is a color too");
  assert.equal(COLORS.length, NAME_COLORS.length);
});

test("a choice is an item, not a place: another item there is not chosen", () => {
  assert.equal(settled(null, 257), null);
  const chosenItem = { at: 3, key: 257 };
  assert.equal(settled(chosenItem, 257), chosenItem);
  assert.equal(settled(chosenItem, undefined), chosenItem, "its page is read again");
  assert.equal(settled(chosenItem, 258), null, "an edit moved the rows");
  assert.deepEqual(settled({ at: 3, key: null }, 258), { at: 3, key: 258 }, "a place the keys went to before its page was read");
  // Enter, Add, Space and a double click wait for the rows of the filter as typed, and a late change forgets the choice.
  const list = readFileSync("src/features/record/ItemList.tsx", "utf8");
  assert.match(list, /const pick = on && filter === wanted \? there : undefined;/);
  assert.match(list, /onDoubleClick=\{\(\) => item && pick\?\.key === item\.key && onAdd\(item\)\}/);
  assert.match(list, /setFilter\(wanted\), setChoice\(null\)/);
  assert.match(list, /key=\{`\$\{v\.index\}:\$\{item\?\.key\}`\}/);
});

test("the filters a list was left with are of one item table", () => {
  const t = { tableId: 1, archiveId: 2, entry: 3, file: null };
  assert.equal(listKey("goods", t), listKey("goods", { ...t, tableId: 9 }), "the same file opened again");
  for (const other of [{ ...t, archiveId: 4 }, { ...t, entry: 4 }, { ...t, file: "D:\\other\\Item.SData" }]) assert.notEqual(listKey("goods", t), listKey("goods", other));
  assert.notEqual(listKey("goods", t), listKey("compare", t));
});

test("sorts follow what is shown: the factions by name, the lapis last, the name shown", () => {
  const up = (key: string) => sortOf([{ key, descending: false }]).map((s) => s.key), down = (key: string) => sortOf([{ key, descending: true }]);
  assert.deepEqual(up("name"), ["name_text", "name", "key"]);
  assert.deepEqual(up("type"), ["type", "key"]);
  const faction = up("family");
  assert.match(faction[0]!, /^key@/);
  assert.deepEqual(faction.slice(1, -2).map((k) => FACTIONS.find(([n]) => k === `family=${n}`)![1]), ["Deatheater", "Elf", "Everyone", "Fury (Deatheater, Vail)", "Human", "Light (Human, Elf)", "Vail"]);
  assert.deepEqual(down("family").slice(1, 3), [{ key: "family=4", descending: false }, { key: "family=2", descending: false }]);
  assert.deepEqual(down("required_level").map((s) => s.descending), [false, true, false], "the lapis last both ways");
});

test("a faction over 6 is everyone's, as the game reads it", () => {
  const items = [0, 2, 3, 5, 6, 9, 255].map((family, i) => ({ key: 256 + i, family }));
  const faction = menu(NO_FIND, "faction");
  const of = (id: string) => kept(goodsFilter(withChoice(NO_FIND, faction, id)), items).map((k) => items[k - 256]!.family);
  assert.deepEqual([of("light"), of("fury")], [[0, 2, 6, 9, 255], [3, 5, 6, 9, 255]]);
});

test("typed text finds by name, or by number as people write them", () => {
  assert.deepEqual(["type 1", "Type12", "1 11", "type 1 id 11", "1:11", "1, 11", "1011", "100001"].map((words) => wordsFilter(words)), [
    "type=1", "type=12", "type=1, type_id=11", "type=1, type_id=11", "type=1, type_id=11", "type=1, type_id=11",
    'name_text~"1011" || name~"1011" || item_id=1011', 'name_text~"100001" || name~"100001" || item_id=100001',
  ]);
  // Only names are searched, never another cell. A comma in a name is no second condition.
  assert.deepEqual(["Edles, Schwert", "2nd Sword", "  "].map((words) => wordsFilter(words)), ['name_text~"Edles, Schwert" || name~"Edles, Schwert"', 'name_text~"2nd Sword" || name~"2nd Sword"', ""]);
  // A number alone is a type, an id, both in one, or a part of a name.
  assert.equal(wordsFilter("15"), 'name_text~"15" || name~"15" || type=15 || type_id=15');
  assert.equal(wordsFilter("2000"), 'name_text~"2000" || name~"2000" || item_id=2000');
  assert.equal(wordsFilter("300"), 'name_text~"300" || name~"300"');
});

test("Clear shows only when something is set", () => {
  assert.equal(isSet(NO_FIND), false);
  for (const f of [{ color: 0 }, { from: "1" }, { to: "9" }, { words: "a" }]) assert.equal(isSet({ ...NO_FIND, ...f }), true);
  assert.equal(isSet(finding("Helmets")), true);
});

test("a drop adds an item to the slot under the mouse, or to the next free one beside the slots; a sold item only moves to a slot", () => {
  const item = { type: 5, id: 3 };
  assert.deepEqual(dropEvent({ item }, "2"), { kind: "add", item, at: 2 });
  assert.deepEqual(dropEvent({ item }, ""), { kind: "add", item, at: null });
  assert.deepEqual(dropEvent({ slot: 0, held: item }, "2"), { kind: "move", from: 0, to: 2, held: item });
  assert.equal(dropEvent({ slot: 0, held: item }, ""), null);
  assert.equal(dropEvent({ item }, undefined), null, "outside the goods: nothing");
  assert.equal(dropEvent({ slot: 0, held: item }, undefined), null);
});

test("a dragged slot that changed meanwhile is not moved, and says so", () => {
  const slot = (id: number): Slot => ({ step: "0", type: 5, id, typed: false });
  const goods = { path: ["shop_items"], slots: [slot(3), { ...slot(0), type: 0 }], hidden: 0 };
  const move = (id: number, from = 0): GoodsEvent => ({ kind: "move", from, to: 1, held: { type: 5, id } });
  assert.ok(goodsEvent(goods, null, move(3)).writes.length > 0);
  for (const e of [move(4), move(3, 7)]) {
    const done = goodsEvent(goods, null, e);
    assert.deepEqual(done.writes, []);
    assert.match(done.words!, /changed while it was dragged/);
  }
});

test("the keyboard walks the available items: arrows, pages, Home and End, from none too", () => {
  assert.equal(stepTo(30, null, "ArrowDown"), 0);
  assert.equal(stepTo(30, 0, "ArrowDown"), 1);
  assert.equal(stepTo(30, 29, "ArrowDown"), 29);
  assert.equal(stepTo(30, 0, "ArrowUp"), 0);
  assert.equal(stepTo(30, 3, "PageDown"), 13);
  assert.equal(stepTo(30, 3, "PageUp"), 0);
  assert.equal(stepTo(30, 5, "Home"), 0);
  assert.equal(stepTo(30, 5, "End"), 29);
  assert.equal(stepTo(30, 0, "a"), null);
  assert.equal(stepTo(0, null, "ArrowDown"), null);
});

test("the goods are dragged with the pointer: HTML drags go to the window's file drop on Windows", () => {
  const source = readFileSync(new URL("../../src/features/record/MerchantGoods.tsx", import.meta.url), "utf8");
  assert.doesNotMatch(source, /draggable|onDragStart|onDrop|dataTransfer/);
});

test("an NpcQuest.SData of a data folder lists and names items from that folder's own Item\\Item.SData", () => {
  assert.deepEqual(itemSource({ file: "C:\\v68\\out\\data\\Npc\\NpcQuest.SData", archiveId: 0 }), { file: "C:\\v68\\out\\data\\Item\\Item.SData" });
  assert.deepEqual(itemSource({ file: "D:/old/data/NPC/npcquest.sdata", archiveId: 0 }), { file: "D:/old/data/Item/Item.SData" });
  // Outside an Npc folder its own item table is not known: none is taken from elsewhere, and the words say so.
  const lost = itemSource({ file: "C:\\loose\\NpcQuest.SData", archiveId: 0 });
  assert.ok("why" in lost && /Item\\Item\.SData/.test(lost.why) && /no items/i.test(lost.why), JSON.stringify(lost));
  assert.match(sourceWords({ file: "C:\\v68\\out\\data\\Item\\Item.SData" }), /C:\\v68\\out\\data\\Item\\Item\.SData/);
});

// ---- the gate keeper's destinations ----------------------------------------------------------------------------------

test("the Gate form names the destination columns in shStudio's order; the map field has no names of its own, so its label shows", () => {
  const gate = formOf("Gate", () => "0").flatMap((g) => g.fields);
  assert.deepEqual(gate.map((f) => f.label), ["Name", "Map ID", "Pos X", "Pos Y", "Pos Z", "Cost"]);
  assert.deepEqual(gate.map((f) => (f.at[0] as Step[])[0]), ["label", "map", "x", "y", "z", "base_cost"]);
  // The map's name is its cell's label: a field without names of its own shows it.
  const map = gate[1]!;
  assert.equal(map.options, undefined);
  assert.equal(map.control, undefined);
  assert.equal(nameShown(map, "19", "Arktuis"), "Arktuis");
});

test("a gate keeper's destinations are shown as one table (FormFields' small list), whatever their columns", () => {
  const col = (key: string, kind: ColumnView["kind"]): ColumnView => ({ key, step: key, ty: "", kind, editable: true, note: "", fixedLen: null });
  const view = (typeName: string, columns: ColumnView[]) => ({ kind: "tables", typeName, columns }) as GridView;
  const gate = [col("map", "integer"), col("x", "float"), col("y", "float"), col("z", "float"), col("label", "utf8"), col("base_cost", "integer")];
  assert.equal(smallList(view("Gate", gate)), true);
  // Another list of as many columns keeps one row at a time; a short one and a list of numbers stay small.
  assert.equal(smallList(view("QuestResult", gate)), false);
  assert.equal(smallList(view("ShopItem", gate.slice(0, 2))), true);
  assert.equal(smallList(view("QuestResult", [col("experience", "integer"), col("reward_items", "list")])), false);
  assert.equal(smallList({ kind: "scalars", typeName: "", columns: gate } as unknown as GridView), true);
});

// ---- the NPC list ----------------------------------------------------------------------------------------------------

const col = (key: string, kind: ColumnView["kind"]): ColumnView => ({ key, step: key, ty: "", kind, editable: true, note: "", fixedLen: null });
const NPC_COLUMNS = [
  col("key", "integer"), col("type", "integer"), col("template_id", "integer"), col("merchant_subtype", "integer"), col("model", "integer"),
  col("movement_distance", "integer"), col("movement_timing", "integer"), col("country", "integer"), col("name", "utf8"), col("greeting", "utf8"),
  col("shop_items", "list"), col("gates", "list"), col("start_quests", "numbers"), col("end_quests", "numbers"),
];

test("the NPC list has shStudio's columns as a view of its own; All columns stays first", () => {
  const views = builtinViews("NPCQ", ["npcs"], NPC_COLUMNS, "key");
  assert.equal(views[0]!.id, "builtin:all");
  const list = views.find((v) => v.id === "builtin:npc-list")!;
  // Type, UID, Name, Cntr, Shape, Family, quests in and out (shStudio's NPC lists).
  assert.deepEqual(list.layout.columns.order, ["type", "template_id", "name", "country", "model", "merchant_subtype", "start_quests", "end_quests"]);
  assert.deepEqual(list.layout.columns.hidden, ["key", "movement_distance", "movement_timing", "greeting", "shop_items", "gates"]);
  assert.equal(builtinViews("NPCQ", ["quests"], NPC_COLUMNS, null).some((v) => v.id === "builtin:npc-list"), false);
});

test("the NPC list has shStudio's tabs: standard NPCs, gate keepers and merchants; the Role filter stays", () => {
  const [kinds, role] = quickFilters("NPCQ:npcs", []);
  assert.equal(kinds!.as, "tabs");
  assert.deepEqual(kinds!.choices.map((c) => [c.name, c.key, c.value]), [["Standard NPCs", "type", "0|3..255"], ["Gate keepers", "type", "2"], ["Merchants", "type", "1"]]);
  assert.equal(role!.id, "role");
  assert.equal(role!.choices.length, 14);
});
