import { test } from "node:test";
import assert from "node:assert/strict";
import type { CellKind, ColumnView } from "../../src/lib/api.ts";
import { cellDisplay, eraseColumns, eraseProblem, isLongText, isRecordText, panelEdit, pasteKind, recordGroups } from "../../src/features/table/record.ts";
import { removeReason } from "../../src/features/table/menu.ts";

const c = (key: string, kind: CellKind): ColumnView => ({ key, step: key, ty: "", kind, editable: true, note: "", fixedLen: null });
test("recordGroups puts each field once, identity first, unnamed record values apart", () => {
  const cols = [c("name", "utf8"), c("key", "integer"), c("level", "integer"), c("record2a", "integer"), c("jobs", "numbers"), c("fixed_record", "list"), c("flag", "bool")];
  assert.deepEqual(recordGroups(cols, "Key"), [
    { name: "Identity", cols: [1] }, { name: "Text", cols: [0] }, { name: "Numbers", cols: [2] }, { name: "Flags", cols: [6] },
    { name: "Number lists", cols: [4] }, { name: "Lists and records", cols: [5] }, { name: "Unnamed record values", cols: [3] },
  ]);
  assert.deepEqual(recordGroups([c("a", "utf8")], null), [{ name: "Text", cols: [0] }]);
});
test("isLongText: over 40 characters or a line break", () => {
  assert.equal(isLongText("short"), false);
  assert.equal(isLongText("x".repeat(40)), false);
  assert.equal(isLongText("x".repeat(41)), true);
  assert.equal(isLongText("a\nb"), true);
});
test("cellDisplay tells absent, empty text, an empty list and zero apart", () => {
  assert.deepEqual(cellDisplay({ text: "0", kind: "integer", absent: true }), { text: "0", tone: "absent" });
  assert.deepEqual(cellDisplay({ text: "0", kind: "integer", absent: false }), { text: "0", tone: "value" });
  assert.deepEqual(cellDisplay({ text: "", kind: "utf8", absent: false }), { text: '""', tone: "emptyText" });
  assert.deepEqual(cellDisplay({ text: "", kind: "numbers", absent: false }), { text: "—", tone: "empty" });
  assert.deepEqual(cellDisplay({ text: "false", kind: "bool", absent: false }), { text: "false", tone: "value" });
});
test("eraseColumns keeps every displayed column but the identity field", () => {
  const cols = ["key", "name", "level"].map((key) => c(key, "integer"));
  assert.deepEqual(eraseColumns([2, 0, 1], cols, ["Key"]), [2, 1]);
  assert.deepEqual(eraseColumns([0, 1], cols, []), [0, 1]);
});
test("eraseColumns keeps every field that identifies the rows: a skill level's id and level", () => {
  const cols = ["id", "level", "name", "power"].map((key) => c(key, "integer"));
  assert.deepEqual(eraseColumns([3, 1, 2, 0], cols, ["id", "level"]), [3, 2]);
  assert.deepEqual(eraseColumns([0, 1], cols, ["id", "level"]), []);
  assert.equal(eraseProblem(cols, ["id", "level"]), null);
  assert.equal(eraseProblem(cols, ["id", "rank"]), "Cannot erase: this list's key column (rank) is not in the schema");
});
test("eraseColumns with only the key shown, or an identity field no column has, erases nothing", () => {
  const cols = ["key", "name"].map((key) => c(key, "integer"));
  assert.deepEqual(eraseColumns([0], cols, ["Key"]), []);
  assert.deepEqual(eraseColumns([0, 1], cols, ["Missing"]), []);
  assert.equal(eraseProblem(cols, ["Missing"]), "Cannot erase: this list's key column (Missing) is not in the schema");
  assert.equal(eraseProblem(cols, ["KEY"]), null);
  assert.equal(eraseProblem(cols, []), null);
});
test("removeReason is the one text for why rows cannot be removed", () => {
  assert.equal(removeReason(false, "position", "why"), "This list has a fixed length");
  assert.equal(removeReason(true, "position", "why"), "why");
  assert.equal(removeReason(true, null, null), "Select rows, not columns");
});
test("record text starts with a line of this list's column keys", () => {
  const keys = ["key", "name", "level"];
  assert.equal(isRecordText("key\tname\r\n1\tA", keys), true);
  assert.equal(isRecordText("name\tlevel\n", keys), true);
  assert.equal(isRecordText("Name\t Level \n1\t2", keys), true);
  assert.equal(isRecordText("1\tA\r\n2\tB", keys), false);
  assert.equal(isRecordText("name", keys), false);
  assert.equal(isRecordText("name\tnope\n1\t2", keys), false);
  assert.equal(isRecordText("name\t\n1\t2", keys), false);
  assert.equal(isRecordText("", keys), false);
  assert.equal(isRecordText("name\n1", ["name"]), true);
});
test("JSON records are records when they name a column of this list", () => {
  const keys = ["key", "name", "level"];
  assert.equal(isRecordText('[\r\n  {"key": 1, "name": "A"}\r\n]', keys), true);
  assert.equal(isRecordText(' {"Name": "A"}', keys), true, "one object is one record; the case of a name aside");
  // A name the list lacks beside one it has: still records, so that the paste refuses it by name.
  assert.equal(isRecordText('[{"name": "A", "nope": 1}]', keys), true);
  // No name of this list, not objects, or not JSON at all: text for the cells, as before.
  assert.equal(isRecordText('[{"nope": 1}]', keys), false);
  assert.equal(isRecordText("[1, 2]", keys), false);
  assert.equal(isRecordText("[]", keys), false);
  assert.equal(isRecordText('[{"name": "A"', keys), false);
  assert.equal(isRecordText("[name]", keys), false);
  assert.equal(pasteKind('[{"name": "A"}]', keys, "rows", false), "over");
  assert.equal(pasteKind('[{"name": "A"}]', keys, "cells", true), "new");
  assert.equal(pasteKind('[{"name": "A"}]', keys, "cells", false), "needRows");
  assert.equal(pasteKind("[1, 2]", keys, "cells", false), "block");
});
test("pasteKind sends records over whole rows only", () => {
  const rec = "key\tname\n1\tA", keys = ["key", "name"];
  assert.equal(pasteKind(rec, keys, "rows", false), "over");
  assert.equal(pasteKind(rec, keys, "all", false), "needRows");
  assert.equal(pasteKind(rec, keys, "cells", false), "needRows");
  assert.equal(pasteKind(rec, keys, null, false), "needRows");
  assert.equal(pasteKind(rec, keys, "cells", true), "new");
  assert.equal(pasteKind("1\tA", keys, "rows", false), "block");
  // Ctrl+Shift+V asks for new rows: text that is not records is refused, never pasted over the selected cells.
  assert.equal(pasteKind("1\tA", keys, "cells", true), "notRecords");
});
test("erase refuses while the view's protected fields are not known (loading, or not a list)", () => {
  const cols = ["key", "name"].map((key) => c(key, "integer"));
  assert.match(eraseProblem(cols, null) ?? "", /not a loaded list/);
  assert.deepEqual(eraseColumns([0, 1], cols, null), []);
  assert.equal(eraseProblem(cols, []), null);
});
test("an open record-panel editor stays with its row: another selected row (or none) shows the edited row, never the editor there", () => {
  const edit = ["items", 4, "name"];
  assert.equal(panelEdit(null, null), "none");
  assert.equal(panelEdit(["items", 4, "name"], null), "none");
  assert.equal(panelEdit(["items", 4, "name"], edit), "here");
  assert.equal(panelEdit(["items", 5, "name"], edit), "close"); // another row selected
  assert.equal(panelEdit(null, edit), "close"); // the selection was cleared (the row left the filter)
  assert.equal(panelEdit(["other", 4, "name"], edit), "close"); // the same index in another list
});
