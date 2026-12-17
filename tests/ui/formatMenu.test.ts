// The open table's Format menu. Its formats are the backend's (`tableFormatMenu`): the table's
// own ticked, one it cannot take greyed with the reason, Episode 8's BinarySData sent to Save in another format as several
// files.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { saveStatus } from "../../src/features/table/autoSave.ts";
import { autoSaveWaits, clientWarned, keptEnvelope, menuEntries, menuRefused, notChecked, switchedText, TABLE_WORDS, type MenuItem } from "../../src/features/table/formatWords.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

const item = (id: string, over: Partial<MenuItem> = {}): MenuItem => ({ id, label: id.toUpperCase(), note: null, current: false, how: "here", several: false, reason: null, ...over });

// A 134-byte Item.SData opened from the disk, as the backend lists it: Episode 6's and Episode 8's legacy file are one
// format.
const BOTH = "Episode 6 and Episode 8's legacy file (Item.SData, 134 bytes a record)";
const STUDIO = "a layout not yet proven on a real file";
const OVER = "written over Episode 8's own files, which you choose";
const wide = [
  item("ep4"),
  item("ep5"),
  item("ep6-132", { note: STUDIO }),
  item("ep6", { label: BOTH, current: true }),
  item("ep8-db", { how: "copy", several: true, note: OVER }),
];

test("the table's own format is ticked once and cannot be chosen again", () => {
  const entries = menuEntries(wide);
  assert.deepEqual(
    entries.filter((e) => e.checked).map((e) => [e.id, e.text]),
    [["ep6", BOTH]],
  );
  for (const e of entries.filter((e) => e.checked)) assert.ok(e.disabled && e.note === "This table's format", e.id);
  const ep5 = entries.find((e) => e.id === "ep5")!;
  assert.ok(!ep5.checked && !ep5.disabled && !ep5.copy);
  assert.match(ep5.note, /Save writes it/);
});

test("Episode 8's BinarySData says Save in another format… (several files) and opens the dialog", () => {
  const db = menuEntries(wide).find((e) => e.id === "ep8-db")!;
  assert.equal(db.note, "Save in another format… (several files)");
  assert.ok(db.copy && !db.disabled && !db.checked);
  // A format of another one file (a DBItemData table's Item.SData) is a copy too.
  const other = menuEntries([item("ep6", { how: "copy" })])[0]!;
  assert.equal(other.note, "Save in another format… (another file)");
  assert.ok(other.copy);
});

test("More names the dialog as the header does: Save in another format…, a server map's Save a copy…", () => {
  const more = read("src/features/table/MoreMenu.tsx");
  assert.match(more, /item\(Copy, map \? "Save a copy…" : "Save in another format…", p\.saveCopy,/);
  assert.doesNotMatch(more, /item\(Copy, "Save a copy…"/);
});

test("a format the table cannot take is greyed with its reason, which the title also gives", () => {
  // One entry's own reason (a model list's format not made from this file's) is said under it.
  const why = "Model list (.MON, MO2) is not made from this file's format";
  const entries = menuEntries([item("mo4", { current: true }), item("mo2", { reason: why })]);
  assert.equal(menuRefused([item("mo4", { current: true }), item("mo2", { reason: why })]), null);
  assert.ok(entries[1]!.disabled);
  assert.equal(entries[1]!.note, why);
  assert.match(entries[1]!.title, /not made/);
});

test("a reason every format shares greys them all and is said once, below the menu", () => {
  const why = "this table is shown read-only";
  const all = wide.map((i) => ({ ...i, reason: why }));
  assert.equal(menuRefused(all), why);
  assert.equal(menuRefused(wide), null);
  const entries = menuEntries(all);
  for (const e of entries) {
    assert.ok(e.disabled, e.id);
    assert.ok(!e.note.includes(why) && !e.title.includes(why), e.id);
  }
  assert.equal(entries.find((e) => e.checked)!.note, "This table's format");
  assert.deepEqual(
    entries.filter((e) => !e.checked).map((e) => e.note),
    ["", "", "", ""],
  );
  const menu = read("src/components/FormatControl.tsx");
  assert.match(menu, /const refused = menuRefused\(menu\?\.items \?\? \[\]\);/);
  assert.match(menu, /\{refused && <p className="border-t border-line px-2 py-1\.5 text-2xs text-text-3">\{refused\}<\/p>\}/);
});

test("a format's note is shown under its entry: shStudio's layout, Episode 8's own files", () => {
  const entries = menuEntries(wide);
  const detail = (id: string) => entries.find((e) => e.id === id)!.detail;
  assert.equal(detail("ep6-132"), STUDIO);
  assert.equal(detail("ep8-db"), OVER);
  assert.equal(detail("ep6"), null);
  const studio = entries.find((e) => e.id === "ep6-132")!;
  assert.match(studio.title, /not yet proven/);
  const menu = read("src/components/FormatControl.tsx");
  assert.match(menu, /\{e\.detail && <span className="text-2xs text-text-2">\{e\.detail\}<\/span>\}/);
});

test("the menu's words are the table's unless another kind of file gives its own", () => {
  const sound = { ...TABLE_WORDS, thing: "sound", here: "Changes this sound" };
  const entries = menuEntries([item("wav", { current: true }), item("ogg")], sound);
  assert.deepEqual(entries.map((e) => e.note), ["This sound's format", "Changes this sound"]);
});

test("the menu says which envelope a change here keeps, and the toast what changed", () => {
  assert.equal(keptEnvelope(null), null);
  assert.match(keptEnvelope(true)!, /keeps the file encrypted/);
  assert.match(keptEnvelope(false)!, /keeps the file not encrypted, as it is now\. Save in another format can change that\.$/);
  assert.match(switchedText("Episode 5", 0), /^This table is now Episode 5\. Nothing is written until you save; one Undo changes it back\.$/);
  assert.match(switchedText("Episode 5", 2), /cannot hold is gone from the table/);
  // What it filled in is said too, when no list was asked about.
  assert.match(switchedText("Episode 6", 0, 1), /^This table is now Episode 6\. It filled in what the old format had no place for \(1 line of the list\)\. Nothing/);
  // The client's words say what Save does, and that auto-save waits for its answer.
  const said = "This EP8 client reads Item.SData as 134 bytes a row; you are saving 81 bytes a row.";
  assert.equal(clientWarned(said), `${said} Save asks before it puts it in the client's change list; auto-save waits until you answer Save anyway.`);
});

test("auto-save waits for a client's table in another format until Save anyway, and the header says why", () => {
  const said = "This client reads Item.SData as 81 bytes a row; you are saving 134 bytes a row.";
  assert.equal(autoSaveWaits(null), null);
  const waits = autoSaveWaits(said)!;
  assert.equal(waits, `Auto-save waits: ${said} Save asks first.`);
  // A check that fails waits and asks too.
  assert.match(autoSaveWaits(notChecked("data.saf could not be read"))!, /^Auto-save waits: The studio could not check which format this client reads \(data\.saf could not be read\)\./);
  const b = { dirty: true, unsaved: 1, saving: false, failed: null, problems: 0, saved: false };
  assert.deepEqual(saveStatus({ ...b, held: waits }), { tone: "gold", text: "Auto-save waits", title: waits });
  assert.equal(saveStatus({ ...b, held: null }).text, "Unsaved (1)");

  // Every auto-save (the pause, a tab change, a closing tab, auto-save turned on later) goes through saveOnce, which
  // waits before it checks or stages; Save anyway lets it save; a change of format and a Redo make it wait again.
  const store = read("src/stores/app.ts");
  const once = store.slice(store.indexOf("const saveOnce = perKeyOnce("));
  assert.match(once.slice(0, once.indexOf("api.tableStage")), /const held = auto && useApp\.getState\(\)\.tables\[tableId\]\?\.formats \? await \(await import\("\.\.\/features\/table\/formatApi"\)\)\.autoHeld\(tableId\) : null;\s+if \(held\) return \{ ok: false, message: held, problems: \[\], held: true \};\s+if \(auto\) \{/);
  assert.equal(store.match(/saveTable\(table\.tableId, true\)/g)?.length, 1, "the closing tab's auto-save");
  const save = read("src/features/table/useSave.ts");
  assert.equal(save.match(/saveTable\(tableId, (?:true|auto)\)/g)?.length, 2, "the tab change's and the pause's");
  assert.match(save, /setHeld\(!o\.ok && o\.held \? o\.message : null\);/);
  const api = read("src/features/table/formatApi.ts");
  assert.match(api, /export const autoHeld = async \(tableId: number\) => autoSaveWaits\(answered\.has\(tableId\) \? null : await check\(tableId\)\);/);
  assert.match(api, /\(\) => \(answered\.add\(tableId\), answer\(true\)\)/);
  assert.match(api, /formatApi\.warning\(tableId\)\.catch\(\(e: unknown\) => notChecked\(errorMessage\(e\)\)\)/);
  // The control closes the menu, then the table's own change runs.
  assert.match(read("src/components/FormatControl.tsx"), /flushSync\(onClose\);\s+change\(id, dry, label\)/);
  assert.match(read("src/features/table/FormatMenu.tsx"), /forget\(info\.tableId\);\s+let said/);
  const actions = read("src/features/table/useTableActions.ts");
  assert.match(actions, /if \(op === api\.tableRedo && useApp\.getState\(\)\.tables\[tableId\]\?\.formats\) await import\("\.\/formatApi"\)\.then\(\(m\) => m\.forget\(tableId\), \(\) => undefined\);[\s\S]{0,240}const state = await \(grouped \? [^\n]* : op\(tableId\)\);/);
  // After an Undo or a Redo the header reads the table's format again.
  assert.match(actions, /: op\(tableId\)\);\s+if \(!state\) return [^\n]*\s+\/\/ [^\n]*\n\s+if \(useApp\.getState\(\)\.tables\[tableId\]\?\.formats\) void api\.tableInfo\(tableId\)\.then\(useApp\.getState\(\)\.setTableInfo, \(\) => undefined\);/);
});

test("the menu shows the entries menuEntries makes: ticks, greyed entries with reasons, copies to the dialog", () => {
  const control = read("src/components/FormatControl.tsx");
  assert.match(control, /menuEntries\(/);
  assert.match(control, /role="menuitemradio"/);
  assert.match(control, /aria-checked=\{e\.checked\}/);
  assert.match(control, /disabled=\{e\.disabled\}/);
  assert.match(control, /title=\{e\.title\}/);
  // A format of other files opens Save a copy on it.
  const menu = read("src/features/table/FormatMenu.tsx");
  assert.match(control, /if \(e\.copy\) return copy\?\.\(e\.id\);/);
  assert.match(menu, /<SaveCopyDialog info=\{info\} start=\{copy\} onClose=\{onClose\} \/>/);
  // Cancel of the question changes nothing: only its yes changes the table, at the revision the list was read from.
  assert.match(control, /onClick=\{\(\) => apply\(asking\.id, asking\.label, asking\.dry\)\}/);
  assert.match(menu, /formatApi\.switchTo\(info\.tableId, id, false, accept\.revision\)/);
  assert.equal(menu.match(/switchTo\([^)]*, false,/g)?.length, 1);
  const header = readFileSync(new URL("../../src/features/table/FileHeader.tsx", import.meta.url), "utf8");
  assert.match(header, /aria-label="Loading Format"/);
  assert.match(header, /lazy\(\(\) => import\("\.\/FormatMenu"\)\)/);
  // Save asks before an old client's table goes in another form than the client's own.
  const save = readFileSync(new URL("../../src/features/table/useSave.ts", import.meta.url), "utf8");
  assert.match(save, /if \(!info\.file && info\.formats\) \{\s+const format = await import\("\.\/formatApi"\);\s+if \(all && \(await format\.asks\(tableId\)\)\) return all\("warn", [^;]+, false;\s+if \(!all && !\(await format\.clientReads\(tableId\)\)\) return false;/);
  const ask = readFileSync(new URL("../../src/features/table/formatApi.ts", import.meta.url), "utf8");
  assert.match(ask, /formatApi\.warning\(tableId\)/);
  assert.match(ask, /yes: "Save anyway"/);
  // Save asks each time, and so Save all never saves one, also after a Save anyway: that answer lasts for auto-save only.
  assert.match(ask, /export const asks = check;/);
});

test("Save in another format says that it reads the table's formats until it has them", () => {
  const dialog = read("src/features/table/SaveCopyDialog.tsx");
  assert.equal(dialog.match(/setListed\(true\)/g)?.length, 2); // the list, or a table without one
  assert.match(dialog, /Reading this table's formats…/);
});
