import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { groupOf, menuFor, type MenuContext } from "../../src/features/table/menu.ts";

const base: MenuContext = {
  editable: true, readOnlyReason: "", growable: true, identity: "uniqueKey", identityReason: "Rows are identified by key.",
  cellEditable: true, drill: false, pinned: false, sorted: false, canRemove: true, removeReason: "", oneRow: true, record: true, pick: null, model: false,
};
const actions = (m: ReturnType<typeof menuFor>) => m.items.map((i) => i.action);
test("a cell menu offers editing and the clipboard", () => {
  assert.deepEqual(actions(menuFor("cell", base)), ["edit", "copy", "cut", "paste", "clear", "copyRecords", "copyRecordsJson", "inspect"]);
  assert.deepEqual(actions(menuFor("cell", { ...base, drill: true })), ["open", "copy", "cut", "paste", "clear", "copyRecords", "copyRecordsJson", "inspect"]);
  // No record panel (the map inspector's embedded table): no Inspect, and nothing to explain.
  assert.deepEqual(actions(menuFor("cell", { ...base, editor: true })).slice(0, 2), ["editor", "edit"]);
  assert.equal(actions(menuFor("row", { ...base, editor: true, editable: false, readOnlyReason: "x" }))[0], "editor");
  assert.equal(actions(menuFor("range", { ...base, editor: true, oneRow: true }))[0], "editor");
  assert.ok(!actions(menuFor("range", { ...base, editor: true, oneRow: false })).includes("editor"));
  const embedded = menuFor("cell", { ...base, record: false });
  assert.deepEqual(actions(embedded), ["edit", "copy", "cut", "paste", "clear", "copyRecords", "copyRecordsJson"]);
  assert.deepEqual(embedded.absent, []);
});
test("a menu's actions stand in kinds: a line is drawn where the kind changes, and Alt+. opens the row's menu", () => {
  const kinds = (m: ReturnType<typeof menuFor>) => m.items.map((i) => groupOf(i.action));
  assert.deepEqual(kinds(menuFor("cell", base)), [1, 2, 2, 2, 2, 2, 2, 1]);
  assert.deepEqual(kinds(menuFor("column", base)), [6, 6, 6, 7, 7, 7, 7]);
  const row = menuFor("row", { ...base, editor: true, model: true, uses: true, create: true });
  assert.deepEqual(row.items.map((i) => `${groupOf(i.action)} ${i.action}`), [
    "1 editor", "2 selectRow", "2 copyRecords", "2 copyRecordsJson", "2 pasteRecords", "2 pasteNew", "3 insertAbove", "3 insertBelow", "3 duplicate", "3 clone", "3 keepTemplate", "3 deleteRows", "3 erase", "1 inspect", "1 uses", "1 model",
  ]);
  const menu = readFileSync("src/features/table/ContextMenu.tsx", "utf8");
  assert.match(menu, /className="studio-pop fixed z-50 /, "the shared menu plane");
  assert.match(menu, /n > 0 && i\.group !== undefined && i\.group !== items\[n - 1\]\?\.group && "menu-divided"/);
  assert.match(readFileSync("src/features/table/useMenuActions.ts", "utf8"), /items: items\.map\(\(i\) => \(\{ \.\.\.i, group: groupOf\(i\.action\) \}\)\)/);
});

test("a position-numbered list has no insert above or below, and says why", () => {
  const m = menuFor("row", { ...base, identity: "position", identityReason: "Rows are numbered by position: new rows go at the end and only rows at the end can be removed." });
  assert.deepEqual(actions(m), ["selectRow", "copyRecords", "copyRecordsJson", "pasteRecords", "pasteNew", "duplicate", "deleteRows", "erase", "inspect"]);
  assert.deepEqual(m.absent.map((a) => a.label), ["Insert above", "Insert below"]);
  assert.match(m.absent[0]!.reason, /numbered by position/);
});
test("a locked list keeps selecting, copying and erasing rows (values change; rows are never added or removed)", () => {
  assert.deepEqual(actions(menuFor("row", { ...base, identity: "locked", identityReason: "never added" })), ["selectRow", "copyRecords", "copyRecordsJson", "pasteRecords", "erase", "inspect"]);
});
test("a list that is only shown gives its reason for every row action, not a fixed length", () => {
  const m = menuFor("row", { ...base, identity: "shownOnly", identityReason: "Shown only: x.", growable: false });
  assert.deepEqual(m.absent.map((a) => a.label), ["Paste as new rows", "Insert above", "Insert below", "Duplicate row", "Delete rows"]);
  assert.ok(m.absent.every((a) => a.reason === "Shown only: x."));
  assert.deepEqual(menuFor("row", { ...base, identity: "free" }).absent, []);
});
test("a read-only table keeps only copying, with the reason", () => {
  const m = menuFor("range", { ...base, editable: false, readOnlyReason: "read-only: rules not ported" });
  assert.deepEqual(actions(m), ["copy", "copyRecords", "copyRecordsJson"]);
  assert.ok(m.absent.length > 0 && m.absent.every((a) => a.reason === "read-only: rules not ported"));
});
test("a column menu sorts, filters, hides, pins and fits", () => {
  assert.deepEqual(actions(menuFor("column", { ...base, sorted: true, pinned: true })), ["sortAsc", "sortDesc", "clearSort", "filter", "hide", "unpin", "fit", "fitAll"]);
  assert.deepEqual(actions(menuFor("column", base)), ["sortAsc", "sortDesc", "filter", "hide", "pin", "fit", "fitAll"]);
});
test("fixed-length lists, uneditable cells and several rows each give their own reason", () => {
  const fixed = menuFor("row", { ...base, growable: false, canRemove: false, removeReason: "This list has a fixed length" });
  assert.deepEqual(fixed.absent.map((a) => a.label), ["Paste as new rows", "Insert above", "Insert below", "Duplicate row", "Delete rows"]);
  assert.ok(fixed.absent.every((a) => a.reason === "This list has a fixed length"));
  assert.equal(menuFor("cell", { ...base, cellEditable: false }).absent[0]?.reason, "This column cannot be edited here");
  assert.equal(menuFor("row", { ...base, oneRow: false }).absent[0]?.reason, "Duplicate needs one selected row");
});
test("Erase rows follows Delete rows, and a read-only table lists it as absent", () => {
  assert.deepEqual(actions(menuFor("row", base)), ["selectRow", "copyRecords", "copyRecordsJson", "pasteRecords", "pasteNew", "insertAbove", "insertBelow", "duplicate", "deleteRows", "erase", "inspect"]);
  assert.deepEqual(actions(menuFor("range", base)), ["copy", "cut", "paste", "clear", "copyRecords", "copyRecordsJson", "batch", "deleteRows", "erase"]);
  const row = menuFor("row", base).items;
  assert.deepEqual(row.filter((i) => ["insertBelow", "deleteRows", "erase"].includes(i.action)).map((i) => i.shortcut), ["Insert", "Delete", "Shift+Delete"]);
  const ro = menuFor("range", { ...base, editable: false, readOnlyReason: "ro" });
  assert.ok(ro.absent.some((a) => a.label === "Erase rows"));
  // Clear shows Backspace, which always clears (Delete deletes rows in a rows selection).
  assert.equal(menuFor("range", base).items.find((i) => i.action === "clear")?.shortcut, "Backspace");
});

test("a cell menu offers Pick icon or Pick by name only where the column has a picker", () => {
  const pick = menuFor("cell", { ...base, pick: "icon" }).items.find((i) => i.action === "pick");
  assert.deepEqual(pick, { action: "pick", label: "Pick icon…", shortcut: "F4" });
  assert.equal(menuFor("cell", { ...base, pick: "ref" }).items.find((i) => i.action === "pick")?.label, "Pick by name…");
  assert.ok(!actions(menuFor("cell", base)).includes("pick"));
  // Read-only and a column that cannot be edited: absent, with the reason.
  assert.equal(menuFor("cell", { ...base, pick: "icon", editable: false, readOnlyReason: "locked" }).absent.find((a) => a.label === "Pick icon…")?.reason, "locked");
  assert.equal(menuFor("cell", { ...base, pick: "icon", cellEditable: false }).absent.find((a) => a.label === "Pick icon…")?.reason, "This column cannot be edited here");
  assert.ok(actions(menuFor("cell", { ...base, pick: "icon", cellEditable: false, drill: true })).includes("pick")); // a skill group's levels cell
});

test("the row and cell menus offer Open model after Inspect only where the table has item models", () => {
  const on = { ...base, model: true };
  assert.deepEqual(actions(menuFor("row", on)).slice(-2), ["inspect", "model"]);
  assert.deepEqual(actions(menuFor("cell", on)).slice(-2), ["inspect", "model"]);
  assert.deepEqual(menuFor("row", on).items.at(-1), { action: "model", label: "Open model", shortcut: "F6" });
  assert.equal(actions(menuFor("row", base)).at(-1), "inspect");
  assert.equal(actions(menuFor("cell", base)).at(-1), "inspect");
});

test("items go into a category from one row on, also in a file that cannot be changed; other rows never", () => {
  for (const target of ["cell", "row", "range"] as const) {
    assert.ok(actions(menuFor(target, { ...base, editable: false, readOnlyReason: "ro", items: 1 })).includes("category"), target);
    assert.ok(!actions(menuFor(target, base)).includes("category"), target);
    assert.match(menuFor(target, { ...base, items: 2001 }).absent.find((a) => a.label === "Add to category…")!.reason, /2000 items at most/);
  }
});

test("items offer Compare with two to seven rows selected (one and six others), and say why not otherwise; other rows never", () => {
  const ro = { ...base, editable: false, readOnlyReason: "ro" };
  for (const target of ["cell", "row", "range"] as const) {
    assert.ok(actions(menuFor(target, { ...ro, items: 2 })).includes("compare"), `${target}: also in a file that cannot be changed`);
    assert.ok(actions(menuFor(target, { ...ro, items: 7 })).includes("compare"), "the one the others are compared with, and six others");
    const why = (items: number) => menuFor(target, { ...base, items }).absent.find((a) => a.label === "Compare items…")?.reason;
    assert.match(why(1)!, /two or more/);
    assert.match(why(8)!, /7 items at most: the one the others are compared with, and 6 others/);
    assert.ok(![...menuFor(target, base).items, ...menuFor(target, base).absent].some((i) => i.label === "Compare items…"));
  }
});
test("items with an enchant material offer its name in their descriptions, for one row too; a file that cannot be changed says why not", () => {
  for (const target of ["cell", "row", "range"] as const) {
    const on = actions(menuFor(target, { ...base, items: 2, materials: true }));
    assert.equal(on[on.indexOf("compare") + 1], "materials", target);
    assert.ok(actions(menuFor(target, { ...base, items: 1, materials: true })).includes("materials"));
    assert.ok(!actions(menuFor(target, { ...base, items: 2 })).includes("materials"));
    assert.equal(menuFor(target, { ...base, editable: false, readOnlyReason: "ro", materials: true }).absent.find((a) => a.label.startsWith("Enchant"))?.reason, "ro");
  }
});

test("any other list of records offers Compare for its rows, named as what they are; never a category", () => {
  for (const target of ["cell", "row", "range"] as const) {
    const menu = menuFor(target, { ...base, editable: false, readOnlyReason: "ro", rows: 3, rowsNoun: "monsters" });
    assert.deepEqual(menu.items.find((i) => i.action === "compare"), { action: "compare", label: "Compare monsters…" }, target);
    assert.ok(!actions(menu).includes("category"), "a category holds items");
    const why = (rows: number) => menuFor(target, { ...base, rows, rowsNoun: "monsters" }).absent.find((a) => a.label === "Compare monsters…")?.reason;
    assert.match(why(1)!, /two or more/);
    assert.match(why(8)!, /7 monsters at most: the one the others are compared with, and 6 others/);
    assert.equal(menuFor(target, { ...base, rows: 2 }).items.find((i) => i.action === "compare")?.label, "Compare rows…");
  }
});

test("Clone and Keep as a template are offered for one row of a list with a Create new form, and nowhere else", () => {
  const base: MenuContext = { editable: true, readOnlyReason: "", growable: true, identity: null, identityReason: null, cellEditable: true, drill: false, pinned: false, sorted: false, canRemove: true, removeReason: "", oneRow: true, record: true, pick: null, model: false };
  const labels = (target: "row" | "cell" | "range", c: MenuContext) => menuFor(target, c).items.map((i) => i.label);
  for (const target of ["row", "cell"] as const) {
    assert.ok(!labels(target, base).includes("Clone…") && !labels(target, base).includes("Keep as a template…"), `${target}: a list without the form offers neither`);
    const withForm = labels(target, { ...base, create: true });
    assert.ok(withForm.includes("Clone…") && withForm.includes("Keep as a template…"), target);
  }
  assert.ok(!labels("range", { ...base, create: true }).includes("Clone…"), "not on a range");
  // Several rows: each says why it is not offered. A read-only table keeps templates and refuses the clone.
  const many = menuFor("row", { ...base, create: true, oneRow: false }).absent;
  assert.deepEqual(many.filter((a) => /Clone|template/.test(a.label)).map((a) => a.reason), ["Clone needs one selected row", "A template is kept of one selected row"]);
  const readOnly = menuFor("row", { ...base, create: true, editable: false, readOnlyReason: "This file is read-only" });
  assert.ok(readOnly.items.some((i) => i.label === "Keep as a template…"));
  assert.deepEqual(readOnly.absent.find((a) => a.label === "Clone…")?.reason, "This file is read-only");
});

test("Put a template here is of an item list's one row, in a table that takes edits", () => {
  const base: MenuContext = { editable: true, readOnlyReason: "", growable: false, identity: null, identityReason: null, cellEditable: true, drill: false, pinned: false, sorted: false, canRemove: false, removeReason: "", oneRow: true, record: true, pick: null, model: false, create: true };
  const has = (c: MenuContext) => menuFor("row", c).items.some((i) => i.label === "Put a template here…");
  assert.ok(!has(base), "a skill's or a monster's list has none");
  assert.ok(has({ ...base, putTemplate: true }), "offered where the list cannot grow: that is what it is for");
  assert.equal(menuFor("row", { ...base, putTemplate: true, oneRow: false }).absent.find((a) => a.label === "Put a template here…")?.reason, "A template is written over one selected row");
  assert.equal(menuFor("row", { ...base, putTemplate: true, editable: false, readOnlyReason: "This file is read-only" }).absent.find((a) => a.label === "Put a template here…")?.reason, "This file is read-only");
});
