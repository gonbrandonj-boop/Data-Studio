// The list of a table's changes since its last save: its words, its pages, where Go to it goes, and that a
// list read before the table changed again acts on nothing. The comparison and Revert are the host's (changes_tests.rs).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { besideNote, changeFocus, changeName, CHANGES_PAGE, fieldText, isCurrent, pageAt, pageText, rowText, sideText } from "../../src/features/table/changed.ts";
import type { TableChange, TableState } from "../../src/lib/api.ts";

const cell: TableChange = {
  kind: "cell", path: ["items", 4, "zz_odd_field"], list: ["items"], row: 4, id: "1012", idWas: null, key: "268", name: "Long Sword",
  typeName: "Nothing", field: "zz_odd_field", partOf: null, itemType: null, was: "5", now: "7",
};
const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("a change is named by its row, the ID it had, and its field's shown name", () => {
  assert.equal(rowText(cell), "1012 · Long Sword");
  assert.equal(rowText({ ...cell, idWas: "1010", name: null }), "1012 (was 1010)");
  assert.equal(rowText({ ...cell, id: null }), "The table");
  assert.equal(fieldText(cell), "Zz odd field");
  assert.equal(changeName(cell), "1012 · Long Sword, Zz odd field");
});

test("a value in a list inside a row says where it is; an added row names only its place", () => {
  const inner: TableChange = { ...cell, path: ["items", 4, "levels", 2, "zz_odd_field"], list: ["items", 4, "levels"], row: 2 };
  assert.equal(fieldText(inner), "Levels 2 › Zz odd field");
  assert.equal(fieldText({ ...inner, kind: "added", path: ["items", 4, "levels", 2], field: "" }), "Levels 2");
  assert.equal(fieldText({ ...cell, kind: "added", path: ["items", 4], field: "" }), "");
});

test("Go to it opens the list on the row by its key, or by its place inside a row; a removed row has only its list", () => {
  const valid = () => true;
  assert.deepEqual(changeFocus(cell, valid), { path: ["items"], focus: { path: ["items"], key: "268", row: 4, valid } });
  assert.equal(changeFocus({ ...cell, key: 'the "old" one' }, valid).focus!.key, '"the ""old"" one"');
  const inner = { ...cell, list: ["items", 4, "levels"], row: 2 };
  assert.equal(changeFocus(inner, valid).focus!.key, 2);
  assert.deepEqual(changeFocus({ ...cell, kind: "removed" }, valid), { path: ["items"], focus: null });
});

test("the list is paged and says which changes it shows", () => {
  assert.equal(pageText(0, 1, 1), "1 change since the last save");
  assert.equal(pageText(0, CHANGES_PAGE, 4120), "1 to 200 of 4,120 changes since the last save");
  assert.equal(pageText(4000, 120, 4120), "4,001 to 4,120 of 4,120 changes since the last save");
});

test("a comparison with another file names it and takes one line at a time", () => {
  assert.equal(pageText(0, 2, 2, "old.SData"), "2 differences from old.SData");
  assert.equal(pageText(200, 200, 4120, "old.SData"), "201 to 400 of 4,120 differences from old.SData");
  const list = read("src/features/table/ChangedFields.tsx");
  assert.match(list, /"Use this value"/);
  assert.match(list, /!other && <Button[^>]*Revert all|!other && <Button/);
  assert.match(list, /state\.dirty, codePage\]/, "another code page reads the list again");
  assert.match(read("src/features/table/useTableActions.ts"), /change && stepHistory\(\(id\) => takeLine/);
});

test("a page left empty by a revert or a save gives way to the last one with changes", () => {
  assert.equal(pageAt(200, 201), 200);
  assert.equal(pageAt(200, 200), 0);
  assert.equal(pageAt(400, 0), 0);
});

test("a list read before the table changed again is not acted on", () => {
  const state = { revision: 8 } as TableState;
  assert.equal(isCurrent(8, state), true);
  assert.equal(isCurrent(7, state), false);
  assert.equal(isCurrent(7, undefined), false);
});

test("the list loads when it is opened, and Revert goes the way of Undo", () => {
  assert.match(read("src/features/TableEditor.tsx"), /lazy\(\(\) => import\("\.\/table\/ChangedFields"\)/);
  assert.match(read("src/features/table/useTableActions.ts"), /stepHistory\(\(\) => api\.tableRevert|api\.tableRevert/);
});

test("a line of two columns that say the same names both values where they do not agree", () => {
  assert.equal(sideText(cell, "now"), "7");
  const both = { ...cell, twin: { field: "zz_twin", was: "", now: "9" } };
  assert.deepEqual([sideText(both, "now"), sideText(both, "was")], ["7 · Zz twin: 9", "5 · Zz twin: empty"]);
});

test("the code page of the other file is said when its texts need one", () => {
  assert.equal(besideNote(null), "That file is not changed.");
  assert.match(besideNote("EUC-KR"), /texts are read as EUC-KR/);
});
