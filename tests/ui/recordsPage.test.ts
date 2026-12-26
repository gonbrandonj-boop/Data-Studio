// The Items and Monsters pages of a client's own page (src/features/legacy/recordsPageRules.ts, ClientRecords.tsx).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { CellView, ColumnView, RowView } from "../../src/lib/api.ts";
import { countSaid, emptySaid, factsOf, isRecordsPage, modelRows, modelSources, modelWords, RECORD_PAGES, sourceLabel, sourceOf, stepped, tableOf } from "../../src/features/legacy/recordsPageRules.ts";

const read = (p: string) => readFileSync(p, "utf8");
const col = (key: string): ColumnView => ({ key, step: key, ty: "uint", kind: "integer", editable: true, note: "", fixedLen: null });
const cell = (text: string): CellView => ({ text, kind: "integer", absent: false, editable: true });
const row = (cells: Record<string, string>, keys: string[]): RowView => ({ index: 0, step: 0, label: "0", cells: keys.map((k) => cell(cells[k] ?? "0")) });

test("a page shows the table opened from its own client, never a file of the disk or another client's", () => {
  const open = [
    { key: "table:1", tableId: 1, archiveId: 0, title: "Item.SData", file: true },
    { key: "table:2", tableId: 2, archiveId: 7, title: "Item.SData", file: false },
    { key: "table:3", tableId: 3, archiveId: 5, title: "Data\\Monster.SData", file: false },
    { key: "table:4", tableId: 4, archiveId: 5, title: "DBItemData.SData", file: false },
  ];
  assert.equal(tableOf(open, 5, "items")?.tableId, 4);
  assert.equal(tableOf(open, 5, "monsters")?.tableId, 3);
  assert.equal(tableOf(open, 7, "items")?.tableId, 2);
  assert.equal(tableOf(open, 7, "monsters"), null, "Borea's monsters are not open: Aurora's do not stand in");
  assert.equal(tableOf(open, 9, "items"), null);
  assert.equal(tableOf(open, 0, "items"), null, "a table file of the disk is no client's");
});

test("the pages are named as the rail names their tables", () => {
  assert.deepEqual(Object.keys(RECORD_PAGES), ["items", "monsters", "models"]);
  assert.equal(RECORD_PAGES.items.label, "Items");
  assert.equal(RECORD_PAGES.monsters.label, "Monsters");
  assert.ok(isRecordsPage("items") && isRecordsPage("monsters"));
  assert.ok(!isRecordsPage("tables") && !isRecordsPage(null) && !isRecordsPage(undefined));
});

test("what the list says of its rows, and where it has none", () => {
  assert.equal(countSaid(16949, 16949, false), "16,949 rows");
  assert.equal(countSaid(1, 1, false), "1 row");
  assert.equal(countSaid(238, 16949, true), "238 / 16,949");
  assert.equal(countSaid(0, 16949, true), "0 / 16,949");
  assert.match(emptySaid("items", "reading"), /^Reading this client's items/);
  assert.match(emptySaid("monsters", "none"), /no Monsters table/);
  assert.match(emptySaid("items", "closed"), /item table of this client was closed/);
});

test("the arrows, Home, End and the page keys move the selection among the rows shown, and stop at the ends", () => {
  const rows = [4, 9, 12, 30, 31, 32, 33, 34, 35, 36, 50];
  assert.equal(stepped(rows, 9, "ArrowDown"), 12);
  assert.equal(stepped(rows, 9, "ArrowUp"), 4);
  assert.equal(stepped(rows, 4, "ArrowUp"), 4, "the first stays");
  assert.equal(stepped(rows, 50, "ArrowDown"), 50, "the last stays");
  assert.equal(stepped(rows, 12, "Home"), 4);
  assert.equal(stepped(rows, 12, "End"), 50);
  assert.equal(stepped(rows, 4, "PageDown"), 35);
  assert.equal(stepped(rows, 36, "PageDown"), 50);
  assert.equal(stepped(rows, 36, "PageUp"), 9);
  assert.equal(stepped(rows, null, "ArrowDown"), 4, "from none: the first");
  assert.equal(stepped(rows, 777, "ArrowUp"), 4, "a row no longer shown: the first");
  assert.equal(stepped(rows, 9, "a"), null, "another key moves nothing");
  assert.equal(stepped([], null, "ArrowDown"), null);
});

test("the preview names up to three numbers of the row, an item's attack as one", () => {
  const keys = ["required_level", "attack", "attack_spread", "defense", "resistance", "str", "record4c"];
  const columns = keys.map(col);
  const sword = row({ required_level: "11", attack: "24", attack_spread: "9", defense: "0", record4c: "1300" }, keys);
  assert.deepEqual(factsOf("ITEM", sword, columns), [{ label: "Level", value: "11" }, { label: "Attack", value: "24 – 33" }, { label: "Buy price", value: "1,300" }]);
  const armor = row({ required_level: "0", attack: "0", defense: "40", resistance: "12", str: "3" }, keys);
  assert.deepEqual(factsOf("ITEM", armor, columns), [{ label: "Level", value: "0" }, { label: "Defense", value: "40" }, { label: "Resistance", value: "12" }], "a 0 says nothing, but the level stands");
  const flat = row({ required_level: "5", attack: "7" }, keys);
  assert.equal(factsOf("ITEM", flat, columns)[1]?.value, "7", "no spread: one number");
  const mob = row({ level: "38", hp: "2765", movement_speed: "2" }, ["level", "hp", "movement_speed"]);
  assert.deepEqual(factsOf("MONS", mob, ["level", "hp", "movement_speed"].map(col)), [{ label: "Level", value: "38" }, { label: "HP", value: "2,765" }, { label: "Move speed", value: "2" }]);
  assert.deepEqual(factsOf("SKIL", sword, columns), [], "a list the Lineup has no numbers for has none here");
});

test("the page reads its table and writes nothing; rows of one table are never drawn under another", () => {
  const page = read("src/features/legacy/ClientRecords.tsx");
  assert.doesNotMatch(page, /api\.(?!tableView\b)\w+\(/, "its only call of the table reads rows");
  assert.doesNotMatch(page, /tableSet|table_set|\brun\(/);
  assert.match(page, /const got = read && read\.tableId === tableId \? read : null;/);
  assert.match(page, /const mine = picked && picked\.tableId === tableId \? picked\.index : null;/);
  assert.match(page, /const selected = got \? \(rows\.find\(\(r\) => r\.index === mine\) \?\? rows\[0\] \?\? null\) : null;/, "the preview is always of a row the list shows");
  assert.match(page, /if \(asked\.current === key\) return;/, "the table is opened once for the page: closed by the user, it stays closed until asked for");
  assert.match(page, /from=\{archiveId\} quiet showInitial/, "the pictures are this client's, whatever editor is in front");
  assert.match(page, /if \(added\) askMode\(opened\.tableId, "record"\);/);
});

test("the list's keys are its rows' keys; what is said speaks of the rows drawn; how far it was read is kept", () => {
  const page = read("src/features/legacy/ClientRecords.tsx");
  assert.match(page, /if \(on\.closest\("button"\) && !on\.closest\("\[role=option\]"\)\) return;\s*if \(e\.key === "Enter" && selected\)/, "Enter on Show more reads more rows: it opens no record");
  assert.match(page, /const searching = page === "models" \? typed\.trim\(\) !== "" : \(got\?\.filter \?\? ""\) !== "";[\s\S]*countSaid\(page === "models" \? rows\.length : got\.head\.matched, count, searching\) : problem \? "Not read" : "Reading…"/, "the count is of the words the rows were read with; a failed read is not a reading one");
  assert.match(page, /searching \? `No \$\{words\.one\} has that name or number\.`/);
  assert.match(page, /useHeld\(`client-records:\$\{archiveId\}:\$\{page\}:more`, 0\)/, "back from the table's tab a row from further down is still in the list");
  assert.match(page, /if \(was\.tableId !== null && \(was\.tableId !== tableId \|\| was\.filter !== filter\)\) setMore\(0\);/, "other words or another table start at the top; being shown again does not");
  assert.match(page, /problem \? "The rows could not be read\." : "Reading…"/);
});

test("Models shows one of the client's model lists: the monsters' first, the one kept while the client has it, searched in its text columns", () => {
  assert.ok(isRecordsPage("models"));
  const tables = [
    { path: "Data\\Item\\Item.SData", entry: 1 }, { path: "Data\\Item\\10.ITM", entry: 2 }, { path: "Data\\Item\\02.ITM", entry: 3 },
    { path: "Data\\Npc\\NPC.MON", entry: 4 }, { path: "Data\\Monster\\Monster.MON", entry: 5 }, { path: "Data\\Character\\Human.MLT", entry: 6 }, { path: "Data\\Monster\\Monster.SData", entry: 7 },
  ];
  const lists = modelSources(tables);
  assert.deepEqual(lists.map(sourceLabel), ["Monster\\Monster.MON", "Npc\\NPC.MON", "Character\\Human.MLT", "Item\\02.ITM", "Item\\10.ITM"], "a table of records is no model list; 02 stands before 10");
  assert.equal(sourceOf(lists, "")?.entry, 5, "nothing kept: the monsters' models");
  assert.equal(sourceOf(lists, "data\\item\\10.itm")?.entry, 2, "the list kept, in any case");
  assert.equal(sourceOf(lists, "Data\\Item\\99.ITM")?.entry, 5, "a list this client has not: the first, never another client's");
  assert.equal(sourceOf([], "x"), null);
  // A monster model has a name of its own; an item model is named by the mesh a cell of it names.
  const columns = [{ key: "model_id" }, { key: "mesh" }, { key: "texture" }] as ColumnView[];
  const cell = (text: string, label?: string) => ({ text, kind: "integer", absent: false, editable: true, label }) as CellView;
  const wolf = { index: 217, label: "217", name: "Mob_Wolf_01_A.3DC", cells: [cell("217"), cell("9"), cell("9")] } as RowView;
  const sword = { index: 0, label: "0", cells: [cell("0"), cell("0", "01001.3DO"), cell("0", "01001.dds")] } as RowView;
  const bare = { index: 5, label: "5", cells: [cell("5"), cell("7"), cell("7")] } as RowView;
  assert.deepEqual(modelWords(wolf, columns), { name: "Mob_Wolf_01_A.3DC", second: "", secondOf: null });
  assert.deepEqual(modelWords(sword, columns), { name: "01001.3DO", second: "01001.dds", secondOf: "texture" });
  assert.deepEqual(modelWords(bare, columns), { name: "5", second: "", secondOf: null }, "a row that names nothing is its number");
  const all = [wolf, sword, bare];
  assert.deepEqual(modelRows(all, " WOLF ").map((r) => r.index), [217], "in any case");
  assert.deepEqual(modelRows(all, "01001 dds").map((r) => r.index), [0], "every word, in a file the row names");
  assert.deepEqual(modelRows(all, "5").map((r) => r.index), [5], "or its number");
  assert.deepEqual(modelRows(all, "zzz"), []);
  assert.equal(modelRows(all, "").length, 3);
  assert.equal(emptySaid("models", "none"), "This client has no model list. Tables lists what it has.");
  const page = read("src/features/legacy/ClientRecords.tsx");
  assert.match(page, /const table = page === "models" \? \(\(source && open\.find\(\(t\) => !t\.file && t\.archiveId === archiveId && t\.entry === source\.entry\)\) \?\? null\) : tableOf\(open, archiveId, page\);/, "the list shown is this client's own entry: a list of the same name of another client is never shown in its place");
  assert.match(page, /const rows = useMemo\(\(\) => \(!got \? \[\] : page === "models" \? modelRows\(got\.rows, typed\) : got\.rows\), \[got, page, typed\]\);/, "a model's name is no column: the list is read whole and narrowed on the page");
  assert.match(page, /onChange=\{\(e\) => \(setSource\(e\.target\.value\), bring\(e\.target\.value\)\)\}/);
});
