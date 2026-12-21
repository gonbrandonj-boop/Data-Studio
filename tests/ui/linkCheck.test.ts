// Check links: its words and where a click goes.
import assert from "node:assert/strict";
import { test } from "node:test";
import { readFileSync } from "node:fs";
import { allThere, byTable, CHECK_COMMAND, CHECK_KINDS, CHECK_LABEL, fileSums, linesIn, linkFocus, linkPlace, linkRest, linkSums, perhapsUsed, ruleSums, sumsOf, type BrokenLink, type LinkCheck, type LinkTable } from "../../src/lib/links.ts";
import { DRAWER_LINES, elsewhere, firstLines } from "../../src/features/drawer/clientChecks.ts";
import { fieldColumn } from "../../src/features/table/findValid.ts";

const table = (title: string, found = 1): LinkTable => ({ title, tableId: null, archiveId: 1, entry: 0, found });
const link = (at: number, over: Partial<BrokenLink> = {}): BrokenLink => ({
  table: at, path: ["quests", 1124, "results", 1, "reward_items", 0, "type_id"], key: "1125", held: null, name: "A quest", why: "no item has key 1", files: [], filesFound: 0, ...over,
});
const check = (over: Partial<LinkCheck> = {}): LinkCheck => ({
  tables: [table("a", 2), table("b")], checked: 71207, found: 3, broken: [link(0), link(1), link(0)], costumes: 0, items: 0, notChecked: [], unread: [], unusedFound: 0, unused: [], idleFound: 0, idle: [], ...over,
});

test("the sums count every link, also those past the list", () => {
  assert.equal(linkSums(check()), "71,207 links looked up, 3 lead nowhere");
  assert.equal(linkSums(check({ found: 1 })), "71,207 links looked up, 1 leads nowhere");
  assert.equal(fileSums(check()), "71,207 models and files looked up, 3 are not there");
  assert.equal(linkRest(check()), null);
  assert.equal(linkRest(check({ found: 9, tables: [table("a", 2499), table("b")] })), "3 of 2,500 are listed. Repair some, then check again.");
});

test("a costume stands for its files in the sums", () => {
  const tables = [table("costumes", 111), table("a", 43)];
  assert.equal(fileSums(check({ found: 17055, costumes: 111, tables })), "71,207 models and files looked up, 17,055 are not there, in 154 lines: 111 costumes and 43 other models and files");
  assert.equal(fileSums(check({ found: 17055, costumes: 110, items: 1, tables })), "71,207 models and files looked up, 17,055 are not there, in 154 lines: 110 costumes, 1 item and 43 other models and files");
  assert.equal(fileSums(check({ found: 153, costumes: 1, tables: [table("costumes")] })), "71,207 models and files looked up, 153 are not there, in 1 line: 1 costume");
});

test("nothing found is said of what was looked at alone", () => {
  const none = { found: 0, broken: [] };
  const unread = [{ title: "a", why: "it was not found" }];
  assert.equal(allThere(check(), true), null);
  assert.equal(allThere(check({ ...none, checked: 0 }), true), null);
  assert.equal(allThere(check(none), true), "Every model and file that was looked up is there.");
  assert.equal(allThere(check({ ...none, unread }), true), "Every model and file of the tables that could be read is there.");
  assert.equal(allThere(check({ ...none, notChecked: [{ target: "map", links: 2 }] }), false), "Every link that could be checked finds its row.");
  assert.equal(perhapsUsed(check()), null);
  assert.equal(perhapsUsed(check({ unread })), "One thing was not checked (below), so it may use some of these.");
});

test("links are grouped by their table, in order", () => {
  assert.deepEqual(byTable(check()).map((g) => [g.table.title, g.links.length]), [["a", 2], ["b", 1]]);
});

test("a place reads as words, its rows by the number the grid gives them", () => {
  assert.equal(linkPlace(link(0).path), "quests, row 1,124, results 1, reward_items 0, type_id");
  assert.equal(linkPlace(["npcs", 0, "start_quests", 3]), "npcs, row 0, start_quests 3");
});

test("a click shows the link's own row, by its key or its number", () => {
  // The field is the row's own: a list inside the row is the column the grid shows for it.
  assert.deepEqual(linkFocus(link(0)), { path: ["quests"], key: "1125", row: 1124, field: "results" });
  assert.deepEqual(linkFocus(link(0, { key: null })), { path: ["quests"], key: 1124, row: 1124, field: "results" });
  assert.deepEqual(linkFocus(link(0, { path: ["quests", 3] })), { path: ["quests"], key: "1125", row: 3 }, "a problem of the whole row names no field");
  assert.equal(linkFocus(link(0, { path: ["single"] })), undefined);
});

test("Check tables counts its tables, and of what it found the errors apart from the warnings", () => {
  const found = check({ checked: 13, found: 42, errors: 2 });
  assert.equal(ruleSums(found), "13 tables checked, 2 errors, 40 warnings");
  assert.equal(ruleSums(check({ checked: 1, found: 2, errors: 1 })), "1 table checked, 1 error, 1 warning");
  assert.equal(ruleSums(check({ checked: 8, found: 0 })), "8 tables checked, 0 errors, 0 warnings");
  assert.deepEqual([sumsOf(found, "rules"), sumsOf(found, "links"), sumsOf(found, "files")], [ruleSums(found), linkSums(found), fileSums(found)]);
  const none = { found: 0, broken: [], tables: [] };
  assert.equal(allThere(check({ ...none, checked: 8 }), "rules"), "The client would accept every table as it is.");
  assert.equal(allThere(check({ ...none, checked: 8, unread: [{ title: "x", why: "y" }] }), "rules"), "The client would accept every table that could be checked.");
  assert.equal(allThere(check({ ...none, checked: 0 }), "rules"), null, "no table was checked: nothing is claimed");
  assert.equal(allThere(found, "rules"), null);
});

test("every check has a command the app registers, and a name", () => {
  const rust = readFileSync(new URL("../../src-tauri/src/lib.rs", import.meta.url), "utf8");
  assert.deepEqual([...CHECK_KINDS].sort(), ["files", "links", "rules"]);
  for (const kind of CHECK_KINDS) {
    assert.match(rust, new RegExp(`checks::${kind}::${CHECK_COMMAND[kind]},`), kind);
    assert.match(CHECK_LABEL[kind], /^Check /);
  }
});

test("beside a table the drawer lists that table's lines, and says how much is elsewhere", () => {
  const tables = [{ ...table("Data\\Item\\Item.SData", 2), entry: 4 }, { ...table("Data\\NPC\\NpcQuest.SData", 5), entry: 9 }];
  const found = check({ tables, broken: [link(0), link(1), link(0)] });
  const here = linesIn(found, 1, 4);
  assert.deepEqual([here?.table.title, here?.links.length], ["Data\\Item\\Item.SData", 2]);
  assert.equal(linesIn(found, 1, 5), null, "a table the check found nothing in");
  assert.equal(linesIn(found, 2, 4), null, "another client's table at the same place");
  assert.equal(elsewhere(found, here!.table), "5 more in 1 other table: NpcQuest.SData");
  assert.equal(elsewhere(found, null), "7 in 2 tables: Item.SData, NpcQuest.SData");
  assert.equal(elsewhere(check({ tables: [tables[0]!] }), tables[0]!), null);
  // A long list is cut, and says so with the whole count (which can be more than the check sent).
  const many = Array.from({ length: DRAWER_LINES + 5 }, () => link(0));
  const cut = firstLines(many, 3000);
  assert.equal(cut.shown.length, DRAWER_LINES);
  assert.match(cut.rest ?? "", new RegExp(`^The first ${DRAWER_LINES} of 3,000 are listed here\\.`));
  assert.deepEqual(firstLines(many.slice(0, 3), 3), { shown: many.slice(0, 3), rest: null });
});

test("a row asked for by a field is stood on in that field's column, when the grid shows it", () => {
  const columns = [{ key: "key" }, { key: "Name" }, { key: "level" }, { key: "results" }];
  const display = [0, 3, 2]; // Name is hidden, results moved before level
  assert.equal(fieldColumn(columns, display, "level"), 2);
  assert.equal(fieldColumn(columns, display, "RESULTS"), 1, "names in any case, as the identity field's");
  assert.equal(fieldColumn(columns, display, "name"), 0, "a hidden column: the row's first");
  assert.equal(fieldColumn(columns, display, "nothing"), 0);
  assert.equal(fieldColumn(columns, display, undefined), 0);
});
