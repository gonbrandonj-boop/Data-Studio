import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import type { Step } from "../../src/lib/api.ts";
import { asText, cellWords, compareRows, NAMES_A_THING, takeValue, type Compared, type CompareRow } from "../../src/features/record/compareRows.ts";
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
  assert.match(source, /setGone\(order\.filter\(\(c\) => !now\.has\(colId\(c\)\)\)/);
  // The keys are compared in the list they were read from.
  assert.match(readFileSync("src/features/record/useRecordEditor.tsx", "utf8"), /list=\{comparing\.list\} keys=\{comparing\.keys\}/);
});

test("the same item of another open client is a column of its own, read from that client's item table", async () => {
  const { byTable, colId, colName, folderName, itemEntry, otherClients } = await import("../../src/features/record/compareSources.ts");
  const own = { tableId: 4, archiveId: 1, entry: 90, file: null };
  const ep5 = { table: { tableId: 9, archiveId: 2, entry: 77, file: null }, client: "EP5" };
  const cols = [{ key: 258 }, { key: 258, from: ep5 }, { key: 259 }];
  assert.deepEqual(cols.map(colId), ["own:258", "9:258", "own:259"], "one key, once for each table");
  assert.deepEqual(byTable(cols, own), [
    { table: own, own: true, cols: [cols[0], cols[2]] },
    { table: ep5.table, own: false, cols: [cols[1]] },
  ]);
  // The window's own table opened again from another client's list is still another column.
  assert.equal(byTable([{ key: 1 }, { key: 1, from: { table: own, client: "EP4" } }], own).length, 2);
  assert.equal(colName(cols[1]!, "Long Sword"), "Long Sword (EP5)");
  assert.equal(colName(cols[0]!, "Long Sword"), "Long Sword");

  assert.equal(folderName("D:\\Clients\\EP5\\data.sah"), "EP5");
  assert.equal(folderName("data.sah"), "data.sah");
  const archives = {
    1: { id: 1, path: "D:\\a\\EP4\\data.sah", client: {} },
    2: { id: 2, path: "D:\\a\\EP5\\data.sah", client: {} },
    3: { id: 3, path: "D:\\packs\\art.pak", client: null },
    5: { id: 5, path: "D:\\b\\EP5\\data.sah", client: {} },
    6: undefined,
  };
  assert.deepEqual(otherClients(archives, 1), [
    { archiveId: 2, name: "D:\\a\\EP5\\data.sah" },
    { archiveId: 5, name: "D:\\b\\EP5\\data.sah" },
  ], "not the own client, not an archive that is no client; two folders of one name by their paths");
  assert.deepEqual(otherClients(archives, 2).map((o) => o.name), ["EP4", "D:\\b\\EP5\\data.sah"]);
  assert.deepEqual(otherClients({ 1: archives[1] }, 1), []);

  assert.deepEqual(itemEntry([{ name: "Item/Item.SData", index: 7 }, { name: "old\\Item\\Item.SData", index: 9 }]), { entry: 7 });
  assert.deepEqual(itemEntry([{ name: "old\\Item\\Item.SData", index: 9 }, { name: "Item\\NotItem.SData", index: 3 }]), { entry: 9 });
  const two = itemEntry([{ name: "a\\Item\\Item.SData", index: 1 }, { name: "b\\Item\\Item.SData", index: 2 }]);
  assert.ok("why" in two && two.why.includes("2 Item.SData files and none at Item\\Item.SData"));
  const none = itemEntry([{ name: "Item\\DBItemData.SData", index: 1 }]);
  assert.ok("why" in none && none.why.includes("no Item\\Item.SData"));
});

test("Compare items reads each column from its own table and gives the other clients' tables back", () => {
  const page = readFileSync(new URL("../../src/features/record/CompareItems.tsx", import.meta.url), "utf8");
  assert.ok(page.includes("byTable(order, table).map(async ({ table: from, own: mine, cols })"), "one read for each table");
  assert.ok(page.includes("mine ? draft : undefined"), "the record editor's draft lies over its own table's row only");
  assert.ok(page.includes("docs.forEach((d) => d.giveBack());"), "a table opened for the comparison is closed with it");
  assert.ok(page.includes('close: (id) => invoke("table_close", { tableId: id, ifSaved: true })'), "and never one that holds unsaved work");
  assert.ok(page.includes("{onOpen && !l.col.from &&"), "another client's item is not opened in this table's editor");
  assert.ok(page.includes("has no item of"), "an item the other client lacks is said, not shown empty");
  assert.ok(page.includes("if (head.namesLate && (await readNames(table.tableId))) head = await page();"), "a table no tab shows reads its names first: a number without its name is no difference");
});

test("a value is given to the first item as its form writes it, and never one that says which item it is", () => {
  const items = [item(1, { Name: "Short", Attack: 100, Level: 10 }), item(1, { Name: "Long", Attack: 112, Level: 10, "Fighter / Warrior": 1 }), item(16, { Defense: 30 })];
  const rows = compareRows(items);
  const id = (label: string) => row(rows, label).id;
  // Every place of the field, as the record editor's Apply writes it: the two bytes of the record.
  assert.deepEqual(takeValue(items, id("Attack"), 1), { label: "Attack", writes: [{ path: ["fixed_record", 42], text: "112" }, { path: ["fixed_record", 43], text: "0" }] });
  assert.deepEqual(takeValue(items, id("Level"), 1), { why: "the first item already holds that Level" });
  assert.deepEqual(takeValue(items, id("Reach"), 2), { why: "that item has no Reach" }, "a helmet has no reach to give");
  assert.deepEqual(takeValue(items, id("Type byte"), 1), { why: "Type byte says which item it is" });
  assert.deepEqual(takeValue(items, id("Attack"), 0), { why: "there is no such value here" }, "the first item is not taken from itself");
  assert.deepEqual(takeValue(items, "no such row", 1), { why: "there is no such value here" });
  // The classes are one row: only the flag that differs is written.
  const classes = takeValue(items, "set:Classes", 1);
  assert.ok("writes" in classes && classes.writes.every((w) => w.text === "1") && classes.writes.some((w) => JSON.stringify(w.path) === JSON.stringify(["jobs", 0])), JSON.stringify(classes));
  // The other way round, the helmet first: it has no reach of its own to write to.
  assert.deepEqual(takeValue([items[2]!, items[0]!], id("Reach"), 1), { why: "the first item has no Reach" });
});

test("the first item's own table says what it can hold and what it lets no one change", () => {
  const first = item(1, { Attack: 100 }), other = item(1, { Level: 300 });
  const rows = compareRows([first, other]);
  const id = (label: string) => row(rows, label).id;
  // A number of another client's wider column does not fit this table's: refused with the reason, nothing cut short.
  const narrow: Compared = { ...first, typeOf: (path) => (path[0] === "required_level" ? "ubyte" : undefined) };
  const wide = takeValue([narrow, other], id("Level"), 1);
  assert.ok("why" in wide && wide.why.startsWith("Level: 300 ") && wide.why.includes("255"), JSON.stringify(wide));
  const locked: Compared = { ...first, fixed: (path) => path[0] === "required_level" };
  assert.deepEqual(takeValue([locked, other], id("Level"), 1), { why: "Level cannot be changed in this table" });
  assert.deepEqual(takeValue([{ ...first, typeOf: () => "ushort" }, other], id("Level"), 1), { label: "Level", writes: [{ path: ["required_level"], text: "300" }, { path: ["fixed_record", 4], text: "44" }, { path: ["fixed_record", 5], text: "1" }] }, "its column and its copy in the record");
});

test("Compare items writes a taken value into the row it read, once, through the table's own change", () => {
  const page = readFileSync(new URL("../../src/features/record/CompareItems.tsx", import.meta.url), "utf8");
  assert.ok(page.includes("rows: { list, count: first.count }, seen: first.seen }"), "never into another row that sits at its place now");
  assert.ok(page.includes("api.tableSetFields(table.tableId, rowPath, got.writes, seen)"), "one change, as the record editor's Apply");
  assert.ok(page.includes("first.col.from ?"), "never into another client's table");
  assert.ok(page.includes("Apply or discard what is typed in the record editor first"), "nor under what is typed in the editor");
  assert.ok(page.includes('toast("warn", `Nothing was changed: ${got.why}.`)'), "a refusal changes nothing and says why");
  // The record editor behind shows the row as the table holds it now: a value typed back to the old one is still a change.
  assert.ok(page.includes(".then((done) => done && onTook?.())"));
  assert.ok(readFileSync(new URL("../../src/features/record/RecordEditor.tsx", import.meta.url), "utf8").includes("onTook={() => setReread((n) => n + 1)}"));
  // A merchant's goods compare items of a table held for reading only: no value is given there.
  assert.ok(!readFileSync(new URL("../../src/features/record/MerchantGoods.tsx", import.meta.url), "utf8").includes("take="));
});
