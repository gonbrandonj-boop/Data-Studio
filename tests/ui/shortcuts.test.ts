import { test } from "node:test";
import assert from "node:assert/strict";
import { editorKey, gridKey, type GridAction, type KeyLike } from "../../src/features/table/keys.ts";
import { SHORTCUTS, shortcutGroups, type Shortcut } from "../../src/features/table/shortcuts.ts";

// Every action type gridKey can return. Adding one to keys.ts without a line here and an entry in SHORTCUTS fails.
const TYPES: Record<GridAction["type"], true> = {
  move: true, page: true, edge: true, edit: true, toggle: true, menu: true, pick: true, model: true, findNext: true, shortcuts: true,
  clear: true, insert: true, delete: true, erase: true, copy: true, cut: true, undo: true, redo: true, save: true, find: true, replace: true,
  selectAll: true, selectRow: true, selectCol: true, inspect: true, pasteNew: true, back: true,
};

const presses = (s: Shortcut): KeyLike[] => [s.press, ...(s.also ?? [])].filter((x): x is KeyLike => !!x);
const sig = (e: KeyLike, editor = false) =>
  `${e.key.length === 1 ? e.key.toLowerCase() : e.key}|${editor ? "" : +e.ctrlKey}${+e.shiftKey}${editor ? "" : +e.altKey}`;
const k = (key: string, ctrl: boolean, shift: boolean, alt: boolean): KeyLike => ({ key, ctrlKey: ctrl, metaKey: false, shiftKey: shift, altKey: alt });

// Every key worth trying, with every modifier combination.
const KEYS = [..."abcdefghijklmnopqrstuvwxyz0123456789", ...Array.from({ length: 12 }, (_, i) => `F${i + 1}`),
  "ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight", "Home", "End", "PageUp", "PageDown", "Insert", "Delete", "Backspace", "Tab", "Enter", "Escape", " ", "ContextMenu"];
const MODS: [boolean, boolean, boolean][] = [[false, false, false], [true, false, false], [false, true, false], [false, false, true], [true, true, false], [true, false, true], [false, true, true]];
const combos = KEYS.flatMap((key) => MODS.map(([c, s, a]) => k(key, c, s, a)));

test("every entry with a key press maps to its action", () => {
  for (const s of SHORTCUTS.filter((s) => s.press)) {
    for (const press of presses(s)) {
      const got = s.editor ? editorKey(press, s.editor.multiline) : gridKey(press);
      assert.ok(got, `${s.keys}: ${sig(press)} gives no action`);
      assert.equal(got.type, s.action, `${s.keys}: ${sig(press)} gives ${got.type}`);
    }
  }
  assert.ok(SHORTCUTS.every((s) => !s.press === !s.action));
  assert.ok(SHORTCUTS.every((s) => s.press || !s.also));
});

test("every action gridKey can return is listed", () => {
  const listed = new Set(SHORTCUTS.filter((s) => !s.editor).map((s) => s.action));
  for (const t of Object.keys(TYPES)) assert.ok(listed.has(t), `${t} has no entry in SHORTCUTS`);
});

test("every grid key that does something has an entry for that very key", () => {
  const have = new Map<string, Set<string | undefined>>();
  for (const s of SHORTCUTS.filter((s) => !s.editor)) for (const p of presses(s)) have.set(sig(p), (have.get(sig(p)) ?? new Set()).add(s.action));
  const covered = (e: KeyLike, type: string) => have.get(sig(e))?.has(type) ?? false;
  const missing: string[] = [];
  for (const e of combos) {
    const a = gridKey(e);
    if (!a || (a.type === "edit" && a.replaceWith !== undefined)) continue; // plain typing: one "Any character" entry
    if (covered(e, a.type)) continue;
    // Shift (and Alt with Ctrl) that gridKey ignores: the same action as the plainer key, which must be listed.
    const plainer = [k(e.key, e.ctrlKey, false, e.altKey), k(e.key, e.ctrlKey, e.shiftKey, false), k(e.key, e.ctrlKey, false, false)]
      .filter((r) => sig(r) !== sig(e) && (e.ctrlKey || !r.ctrlKey) && JSON.stringify(gridKey(r)) === JSON.stringify(a));
    if (!plainer.some((r) => covered(r, a.type))) missing.push(`${[e.ctrlKey && "Ctrl", e.shiftKey && "Shift", e.altKey && "Alt", e.key === " " ? "Space" : e.key].filter(Boolean).join("+")} (${a.type})`);
  }
  assert.deepEqual(missing, [], "keys with an action but no panel entry");
});

test("every editor key that does something has an entry", () => {
  const have = new Set(SHORTCUTS.filter((s) => s.editor).flatMap((s) => presses(s).map((p) => `${sig(p, true)}|${s.action}`)));
  const missing: string[] = [];
  for (const multiline of [false, true]) {
    for (const e of combos) {
      const a = editorKey(e, multiline);
      if (!a) continue;
      // Ctrl and Alt are ignored by editorKey: they must not change the answer (the entry says so), Shift may.
      assert.deepEqual(a, editorKey(k(e.key, false, e.shiftKey, false), multiline), `${sig(e)}: editorKey reads Ctrl or Alt now`);
      if (!have.has(`${sig(e, true)}|${a.type}`)) missing.push(`${e.shiftKey ? "Shift+" : ""}${e.key} (${a.type}${multiline ? ", long text" : ""})`);
    }
  }
  assert.deepEqual([...new Set(missing)], [], "editor keys with an action but no panel entry");
});

test("groups come in the fixed order and none is empty", () => {
  const names = shortcutGroups().map((g) => g.group);
  assert.deepEqual(names, ["Move", "Select", "Edit", "Rows", "Copy and paste", "Find", "Panels and pickers", "Menus and dialogs", "Record editor", "Tile view", "Save and history"]);
  assert.ok(shortcutGroups().every((g) => g.items.length > 0));
  assert.equal(shortcutGroups().reduce((n, g) => n + g.items.length, 0), SHORTCUTS.length);
});
