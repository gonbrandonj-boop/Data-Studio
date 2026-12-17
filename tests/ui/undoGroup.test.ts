// One undo over several tables and files: what the buttons say, and Batch edit in several tables.
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import type { TableInfo, TableState } from "../../src/lib/api.ts";
import { alike, ready, replaceOp, sameRows, wordsOf, type Part } from "../../src/features/table/batchMany.ts";
import { stepped, stepWords } from "../../src/features/table/undoGroup.ts";

const tables = [{ id: 1, title: "a" }, { id: 2, title: "b" }];
const group = { id: 7, name: "Batch edit", tables, archives: [] };

test("Undo and Redo name the action they take back, and what goes with it", () => {
  assert.equal(stepWords("Undo", null), "Undo (Ctrl+Z)");
  assert.equal(stepWords("Redo", undefined), "Redo (Ctrl+Y)");
  assert.equal(stepWords("Undo", group), "Undo “Batch edit” in 2 tables (Ctrl+Z)");
  assert.equal(stepWords("Redo", { ...group, name: "Rename", tables: tables.slice(1), archives: [3] }), "Redo “Rename” with its files (Ctrl+Y)");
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
});

test("the pages of several tables go back in one call, all or none", () => {
  const text = readFileSync("src/features/table/CodePages.tsx", "utf8");
  assert.match(text, /invoke\("table_put_pages", \{ pages \}\)/);
});
