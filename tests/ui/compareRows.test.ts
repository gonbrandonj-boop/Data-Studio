import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import type { Step } from "../../src/lib/api.ts";
import { asText, cellWords, compareRows, NAMES_A_THING, type Compared, type CompareRow } from "../../src/features/record/compareRows.ts";
import { plainField, type Get, type Place } from "../../src/features/record/form.ts";
import { itemForm } from "../../src/features/record/item.ts";

/** An item as its form reads it: every field 0 but those given, by label, in every place of the field. */
function item(type: number, values: Record<string, string | number> = {}, second: Record<string, number> = {}, bytes = true): Compared {
  const held = new Map<string, string>([[JSON.stringify(["key"]), String(type * 256 + 1)]]);
  const at = (path: Step[]) => JSON.stringify(path);
  const write = (p: Place, text: string) => {
    if (Array.isArray(p)) return void held.set(at(p), text);
    if (!bytes) return;
    for (let i = 0; i < p.size; i++) held.set(at([p.list, p.byte + i]), String(Math.floor(Number(text) / 256 ** i) % 256));
  };
  const get: Get = (path) => held.get(at(path));
  const groups = itemForm(get);
  for (const f of groups.flatMap((g) => g.fields)) {
    f.at.forEach((p) => write(p, String(values[f.label] ?? 0)));
    if (second[f.label] !== undefined) write(f.at.at(-1)!, String(second[f.label]));
  }
  return { groups, get, nameOf: () => undefined };
}
const row = (rows: CompareRow[], label: string) => rows.find((r) => r.label === label)!;
const words = (r: CompareRow) => r.cells.map(cellWords);

test("three swords: a row a field, what differs, and how far each number is from the first item's", () => {
  const rows = compareRows([item(1, { Name: "Short", Attack: 100, Level: 10 }), item(1, { Name: "Long", Attack: 112, Level: 10 }), item(45, { Name: "Old", Attack: 95, Level: 10 })]);
  const attack = row(rows, "Attack");
  assert.deepEqual([attack.group, attack.differs, attack.cells.map((c) => c?.delta)], ["Attack and defense", true, [undefined, "+12", "−5"]]);
  assert.equal(row(rows, "Level").differs, false);
  assert.deepEqual(words(row(rows, "Name")), ["Short", "Long", "Old"]);
  assert.equal(new Set(rows.map((r) => r.id)).size, rows.length);
});

test("a sword with a helmet: a field only one kind has is empty for the other, and its group stays whole", () => {
  const rows = compareRows([item(1, { Reach: 2 }), item(16, { Defense: 30 })]);
  assert.deepEqual(words(row(rows, "Reach")), ["2", "–"]);
  assert.equal(row(rows, "Reach").differs, true);
  assert.equal(row(rows, "Reach").cells[1], null);
  assert.deepEqual(row(rows, "Defense").cells.map((c) => c?.delta), [undefined, "+30"]);
  const groups = rows.map((r) => r.group);
  assert.deepEqual(groups.filter((g, i) => g !== groups[i - 1]), [...new Set(groups)], "no group twice");
});

test("a sword with a lapis: who can use it and what it fits are groups of their own, the bonuses the same rows", () => {
  const rows = compareRows([item(1, { "Mage / Pagan": 1, STR: 4 }), item(30, { Helmets: 1, Rings: 1, STR: 6 }), item(25)]);
  assert.deepEqual(words(row(rows, "Classes")), ["Mage / Pagan", "–", "None"]);
  assert.deepEqual(words(row(rows, "Fits")), ["–", "Helmets, Rings", "–"]);
  assert.deepEqual(row(rows, "STR").cells.map((c) => c?.raw), ["4", "6", "0"]);
  assert.equal(rows.filter((r) => r.label === "STR").length, 1);
  const groups = rows.map((r) => r.group);
  assert.deepEqual(groups.filter((g, i) => g !== groups[i - 1]), [...new Set(groups)]);
});

test("numbers with names say both, and have no distance", () => {
  const rows = compareRows([item(1, { Faction: 0, "Name color": 1, "Enchant material": 0 }), item(1, { Faction: 99, "Name color": 5, "Enchant material": 25001 })]);
  assert.deepEqual(words(row(rows, "Faction")), ["Human (0)", "99"]);
  assert.deepEqual(words(row(rows, "Name color")), ["Light blue (1)", "Orange (5)"]);
  assert.deepEqual(words(row(rows, "Enchant material")), ["none (0)", "25001"]);
  for (const label of ["Faction", "Name color", "Enchant material"]) assert.deepEqual(row(rows, label).cells.map((c) => c?.delta), [undefined, undefined]);
  // Every name in the list is a field some item has.
  const all = [1, 17, 22, 25, 30, 42, 95, 121].flatMap((type) => [0, 0x25, 0x2a, 0x49].flatMap((special) => itemForm((p) => (p[0] === "key" ? String(type * 256) : p[0] === "special" ? String(special) : undefined)).flatMap((g) => g.fields.map((f) => f.label))));
  assert.deepEqual(NAMES_A_THING.filter((n) => !all.includes(n)), []);
});

test("a second copy of a value that says something else is a difference", () => {
  const rows = compareRows([item(1, { Level: 10 }), item(1, { Level: 10 }, { Level: 12 })]);
  assert.equal(row(rows, "Level").differs, true);
  assert.equal(cellWords(row(rows, "Level").cells[1]!), "10, and 12 in its other copy");
});

test("Episode 5.4 items have no record: values only it holds are left out", () => {
  const rows = compareRows([item(1, {}, {}, false), item(1, {}, {}, false)]);
  assert.equal(row(rows, "Defense"), undefined);
  assert.ok(row(rows, "Level"));
});

test("columns no form names show under their own names, without a distance", () => {
  const f = plainField({ key: "some_value", kind: "integer" } as Parameters<typeof plainField>[0]);
  const one = (n: string): Compared => ({ groups: [{ name: "Values", fields: [f] }], get: () => n, nameOf: () => undefined });
  assert.deepEqual(compareRows([one("1"), one("4")]).map((r) => [r.label, r.differs, r.cells[1]?.delta]), [["Some value", true, undefined]]);
});

test("copied as text: tab separated, numbers alone, and what holds a line break in quotes", () => {
  const rows = compareRows([item(1, { "Purchasing price": 1500, Description: "Sharp\nand \"old\"", Faction: 1 }), item(16)]);
  const lines = asText([{ name: "Short", number: "1, 1" }, { name: "Helm", number: "16, 1" }], rows).split("\r\n");
  assert.equal(lines[0], "Group\tField\tShort\tHelm");
  assert.equal(lines[1], "\tType and ID\t1, 1\t16, 1");
  assert.ok(lines.includes("Price and trade\tPurchasing price (gold)\t1500\t0"));
  assert.ok(lines.includes("Who can use it\tFaction\tElf (1)\tHuman (0)"));
  assert.ok(lines.includes('Name and look\tDescription\t"Sharp\nand ""old"""\t0'));
});

test("copied text a spreadsheet would run as a formula is kept as text, a number as a number", () => {
  const cell = (text: string) => asText([{ name: text, number: "" }], []).split("\r\n")[0]!.split("\t")[2];
  assert.deepEqual(["=1+1", "+Sword", "-Axe", "@x", "-5", "1.5", "Sword"].map(cell), ["'=1+1", "'+Sword", "'-Axe", "'@x", "-5", "1.5", "Sword"]);
});

test("Compare items holds the items' keys: one that is gone loses its column, said in a word", () => {
  const source = readFileSync("src/features/record/CompareItems.tsx", "utf8");
  assert.match(source, /`key@\$\{keys\.join\("\|"\)\}`/);
  assert.match(source, /no longer in the table/);
  // Its key stays, so it has its column again, and the word goes, when an undo brings it back.
  assert.match(source, /setGone\(order\.filter\(\(k\) => !now\.has\(k\)\)/);
  // The keys are compared in the list they were read from.
  assert.match(readFileSync("src/features/record/useRecordEditor.tsx", "utf8"), /list=\{comparing\.list\} keys=\{comparing\.keys\}/);
});
