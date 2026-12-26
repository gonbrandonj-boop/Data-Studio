import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import test from "node:test";
import type { Step } from "../../src/lib/api.ts";
import { asText, cellWords, compareRows, differsFromFirst, FACTION_ROWS, NAMES_A_THING, takeMany, takeValue, type Compared, type CompareRow } from "../../src/features/record/compareRows.ts";
import { a, elsewhere, fileName, kindOf, mayBeAnother, mostSaid, sameEntry, titleOf } from "../../src/features/record/compareKinds.ts";
import { heldGet } from "../../src/features/record/dbRow.ts";
import { MOST_COMPARED_SAID } from "../../src/features/table/menu.ts";
import type { Held } from "../../src/lib/legacy/dbApi.ts";
import { plainField, type Get, type Place } from "../../src/features/record/form.ts";
import { itemForm } from "../../src/features/record/item.ts";

/** The reading of the rows, which the window "Compare items" and the page "Compare values" share. */
const READING = readFileSync(new URL("../../src/features/record/compareRead.ts", import.meta.url), "utf8");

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
  const rows = compareRows([item(1, { Name: "Short", "Min attack": 100, "Required level": 10 }), item(1, { Name: "Long", "Min attack": 112, "Required level": 10 }), item(45, { Name: "Old", "Min attack": 95, "Required level": 10 })]);
  const attack = row(rows, "Min attack");
  assert.deepEqual([attack.group, attack.differs, attack.cells.map((c) => c?.delta)], ["Combat", true, [undefined, "+12", "−5"]]);
  assert.equal(row(rows, "Required level").differs, false);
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
  const rows = compareRows([item(1, { "Required level": 10 }), item(1, { "Required level": 10 }, { "Required level": 12 })]);
  assert.equal(row(rows, "Required level").differs, true);
  assert.equal(cellWords(row(rows, "Required level").cells[1]!), "10, and 12 in its other copy");
});

test("Episode 5.4 items have no record: values only it holds are left out", () => {
  const rows = compareRows([item(1, {}, {}, false), item(1, {}, {}, false)]);
  assert.equal(row(rows, "Defense"), undefined);
  assert.ok(row(rows, "Required level"));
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
  assert.ok(lines.includes("Economy & sockets\tPurchasing price (gold)\t1500\t0"));
  assert.ok(lines.includes("Requirements\tFaction\tElf (1)\tHuman (0)"));
  assert.ok(lines.includes('General\tDescription\t"Sharp\nand ""old"""\t0'));
});

test("copied text a spreadsheet would run as a formula is kept as text, a number as a number", () => {
  const cell = (text: string) => asText([{ name: text, number: "" }], []).split("\r\n")[0]!.split("\t")[2];
  assert.deepEqual(["=1+1", "+Sword", "-Axe", "@x", "-5", "1.5", "Sword"].map(cell), ["'=1+1", "'+Sword", "'-Axe", "'@x", "-5", "1.5", "Sword"]);
});

test("Compare items holds the items' keys: one that is gone loses its column, said in a word", () => {
  const source = readFileSync("src/features/record/CompareItems.tsx", "utf8");
  // The rows are read by the module the window and the page "Compare values" share.
  assert.match(readFileSync("src/features/record/compareRead.ts", "utf8"), /`key@\$\{keys\.join\("\|"\)\}`/);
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
    3: { id: 3, path: "D:\\packs\\art.zip", client: null },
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
  assert.ok(page.includes("has no ${kind.one} of"), "an item the other client lacks is said, not shown empty");
  assert.ok(READING.includes("if (head.namesLate && (await readNames(table.tableId))) head = await page();"), "a table no tab shows reads its names first: a number without its name is no difference");
});

test("an item's attack is compared and given as the row stores it: the lowest attack and the spread, each alone", () => {
  // The form shows the highest attack (lowest + spread); a row given to another writes its own places and no other's.
  const first = item(1, { Name: "Short", "Min attack": 100, "Max attack": 5 }), other = item(1, { Name: "Long", "Min attack": 112, "Max attack": 9 });
  const rows = compareRows([first, other]);
  assert.deepEqual(rows.filter((r) => /attack$|spread/i.test(r.label)).map((r) => [r.label, ...r.cells.map(cellWords)]), [["Min attack", "100", "112"], ["Attack spread", "5", "9"]]);
  assert.equal(rows.some((r) => r.label === "Max attack"), false);
  const { can } = takeMany([first, other], 1);
  const paths = (label: string) => can.find((g) => g.label === label)!.writes.map((w) => w.path[1]);
  assert.deepEqual(paths("Min attack"), [42, 43]);
  assert.deepEqual(paths("Attack spread"), [44, 45]);
  assert.deepEqual(can.find((g) => g.label === "Attack spread")!.writes.map((w) => w.text), ["9", "0"], "the other row's spread, not its highest attack");
});

test("a value is given to the first item as its form writes it, and never one that says which item it is", () => {
  const items = [item(1, { Name: "Short", "Min attack": 100, "Required level": 10 }), item(1, { Name: "Long", "Min attack": 112, "Required level": 10, "Fighter / Warrior": 1 }), item(16, { Defense: 30 })];
  const rows = compareRows(items);
  const id = (label: string) => row(rows, label).id;
  // Every place of the field, as the record editor's Apply writes it: the two bytes of the record.
  assert.deepEqual(takeValue(items, id("Min attack"), 1), { label: "Min attack", writes: [{ path: ["fixed_record", 42], text: "112" }, { path: ["fixed_record", 43], text: "0" }] });
  assert.deepEqual(takeValue(items, id("Required level"), 1), { why: "the first item already holds that Required level" });
  assert.deepEqual(takeValue(items, id("Reach"), 2), { why: "that item has no Reach" }, "a helmet has no reach to give");
  assert.deepEqual(takeValue(items, id("Type byte"), 1), { why: "Type byte says which item it is" });
  assert.deepEqual(takeValue(items, id("Min attack"), 0), { why: "there is no such value here" }, "the first item is not taken from itself");
  assert.deepEqual(takeValue(items, "no such row", 1), { why: "there is no such value here" });
  // The classes are one row: only the flag that differs is written.
  const classes = takeValue(items, "set:Classes", 1);
  assert.ok("writes" in classes && classes.writes.every((w) => w.text === "1") && classes.writes.some((w) => JSON.stringify(w.path) === JSON.stringify(["jobs", 0])), JSON.stringify(classes));
  // The other way round, the helmet first: it has no reach of its own to write to.
  assert.deepEqual(takeValue([items[2]!, items[0]!], id("Reach"), 1), { why: "the first item has no Reach" });
});

test("the first item's own table says what it can hold and what it lets no one change", () => {
  const first = item(1, { "Min attack": 100 }), other = item(1, { "Required level": 300 });
  const rows = compareRows([first, other]);
  const id = (label: string) => row(rows, label).id;
  // A number of another client's wider column does not fit this table's: refused with the reason, nothing cut short.
  const narrow: Compared = { ...first, typeOf: (path) => (path[0] === "required_level" ? "ubyte" : undefined) };
  const wide = takeValue([narrow, other], id("Required level"), 1);
  assert.ok("why" in wide && wide.why.startsWith("Required level: 300 ") && wide.why.includes("255"), JSON.stringify(wide));
  const locked: Compared = { ...first, fixed: (path) => path[0] === "required_level" };
  assert.deepEqual(takeValue([locked, other], id("Required level"), 1), { why: "Required level cannot be changed in this table" });
  assert.deepEqual(takeValue([{ ...first, typeOf: () => "ushort" }, other], id("Required level"), 1), { label: "Required level", writes: [{ path: ["required_level"], text: "300" }, { path: ["fixed_record", 4], text: "44" }, { path: ["fixed_record", 5], text: "1" }] }, "its column and its copy in the record");
});

test("Compare items writes a taken value into the row it read, once, through the table's own change", () => {
  const page = readFileSync(new URL("../../src/features/record/CompareItems.tsx", import.meta.url), "utf8");
  assert.ok(page.includes("rows: { list: first.at.list, count: first.count }, seen: first.seen }"), "never into another row that sits at its place now");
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

// ---- Any list's rows, and the database's row (compareKinds.ts, dbRow.ts `heldGet`) ----

test("an item is held by its key and any other row by its place; the words follow the kind", () => {
  assert.deepEqual(kindOf("Item"), { type: "Item", one: "item", many: "items", by: "key", levels: false });
  assert.deepEqual(kindOf("Monster"), { type: "Monster", one: "monster", many: "monsters", by: "index", levels: false });
  assert.deepEqual(kindOf("SkillGroup"), { type: "SkillGroup", one: "skill", many: "skills", by: "index", levels: true });
  assert.deepEqual(kindOf("Whatever"), { type: "Whatever", one: "row", many: "rows", by: "index", levels: false });
  assert.deepEqual([a("item"), a("monster"), a("NPC")], ["an item", "a monster", "an NPC"]);
  assert.equal(titleOf(kindOf("Monster")), "Compare monsters");
  assert.equal(mostSaid(kindOf("Monster")), "7 monsters at most: the one the others are compared with, and 6 others");
  assert.equal(mostSaid(kindOf("Item")), MOST_COMPARED_SAID, "as the menu says it for items");
});

test("a row held by its place is taken out once rows were added or removed, unless its place is what the game finds it by", () => {
  const monsters = kindOf("Monster"), rows = kindOf("Whatever");
  // A monster's ID is its row: nothing is ever put before it.
  assert.equal(mayBeAnother(monsters, { by: "position" }, 3, 4), false);
  assert.equal(mayBeAnother(kindOf("SkillGroup"), { by: "idIsPosition" }, 3, 4), false);
  // Any other list: one row added or removed anywhere, and the place may hold another row.
  assert.equal(mayBeAnother(rows, { by: "uniqueKey" }, 3, 4), true);
  assert.equal(mayBeAnother(rows, null, 3, 4), true);
  assert.equal(mayBeAnother(rows, null, 3, 3), false, "the same rows as when it was added");
  assert.equal(mayBeAnother(rows, null, undefined, 9), false, "its first read: there is nothing to have changed since");
  assert.equal(mayBeAnother(kindOf("Item"), null, 3, 4), false, "an item's key is its own");
});

test("the same row in another client: an item by its key, a monster by its place, any other not at all", () => {
  assert.equal(elsewhere(kindOf("Item"), null, null), "key");
  assert.equal(elsewhere(kindOf("Monster"), { by: "position" }, { by: "position" }), "place");
  const none = elsewhere(kindOf("Npc"), { by: "uniqueKey" }, { by: "uniqueKey" });
  assert.ok(typeof none !== "string" && none.why.includes("not numbered by their place"));
  assert.ok(typeof elsewhere(kindOf("Monster"), { by: "position" }, null) !== "string", "both tables must find their rows by place");
  // The other client's file of the same name and folder, and no other of that name.
  const files = [{ name: "Monster\\Monster.SData", index: 4 }, { name: "Old\\Monster\\Monster.SData", index: 9 }];
  assert.deepEqual(sameEntry(files, "data\\monster/monster.sdata"), { entry: 4 });
  assert.deepEqual(sameEntry(files, "Npc\\Monster.SData"), { why: "it has no Npc\\Monster.SData" });
  assert.deepEqual(sameEntry([...files, files[0]!], "Monster\\Monster.SData"), { why: "it has 2 files named Monster\\Monster.SData" });
  assert.equal(fileName("Monster\\Monster.SData"), "Monster.SData");
});

test("the database's row is read like the client's: a column, a part of a list, the bytes of a record's number", () => {
  const held = (grid: string, text: string, more: Partial<Held> = {}): Held => ({ grid, text, agrees: false, part: null, at: null, low: false, ...more });
  const get = heldGet([
    held("hp", "1200"), held("jobs", "true", { part: 0 }), held("jobs", "true (3)", { part: 1 }), held("fixed_record", "300", { at: [42, 2] }),
    held("attacktype1", "513", { low: true }), held("name", ""), held("items", "77", { part: 2 }), held("items", "5", { part: 3 }), held("fixed_record", "70000", { at: [50, 2] }),
  ]);
  assert.equal(get(["hp"]), "1200");
  // A monster's value says where its file keeps it too: it is still the column's value, and no byte of a record.
  const monster = heldGet([held("level", "38", { at: [2, 2] }), held("hp", "4321", { at: [5, 4] })]);
  assert.deepEqual([monster(["level"]), monster(["hp"]), monster(["level", 2]), monster(["fixed_record", 2]), monster(["fixed_record"])], ["38", "4321", undefined, undefined, undefined]);
  assert.deepEqual([get(["jobs", 0]), get(["jobs", 1]), get(["jobs", 2])], ["1", "3", undefined], "a flag as its number; a part it does not keep");
  assert.deepEqual([get(["fixed_record", 42]), get(["fixed_record", 43]), get(["fixed_record", 44])], ["44", "1", undefined], "300 is 44 and 1");
  assert.equal(get(["attacktype1"]), "1", "the file keeps one byte of it: 513 is shown as that byte");
  assert.equal(get(["name"]), "", "a NULL is an empty text");
  assert.deepEqual([get(["items", 1, "id"]), get(["items", 1, "count"])], ["77", "5"], "a product's second item and its count");
  assert.equal(get(["fixed_record", 50]), undefined, "a number two bytes cannot hold is not cut short");
  assert.deepEqual([get(["level"]), get(["hp", 0]), get([3])], [undefined, undefined, undefined]);
});

test("a source that holds only some values: one it lacks is no difference, and its numbers need no name", () => {
  const client = item(1, { Name: "Short", "Min attack": 100, "Required level": 10 });
  // The database keeps the level and the attack, and names nothing.
  const kept = new Map([[JSON.stringify(["required_level"]), "10"], [JSON.stringify(["fixed_record", 42]), "112"], [JSON.stringify(["fixed_record", 43]), "0"]]);
  const database: Compared = { groups: client.groups, get: (path) => kept.get(JSON.stringify(path)), nameOf: () => undefined, partial: true };
  const rows = compareRows([client, database]);
  const attack = row(rows, "Min attack"), name = row(rows, "Name");
  assert.deepEqual([attack.differs, attack.cells[1]?.raw, attack.cells[1]?.delta], [true, "112", "+12"]);
  assert.deepEqual([name.differs, name.cells[1], name.lacks], [false, null, [false, true]], "the database keeps no name: not a difference");
  assert.deepEqual(rows.filter((r) => r.differs).map((r) => r.label), ["Min attack"], "only what the database holds another value of");
  assert.equal(differsFromFirst(attack, 1, [false, true]), true);
  assert.equal(differsFromFirst(name, 1, [false, true]), false);
  // Its value goes to the first item like any other's.
  assert.deepEqual(takeValue([client, database], attack.id, 1), { label: "Min attack", writes: [{ path: ["fixed_record", 42], text: "112" }, { path: ["fixed_record", 43], text: "0" }] });
  // Without such a source no row says what it lacks.
  assert.ok(compareRows([client, item(1, { "Min attack": 100 })]).every((r) => r.lacks === undefined));
  // The words name the kind of row.
  assert.deepEqual(takeValue([client, item(16, { Defense: 30 })], row(compareRows([client, item(16, { Defense: 30 })]), "Reach").id, 1, "monster"), { why: "that monster has no Reach" });
});

test("the comparison window is the same for every list of records", async () => {
  const { byTable, colId, colName } = await import("../../src/features/record/compareSources.ts");
  const page = readFileSync(new URL("../../src/features/record/CompareItems.tsx", import.meta.url), "utf8");
  assert.ok(READING.includes("api.tableView(table.tableId, list, place, 1, \"\", [])"), "a row held by its place is read at its place, unfiltered and unsorted");
  assert.ok(page.includes("mayBeAnother(kind, l.identity, shapes.current.get(l.id), l.shape)"), "and taken out when its place may hold another row");
  assert.ok(page.includes("may hold another row now: taken out of the comparison"), "which is said");
  assert.ok(READING.includes("const inner = [...list, row.step, ...LEVELS];"), "a skill is read as one of its levels");
  assert.ok(page.includes("const rowPath = [...first.at.list, first.at.step];"), "and a value given to it goes into that level");
  assert.ok(page.includes('first.col.db ? "The database\'s row is not changed here"'), "the database's row is never written from here");
  assert.ok(page.includes("return [{ ...whole, item: { ...NOTHING, partial: true }, note: `Not read: ${errorMessage(e)}` }];"), "a database that cannot be asked is said in its column");
  assert.ok(readFileSync(new URL("../../src/features/record/compareSources.ts", import.meta.url), "utf8").includes("if (c.db) continue;"), "the database's row is read from no table");
  const editor = readFileSync(new URL("../../src/features/record/useRecordEditor.tsx", import.meta.url), "utf8");
  assert.ok(editor.includes('kind.by === "index" ? rows :'), "the grid hands over places for rows that are not items");
  assert.deepEqual([colId({ key: 5 }), colId({ key: 5, db: true }), colName({ key: 5, db: true }, "Wolf")], ["own:5", "db:5", "Wolf (database)"]);
  assert.deepEqual(byTable([{ key: 5 }, { key: 5, db: true }], { tableId: 1, archiveId: 1, entry: 0, file: null }).map((g) => g.cols.length), [1]);
});

// ---- Several values at once (compareRows.ts `takeMany`, GiveMany.tsx) ----

test("several values at once: each that can be given with what it holds now and would hold, each that cannot with why", () => {
  const first = item(1, { Name: "Light", "Min attack": 100, "Required level": 10, Faction: 1 });
  const other = item(1, { Name: "Fury", "Min attack": 112, "Required level": 10, Faction: 2, "Fighter / Warrior": 1 });
  const { can, cannot } = takeMany([first, other], 1);
  assert.deepEqual(can.map((g) => g.label), ["Name", "Faction", "Classes", "Min attack"], "in the order of the form; the level is the same and is not there");
  const attack = can.find((g) => g.label === "Min attack")!;
  assert.deepEqual([attack.now, attack.then, attack.writes], ["100", "112", [{ path: ["fixed_record", 42], text: "112" }, { path: ["fixed_record", 43], text: "0" }]]);
  assert.deepEqual(cannot, [], "both are the same kind of item, of the same type and ID");
  // A copy for the other faction leaves who may use it.
  assert.deepEqual(can.filter((g) => !FACTION_ROWS.includes(g.label)).map((g) => g.label), ["Name", "Classes", "Min attack"]);
  // Another item's type and ID are never given, and are said.
  const helmet = takeMany([first, item(16, { Name: "Helm", Defense: 30, "Type byte": 16 })], 1);
  assert.ok(helmet.cannot.some((c) => c.label === "Type byte" && c.why === "Type byte says which item it is"), JSON.stringify(helmet.cannot));
  assert.ok(!helmet.can.some((g) => g.label === "Type byte" || g.label === "Reach"), "nor a value the other has none of");
  // The first row itself, and a row that is not there: nothing.
  assert.deepEqual(takeMany([first, other], 0), { can: [], cannot: [] });
  assert.deepEqual(takeMany([first, other], 5), { can: [], cannot: [] });
  // What the table lets no one change is said, not given.
  const locked = takeMany([{ ...first, fixed: (path) => path[0] === "required_level" }, item(1, { Name: "Light", "Min attack": 100, "Required level": 20, Faction: 1 })], 1);
  assert.deepEqual([locked.can, locked.cannot], [[], [{ label: "Required level", why: "Required level cannot be changed in this table" }]]);
});

test("the ticked values are written as one change of the first row, after they were shown", () => {
  const page = readFileSync(new URL("../../src/features/record/CompareItems.tsx", import.meta.url), "utf8");
  assert.ok(page.includes("const writes = given.flatMap((g) => g.writes);"), "all of them together");
  assert.ok(page.includes("(seen) => api.tableSetFields(table.tableId, rowPath, writes, seen));"), "one write, so one undo step, into the row that was read");
  assert.ok(page.includes("if (!take || !first || !other || noTake || given.length === 0) return;"), "never into another client's row, the database's, or under what is typed in the editor");
  const many = readFileSync(new URL("../../src/features/record/GiveMany.tsx", import.meta.url), "utf8");
  assert.ok(many.includes("onClick={() => onGive(ticked)}") && many.includes("disabled={why !== null || ticked.length === 0}"), "only what is ticked, and nothing while it cannot be given");
  assert.ok(many.includes("setOff(new Set(faction.map((g) => g.id)))"), "All but the faction unticks who may use it");
  assert.ok(many.includes("Nothing changes until you press the button"));
});
