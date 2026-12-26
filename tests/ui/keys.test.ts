import { test } from "node:test";
import assert from "node:assert/strict";
import type { Step } from "../../src/lib/api.ts";
import { afterStep, backFrom, cellPath, identityText, listsAbove } from "../../src/features/table/common.ts";
import { editorKey, gridKey, type KeyLike } from "../../src/features/table/keys.ts";

const k = (key: string, m: Partial<KeyLike> = {}): KeyLike => ({ key, ctrlKey: false, metaKey: false, shiftKey: false, altKey: false, ...m });
test("grid keys", () => {
  assert.deepEqual(gridKey(k("Enter")), { type: "edit" });
  assert.deepEqual(gridKey(k("F2")), { type: "edit" });
  assert.deepEqual(gridKey(k("q")), { type: "edit", replaceWith: "q" });
  assert.deepEqual(gridKey(k("ArrowDown", { shiftKey: true })), { type: "move", dRow: 1, dCol: 0, grow: true });
  assert.deepEqual(gridKey(k("Tab", { shiftKey: true })), { type: "move", dRow: 0, dCol: -1, grow: false });
  assert.deepEqual(gridKey(k("Delete")), { type: "delete" });
  assert.deepEqual(gridKey(k("Backspace")), { type: "clear" });
  assert.deepEqual(gridKey(k("a", { ctrlKey: true })), { type: "selectAll" });
  assert.deepEqual(gridKey(k("c", { ctrlKey: true })), { type: "copy" });
  assert.deepEqual(gridKey(k("x", { ctrlKey: true })), { type: "cut" });
  assert.deepEqual(gridKey(k("z", { ctrlKey: true })), { type: "undo" });
  assert.deepEqual(gridKey(k("z", { ctrlKey: true, shiftKey: true })), { type: "redo" });
  assert.deepEqual(gridKey(k("y", { ctrlKey: true })), { type: "redo" });
  assert.deepEqual(gridKey(k(" ")), { type: "toggle" });
  assert.deepEqual(gridKey(k(" ", { shiftKey: true })), { type: "selectRow" });
  assert.deepEqual(gridKey(k(" ", { ctrlKey: true })), { type: "selectCol" });
  assert.deepEqual(gridKey(k("Home", { ctrlKey: true })), { type: "edge", row: "first", col: "first", grow: false });
  assert.deepEqual(gridKey(k("PageDown")), { type: "page", dir: 1, grow: false });
  assert.equal(gridKey(k("v", { ctrlKey: true })), null); // paste arrives as the DOM paste event
});
test("editor keys", () => {
  assert.deepEqual(editorKey(k("Enter"), false), { type: "commit", dRow: 1, dCol: 0 });
  assert.deepEqual(editorKey(k("Enter", { shiftKey: true }), true), { type: "newline" });
  assert.deepEqual(editorKey(k("Enter", { shiftKey: true }), false), { type: "commit", dRow: -1, dCol: 0 });
  assert.deepEqual(editorKey(k("Tab"), false), { type: "commit", dRow: 0, dCol: 1 });
  assert.deepEqual(editorKey(k("Escape"), true), { type: "cancel" });
  assert.equal(editorKey(k("a"), false), null);
});
test("Ctrl+Arrow jumps to the edge in all four directions", () => {
  const ctrl = (key: string, grow = false) => gridKey(k(key, { ctrlKey: true, shiftKey: grow }));
  assert.deepEqual(ctrl("ArrowUp"), { type: "edge", row: "first", col: null, grow: false });
  assert.deepEqual(ctrl("ArrowDown"), { type: "edge", row: "last", col: null, grow: false });
  assert.deepEqual(ctrl("ArrowLeft"), { type: "edge", row: null, col: "first", grow: false });
  assert.deepEqual(ctrl("ArrowRight", true), { type: "edge", row: null, col: "last", grow: true });
});
test("Ctrl+S saves the table; Ctrl+Shift+S is Save all's and no key of the grid", () => {
  assert.deepEqual(gridKey(k("s", { ctrlKey: true })), { type: "save" });
  assert.equal(gridKey(k("S", { ctrlKey: true, shiftKey: true })), null);
});
test("AltGr characters (ctrl+alt) are typed text", () => {
  assert.deepEqual(gridKey(k("@", { ctrlKey: true, altKey: true })), { type: "edit", replaceWith: "@" });
  assert.deepEqual(gridKey(k("€", { ctrlKey: true, altKey: true })), { type: "edit", replaceWith: "€" });
  assert.deepEqual(gridKey(k("q", { ctrlKey: true, altKey: true })), { type: "edit", replaceWith: "q" });
  assert.deepEqual(gridKey(k("ArrowLeft", { ctrlKey: true, altKey: true })), { type: "edge", row: null, col: "first", grow: false });
});
test("Ctrl+Alt chords the Ctrl branch maps keep their action", () => {
  const ca = (key: string) => gridKey(k(key, { ctrlKey: true, altKey: true }));
  assert.deepEqual(ca("s"), { type: "save" });
  assert.deepEqual(ca("a"), { type: "selectAll" });
  assert.deepEqual(ca("c"), { type: "copy" });
  assert.deepEqual(ca("x"), { type: "cut" });
  assert.deepEqual(ca("z"), { type: "undo" });
  assert.deepEqual(ca("y"), { type: "redo" });
  assert.deepEqual(ca("f"), { type: "find" });
  assert.deepEqual(ca("S"), { type: "save" });
  assert.deepEqual(ca(" "), { type: "selectCol" });
});

test("menu keys", () => {
  assert.deepEqual(gridKey(k("F10", { shiftKey: true })), { type: "menu" });
  assert.deepEqual(gridKey(k("ContextMenu")), { type: "menu" });
  assert.equal(gridKey(k("F10")), null);
  // Direction D v31's record actions: Alt+. opens the same menu of the row in front.
  assert.deepEqual(gridKey(k(".", { altKey: true })), { type: "menu" });
  assert.equal(gridKey(k(".", { altKey: true, shiftKey: true })), null);
});
test("Alt+Enter inspects the record", () => {
  assert.deepEqual(gridKey(k("Enter", { altKey: true })), { type: "inspect" });
});
test("F6 opens the model", () => assert.deepEqual(gridKey(k("F6")), { type: "model" }));
test("F4 and Alt+Down pick", () => {
  assert.deepEqual(gridKey(k("F4")), { type: "pick" });
  assert.deepEqual(gridKey(k("ArrowDown", { altKey: true })), { type: "pick" });
  assert.deepEqual(gridKey(k("ArrowDown")), { type: "move", dRow: 1, dCol: 0, grow: false });
});
test("find next keys", () => {
  assert.deepEqual(gridKey(k("F3")), { type: "findNext", back: false });
  assert.deepEqual(gridKey(k("F3", { shiftKey: true })), { type: "findNext", back: true });
  assert.deepEqual(gridKey(k("g", { ctrlKey: true })), { type: "findNext", back: false });
  assert.deepEqual(gridKey(k("G", { ctrlKey: true, shiftKey: true })), { type: "findNext", back: true });
  assert.deepEqual(gridKey(k("g", { ctrlKey: true, altKey: true })), { type: "findNext", back: false });
});
test("Ins, Del and Shift+Del", () => {
  assert.deepEqual(gridKey(k("Insert")), { type: "insert" });
  assert.deepEqual(gridKey(k("Delete")), { type: "delete" });
  assert.deepEqual(gridKey(k("Delete", { shiftKey: true })), { type: "erase" });
  assert.deepEqual(gridKey(k("Backspace")), { type: "clear" });
});
test("Ctrl+Shift+V pastes records as new rows", () => {
  assert.deepEqual(gridKey(k("V", { ctrlKey: true, shiftKey: true })), { type: "pasteNew" });
  assert.equal(gridKey(k("v", { ctrlKey: true })), null);
});

test("Alt+Left goes back to the list a nested one is in, never past the list the editor opened on", () => {
  assert.deepEqual(gridKey(k("ArrowLeft", { altKey: true })), { type: "back" });
  const from = (path: Step[]) => backFrom(path, ["skills"], ["skills", "npc_skills"]);
  assert.deepEqual(from(["skills", 4, "levels", 2, "ability_types"]), ["skills", 4, "levels"]);
  assert.deepEqual(from(["skills", 4, "levels", 2]), ["skills", 4, "levels"]);
  assert.deepEqual(from(["skills", 4, "levels"]), ["skills"]);
  assert.deepEqual(from(["npc_skills", 4]), ["npc_skills"]);
  assert.deepEqual(from([]), ["skills"]);
  assert.equal(from(["skills"]), null);
  assert.equal(from(["npc_skills"]), null); // a tab of its own
  assert.deepEqual(backFrom(["bytes"], [], []), []);
  // Never above the record the editor was opened on.
  assert.deepEqual(backFrom(["portals", 3, "points"], ["portals", 3], []), ["portals", 3]);
});

test("an undo or redo that moves the rows above the open list goes back to the topmost list it changed", () => {
  const open: Step[] = ["npcs", 5, "shops", 2, "goods"];
  assert.deepEqual(listsAbove(open), [["npcs"], ["npcs", 5, "shops"]]);
  assert.deepEqual(listsAbove(["npcs", 5]), [["npcs"]]); // one record: its number is a row's too
  assert.deepEqual(listsAbove(["npcs"]), []);
  // The counts of the lists above, then of the open one.
  assert.equal(afterStep(open, [9, 3, 4], [9, 3, 4]), null);
  assert.equal(afterStep(open, [9, 3, 4], [9, 3, 5]), null); // its own rows: it stays open, as a list of the table does
  assert.deepEqual(afterStep(open, [9, 3, 4], [10, 3, 4]), ["npcs"]);
  assert.deepEqual(afterStep(open, [9, 3, 4], [9, 2, 4]), ["npcs", 5, "shops"]);
  assert.deepEqual(afterStep(open, [9, 3, 4], [8, 2, null]), ["npcs"]);
  assert.deepEqual(afterStep(["npcs", 5], [9, 30], [8, 30]), ["npcs"]);
  // A count that cannot be read.
  assert.deepEqual(afterStep(open, [9, 3, 4], [null, null, null]), ["npcs"]);
  assert.deepEqual(afterStep(open, [null, 3, 4], [9, 3, 4]), ["npcs"]);
  assert.deepEqual(afterStep(open, [9, 3, 4], [9, 3, null]), ["npcs", 5, "shops"]);
  // Opened while the step ran: no count of it is known.
  assert.deepEqual(afterStep(open, [], []), ["npcs"]);
  // A list of the table has nothing above it.
  for (const after of [[8], [null], []]) assert.equal(afterStep(["npcs"], [9], after), null);
});

test("a list whose rows all come and go does not say that nothing refers to them", () => {
  assert.equal(identityText({ by: "free" }), "Any row can be added or removed.");
});

test("F1 opens the shortcuts panel", () => {
  assert.deepEqual(gridKey(k("F1")), { type: "shortcuts" });
});

test("an edit in a sorted or filtered grid goes to the row's own path, not its place in the view", () => {
  // Row 7 of the NPCs, shown first by a sort or a filter.
  const shownFirst = { step: 7 }, id = { step: "id" }, whole = { step: null };
  assert.deepEqual(cellPath(["npcs"], true, shownFirst, id), ["npcs", 7, "id"]);
  assert.deepEqual(cellPath(["npcs", 7, "points"], true, { step: 2 }, { step: "x" }), ["npcs", 7, "points", 2, "x"]);
  // A record shows its fields as rows: the row is the field.
  assert.deepEqual(cellPath(["npcs", 7], false, { step: "id" }, whole), ["npcs", 7, "id"]);
});
