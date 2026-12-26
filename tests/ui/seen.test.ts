// A typed value goes only into the row it was typed for: what the page saw travels with the write, Rust checks it under
// the lock it writes under, and a refusal keeps the typed text. The check itself is tested in Rust
// (src-tauri/src/commands/tables_seen_tests.rs); here, what the page sends and what it does with a refusal.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { ROWS_MOVED, VALUE_CHANGED, VALUE_NOW_OTHER, againText, mustSee, oldestRead, seenAgain, seenAt, seenOfRow, stampRows, staleText, staleWrite } from "../../src/features/table/seen.ts";
import { rowsMoved } from "../../src/features/table/autoSave.ts";

const read = (path: string) => readFileSync(path, "utf8");

test("the count of rows cannot tell a row from another one at its place: as many rows are there again", () => {
  // Sword, Axe, Bow; the Sword leaves and a Mace is added: three rows, and the Axe where the Sword was.
  assert.equal(rowsMoved(3, 3, "70"), null, "the page's count lets the write through");
  // What the page saw says so: the rows' count moved with the removal.
  const before = seenAt({ tableRevision: 4, shape: 0 }, "11");
  const now = { revision: 6, shape: 6 };
  assert.notEqual(before.shape, now.shape);
});

test("what the page saw is a view's counts, with the text of the value an editor opens on", () => {
  assert.deepEqual(seenAt({ tableRevision: 4, shape: 2 }, "11"), { revision: 4, shape: 2, old: "11" });
  assert.deepEqual(seenAt({ tableRevision: 4, shape: 2 }), { revision: 4, shape: 2 }, "a pick or a form's draft names the row only");
  assert.deepEqual(seenAt({ revision: 9, shape: 3 }), { revision: 9, shape: 3 }, "a table's state has the same counts");
  assert.deepEqual(seenAt({ tableRevision: 4, shape: 2 }, ""), { revision: 4, shape: 2, old: "" }, "an empty value is a value");
});

test("each row says which read of the table it is of, and a row kept from an older read is seen again", () => {
  const sword = { index: 0 }, axe = { index: 1 };
  assert.equal(seenOfRow(sword), undefined, "a row no read was noted for says nothing, and its writer must");
  stampRows([sword, axe], { tableRevision: 1, shape: 0 });
  assert.deepEqual(seenOfRow(axe, "12"), { revision: 1, shape: 0, old: "12" });
  // The page is read again after a change; the grid keeps the row object whose values are the same.
  stampRows([axe], { tableRevision: 5, shape: 3 });
  assert.deepEqual(seenOfRow(axe), { revision: 5, shape: 3 });
  assert.deepEqual(seenOfRow(sword), { revision: 1, shape: 0 }, "a row of a page not read again keeps its older read");
});

test("Rust's two refusals are told apart from any other error, and their toast carries the typed text", () => {
  assert.equal(staleWrite({ code: ROWS_MOVED, message: "x" }), "rows");
  assert.equal(staleWrite({ code: VALUE_CHANGED, message: "x" }), "value");
  for (const other of [{ code: "conflict", message: "x" }, { code: "invalid_data", message: "x" }, new Error("x"), null, "rows_moved"]) assert.equal(staleWrite(other), null);
  const long = "line one\nline two ".repeat(40);
  for (const why of ["rows", "value"] as const) {
    const said = staleText(why, long);
    assert.ok(said.endsWith(`Your text: «${long}»`), "in full: the toast is its only copy");
    assert.match(said, /^Not applied: .*Nothing was changed\./s);
  }
  const rust = read("src-tauri/src/commands/tables.rs");
  assert.match(rust, new RegExp(`ROWS_MOVED: &str = "${ROWS_MOVED}"`));
  assert.match(rust, new RegExp(`VALUE_CHANGED: &str = "${VALUE_CHANGED}"`));
});

test("a typed write cannot be sent without what the page saw", () => {
  const rust = read("src-tauri/src/commands/tables.rs");
  const command = rust.slice(rust.indexOf("pub async fn table_set("), rust.indexOf("/// [`table_set`] on the app state."));
  assert.match(command, /\n    seen: Seen,\n/, "not optional: a call without it does not run");
  const set = rust.slice(rust.indexOf("pub(crate) fn set("), rust.indexOf("/// Points a reference column"));
  assert.match(set, /guarded_edit\(state, table_id, Change::Set \{ path, text \}, impact, \|doc\| \{\s+still\(doc, path, seen\)\?;\s+doc\.session\.set\(path, text\)\?;/, "checked under the lock the write is made under");
  assert.match(read("src/lib/api.ts"), /tableSet: \(tableId: number, path: Step\[\], text: string, seen: Seen, impact\?: string\) => invoke<TableState>\("table_set", \{ tableId, path, text, impact, seen \}\)/);
});

test("the grid, the record panel, the pickers and the form each send what they saw of the row", () => {
  const typed = read("src/features/table/useCellEdit.ts");
  const write = typed.slice(typed.indexOf("export const typedSet"), typed.indexOf("/** A text field has focus"));
  assert.match(write, /return await \(write \? write\(at\) : api\.tableSet\(tableId, e\.path, text, at\)\);/);
  // The text stays in a toast and no editor comes back at that place, unless the caller says it brings its own back.
  assert.match(write, /const why = staleWrite\(refused\);\s+if \(!why\) throw refused;\s+(?:\/\/[^\n]*\n\s+){2}const back = seen\?\.\(-1, why\) === true;[^\n]*\n(?:[^\n]*\n){2}\s+throw back \? Object\.assign\(new Error\(VALUE_NOW_OTHER\), \{ saidByCaller: true \}\) : Object\.assign\(new Error\(staleText\(why, text\)\), \{ sticky: true \}\);/);
  assert.equal(typed.match(/seen: seenOfRow\(r, cell\.text\)/g)?.length, 2, "an editor and a yes/no flip, of the row as read");
  const panel = read("src/features/table/RecordPanel.tsx");
  assert.equal(panel.match(/seen: seenOfRow\(row, cell\.text\)/g)?.length, 2);
  assert.match(read("src/features/table/IconPicker.tsx"), /seen: seenOfRow\(row\) \}/);
  assert.match(read("src/features/table/usePick.ts"), /seen: seenOfRow\(open\.row\)/);
  assert.match(read("src/features/table/RefPicker.tsx"), /seen: p\.seen \}, h\.name, undefined, \(at\) => api\.tableSetRef\(tableId, rowPath, column\.key, Number\(to\), at\)/);
  assert.match(read("src/features/record/RecordEditor.tsx"), /seen: sight\.current \?\? seenAt\(rec\.head\) \};[\s\S]{0,200}\(seen\) => api\.tableSetFields\(tableId, rowPath, edits, seen\)/);
  assert.match(read("src/features/table/useGrid.ts"), /pages\.current\.set\(page, shown\);[\s\S]{0,200}stampRows\(shown, raw\);/, "every page read notes its rows, kept ones too");
});

test("an editor that comes back after another refusal is of the row as it is read now", () => {
  assert.match(read("src/features/table/useCellEdit.ts"), /a\.setEditing\(\{ \.\.\.e, text, seen: seenOfRow\(r!, e\.base\) \?\? e\.seen, replaceWith: undefined \}\);/);
  assert.match(read("src/features/table/RecordPanel.tsx"), /setEdit\(\{ \.\.\.e, text, row: r, seen: seenOfRow\(r, e\.base\) \?\? e\.seen \}\);/);
});

test("an act on many rows cannot be sent without the read its rows were named on", () => {
  const rust = read("src-tauri/src/commands/tables.rs");
  const command = (name: string) => {
    const from = rust.indexOf(`pub async fn ${name}(`);
    assert.notEqual(from, -1, name);
    return rust.slice(from, rust.indexOf("\n}\n", from));
  };
  // Only the table's own page sends these: a call without the read does not run.
  for (const name of ["table_paste", "table_paste_records", "table_clear", "table_batch", "table_create_row"]) assert.match(command(name), /\n    seen: Seen,\n/, name);
  // The map's panel sends these too, for rows it names by its own means.
  for (const name of ["table_insert_row", "table_remove_rows", "table_rows"]) assert.match(command(name), /\n    seen: Option<Seen>,\n/, name);
  // Under the lock of the write, by how the rows are named.
  const body = (name: string) => {
    const from = rust.indexOf(`pub(crate) fn ${name}(`);
    return rust.slice(from, rust.indexOf("\n}\n", from));
  };
  for (const name of ["paste_labelled", "clear_labelled", "paste_records_labelled"]) assert.match(body(name), /plain: plain\(filter, sort\),\s+\};\s+with_edit\(state, table_id, \|doc\| \{\s+rows_still\(doc, seen, named\)\?;/, name);
  assert.match(body("remove_rows_asked"), /guarded_edit\(\s+state,\s+table_id,\s+Change::Remove \{ list, rows \},\s+impact,\s+\|doc\| \{\s+rows_still\(doc, seen, Named::Rows\)\?;/, "remove_rows_asked");
  for (const name of ["batch", "insert_like_seen", "insert_chosen"]) assert.match(body(name), /with_edit\(state, table_id, \|doc\| \{\s+rows_still\(doc, seen, Named::Rows\)\?;/, name);
  // Create new, and the look at the row before it: both check the read first, by the door of an edit.
  assert.match(command("table_create_row"), /super::new_row_check::create\(state, table_id, &form, &seen\)/);
  const looks = read("src-tauri/src/commands/new_row_check.rs");
  assert.equal(looks.match(/with_edit\(state, table_id, \|doc\| \{\s+\/\/[^\n]*\n\s+rows_still\(doc, Some\(seen\), Named::Rows\)\?;/g)?.length, 2);
  assert.ok(!looks.includes("with_doc("));
});

test("paste, clear, batch, new rows and removal send the read the grid's rows are of", () => {
  assert.throws(() => mustSee(undefined), /still being read: nothing was changed/);
  const at = { revision: 4, shape: 2 };
  assert.equal(mustSee(at), at);
  const grid = read("src/features/table/useGrid.ts");
  assert.match(grid, /stampRows\(shown, raw\);\s+reads\.current\.set\(page, seenAt\(raw\)\);/, "each page held says which read it is of");
  assert.match(grid, /const seen = \(\) => oldestRead\(reads\.current\.values\(\)\);/, "the oldest: a block can reach over a page not read again yet");
  assert.match(grid, /lastNames\.current = undefined;\s+reads\.current = new Map\(\);/, "another list or filter: no read of it yet");
  assert.match(grid, /named\.current\.delete\(p\), reads\.current\.delete\(p\)\);/, "a page dropped takes its read with it");
  assert.equal(oldestRead([]), undefined);
  assert.deepEqual(oldestRead([{ revision: 7, shape: 7 }, { revision: 5, shape: 2 }, { revision: 6, shape: 6 }]), { revision: 5, shape: 2 });
  const clip = read("src/features/table/useClipboard.ts");
  assert.match(clip, /api\.tablePaste\(info\.tableId, a\.path, a\.filter, a\.sortKeys, block, text, a\.display, mustSee\(at\), names\)/);
  assert.match(clip, /api\.tablePasteRecords\(info\.tableId, a\.path, a\.filter, a\.sortKeys, text, target, mustSee\(at\), names\)/);
  assert.equal(read("src/features/table/useCellEdit.ts").match(/api\.tableClear\([^\n]*mustSee\(at\), names\)/g)?.length, 2, "Delete and Shift+Delete");
  const acts = read("src/features/table/useTableActions.ts");
  assert.match(acts, /const rows = await rowIndexes\(undefined, seen\);\s+const r = await api\.tableRemoveRows\(tableId, path, rows, seen, impact\)/, "named and removed on one read");
  assert.match(acts, /\(await rowIndexes\(undefined, seen\)\)\[0\] : undefined;\s+const r = await api\.tableInsertRow\(tableId, path, at, source \?\? null, undefined, like, key, seen\)/);
  assert.match(acts, /api\.tableCreateRow\(tableId, path, form, mustSee\(read\)\)/);
  // The form's row to copy was chosen on the table as the form opened, not as Create is pressed.
  assert.match(acts, /const createRow = \(form: NewRowForm, read = a\.seen\(\)\) => \{/);
  assert.match(read("src/features/table/NewThing.tsx"), /const \[read\] = useState\(\(\) => seen\(\)\);[\s\S]*api\.tableNewRowCheck\(tableId, path, form, read\)[\s\S]*onCreate\(form, read\);/);
  // A cut copies first, which can take a while: it clears on the read it copied from.
  assert.match(clip, /const names = a\.names\(\), at = a\.seen\(\);[^\n]*\n\s+try \{[\s\S]{0,400}if \(cut\) a\.clear\(names, at\);/);
  assert.match(read("src/features/table/useCellEdit.ts"), /const clear = \(names = a\.names\(\), at = a\.seen\(\)\) => \{/);
  // Material names in descriptions: rows by their places too.
  const names = read("src-tauri/src/commands/name_text.rs");
  assert.match(names, /pattern: String,\s+seen: Seen,\s+\) -> CommandResult<EditResult>/);
  assert.match(names, /rows_still\(doc, Some\(&seen\), Named::Rows\)\?;\s+let value = doc\.session\.name_in_text\(/);
  assert.match(read("src/features/table/NameInText.tsx"), /const at = mustSee\(seen\(\)\);\s+const r = await nameApi\.write\(tableId, path, sameRows\(shown\?\.rows \?\? \[\], await rowIndexes\(at\)\), pattern, at\);/);
  assert.match(read("src/features/table/BatchDialog.tsx"), /const at = mustSee\(seen\(\)\);\s+const r = await api\.tableBatch\(tableId, path, sameRows\(plan\?\.rows \?\? \[\], await rowIndexes\(by, at\)\), column, op, at\);/);
  // The selected rows and every row shown are named by one call, with the read and the names it was given.
  const rows = read("src/features/table/useRowIndexes.ts");
  assert.match(rows, /api\.tableRows\(tableId, path, filter, sort, spans, at, by\)/);
  assert.match(rows, /resolve\(spansOf\(sel, bounds\), at, by\)/);
  assert.match(rows, /resolve\(\[\{ top: 0, rows: bounds\.rows \}\], at, by\)/);
});

test("the record form's own change to a list inside the row is not taken for a change made elsewhere", () => {
  const form = read("src/features/record/RecordEditor.tsx");
  // The read the form's writes name: the row's, then the table right after each list change of its own.
  assert.match(form, /useLayoutEffect\(\(\) => void \(sight\.current = rec \? seenAt\(rec\.head\) : undefined\), \[rec\]\);/);
  assert.match(form, /const sawOwn = \(done: \{ state: TableState \}\) => \(\(sight\.current = seenAt\(done\.state\)\), done\.state\);/);
  assert.equal(form.match(/sawOwn\(await api\.table(InsertRow|RemoveRows)\([^;]*sight\.current\)\)/g)?.length, 3, "the shop slot, a list's new row and a list's removed row");
  assert.match(form, /seen: sight\.current \?\? seenAt\(rec\.head\) \};/, "Apply after one says the same read");
  assert.doesNotMatch(form, /rec \? seenAt\(rec\.head\) : undefined\)\)\.state/, "no list change is sent on the row's first read alone");
  // A table's counts after a change stand for the read: the rows moved last at that very change.
  assert.deepEqual(seenAt({ revision: 9, shape: 9 }), { revision: 9, shape: 9 });
});

test("after a value was changed elsewhere, the editor comes back over the value as it is now, only on the same row", () => {
  // The editor opened on Model = 3 of the row at place 5 of `items`; meanwhile it became 9.
  const opened = seenAt({ tableRevision: 4, shape: 2 }, "3");
  const path = ["items", 5, "model"];
  const read = (shape: number, index = 5) => ({
    tableRevision: 6,
    shape,
    columns: [{ step: "key" }, { step: "model" }, { step: null }],
    rows: [{ index, cells: [{ text: "257" }, { text: "9" }, { text: "" }] }],
  });
  assert.deepEqual(seenAgain(opened, path, read(2)), { seen: { revision: 6, shape: 2, old: "9" }, text: "9" }, "the next commit is checked against 9");
  assert.equal(seenAgain(opened, path, read(3)), null, "a row was added or removed since: the place may hold another row");
  assert.equal(seenAgain(opened, path, read(2, 6)), null, "the read is of another place");
  assert.equal(seenAgain(opened, path, { ...read(2), rows: [] }), null, "the row is gone");
  assert.equal(seenAgain(opened, ["items", 5, "price"], read(2)), null, "no such column in the read");
  assert.equal(seenAgain(undefined, path, read(2)), null, "an editor that noted no read of its row gets none back");
  assert.equal(seenAgain(opened, ["items", "first", "model"], read(2)), null, "a place that is not a row number");
  assert.equal(seenAgain(opened, ["model"], read(2)), null);
  assert.match(againText("9"), /^Not applied yet: .*now «9».*Enter puts it over «9», Escape leaves «9»/);
  assert.doesNotMatch(VALUE_NOW_OTHER, /Your text/, "never shown with the text: its writer says what happened");
});

test("the grid's editor is the one that comes back; every other writer keeps the typed text in a toast that stays", () => {
  const cell = read("src/features/table/useCellEdit.ts");
  assert.match(cell, /const back = seen\?\.\(-1, why\) === true;/);
  assert.match(cell, /throw back \? Object\.assign\(new Error\(VALUE_NOW_OTHER\), \{ saidByCaller: true \}\) : Object\.assign\(new Error\(staleText\(why, text\)\), \{ sticky: true \}\);/);
  assert.match(cell, /if \(valueChanged\) return valueAgain\(e, text, done\.closing\);/);
  // Read again at its own place, unfiltered and unsorted, and never reopened without that read or over another field.
  assert.match(cell, /api\.tableView\(info\.tableId, e\.path\.slice\(0, -2\), place, 1, "", \[\]\)/);
  assert.match(cell, /if \(!fresh \|\| afterRefusal\(shown, fieldInUse\(\), closing\) === "toast"\) return toast\("error", staleText\("value", text\), true\);/);
  assert.match(read("src/features/table/useChange.ts"), /if \(!told\?\.saidByCaller && !askInstead\(e, tableId\)\) toast\("error", errorMessage\(e\), !!told\?\.sticky\);/, "one message, and it is the writer's");
  assert.match(cell, /a\.setEditing\(\{ \.\.\.e, text, base: fresh\.text, seen: fresh\.seen, replaceWith: undefined \}\);/);
  // The record panel's callback answers nothing, so its refusal still carries the text.
  assert.match(read("src/features/table/RecordPanel.tsx"), /typedSet\(info\.tableId, e, text, \(n\) => void \(now = n\)\)/);
});
