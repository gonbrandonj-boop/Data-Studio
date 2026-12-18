import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import type { NewRowSample } from "../../src/lib/api.ts";
import { formOf } from "../../src/features/table/create.ts";
import { codeWhy, copyShown, freeType, idText, itemKey, itemKinds, kindCount, numberHint, numberLabel, numberWhy, sampleText, samplesFor, startType, takenIds, typeChoices, typeName } from "../../src/features/table/newRowWords.ts";

test("items, skills, NPC skills and monsters get a creation form; NPCs keep their kind menu, other lists none", () => {
  assert.equal(formOf("ITEM", ["items"]), "item");
  assert.equal(formOf("SKIL", ["skills"]), "skill");
  assert.equal(formOf("SKIL", ["npc_skills"]), "skill");
  assert.equal(formOf("MONS", ["monsters"]), "monster");
  assert.equal(formOf("MONX", ["monsters"]), "monster");
  assert.equal(formOf("NPCQ", ["npcs"]), null);
  assert.equal(formOf("ITEM", ["items", 3, "jobs"]), null);
});

test("a new item's kind is chosen first, as the item grid's Kind tabs name them", () => {
  const ids = (newer: boolean) => itemKinds(newer).map((k) => k.id);
  const all = ["weapons", "armor", "accessories", "cloaks", "lapis", "mounts", "pets", "wings", "costumes", "sigils", "skins", "consumables", "materials"];
  assert.deepEqual(ids(true), [...all, "other"]);
  assert.deepEqual(ids(false), [...all.filter((k) => !["pets", "wings", "costumes", "sigils", "skins"].includes(k)), "other"], "pets, wings, costumes, sigils and skins: Episode 6 and later");
});

test("a kind offers the item types that count as it, named and counted", () => {
  const kind = (id: string) => itemKinds(true).find((k) => k.id === id)!;
  assert.deepEqual(kind("cloaks").types, [24, 39]);
  assert.deepEqual(kind("wings").types, [121, 221]);
  assert.ok(kind("weapons").types.includes(45), "45 counts as category 1");
  assert.deepEqual(kind("costumes").types, [150, 151]);
  const other = kind("other").types;
  assert.ok(other.includes(26) && other.includes(152) && !other.includes(1), "other: no kind's");
  const types = itemKinds(true).flatMap((k) => k.types).sort((a, b) => a - b);
  assert.deepEqual(types, Array.from({ length: 255 }, (_, i) => i + 1), "every type 1 to 255, once, in one kind");
  assert.ok(!itemKinds(false).some((k) => k.types.includes(120)), "an Episode 4 or 5 client: no pets, even under Other");
  assert.equal(typeName(1), "One-handed sword");
  assert.equal(typeName(16), "Helmet");
  const counts = [{ kind: 24, count: 5 }, { kind: 39, count: 2 }, { kind: 1, count: 12 }];
  assert.equal(kindCount(kind("cloaks"), counts), 7);
  assert.deepEqual(typeChoices(kind("cloaks"), counts), [
    { type: 24, text: "24 · Cloak (5 items)" },
    { type: 39, text: "39 · Cloak (2 items)" },
  ]);
  assert.equal(typeChoices(kind("weapons"), [])[1]?.text, "2 · Two-handed sword (none yet)");
});

test("an item key is type << 8 | id; ids show as the game numbers them", () => {
  assert.equal(itemKey(1, 4), 260);
  assert.equal(idText("item", 260), "1:4 (key 260)");
  assert.equal(idText("skill", 461), "461");
  assert.equal(idText("monster", 0), "0");
});

test("the rows to copy show name and number, and a search finds them by either", () => {
  const samples: NewRowSample[] = [
    { row: 0, key: 1, name: "Wolf" },
    { row: 1, key: 2, name: "Bear" },
    { row: 7, key: 8, name: null },
  ];
  assert.equal(sampleText("monster", samples[0]!), "Wolf · 1");
  assert.equal(sampleText("monster", samples[2]!), "(no name) · 8");
  assert.equal(sampleText("item", { row: 3, key: 260, name: "Axe" }), "Axe · 1:4");
  assert.deepEqual(samplesFor("monster", samples, "be").map((s) => s.row), [1]);
  assert.deepEqual(samplesFor("monster", samples, "8").map((s) => s.row), [7]);
  assert.equal(samplesFor("monster", samples, "").length, 3);
});

test("the row copied is always one the list shows: a search that hides the chosen one moves to the first shown", () => {
  const shown: NewRowSample[] = [{ row: 1, key: 2, name: "Bear" }, { row: 4, key: 5, name: "Bear King" }];
  assert.equal(copyShown(4, shown, true), 4);
  assert.equal(copyShown(0, shown, true), 1, "Wolf (row 0) is hidden by the search");
  assert.equal(copyShown(-1, shown, true), -1, "nothing stays nothing for an item or monster");
  assert.equal(copyShown(-1, shown, false), 1, "a skill always copies one");
  assert.equal(copyShown(0, [], false), -1, "none shown: nothing to copy");
});

test("a full type gives the next type of its kind with an id free, and a full kind gives none", () => {
  const kind = { id: "lapis", name: "Lapis", types: [30, 31, 32] };
  const full = (...types: number[]) => types.map((t) => ({ kind: t, count: 255 }));
  assert.equal(freeType(kind, [...full(30, 31), { kind: 32, count: 254 }], 30), 32);
  assert.equal(freeType(kind, full(30, 32), 30), 31, "a type with no items yet is free");
  assert.equal(freeType(kind, full(31, 32), 32), 30, "past the last, from the start");
  assert.equal(freeType(kind, full(30, 31, 32), 31), null);
});

test("the form starts at the type asked for, or when that is full at the next of its kind with room", () => {
  const kind = { id: "lapis", name: "Lapis", types: [30, 31, 32] };
  const full = (...types: number[]) => types.map((t) => ({ kind: t, count: 255 }));
  assert.equal(startType(kind, [{ kind: 30, count: 254 }], 30), 30);
  assert.equal(startType(kind, full(30), 30), 31);
  assert.equal(startType(kind, full(30, 31, 32), 30), 30, "none has room: it stays, and the form says so");
});

test("a number typed is refused at once when it is out of the range or another row's, which is named", () => {
  const taken = [{ row: 3, key: 4, name: "Wolf" }, { row: 7, key: 9, name: null }];
  assert.equal(numberWhy("5", 1, 13, taken), null);
  assert.equal(numberWhy("4", 1, 13, taken), "4 is taken by Wolf");
  assert.equal(numberWhy("9", 1, 13, taken), "9 is taken by row 7");
  for (const typed of ["", " ", "0", "14", "1.5", "x"]) assert.equal(numberWhy(typed, 1, 13, taken), "A number from 1 to 13", typed);
});

test("a code typed is refused when it is another product's in any case, empty or too long", () => {
  const taken = [{ row: 2, key: "PKG1", name: "Potion" }];
  assert.equal(codeWhy("PKG2", 21, taken), null);
  assert.equal(codeWhy(" pkg1 ", 21, taken), "pkg1 is taken by Potion");
  for (const typed of ["", "  ", "A".repeat(22)]) assert.equal(codeWhy(typed, 21, taken), "A code of 1 to 21 letters", typed);
});

test("what is said under a number is true of the row it goes after", () => {
  const next = { field: "effect", id: "5", least: 1, most: 13, code: false, place: false, within: "set 4", follows: 2, why: null, taken: [] };
  assert.equal(numberHint(next, 2), "In set 4, as the selected row");
  assert.equal(numberHint(next, null), "In set 4, as row 2", "nothing selected: the last row's set");
  assert.equal(numberHint({ ...next, within: "set 5", follows: null }, 2), "In set 5, the next one with room");
  assert.equal(numberHint({ ...next, field: "id", id: "12", place: true, within: "type 1", follows: null }, null), "In type 1. It is the place in the list, so it cannot be chosen");
  assert.equal(numberHint({ ...next, within: "", id: "", code: true, why: "There is no code before it" }, null), "There is no code before it");
  assert.deepEqual([numberLabel("type_id"), numberLabel("id"), numberLabel("slot")], ["Type ID", "ID", "Slot"]);
});

test("the number shown and the row made are asked for at one place, and a chosen Type ID stays while it is free", () => {
  const read = (f: string) => readFileSync(new URL(`../../src/features/table/${f}`, import.meta.url), "utf8");
  const bar = read("Toolbar.tsx");
  assert.match(bar, /const at = near && !positionLocked \? near\.index \+ 1 : null;/);
  assert.match(bar, /at=\{at\} onCreate=\{\(key\) => createNumbered\(thing, at, key\)\}/);
  assert.match(bar, /!!head\?\.numbered/);
  assert.match(read("NewNumber.tsx"), /api\.tableNextNumber\(tableId, path, at\)/);
  assert.deepEqual(takenIds(93, [{ row: 1, key: (93 << 8) | 7, name: "A" }, { row: 2, key: (1 << 8) | 8, name: "B" }]), [{ row: 1, key: 7, name: "A" }]);
  // Enter makes the row, Escape closes from the start, and the keys go back to the button.
  assert.doesNotMatch(read("RowNumber.tsx"), /preventDefault/);
  assert.match(read("NewNumber.tsx"), /panel\.current\?\.focus\(\)/);
});
