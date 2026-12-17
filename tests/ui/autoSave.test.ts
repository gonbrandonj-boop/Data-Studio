import { test } from "node:test";
import assert from "node:assert/strict";
import { afterRefusal, autoSaveFromPrefs, autoSaveStep, autoSaveWritten, behindSave, closeAction, holding, keepToasts, notApplied, opensBehind, perKeyOnce, rowsMoved, saveOnLeave, saveStatus, typedToasts, valueBeingEdited, newestState } from "../../src/features/table/autoSave.ts";
import { runningChange, track } from "../../src/features/table/pending.ts";

test("auto-save waits for edits, the guard, a running save and dialogs", () => {
  const s = { enabled: true, editable: true, dirty: true, editing: false, busy: false, saving: false, dialog: false };
  assert.equal(autoSaveStep(s), "save");
  for (const k of ["enabled", "editable", "dirty"] as const) assert.equal(autoSaveStep({ ...s, [k]: false }), "idle");
  for (const k of ["editing", "busy", "saving", "dialog"] as const) assert.equal(autoSaveStep({ ...s, [k]: true }), "wait");
});
test("save status says Saved only after a confirmed save", () => {
  const b = { dirty: false, unsaved: 0, saving: false, failed: null, problems: 0, saved: false };
  assert.equal(saveStatus(b).text, "No edits");
  assert.equal(saveStatus({ ...b, saved: true }).text, "Saved");
  assert.equal(saveStatus({ ...b, dirty: true, unsaved: 3 }).text, "Unsaved (3)");
  assert.equal(saveStatus({ ...b, dirty: true, unsaved: 3, saving: true }).text, "Saving…");
  assert.equal(saveStatus({ ...b, dirty: true, unsaved: 1, problems: 1 }).text, "Not saved: 1 problem");
  assert.equal(saveStatus({ ...b, dirty: true, unsaved: 1, problems: 2 }).tone, "error");
  assert.deepEqual(saveStatus({ ...b, dirty: true, unsaved: 1, failed: "disk full" }), { tone: "error", text: "Save failed", title: "disk full" });
});
test("closing a dirty table with auto-save on saves first, once", () => {
  const s = { dirty: true, autoSave: true, afterSave: false, byHand: false };
  assert.equal(closeAction(s), "save");
  assert.equal(closeAction({ ...s, afterSave: true }), "ask");
  assert.equal(closeAction({ ...s, autoSave: false }), "ask");
  assert.equal(closeAction({ ...s, dirty: false }), "close");
  assert.equal(closeAction({ ...s, byHand: true }), "ask");
});
test("leaving saves only a table that is still open", () => {
  const s = { enabled: true, editable: true, dirty: true, open: true, byHand: false };
  assert.equal(saveOnLeave(s), true);
  for (const k of ["enabled", "editable", "dirty", "open"] as const) assert.equal(saveOnLeave({ ...s, [k]: false }), false);
  assert.equal(saveOnLeave({ ...s, byHand: true }), false);
});
test("perKeyOnce never runs two saves of one table at once", async () => {
  let runs = 0;
  let release = () => {};
  const once = perKeyOnce((k) => ((runs += 1), new Promise<number>((r) => (release = () => r(k)))));
  const a = once(1);
  assert.equal(once(1), a);
  assert.equal(runs, 1);
  release();
  assert.equal(await a, 1);
  void once(1);
  assert.equal(runs, 2);
});
/**
 * The editor's `run` (useChange): tracked, through the store's queue, then the one-change guard (`g.busy`); a cell
 * commit then checks its list's row count (useCellEdit). `delta`: the rows a change adds or removes; `rows`: the row
 * count a commit's editor saw when it opened (by default, the count when the commit is made).
 */
function editor(afterSave: ReturnType<typeof behindSave>, key: number) {
  const g = { busy: false };
  const doc = { rows: 100 };
  const applied: string[] = [];
  const change = (name: string, queue: boolean, ms = 5, delta = 0, rows = doc.rows) =>
    track(
      key,
      afterSave(
        key,
        () => {
          if (g.busy) return Promise.resolve(`${name} WAIT`);
          const moved = queue ? rowsMoved(rows, doc.rows, name) : null;
          if (moved !== null) return Promise.resolve(moved);
          g.busy = true;
          return new Promise<string>((r) => setTimeout(() => ((doc.rows += delta), (g.busy = false), applied.push(name), r(name)), ms));
        },
        queue,
        () => `${name} WAIT`,
      ),
    );
  return { g, doc, applied, change };
}
test("during a save, cell commits wait for it and apply in order; any other change is refused (WAIT)", async () => {
  let release = () => {};
  let save: Promise<void> | undefined = new Promise<void>((r) => (release = r));
  const { applied, change } = editor(behindSave(() => save, runningChange), 21);
  const a = change("a", true);
  const repeat = change("Ctrl+Z repeat", false); // a key repeat or a second toolbar click must not apply twice
  const b = change("b", true); // a tab click's blur commit: its editor is gone, so a refusal would lose the text
  release();
  save = undefined;
  assert.deepEqual(await Promise.all([a, repeat, b]), ["a", "Ctrl+Z repeat WAIT", "b"]);
  assert.deepEqual(applied, ["a", "b"]);
});
test("a cell commit during a running change waits for it, then applies; any other change is refused (WAIT)", async () => {
  const { applied, change } = editor(behindSave(() => undefined, runningChange), 22);
  const batch = change("batch", false, 20); // a slow change: a TSV import, a batch edit, a large paste
  assert.equal(await change("Remove again", false), "Remove again WAIT");
  const typed = change("typed", true); // a tab click's blur commit while it runs
  assert.deepEqual(await Promise.all([batch, typed]), ["batch", "typed"]);
  assert.deepEqual(applied, ["batch", "typed"]);
  assert.equal(await change("c", false), "c"); // nothing running: it runs at once
});
test("a save holds the editor's guard and frees it before the commits queued behind it run", async () => {
  // The editor's tick starts the save, or (late) joins a store-started leave or close save after a commit queued.
  for (const [key, late] of [[23, false], [24, true]] as const) {
    let release = () => {};
    const once = perKeyOnce((_k: number) => new Promise<void>((r) => (release = r)));
    const { g, applied, change } = editor(behindSave((k) => once.running(k), runningChange), key);
    const hold = (b: boolean) => void (g.busy = b);
    if (late) void once(key);
    const saved = late ? undefined : holding(hold, () => once(key));
    const typed = change("typed", true);
    const joined = saved ?? holding(hold, () => once(key));
    assert.equal(g.busy, true);
    release();
    assert.equal(await typed, "typed");
    await joined;
    assert.deepEqual(applied, ["typed"]);
  }
});
test("a commit applies when its list's row count did not change while it waited: behind a value edit, two in order; behind a save", async () => {
  const { applied, change } = editor(behindSave(() => undefined, runningChange), 25);
  const edit = change("value edit", false, 20); // a slow change that keeps the row count
  const a = change("row 20 name", true); // editors opened during it, then Enter, Enter
  const b = change("row 21 name", true);
  assert.deepEqual(await Promise.all([edit, a, b]), ["value edit", "row 20 name", "row 21 name"]);
  assert.deepEqual(applied, ["value edit", "row 20 name", "row 21 name"]);

  let release = () => {};
  let save: Promise<void> | undefined = new Promise<void>((r) => (release = r));
  const saving = editor(behindSave(() => save, runningChange), 26);
  const typed = saving.change("typed during the save", true);
  release();
  save = undefined;
  assert.equal(await typed, "typed during the save"); // a save never adds or removes rows
  assert.deepEqual(saving.applied, ["typed during the save"]);
});
test("a commit whose list gained or lost rows while it waited is not applied; the toast shows the typed text", async () => {
  const said = (text: string) => `Not applied: rows were added or removed while you typed. Your text: «${text}»`;
  for (const [key, slow, delta] of [[27, "Remove rows 5–10", -6], [28, "Add row", 1], [29, "Undo of a Duplicate", -1]] as const) {
    const { applied, doc, change } = editor(behindSave(() => undefined, runningChange), key);
    const running = change(slow, false, 20, delta);
    const typed = change("Gladius", true); // row 20's editor opened during the change: it saw 100 rows
    assert.deepEqual(await Promise.all([running, typed]), [slow, said("Gladius")]);
    assert.deepEqual(applied, [slow]); // never written to the row now at index 20
    // The editor stays open with the text; the user checks the row and presses Enter again (it sees the new count).
    assert.equal(await change("Gladius", true, 5, 0, doc.rows), "Gladius");
  }
  assert.equal(rowsMoved(100, 100, "x"), null);
  const long = `${"é".repeat(200)}🗡️ and more\nsecond line`;
  assert.equal(rowsMoved(100, 94, long), said(long)); // in full, line breaks kept: the toast is its only copy
});
test("turning auto-save off always takes effect; a refused write never turns it on, and says why", () => {
  assert.deepEqual(autoSaveWritten(true, { tableAutoSave: true }), { autoSave: true, error: null });
  assert.deepEqual(autoSaveWritten(false, { tableAutoSave: false }), { autoSave: false, error: null });
  // The file became newer, unreadable or unwritable while the studio runs.
  const off = autoSaveWritten(false, { error: "preferences.json is from a newer studio (format 2)" });
  assert.equal(off.autoSave, false);
  assert.match(off.error ?? "", /^Auto-save is off for this session; .*could not be saved: preferences\.json is from a newer studio/);
  const on = autoSaveWritten(true, { error: "access denied" });
  assert.equal(on.autoSave, false);
  assert.match(on.error ?? "", /^Auto-save stays off; .*could not be saved: access denied$/);
});
test("a preferences file this studio cannot write keeps auto-save off, the switch disabled with the reason", () => {
  assert.deepEqual(autoSaveFromPrefs({ formatVersion: 1, tableAutoSave: true }), { autoSave: true, autoSaveLocked: null });
  assert.deepEqual(autoSaveFromPrefs({ formatVersion: 1, tableAutoSave: false }), { autoSave: false, autoSaveLocked: null });
  const newer = autoSaveFromPrefs({ formatVersion: 2, tableAutoSave: true });
  assert.equal(newer.autoSave, false);
  assert.match(newer.autoSaveLocked ?? "", /^preferences\.json is from a newer studio \(format 2\).*auto-save stays off/);
  const unreadable = autoSaveFromPrefs({ error: "preferences.json cannot be read: expected value at line 1 column 2; it is left as it is" });
  assert.equal(unreadable.autoSave, false);
  assert.match(unreadable.autoSaveLocked ?? "", /^preferences\.json cannot be read: .*Auto-save stays off/);
});
test("a refused typed commit reopens its editor only on its own row with no other editor in use; else a toast that stays keeps the text", () => {
  assert.equal(afterRefusal(true, false), "reopen");
  assert.equal(afterRefusal(true, true), "toast"); // another editor (or field) is in use: reopening would take its place
  assert.equal(afterRefusal(false, false), "toast"); // the cell shows another row now, or none
  assert.equal(afterRefusal(false, true), "toast");
  assert.equal(notApplied("Gladius"), "Not applied. Your text: «Gladius»");
  const long = `${"a".repeat(150)}\n${"b".repeat(149)}`; // 300 characters with a line break
  assert.equal(notApplied(long), `Not applied. Your text: «${long}»`); // in full: the toast is its only copy
});
test("closing the window while a table value is being edited only says so: a prompt would leave Escape to the editor", () => {
  assert.equal(valueBeingEdited({ "table:3": "a value is being edited" }), true);
  assert.equal(valueBeingEdited({ "asset:1:2": "edits that are not saved", "config:game.toml": "edits that are not saved" }), false);
  assert.equal(valueBeingEdited({}), false);
});
test("toasts that carry typed text stay: never trimmed by newer toasts", () => {
  type T = { id: number; tone: string; text: string; sticky?: boolean };
  const said = (id: number, sticky?: boolean): T => ({ id, tone: "ok", text: `m${id}`, sticky });
  let list: T[] = [];
  list = keepToasts(list, said(1, true));
  for (let id = 2; id <= 9; id++) list = keepToasts(list, said(id));
  assert.deepEqual(list.map((t) => t.id), [1, 6, 7, 8, 9]); // the sticky one, then the last four as before
  list = keepToasts(list, said(10, true));
  assert.deepEqual(list.map((t) => t.id), [1, 7, 8, 9, 10]);
});
test("closing counts the toasts that carry typed text, not a message that only stays", () => {
  assert.equal(typedToasts([{ sticky: true }, { sticky: "message" }, {}]), 1);
});
test("a tab that is ready late opens behind what the user went on with", () => {
  const start = { tab: "tools", typed: 7 };
  const behind = (now: Partial<typeof start>, editing = false) => opensBehind(start, { ...start, ...now }, "table:5", editing);
  assert.equal(behind({}), false); // nothing done since the click
  assert.equal(behind({ typed: 8 }), true); // typed on in the same tab
  assert.equal(behind({ tab: "settings" }), true); // went to another tab
  assert.equal(behind({ tab: "settings", typed: 8 }), true);
  assert.equal(behind({ tab: "table:5" }), false); // went to the table's own tab, or asked for it twice
  assert.equal(behind({ tab: "table:5", typed: 8 }), true); // and typed there
  assert.equal(behind({}, true), true); // a value being edited or an open form
});

test("a save's late answer does not hide an edit made while it ran", () => {
  const edited = { revision: 6, dirty: true };
  assert.equal(newestState(edited, { revision: 5, dirty: false }), edited);
  assert.equal(newestState(edited, { revision: 6, dirty: false }).dirty, false); // saving does not count as an edit
});

test("Done or × after a refused value never drops what was typed", () => {
  // The blur commit of a click on Done or × is refused while its tab closes: no editor comes back, a toast that stays has it.
  assert.equal(afterRefusal(true, false, true), "toast");
  assert.equal(afterRefusal(true, false, false), "reopen");
});
