// An old client's .wld and TacticsZone.zon edited: the Edit view loads on first use and only for a
// client's file in a tab; what it sends is what the Rust commands take; a name opens the file the client would read,
// found in the Client folder's tree by its folder and name in any case. A tab's edits reach the file
// one at a time, in order, and one asked as the view closes is there when it opens again. An edit the file as it is
// now refused stays listed, through later answers and a save.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { NO_DRAFT, UNSAVED, broughtBack, editInTurn, entryNamed, folderOf, foldersUnder, inTurn, keptAfter, markOf, onBase, afterSave, redoStep, undoStep, type MapDraft, type MapEdit, type MapOp } from "../../src/lib/legacy/mapEditApi.ts";
import type { ClientRow, FolderNode } from "../../src/lib/legacy/openApi.ts";
import { withGesture, withoutGesture } from "../../src/features/servermap/tools/gestureLog.ts";
import { withKept } from "../../src/features/table/virtual.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

const node = (parent: number | null, name: string): FolderNode => ({ parent, name, nameBytes: null, folders: 0, files: 0, first: 0 }) as FolderNode;
const nodes = [node(null, "Data"), node(0, "Entity"), node(1, "Tree"), node(1, "Building"), node(3, "Old")];
const row = (index: number, name: string) => ({ index, name }) as ClientRow;
const rows: Record<number, ClientRow[]> = { 2: [row(7, "Pine.SMOD")], 4: [row(9, "hut.smod")] };
const load = { tree: async () => nodes, folder: async (f: number) => rows[f] ?? [] };

test("a name opens the entry of its folder and file, in any case, through folders the name holds", async () => {
  assert.equal(folderOf(nodes, "entity\\TREE"), 2);
  assert.equal(folderOf(nodes, "Entity\\Shape"), null);
  assert.equal((await entryNamed(load, "Entity\\Tree", "pine.smod"))?.index, 7);
  assert.equal((await entryNamed(load, "Entity\\Building", "Old\\HUT.smod"))?.index, 9);
  assert.equal((await entryNamed(load, "Entity\\Building", "Old/hut.smod"))?.index, 9);
  assert.equal(await entryNamed(load, "Entity\\Tree", "oak.smod"), null);
  // Add offers the files of the folders below a list's folder too, named as the name holds them.
  assert.deepEqual(foldersUnder(nodes, 3), [{ index: 3, path: "" }, { index: 4, path: "Old" }]);
  assert.deepEqual(foldersUnder(nodes, 1).map((f) => f.path), ["", "Tree", "Building", "Building\\Old"]);
});

test("the Edit view loads on first use, only for a client's world, timeline or zone file in a tab", () => {
  const map = read("src/features/legacy/LegacyMap.tsx");
  assert.match(map, /const LegacyMapEdit = lazy\(\(\) => import\("\.\/LegacyMapEdit"\)\);/);
  // A map read only by passing over what the game would not (bytes after its last list, spawn counts that do not
  // fit) is shown with the reason and has no Edit view.
  assert.match(map, /const edits = \(kind === "world" \|\| kind === "tacticsZones" \|\| kind === "environmentPhases"\) && !read\?\.readOnly;/);
  assert.match(map, /<Badge tone="warn" title=\{read\.readOnly \?\? "Read as the client reads it;/);
  assert.match(read("src/features/AssetTab.tsx"), /<LegacyMap tabKey=\{tabKey\} archiveId=\{archiveId\} entry=\{entry\} \/>/);
  const edit = read("src/features/legacy/LegacyMapEdit.tsx");
  assert.match(edit, /openClientFile\(archiveId, row\)/, "the Client folder's own open path");
  assert.match(edit, /setDraft\(tabKey, d, markOf\(d\)\)/, "the tab keeps each answer's edits, also when the view closes");
  assert.match(edit, /return \(\) => \{\s*void commitNow\.current\(\);/, "a value being typed when the view closes is kept");
  assert.match(edit, /counted\(editInTurn\(tabKey, store, \(d\) => onBase\(next\(d\), shownView\.current\?\.base \?\? null\), call, labelsOf\(shownView\.current\)\)\)/, "edits in turn");
  assert.match(edit, /This tab's edits are kept/, "edits that no longer apply stay kept, with a choice");
  assert.doesNotMatch(edit, /were dropped/, "returning to the view never drops the list");
  assert.equal(edit.match(/counted\(\s*inTurn\(tabKey,/g)?.length, 5, "the first read, Save, Heights out, the error screen's Drop and the kept edits brought back, in turn");
  assert.doesNotMatch(edit, /invoke\(/, "through mapEditApi only");
});

test("the edits and saves send what the Rust commands take", () => {
  const api = read("src/lib/legacy/mapEditApi.ts");
  const rust = read("src-tauri/src/legacy/map_edit.rs");
  const commands: [string, string, string[]][] = [
    ["legacy_map_edit", "{ archiveId, entry, name, base, ops, list }", ["archive_id: u64", "entry: usize", "name: Option<String>", "base: Option<String>", "ops: Vec<Op>", "list: Option<String>"]],
    ["legacy_map_save", "{ archiveId, entry, name, seen, base, ops, target }", ["name: String", "seen: String", "base: String", "ops: Vec<Op>", "target: Option<PathBuf>"]],
    ["legacy_map_heights_out", "{ archiveId, entry, name, base, ops, target }", ["name: String", "base: String", "ops: Vec<Op>", "target: PathBuf"]],
  ];
  for (const [command, sent, taken] of commands) {
    assert.ok(api.includes(`("${command}", ${sent})`), `${command} sends ${sent}`);
    const params = new RegExp(`pub async fn ${command}\\(([^)]*)\\)`).exec(rust)?.[1] ?? "";
    for (const key of taken) assert.ok(params.includes(key), `${command} takes ${key}`);
    assert.match(read("src-tauri/src/lib.rs"), new RegExp(`legacy::map_edit::${command},`));
  }
  for (const op of ["Set", "Rename", "Add", "Delete", "Heights"]) {
    assert.match(rust, new RegExp(`\\n    ${op} \\{`), `Op::${op}`);
    assert.ok(api.includes(`op: "${op.toLowerCase()}"`), `MapOp ${op.toLowerCase()}`);
  }
  assert.match(rust, /#\[serde\(tag = "op", rename_all = "camelCase", rename_all_fields = "camelCase"\)\]/);
});

/** A tab's kept draft, and a call that answers each edit list as applied; the first answer waits until `release`. */
function tab() {
  let kept: MapDraft = { base: "b", seen: "s", ops: [], list: "place0" };
  const calls: MapDraft[] = [];
  let release!: () => void;
  const gate = new Promise<void>((r) => (release = r));
  const call = async (d: MapDraft) => {
    calls.push(d);
    if (calls.length === 1) await gate;
    if (d.ops.some((o) => o.op === "set" && o.value === "x")) throw new Error("Edit 2 was refused: x is not a number");
    return { base: d.base ?? "b", seen: "s", ops: d.ops } as MapEdit;
  };
  const store = { get: () => kept, set: (d: MapDraft) => void (kept = d) };
  return { store, calls, call, release, kept: () => kept };
}

const typed = (value: string): MapOp => ({ op: "set", list: "place0", row: 0, column: "x", value });

test("a slow edit, then a click on another list: the value is kept and the order holds", async () => {
  const t = tab();
  const blur = editInTurn("t1", t.store, (d) => ({ ...d, ops: [...d.ops, typed("5.5")] }), t.call);
  const click = editInTurn("t1", t.store, (d) => ({ ...d, list: "place2" }), t.call);
  const refused = editInTurn("t1", t.store, (d) => ({ ...d, ops: [...d.ops, typed("x")] }), t.call);
  const next = editInTurn("t1", t.store, (d) => ({ ...d, ops: [...d.ops, typed("7")] }), t.call);
  await new Promise((r) => setTimeout(r, 10));
  assert.equal(t.calls.length, 1, "the click waits for the edit before it");
  t.release();
  await Promise.all([blur, click, next]);
  await assert.rejects(refused, /Edit 2 was refused/);
  assert.deepEqual(
    t.calls.map((c) => [c.ops.map((o) => (o.op === "set" ? o.value : o.op)), c.list]),
    [[["5.5"], "place0"], [["5.5"], "place2"], [["5.5", "x"], "place2"], [["5.5", "7"], "place2"]],
  );
  assert.deepEqual(t.kept(), { base: "b", seen: "s", ops: [typed("5.5"), typed("7")], list: "place2" });
});

test("Enter, then leaving the view: the edit is there when the view opens again", async () => {
  const t = tab();
  void editInTurn("t2", t.store, (d) => ({ ...d, ops: [...d.ops, typed("5.5")] }), t.call);
  // The view closed; the one opening again reads what the tab keeps in turn, after the edit.
  const opened = inTurn("t2", async () => t.store.get());
  t.release();
  assert.deepEqual((await opened).ops, [typed("5.5")]);
});

test("an edit the file as it is now refused stays listed, through later answers and a save, until dropped", async () => {
  const refused = [{ op: typed("7"), why: "Edit 1 (X of row 1 of Buildings) was not applied: that row no longer holds what it held." }];
  const fresh = keptAfter({ base: null, seen: "s", ops: [typed("7"), typed("5")], list: "place0" }, { base: "n", seen: "s", ops: [typed("5")], refused } as MapEdit);
  assert.deepEqual(fresh, { base: "n", seen: "s", ops: [typed("5")], list: "place0", refused });
  assert.equal(markOf(fresh), UNSAVED);
  // A later edit in turn, on the new base: its answer refuses nothing, and the refused edit is still listed.
  let kept: MapDraft = { ...fresh, ops: [] };
  const store = { get: () => kept, set: (d: MapDraft) => void (kept = d) };
  const answer = async (d: MapDraft) => ({ base: d.base ?? "n", seen: "s", ops: d.ops }) as MapEdit;
  await editInTurn("t3", store, (d) => ({ ...d, ops: [typed("6")] }), answer);
  assert.deepEqual(kept.refused, refused);
  assert.equal(markOf({ ...kept, ops: [] }), UNSAVED);
  await editInTurn("t3", store, (d) => ({ ...d, ops: [], refused: [] }), answer);
  assert.equal(markOf(kept), null);
  const page = read("src/features/legacy/LegacyMapEdit.tsx");
  assert.match(page, /store\.set\(afterSave\(d, stepOf\(r\)\)\)/, "a save keeps them listed (afterSave)");
  assert.deepEqual(afterSave({ ...kept, ops: [typed("1")] }).refused, kept.refused);
  assert.match(page, /setNotApplied\(d\.refused \?\? \[\]\)/, "the view lists them");
});

test("an edit made on the view goes with the base of the reading the view shows, never with none", async () => {
  // The first edit of a tab, and the first after a save: the tab keeps no base yet.
  let kept: MapDraft = { base: null, seen: null, ops: [], list: "place0" };
  const sent: (string | null)[] = [];
  const store = { get: () => kept, set: (d: MapDraft) => void (kept = d) };
  const answer = async (d: MapDraft) => (sent.push(d.base), { base: d.base ?? "now", seen: "s", ops: d.ops }) as MapEdit;
  await editInTurn("t4", store, (d) => onBase({ ...d, ops: [typed("7")] }, "shown"), answer);
  await editInTurn("t4", store, (d) => onBase({ ...d, ops: [...d.ops, typed("8")] }, "other"), answer);
  assert.deepEqual(sent, ["shown", "shown"], "the view's reading first, then the tab's own base");
  const page = read("src/features/legacy/LegacyMapEdit.tsx");
  assert.match(page, /editInTurn\(tabKey, store, \(d\) => onBase\(next\(d\), shownView\.current\?\.base \?\? null\), call, labelsOf\(shownView\.current\)\)/, "every edit of the view goes through it");
  // Fix 3: the stuck screen lists what its "Drop the edits" also drops.
  const stuck = page.slice(page.indexOf("if (stuck)"), page.indexOf("if (!view) return <div"));
  assert.match(stuck, /\{listed\}/);
});

test("an edit refused because the file changed under it stays listed with its value, and the screens show it", async () => {
  let kept: MapDraft = { base: "old", seen: "s", ops: [typed("5")], list: "place0" };
  const store = { get: () => kept, set: (d: MapDraft) => void (kept = d) };
  const labels = { list: (k: string) => (k === "place0" ? "Buildings" : k), column: (_l: string, c: string) => c.toUpperCase() };
  // The tab's own save (or another tab) changed the file before the edit's turn came.
  const changed = async (): Promise<MapEdit> => Promise.reject({ code: "conflict", message: "0.wld changed since its edits began." });
  await assert.rejects(editInTurn("t5", store, (d) => ({ ...d, ops: [...d.ops, typed("7.25")] }), changed, labels), { code: "conflict" });
  assert.deepEqual(kept.ops, [typed("5")], "the kept edits as they were");
  assert.deepEqual(kept.refused?.map((r) => r.op), [typed("7.25")]);
  assert.match(kept.refused?.[0]?.why ?? "", /^Row 0 of Buildings: X "7\.25"\. Not applied: 0\.wld changed since its edits began\./);
  assert.equal(markOf(kept), UNSAVED);
  // A value the client would not read is still only refused, as before: nothing new is listed.
  const bad = async (): Promise<MapEdit> => Promise.reject({ code: "refused", message: "Edit 2 was refused: x is not a number" });
  await assert.rejects(editInTurn("t5", store, (d) => ({ ...d, ops: [...d.ops, typed("x")] }), bad));
  assert.equal(kept.refused?.length, 1);
  const page = read("src/features/legacy/LegacyMapEdit.tsx");
  const stuck = page.slice(page.indexOf("if (stuck)"), page.indexOf("if (!view) return <div"));
  assert.match(stuck, /\{listed && <p[^>]*>“Drop the edits” drops these too\.<\/p>\}/, "visible words, not only a title");
  const error = page.slice(page.indexOf("if (error)"), page.indexOf("if (stuck)"));
  assert.match(error, /\{listed\}/, "the error screen lists them");
  assert.match(error, /Drop them/, "and offers Drop");
});

test("Redo makes the gesture Undo took back again, exactly, and any other edit ends it", async () => {
  // Three edits: one alone, then a gesture of two (joined).
  const full: MapDraft = { base: "b", seen: "s", ops: [typed("1"), typed("2"), typed("3")], list: null, joined: [2] };
  const one = undoStep(full);
  assert.deepEqual(one.ops, [typed("1")], "Undo takes the gesture of two whole");
  assert.equal(one.joined, undefined);
  assert.deepEqual(one.undone, [[typed("2"), typed("3")]]);
  const none = undoStep(one);
  assert.deepEqual([none.ops, none.undone], [[], [[typed("2"), typed("3")], [typed("1")]]]);
  assert.equal(undoStep(none), none, "nothing left to take back: nothing changes");
  // Redo, last taken back first, gives the lists and their joins back as they were.
  assert.deepEqual(redoStep(none), one);
  assert.deepEqual(redoStep(redoStep(none)), full, "no trace is left once all is made again");
  assert.equal(redoStep(full), full, "nothing taken back: nothing changes");
  // Saved to the change list: no edit is left to save; what Undo took back before the save can still be made again,
  // and what was refused stays listed (Undo over the save itself: undoAfterSave.test.ts).
  const refusedOne = [{ at: 0, why: "x" }] as unknown as MapDraft["refused"];
  assert.deepEqual(afterSave({ ...one, list: "place0", refused: refusedOne }), { base: null, seen: null, ops: [], list: "place0", undone: one.undone, refused: refusedOne });
  assert.deepEqual(afterSave(full), { base: null, seen: null, ops: [], list: null });

  // In the tab: Undo and Redo keep what can be made again; a new edit ends it.
  const t = tab();
  t.release();
  await editInTurn("t2", t.store, (d) => ({ ...d, ops: [...d.ops, typed("1")] }), t.call);
  await editInTurn("t2", t.store, (d) => ({ ...d, ops: [...d.ops, typed("2")] }), t.call);
  await editInTurn("t2", t.store, undoStep, t.call);
  assert.deepEqual([t.kept().ops, t.kept().undone], [[typed("1")], [[typed("2")]]]);
  assert.deepEqual(t.calls.at(-1)!.ops, [typed("1")], "the file is asked for the list without the edit");
  await editInTurn("t2", t.store, redoStep, t.call);
  assert.deepEqual([t.kept().ops, t.kept().undone], [[typed("1"), typed("2")], undefined]);
  await editInTurn("t2", t.store, undoStep, t.call);
  await editInTurn("t2", t.store, (d) => ({ ...d, list: "place2" }), t.call);
  assert.deepEqual(t.kept().undone, [[typed("2")]], "choosing another list is no edit");
  await editInTurn("t2", t.store, (d) => ({ ...d, ops: [...d.ops, typed("7")] }), t.call);
  assert.equal(t.kept().undone, undefined, "a new edit: what was taken back cannot be made again");
  assert.deepEqual(redoStep(t.kept()).ops, [typed("1"), typed("7")]);
});

test("a step of both halves keeps what Redo can make again, and a Redo the file refuses is not listed as typed", async () => {
  // A gesture of both halves G (the log's), then a client edit B. Undo takes B, then G; Redo makes G, then B.
  const g = { from: 1, ops: [typed("g")] };
  let kept: MapDraft = { base: "b", seen: "s", ops: [typed("1"), typed("g"), typed("b")], list: null };
  const store = { get: () => kept, set: (d: MapDraft) => void (kept = d) };
  let refuse: unknown = null;
  const call = async (d: MapDraft) => {
    if (refuse) throw refuse;
    return { base: d.base ?? "b", seen: "s", ops: d.ops } as MapEdit;
  };
  await editInTurn("t4", store, undoStep, call);
  await editInTurn("t4", store, (d) => withoutGesture(d, g), call);
  assert.deepEqual([kept.ops, kept.undone], [[typed("1")], [[typed("b")]]], "the log's Undo keeps B to be made again");
  await editInTurn("t4", store, (d) => withGesture(d, g), call);
  assert.deepEqual(kept.undone, [[typed("b")]], "and so does its Redo");
  // The file changed under the tab: Redo is refused, nothing is listed as not applied, and Redo is still there.
  const before = kept;
  refuse = { code: "conflict", message: "the file changed" };
  await assert.rejects(editInTurn("t4", store, redoStep, call));
  assert.equal(kept, before);
  assert.equal(kept.refused, undefined);
  // The same for a Redo of both halves, whose edits come from the gesture log.
  await assert.rejects(editInTurn("t4", store, (d) => withGesture(d, { from: 2, ops: [typed("h")] }), call));
  assert.equal(kept.refused, undefined);
  // A typed edit refused the same way is listed, as before.
  await assert.rejects(editInTurn("t4", store, (d) => ({ ...d, ops: [...d.ops, typed("9")] }), call));
  assert.equal(kept.refused?.length, 1);
  assert.deepEqual(kept.undone, [[typed("b")]], "a refused edit ends nothing");
  refuse = null;
  await editInTurn("t4", store, redoStep, call);
  assert.deepEqual([kept.ops, kept.undone], [[typed("1"), typed("g"), typed("b")], undefined]);
});

test("the edits a stopped save kept come back as the tab's own, on the file they began on", () => {
  const op: MapOp = { op: "set", list: "place0", row: 0, column: "x", value: "5.5", held: "aa" };
  const left = { words: "The program stopped during a save.", title: "world\\0.wld", base: "b1", ops: [op] };
  const listed = [{ op, why: "not applied" }];
  const back = broughtBack({ ...NO_DRAFT, list: "place0", seen: "old", undone: [[op]], refused: listed }, left);
  assert.deepEqual(back, { base: "b1", seen: null, ops: [op], list: "place0", name: "world\\0.wld", refused: listed });
  assert.equal(markOf(back!), UNSAVED, "brought back, they are not saved");
  // A tab with edits of its own keeps them: nothing is brought back over them.
  assert.equal(broughtBack({ ...NO_DRAFT, ops: [op] }, left), null);
  // The page offers them and never brings them back unasked; the tab's edits are looked at in turn, when it acts,
  // and what was kept goes only once the tab holds them.
  const edit = readFileSync(new URL("../../src/features/legacy/LegacyMapEdit.tsx", import.meta.url), "utf8");
  assert.match(edit, /useEffect\(\(\) => void askLeft\(false\), \[askLeft\]\)/);
  assert.match(edit, /inTurn\(tabKey, async \(\) => \{\s*const back = broughtBack\(store\.get\(\), l\);\s*if \(back\) store\.set\(back\);/);
  // What was kept on the disk is forgotten only once the file took the edits: a reading that failed keeps it there.
  // So does a reading that took only some of them: the others are only listed in the tab.
  assert.match(edit, /load\(\)\.then\(\(read\) => \(read && \(store\.get\(\)\.refused\?\.length \?\? 0\) <= back \? askLeft\(true\) : toast\("warn", read \? "The kept edits are this tab's now, and some do not apply to the file as it is: they are listed here, and all of them stay kept on the disk too/);
  assert.match(edit, /: "The kept edits are this tab's now, and they do not apply to the file as it is: they stay kept on the disk too/);
  assert.match(edit, /shown\(v, now\);\s*return true;\s*\} catch \(e\) \{\s*if \(!live\.current\) return false;/);
});

test("a value being typed in the Edit table is not lost when its row scrolls away or another cell is opened", () => {
  const edit = readFileSync(new URL("../../src/features/legacy/LegacyMapEdit.tsx", import.meta.url), "utf8");
  // The row being typed in stays in the page however far the list is scrolled, so its field is never taken away
  // with a value in it (withKept, as the tile view keeps its picked row).
  assert.match(edit, /const typedRow = cell && !\("names" in cell\) \? cell\.row : undefined;/);
  assert.match(edit, /rangeExtractor: \(r: Range\) => withKept\(defaultRangeExtractor\(r\), \[typedRow\], rows\.length\)/);
  assert.deepEqual(withKept([40, 41, 42], [3], 100), [3, 40, 41, 42], "a row far above the window is drawn with it");
  assert.deepEqual(withKept([40, 41, 42], [undefined], 100), [40, 41, 42]);
  // Another cell opened hands the one still open on first; none opens while an edit is on its way.
  assert.match(edit, /const openCell = \(next: Cell\) => \{\s*if \(busy\) return;\s*if \(typing\.current\) void commit\(\);\s*type\(next\);\s*\};/);
  // A name's pencil opens its field the same way.
  assert.match(edit, /onClick=\{\(\) => openCell\(\{ names: names\.key, at: i, text: n \}\)\}/);
  assert.doesNotMatch(edit, /onClick=\{\(\) => type\(\{/);
  // A value that is refused, and not kept listed, goes back into its field, marked; left as it is, it is not sent again.
  assert.match(edit, /if \(!kept && live\.current && typing\.current === null && \(store\.get\(\)\.refused\?\.length \?\? 0\) === listed\) type\(\{ \.\.\.cell, refused: cell\.text \}\);/);
  assert.match(edit, /if \(cell\.refused === cell\.text\) return Promise\.resolve\(true\);/);
  assert.equal(edit.match(/\{\.\.\.refusedIn\(cell\)\}/g)?.length, 2, "the row's field and the name's field both say it");
  // A save with a value still in its field hands it on first, and stops when it is refused.
  assert.match(edit, /if \(open && open\.refused === open\.text\) return say\("warn", `"\$\{open\.text\}" was not kept and is still in its field/);
  assert.match(edit, /if \(e\.key === "Enter" && typing\.current\?\.refused !== typing\.current\?\.text\) void commit\(\);/);
  assert.match(edit, /if \(open && !\(await commitNow\.current\(\)\)\) return false;\s*\/\/ Nothing to write[^\n]*\n\s*if \(!shownView\.current\?\.changed\)/);
  // A file taken out lets its name go with the click, and no file is taken out or added while an edit is on its way:
  // a second click would act on the file that moved into the slot.
  assert.match(edit, /const at = picked\.name;\s*if \(at === null \|\| taking\.current\) return;\s*taking\.current = true;\s*setPicked\(\(p\) => \(\{ \.\.\.p, name: null \}\)\);\s*void ask\(\(d\) => \(\{ \.\.\.d, ops: \[\.\.\.d\.ops, \{ op: "delete", list: current\.key, at \}\] \}\)\)\.finally\(\(\) => void \(taking\.current = false\)\);/);
  assert.match(edit, /icon=\{Trash2\}\s*disabled=\{busy\}\s*onClick=\{\(\) => \{\s*\/\/ One at a time/);
  assert.match(edit, /onClick=\{\(\) => openCell\(\{ row: r, column: k, text: rows\[r\]\?\.\[k\] \?\? "" \}\)\}/);
  // A tab closed with edits that change nothing is told so, not that they do not apply.
  assert.match(edit, /"Its edits leave the file as it is, so there is nothing to save: undo them in its Edit view, or change something\."/);
});
