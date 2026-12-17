// Check links: its words and where a click goes.
import assert from "node:assert/strict";
import { test } from "node:test";
import { allThere, byTable, fileSums, linkFocus, linkPlace, linkRest, linkSums, perhapsUsed, type BrokenLink, type LinkCheck, type LinkTable } from "../../src/lib/links.ts";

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
  assert.deepEqual(linkFocus(link(0)), { path: ["quests"], key: "1125", row: 1124 });
  assert.deepEqual(linkFocus(link(0, { key: null })), { path: ["quests"], key: 1124, row: 1124 });
  assert.equal(linkFocus(link(0, { path: ["single"] })), undefined);
});
