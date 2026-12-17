// The user's own type names and categories: the words, filters and choices made of them (ownShown.ts, ownWords.ts).
import assert from "node:assert/strict";
import test from "node:test";
import type { GridView } from "../../src/lib/api.ts";
import { itemNumber } from "../../src/features/record/compareRows.ts";
import type { Get } from "../../src/features/record/form.ts";
import { subtitleOf } from "../../src/features/record/forms.ts";
import { goodsFilter, goodsKinds, menusOf, NO_FIND, searchIn, withKind } from "../../src/features/record/goods.ts";
import { typeWords } from "../../src/features/record/item.ts";
import { nameView } from "../../src/features/record/names.ts";
import { NO_OWN, type OwnNames } from "../../src/features/table/ownShown.ts";
import { dropBefore, insideOf, insideWords, keysIn, slotName, stepBefore, typesIn, withOwnTypes } from "../../src/features/table/ownWords.ts";
import { choose, quickFilters, refreshed, strays } from "../../src/features/table/quick.ts";
import { DEFAULT_LAYOUT, sameLayout } from "../../src/features/table/views.ts";

const ITEMS = "ITEM:items";
const none = { color: "", icon: null };
const own: OwnNames = {
  types: { 1: { name: "Katana", note: "" }, 45: { name: "Rapier", note: "" }, 22: { name: "", note: "only a note" }, 23: { name: "Amulet", note: "" } },
  categories: [
    { id: "a", name: "Event", ...none, types: [1], items: [513, 600] },
    { id: "b", name: "Gems", ...none, types: [30], items: [] },
    { id: "c", name: "Nothing yet", ...none, types: [], items: [] },
  ],
  readOnly: null,
};

test("an own name stands for the built-in one, and the number stays", () => {
  assert.deepEqual([typeWords(1, own), typeWords(2, own), typeWords(22, own)], ["Katana", "Two-handed sword", "Ring"]);
  assert.equal(itemNumber(257, own), "Katana, type 1, ID 1");
  const get: Get = Object.assign((path: (string | number)[]) => ({ key: "257", required_level: "5" })[String(path[0])] ?? "0", { own });
  assert.equal(subtitleOf("Item", get), "Katana, level 5 (type 1, id 1, item ID 1001)");
  const columns = ["key", "type"].map((key) => ({ key, step: key, ty: "", kind: "integer", editable: true, note: "", fixedLen: null, ...(key === "type" && { partOf: "key" }) }));
  const view = { path: ["items"], kind: "tables", typeName: "Item", columns, rows: [{ index: 0, step: 0, label: "0", cells: ["257", "1"].map((text) => ({ text, kind: "integer" })) }] } as unknown as GridView;
  assert.equal(nameView(view, "", own).rows[0]!.cells[1]!.label, "Katana");
});

test("a search finds a renamed type by both names, and others as before", () => {
  const types = (word: string) => withOwnTypes(word, own);
  assert.equal(types("katana"), '*~"katana" || key@256..511');
  assert.equal(types("One-handed sword"), '*~"One-handed sword" || key@256..511 || key@11520..11775', "45 counts as one-handed sword too");
  for (const same of ["two-handed", "k", "", "name~katana", "katana, level>5", "katana || sword", '"katana"']) assert.equal(types(same), same);
  assert.equal(withOwnTypes("katana", NO_OWN), "katana");
  // A quote never ends the word it is put in; a backslash is a letter like another.
  const odd: OwnNames = { ...own, types: { 1: { name: 'Big "K" a\\b', note: "" } } };
  for (const same of ['big "k"', '"k', 'k"']) assert.equal(withOwnTypes(same, odd), same);
  assert.equal(withOwnTypes("a\\b", odd), '*~"a\\b" || key@256..511');
  assert.equal(goodsFilter({ ...NO_FIND, words: '"k" a' }, odd), 'name_text~"""k"" a" || name~"""k"" a" || key@256..511');
  assert.equal(goodsFilter({ ...NO_FIND, words: "amulet" }, own), 'name_text~"amulet" || name~"amulet" || key@5888..6143');
});

test("a category is a filter over the keys of what is in it", () => {
  assert.equal(keysIn({ types: [2, 1, 9], items: [513, 5000, 768, 769] }), "256..769|2304..2559|5000");
  assert.equal(keysIn({ types: [], items: [] }), "-1");
  assert.deepEqual(typesIn(own.categories[0]!), [1, 2]);
  assert.deepEqual(insideOf(own.categories[0]!, [300, 513, 514]), { inside: 2, byType: 1, out: [514] }, "what is in by its whole type stays when items are taken out");
  assert.deepEqual(own.categories.map(insideWords), ["1 type, 2 items", "1 type", "empty"]);
});

test("the Kind tabs, class and faction follow an own category, and a saved view its contents of today", () => {
  const kind = quickFilters(ITEMS, [], own)[0]!;
  assert.deepEqual(kind.choices.slice(-4).map((c) => c.name), ["Other", "Event", "Gems", "Nothing yet"]);
  const event = choose(ITEMS, [], kind, "own-a", own);
  assert.deepEqual(event.map((c) => [c.key, c.op, c.value, c.quick]), [["key", "in", "256..511|513|600", "kind:own-a"]]);
  const offered = (chips: typeof event) => quickFilters(ITEMS, chips, own).map((q) => q.id);
  assert.deepEqual(offered(event), ["kind", "class", "faction", "names"]);
  assert.deepEqual(offered(choose(ITEMS, [], kind, "own-b", own)), ["kind", "names"], "a lapis has no class of its own");
  const now = { ...own, categories: [{ ...own.categories[0]!, items: [] }] };
  assert.equal(refreshed(ITEMS, event, now)[0]!.value, "256..511");
  const renamed = { ...own, categories: [{ ...own.categories[0]!, name: "Summer" }] };
  assert.deepEqual(refreshed(ITEMS, event, renamed), [{ ...event[0]!, label: "Kind: Summer" }], "the chip has the name of today");
  assert.equal(refreshed(ITEMS, event, own), event);
  assert.equal(sameLayout({ ...DEFAULT_LAYOUT, chips: event }, { ...DEFAULT_LAYOUT, chips: refreshed(ITEMS, event, renamed) }), true, "which is no change to a saved view");
  assert.deepEqual(strays(ITEMS, event, own), []);
  assert.deepEqual(strays(ITEMS, event, NO_OWN), event, "deleted: shown, to be removed");
});

test("a kind of several types says which of them the user named", () => {
  assert.equal(slotName("One-handed sword", [1, 45, 181], own), "One-handed sword (1 Katana, 45 Rapier)");
  assert.equal(slotName("Necklaces", [23], own), "Amulet");
  assert.equal(slotName("Rings", [22], own), "Rings");
  const weapons = choose(ITEMS, [], quickFilters(ITEMS, [])[0]!, "weapons");
  const slot = quickFilters(ITEMS, weapons, own).find((q) => q.id === "slot")!;
  assert.equal(slot.choices[0]!.id, "One-handed sword", "a saved view keeps the built-in name");
  assert.match(slot.choices[0]!.name, /1 Katana/);
});

test("a merchant's goods are found by an own category", () => {
  const kinds = goodsKinds(own);
  const event = kinds.find((k) => k.name === "Event")!;
  assert.equal(event.group, "Your categories");
  const find = withKind(NO_FIND, event, own);
  assert.equal(goodsFilter(find, own), "key@256..511|513|600");
  assert.match(goodsFilter({ ...find, from: "5" }, own), /key@.*, required_level>=5, key@0\.\./, "a lapis's level is not its own");
  assert.ok(menusOf(find, own).some((q) => q.id === "class"));
  assert.deepEqual(searchIn(find, NO_OWN).chips, [], "a table of another client without it");
});
test("a category moves by a step and by a drop", () => {
  const ids = ["a", "b", "c", "d"];
  const moved = (id: string, before: string | null | undefined) => {
    if (before === undefined) return ids.join("");
    const rest = ids.filter((x) => x !== id);
    return rest.toSpliced(before === null ? rest.length : rest.indexOf(before), 0, id).join("");
  };
  assert.deepEqual([moved("b", stepBefore(ids, "b", -1)), moved("b", stepBefore(ids, "b", 1)), moved("c", stepBefore(ids, "c", 1))], ["bacd", "acbd", "abdc"]);
  assert.deepEqual([stepBefore(ids, "a", -1), stepBefore(ids, "d", 1)], [undefined, undefined]);
  assert.deepEqual([moved("a", dropBefore(ids, "a", "c")), moved("d", dropBefore(ids, "d", "b")), moved("a", dropBefore(ids, "a", "d")), moved("b", dropBefore(ids, "b", "b"))], ["bcad", "adbc", "bcda", "abcd"]);
});
