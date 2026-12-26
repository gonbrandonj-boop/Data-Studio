// One undo over several tables and files: what the buttons say, and Batch edit in several tables.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import type { TableInfo, TableState } from "../../src/lib/api.ts";
import { alike, anyCaseOf, ready, replaceIn, replaceOp, replaceStart, sameRows, wordsOf, type Part } from "../../src/features/table/batchMany.ts";
import { rolledBack, steppedPages, stillOpen, withSince, type LastChange } from "../../src/features/table/pageAdvice.ts";
import { stepped, steppedWords, stepWords } from "../../src/features/table/undoGroup.ts";

const tables = [{ id: 1, title: "a" }, { id: 2, title: "b" }];
const group = { id: 7, name: "Batch edit", tables, archives: [] };

test("Undo and Redo name the action they take back, and what goes with it", () => {
  assert.equal(stepWords("Undo", null), "Undo (Ctrl+Z)");
  assert.equal(stepWords("Redo", undefined), "Redo (Ctrl+Y)");
  assert.equal(stepWords("Undo", group), "Undo “Batch edit” in 2 tables (Ctrl+Z)");
  assert.equal(stepWords("Redo", { ...group, name: "Rename", tables: tables.slice(1), archives: [3] }), "Redo “Rename” with its files (Ctrl+Y)");
});

test("a stepped action says where it went, and what it left alone in place of its files", () => {
  const files = { ...group, name: "Clone as Blue Blade", archives: [3] };
  assert.equal(steppedWords("Undo", group), "“Batch edit” undone in 2 tables.");
  assert.equal(steppedWords("Redo", files), "“Clone as Blue Blade” redone in 2 tables with its files.");
  assert.equal(steppedWords("Undo", files, "Its new files stay."), "“Clone as Blue Blade” undone in 2 tables. Its new files stay.");
  assert.equal(steppedWords("Undo", { ...files, tables: tables.slice(1) }, "Its new files stay."), "“Clone as Blue Blade” undone. Its new files stay.");
});

test("an undone action is the next Redo, a redone one the next Undo", () => {
  const state: TableState = { dirty: true, canUndo: true, canRedo: true, unsaved: 1, revision: 2, redoGroup: group };
  assert.equal(stepped("Undo", state), group);
  assert.equal(stepped("Redo", state), null);
});

test("Batch edit offers the open tables of the same kind only, and none from a list inside a row", () => {
  const table = (tableId: number, more: Partial<TableInfo> = {}) => ({ tableId, schemaId: "ITEM", editable: true, ...more }) as TableInfo;
  const own = table(1);
  const open = [own, table(2), table(3, { schemaId: "SKIL" }), table(4, { editable: false })];
  assert.deepEqual(alike(open, own, ["items"]).map((t) => t.tableId), [2]);
  assert.deepEqual(alike(open, own, ["items", 3, "drops"]), []);
});

test("Apply waits for every table's preview: one that refuses stops all of them", () => {
  const part = (said: Part["said"]): Part => ({ tableId: 1, rows: [0], revision: 1, said });
  const none = part({ rows: 1, changes: 0, sample: [] }), one = part({ rows: 1, changes: 1, sample: [] });
  assert.equal(ready([none, one]), true);
  assert.equal(ready([none]), false);
  assert.equal(ready([one, part("it is out of range")]), false);
});

test("Apply changes the rows that were shown, or says that they are others now", () => {
  assert.deepEqual(sameRows([3, 1], [3, 1]), [3, 1]);
  // The filter found them by a category that has other items now.
  for (const now of [[3], [3, 2], [], [1, 3]]) assert.throws(() => sameRows([3, 1], now), /other rows/);
});

test("find and replace is an operation of a batch, with any text", () => {
  assert.equal(replaceOp('a"', "=/é"), '/["a\\"","=/é"]');
  assert.deepEqual(wordsOf(replaceOp('a"', "=/é")), ['a"', "=/é"]);
  for (const op of ["=/x", "/x", '/["a"]', "/[1,2]"]) assert.equal(wordsOf(op), null, op);
  // Upper and lower case as one: a third word, and nothing else in its place.
  assert.equal(replaceOp("a", "b", true), '/["a","b","i"]');
  assert.deepEqual(wordsOf(replaceOp("a", "b", true)), ["a", "b"]);
  assert.deepEqual([replaceOp("a", "b"), replaceOp("a", "b", true), "=x", '/["a","b","I"]'].map(anyCaseOf), [false, true, false, false]);
  assert.equal(wordsOf('/["a","b","I"]'), null);
  assert.equal(wordsOf('/["a","b","i","i"]'), null);
});

test("the pages of several tables go back in one call, all or none", () => {
  const text = readFileSync("src/features/table/CodePages.tsx", "utf8");
  // One call for all of them; an Undo also says where each page had come from.
  assert.match(text, /invoke<string \| null>\("table_put_pages", \{ pages, told \}\)/);
  assert.match(text, /lost = await put\(pages, undone \? null : told\);/);
  // The tables closed since are left out before any is changed, and with none left the Undo goes with its button.
  assert.match(text, /const \{ change, closed \} = stillOpen\(last, [^\n]*\);\s+if \(!change\) return keep\(null\);[\s\S]*?await automatic\(/);
  assert.match(text, /\{last && !over && <Button/);
  // Automatic again is every table or none: those that took it get the page they had when another refuses.
  assert.match(text, /if \(refused\) \{[\s\S]*?await put\(took\.was, took\.told\)[\s\S]*?throw new Error\(rolledBack\(refused\.why, /);
});

test("the Undo of a change is kept where the change is made, and its window stays while one runs", () => {
  const text = readFileSync("src/features/table/CodePages.tsx", "utf8");
  assert.match(text, /const keep = \(next: LastChange \| null\) => \{\s+kept = next;\s+setLast\(next\);/);
  assert.equal(text.match(/setLast\(/g)?.length, 1, "nothing changes it without keeping it");
  assert.match(text, /const close = \(\) => \{\s+if \(!busy\) onClose\(\);/);
  // A table closed while the change was made is no part of what can be undone.
  assert.match(text, /c\.why === null && tables\[c\.tableId\] && after\[c\.tableId\] && \(/);
  assert.match(text, /onClose=\{close\}/);
  assert.match(text, /disabled=\{busy\} onClick=\{close\}>Close</);
});

test("a change is undone in the tables of it that are still open, and says how many were closed", () => {
  const last: LastChange = { was: [[1, "a"], [2, "b"], [3, "c"]], told: [["texts", true], ["client", false], ["table", false]], now: [[1, "x"], [2, "x"], [3, "x"]], open: [1, 2, 3], undone: false, auto: true };
  assert.deepEqual(stillOpen(last, () => true), { change: last, closed: 0 });
  assert.deepEqual(stillOpen(last, (id) => id !== 2), { change: { ...last, was: [[1, "a"], [3, "c"]], told: [["texts", true], ["table", false]], now: [[1, "x"], [3, "x"]] }, closed: 1 });
  assert.deepEqual(stillOpen(last, () => false), { change: null, closed: 3 });
  assert.equal(steppedPages(false, 3, 0), "Undone in 3 tables.");
  assert.equal(steppedPages(true, 1, 1), "Changed again in 1 table. 1 table of the change was closed since and is left out.");
  assert.equal(steppedPages(false, 1, 2), "Undone in 1 table. 2 tables of the change were closed since and are left out.");
});

test("an Undo to Automatic that one table refuses still says which choice could not be kept", () => {
  assert.equal(rolledBack("it has unsaved edits", [null, null]), "No table was changed. One cannot go back to Automatic: it has unsaved edits.");
  // The tables show the page they had, and one of those choices is not kept for the next start: said once.
  assert.equal(
    rolledBack("it has unsaved edits", ["The choice for Item.SData could not be kept.", null, "The choice for Item.SData could not be kept."]),
    "No table was changed. One cannot go back to Automatic: it has unsaved edits. The choice for Item.SData could not be kept.",
  );
  const page = readFileSync(new URL("../../src/features/table/CodePages.tsx", import.meta.url), "utf8");
  assert.match(page, /throw new Error\(rolledBack\(refused\.why, \[said\.find\(\(c\) => c\.notKept\)\?\.notKept \?\? null, back\]\)\);/);
  assert.match(page, /const back = took\s+\? await put\(took\.was, took\.told\)\.catch\(/);
});

test("a table of the same texts opened since the change goes back and forth with it", () => {
  const last: LastChange = { was: [[1, "a"], [2, "b"]], told: [["texts", true], ["client", false]], now: [[1, "x"], [2, "x"]], open: [1, 2, 3], undone: false, auto: false };
  // Table 7 was opened after it on the texts of table 2, whose page it took: it gets what table 2 gets.
  const whole = withSince(last, [[7, 2]], () => "x");
  assert.deepEqual(whole, { ...last, was: [[1, "a"], [2, "b"], [7, "b"]], told: [["texts", true], ["client", false], ["client", false]], now: [[1, "x"], [2, "x"], [7, "x"]] });
  // Before a Redo it is one that has the page from before the change.
  assert.deepEqual(withSince({ ...last, undone: true }, [[7, 2]], () => "b").was.length, 3);
  // One given another page since is no part of the change, nor is one closed meanwhile or beside no table of it.
  assert.deepEqual(withSince(last, [[7, 2]], () => "c"), last);
  assert.deepEqual(withSince(last, [[7, 2]], () => undefined), last);
  assert.deepEqual(withSince(last, [[7, 9]], () => "x"), last);
  const text = readFileSync("src/features/table/CodePages.tsx", "utf8");
  // Which those are is asked before any table is changed, and they are kept as part of the change.
  assert.match(text, /invoke<\[number, number\]\[\]>\("table_pages_since", \{ tableIds: change\.was\.map\(\(\[id\]\) => id\), open: change\.open \}\)[\s\S]*?await automatic\(pages/);
  assert.match(text, /keep\(\{ \.\.\.whole, open: Object\.keys\(useApp\.getState\(\)\.tables\)\.map\(Number\), undone: !undone \}\)/);
});

test("a backup put back says when the page chosen for its file may not be kept", () => {
  const text = readFileSync("src/features/table/Backups.tsx", "utf8");
  assert.match(text, /s\.toast\(done\.pageNotKept \? "warn" : "ok", `[^`]*\$\{done\.pageNotKept \? `\. \$\{done\.pageNotKept\}` : ""\}`\)/);
});

test("find and replace starts in the active text column, on the selected rows or on all that are shown", () => {
  const columns = [{ key: "level", kind: "integer" }, { key: "name", kind: "codePage" }, { key: "description", kind: "utf8" }];
  assert.deepEqual(replaceStart(columns, "description", ["wolf", "cub"]), { column: "description", op: '/["wolf",""]' });
  // A number column is not replaced in: the list's first text column instead, and nothing typed without a filter.
  assert.deepEqual(replaceStart(columns, "level", []), { column: "name", op: '/["",""]' });
  assert.deepEqual(replaceStart(columns, undefined, []), { column: "name", op: '/["",""]' });
  assert.equal(replaceStart([{ key: "level", kind: "integer" }], "level", []), null);
  // One row selected is where the cursor is, not a choice of rows; every row selected is the list.
  assert.deepEqual([replaceIn(0, 50), replaceIn(1, 50), replaceIn(2, 50), replaceIn(50, 50)], ["shown", "shown", "selected", "shown"]);
});
