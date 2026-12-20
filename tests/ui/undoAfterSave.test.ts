// Undo and Redo of the client's map after a save. A save of the tab's edits is kept as a step (map_edit_steps.rs):
// with no edit of its own left, Undo steps back over the last save (the change list holds the map as it was before
// it), that save's edits are the tab's again, and the ordinary Undo takes the last one back. What Undo took back before
// a save can still be made again after it. A save the studio no longer holds is forgotten with those before it, and
// Undo stops there. The gestures of both halves follow their edits through a save and back.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { NO_DRAFT, UNSAVED, afterSave, backInTurn, broughtBack, canStepBack, editInTurn, isGone, markOf, putBack, redoStep, stepOf, steppedBack, undoStep, withoutPast, withoutSteps, type MapBack, type MapDraft, type MapEdit, type MapLeft, type MapOp, type SavedStep } from "../../src/lib/legacy/mapEditApi.ts";
import { historyOf, nextWords } from "../../src/features/servermap/historySteps.ts";
import { next, nextOverSave, recorded, savedOver, stepped, steppedBackOver, withGesture, withoutGesture, type Log } from "../../src/features/servermap/tools/gestureLog.ts";
import { opWords } from "../../src/lib/legacy/mapEditApi.ts";
import { DEFAULT_MB, MOST_MB, heldWords, typedMb } from "../../src/features/servermap/historyMemory.ts";
import { memoryChanged, onMemoryChanged } from "../../src/lib/legacy/mapEditApi.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const op = (row: number): MapOp => ({ op: "removeRow", list: "npcs", row });
const tab = (start: MapDraft) => {
  let kept = start;
  return { store: { get: () => kept, set: (d: MapDraft) => void (kept = d) }, kept: () => kept };
};
const back = (base: string): MapBack => ({ changes: {} as MapBack["changes"], base, seen: "seen-now", message: "stepped back" });

test("a save keeps its edits as a step, and what Undo took back before it can still be made again", () => {
  const d: MapDraft = { base: "b0", seen: "s0", ops: [op(1), op(2), op(3)], list: "npcs", joined: [2], undone: [[op(9)]] };
  const saved = afterSave(d, 7);
  assert.deepEqual(saved, { base: null, seen: null, ops: [], list: "npcs", undone: [[op(9)]], past: [{ step: 7, base: "b0", ops: [op(1), op(2), op(3)], joined: [2] }] });
  assert.equal(markOf(saved), null, "nothing is left to save");
  assert.ok(canStepBack(saved));
  // Redo after the save makes the edit again, on the saved map, as an edit that is not saved.
  const again = redoStep(saved);
  assert.deepEqual([again.ops, again.undone, again.past?.length], [[op(9)], undefined, 1]);
  assert.equal(markOf(again), UNSAVED);
  assert.ok(!canStepBack(again), "an edit of the tab's own is taken back first");
  // A second save joins the first; each keeps the file its edits began on.
  const twice = afterSave({ ...again, base: "b1", seen: "s1" }, 8);
  assert.deepEqual(twice.past?.map((s) => [s.step, s.base, s.ops.length]), [[7, "b0", 3], [8, "b1", 1]]);
});

test("a save that was not kept ends the saves before it; one that staged nothing leaves them", () => {
  const past: SavedStep[] = [{ step: 1, base: "b0", ops: [op(1)] }];
  const d: MapDraft = { base: "b1", seen: "s", ops: [op(2)], list: null, past };
  // Not kept (too large for the history memory, or it could not be read): Undo cannot pass it, so nothing before it either.
  assert.deepEqual(afterSave(d, null), { base: null, seen: null, ops: [], list: null });
  assert.deepEqual(afterSave(d), { base: null, seen: null, ops: [], list: null }, "the same with no answer about a step");
  // Staged nothing: the file is as the last save left it.
  assert.deepEqual(afterSave(d, "same").past, past);
  // How a save's answer is read.
  assert.equal(stepOf({ changes: {}, step: 4 }), 4);
  assert.equal(stepOf({ changes: {} }), null);
  assert.equal(stepOf({ changes: null }), "same");
});

test("Undo with no edit left steps back over the last save: its edits are the tab's again, not saved", async () => {
  const first = afterSave({ base: "b0", seen: "s0", ops: [op(1), op(2)], list: null }, 3);
  const second = afterSave({ ...first, base: "b1", seen: "s1", ops: [op(5), op(6), op(7)], joined: [2] }, 4);
  const t = tab(second);
  const asked: number[] = [];
  const call = async (s: SavedStep) => (asked.push(s.step), back(s.base));
  assert.deepEqual((await backInTurn("u1", t.store, call))?.base, "b1");
  assert.deepEqual(asked, [4], "the last save, by its step");
  assert.deepEqual(t.kept(), { base: "b1", seen: "seen-now", ops: [op(5), op(6), op(7)], list: null, joined: [2], past: [{ step: 3, base: "b0", ops: [op(1), op(2)] }] });
  assert.equal(markOf(t.kept()), UNSAVED, "they are edits again");
  // The tab has edits of its own now: nothing more is stepped back over until they are taken back.
  assert.equal(await backInTurn("u1", t.store, call), null);
  assert.deepEqual(asked, [4]);
  // The ordinary Undo then takes the save's last gesture back (two joined edits), and Redo makes it again.
  t.store.set(undoStep(t.kept()));
  assert.deepEqual([t.kept().ops, t.kept().undone], [[op(5)], [[op(6), op(7)]]]);
  t.store.set(undoStep(t.kept()));
  assert.ok(canStepBack(t.kept()), "all of that save taken back: the save before it is next");
  await backInTurn("u1", t.store, call);
  assert.deepEqual(asked, [4, 3]);
  assert.deepEqual([t.kept().ops, t.kept().past, t.kept().base], [[op(1), op(2)], undefined, "b0"]);
  assert.deepEqual(t.kept().undone, [[op(6), op(7)], [op(5)]], "what Redo can make again stays, behind them");
  t.store.set(undoStep(undoStep(t.kept())));
  assert.deepEqual([t.kept().ops, canStepBack(t.kept()), markOf(t.kept())], [[], false, null], "back at the file before every edit");
  // Every step made again gives the edits of both saves, in order.
  let d = t.kept();
  for (let i = 0; i < 4; i++) d = redoStep(d);
  assert.deepEqual(d.ops, [op(1), op(2), op(5), op(6), op(7)]);
  assert.deepEqual(d.joined, [4], "the gesture of two is one step again");
});

test("a step back that is refused changes nothing; a save the studio no longer holds is forgotten with those before it", async () => {
  const d = afterSave(afterSave({ base: "b0", seen: "s", ops: [op(1)], list: null }, 1), "same");
  const two = afterSave({ ...d, base: "b1", ops: [op(2)] }, 2);
  const t = tab(two);
  // The file changed since (another tab, the change list): the tab keeps what it kept, and Undo can be tried again.
  await assert.rejects(backInTurn("u2", t.store, async () => Promise.reject({ code: "conflict", message: "changed since" })), { code: "conflict" });
  assert.equal(t.kept(), two);
  // No longer held: said once, and Undo then has nothing more to take back.
  const gone = { code: "gone", message: "The studio no longer holds it" };
  assert.ok(isGone(gone) && !isGone({ code: "conflict" }) && !isGone(null) && !isGone("gone"));
  await assert.rejects(backInTurn("u2", t.store, async () => Promise.reject(gone)), gone);
  assert.deepEqual(t.kept(), withoutPast(two));
  assert.ok(!canStepBack(t.kept()));
  assert.equal(await backInTurn("u2", t.store, async () => assert.fail("nothing to ask for")), null);
});

test("a save stepped back over gives its edits back whatever the tab holds by then", async () => {
  const one = afterSave({ base: "b0", seen: "s", ops: [op(1), op(2)], joined: [1], list: null }, 1);
  const two = afterSave({ ...one, base: "b1", ops: [op(3)] }, 2);
  // While the step back over save 2 was asked for, the tab took an edit outside its turn: it was made on the saved
  // map, so it comes after the save's own edits, and its mark moves with it.
  const t = tab(two);
  const answered = await backInTurn("u3", t.store, async () => (t.store.set({ ...t.kept(), ops: [op(8), op(9)], joined: [1] }), back("b1")));
  assert.ok(answered);
  assert.deepEqual(t.kept().ops, [op(3), op(8), op(9)]);
  assert.deepEqual(t.kept().joined, [2]);
  assert.equal(t.kept().base, "b1");
  assert.deepEqual(t.kept().past?.map((s) => s.step), [1]);
  // The save asked about is the one put back, also when the tab forgot it meanwhile; the saves after it go.
  const three = afterSave({ ...two, base: "b2", ops: [op(4)] }, 3);
  assert.deepEqual(putBack(withoutPast(three), three.past![1], { base: "b1", seen: "s" }).ops, [op(3)]);
  const mid = putBack(three, three.past![1], { base: "b1", seen: "s" });
  assert.deepEqual([mid.ops, mid.past?.map((s) => s.step)], [[op(3)], [1]]);
  // The plain case is as before: the save's edits and marks, on the file they began on.
  assert.deepEqual(putBack(one, one.past![0], { base: "b0", seen: "s" }), steppedBack(one, { base: "b0", seen: "s" }));
  assert.deepEqual(steppedBack(one, { base: "b0", seen: "s" }).joined, [1]);
});

test("the tab forgets the saves the history memory let go, and the ones before them", () => {
  const past: SavedStep[] = [1, 2, 3, 4].map((step) => ({ step, base: `b${step}`, ops: [op(step)] }));
  const d: MapDraft = { ...NO_DRAFT, past };
  assert.equal(withoutSteps(d, []), d);
  assert.equal(withoutSteps(d, [9]), d, "not one of its own");
  assert.deepEqual(withoutSteps(d, [1, 2]).past?.map((s) => s.step), [3, 4]);
  // A newer one gone takes the older ones with it: Undo could never reach them.
  assert.deepEqual(withoutSteps(d, [3]).past?.map((s) => s.step), [4]);
  assert.deepEqual(withoutSteps(d, [4]), NO_DRAFT);
  // Stepping back with edits of its own, or with no save, changes nothing.
  assert.equal(steppedBack({ ...d, ops: [op(7)] }, { base: "x", seen: "y" }).ops.length, 1);
  assert.equal(steppedBack(NO_DRAFT, { base: "x", seen: "y" }), NO_DRAFT);
});

test("what is kept on the disk for a crash is the edits alone, and edits brought back keep the saves behind them", () => {
  const keeping = read("src/features/servermap/unsaved/keeping.ts");
  assert.match(keeping, /unsavedKeepClient\(map, d\.base \?\? "", count, \{ \.\.\.d, undone: undefined, past: undefined \}\)/, "the saves are held for this run of the studio only");
  const past: SavedStep[] = [{ step: 1, base: "b0", ops: [op(1)] }];
  const left = { title: "0.wld", base: "b1", ops: [op(2)] } as unknown as MapLeft;
  assert.deepEqual(broughtBack({ ...NO_DRAFT, past }, left)?.past, past);
});

test("the History panel lists a save's steps under the tab's own, and the buttons name the next step", () => {
  const saved = afterSave({ base: "b0", seen: "s", ops: [op(1), op(2), op(3)], list: null, joined: [2] }, 1);
  const h = historyOf({ draft: { ...saved, base: "b1", ops: [op(4)] } });
  assert.deepEqual(h.steps.map((s) => [s.words, s.at, !!s.saved]), [
    [opWords(op(4)), 3, false],
    [`${opWords(op(2))}, and 1 more with it`, 2, true],
    [opWords(op(1)), 1, true],
  ]);
  assert.deepEqual([h.done, h.savedAt], [3, [2]], "two steps were done at the save");
  assert.match(h.notes.at(-1) ?? "", /Undo steps back over that save first/);
  // Right after the save: now stands at the save.
  const at = historyOf({ draft: saved });
  assert.deepEqual([at.done, at.savedAt, at.steps.length], [2, [2], 2]);
  assert.deepEqual(historyOf({ draft: { ...NO_DRAFT, ops: [op(1)] } }).savedAt, []);

  // The next Undo and Redo, in the same words.
  assert.deepEqual(nextWords({ draft: null }), { overSave: false });
  assert.deepEqual(nextWords({ draft: { ...saved, base: "b1", ops: [op(4)] } }), { undo: opWords(op(4)), overSave: false });
  assert.deepEqual(nextWords({ draft: saved }), { undo: `${opWords(op(2))}, and 1 more with it`, overSave: true });
  const undone = undoStep({ ...saved, base: "b1", ops: [op(4), op(5)] });
  assert.deepEqual(nextWords({ draft: undone }), { undo: opWords(op(4)), redo: opWords(op(5)), overSave: false });
  assert.deepEqual(nextWords({ draft: afterSave(undone, 2) }), { undo: opWords(op(4)), redo: opWords(op(5)), overSave: true }, "Redo after a save");

  const panel = read("src/features/servermap/HistoryPanel.tsx");
  assert.match(panel, /savedAt\.has\(s\.at\) && <p[^>]*>\{saved\}<\/p>/);
  assert.match(panel, /saved="saved: the steps below are in the change list"/);
  assert.match(panel, /\{memory && <p>\{heldWords\(memory\)\}<\/p>\}/, "and what the history memory holds");
});

test("a gesture of both halves follows its edits through a save and back", () => {
  const log: Log = { done: [], undone: [] };
  // One edit alone, then a gesture of both halves (two client edits at place 1, the table at revision 5).
  const g = { revision: 5, from: 1, ops: [op(2), op(3)], about: "Ladder 2 moved, with its server ladder" };
  let d: MapDraft = { base: "b0", seen: "s", ops: [op(1), op(2), op(3)], list: null, joined: [2] };
  recorded(log, g);
  assert.equal(next(log, "Undo", 5, d)?.about, g.about);

  // Saved: the tab's list is empty, and the gesture is no longer the next step of anything.
  savedOver(log, d.ops.length, 1);
  d = afterSave(d, 1);
  assert.deepEqual([log.done, log.saved?.length], [[], 1]);
  assert.equal(next(log, "Undo", 5, d), null);
  // An edit made after the save at the gesture's old place, with its very words, is not taken for it: the server's
  // saved step is not undone with it.
  const same: MapDraft = { ...d, base: "b1", ops: [op(9), op(2), op(3)], joined: [2] };
  assert.equal(next(log, "Undo", 5, same), null);
  assert.equal(nextWords({ draft: same, log, revision: 5 }).undo, `${opWords(op(2))}, and 1 more with it`);

  // The table's next Undo would take the gesture's server half while its client half is in the save: that is known,
  // so Undo steps back over the save first (useMapTools.ts `stepBoth`). Not once the table stepped, the tab has an
  // edit of its own, the tab no longer keeps that save, or the gesture was not the save's last edit.
  assert.equal(nextOverSave(log, 5, d)?.about, g.about);
  assert.equal(nextOverSave(log, 6, d), null, "the table is not as the gesture left it");
  assert.equal(nextOverSave(log, 5, same), null, "an edit since the save comes first");
  assert.equal(nextOverSave(log, 5, { ...d, past: [] }), null);
  assert.equal(nextOverSave(log, 5, { ...d, past: [{ ...d.past![0]!, step: 7 }] }), null, "another save is the tab's last");
  assert.equal(nextOverSave({ done: [], undone: [], saved: [{ done: [g], count: 4, step: 1 }] }, 5, d), null, "an edit after the gesture was saved with it");
  // A step back over a save the log does not hold changes nothing.
  steppedBackOver(log, 9);
  assert.deepEqual([log.done, log.saved?.length], [[], 1]);

  // Undo steps back over the save: the gesture is the next step again, both halves as one.
  steppedBackOver(log, 1);
  assert.equal(nextOverSave(log, 5, d), null);
  d = steppedBack(d, { base: "b0", seen: "s" });
  assert.equal(next(log, "Undo", 5, d)?.about, g.about);
  assert.deepEqual(nextWords({ draft: d, log, revision: 5 }), { undo: g.about, overSave: false, bothUndo: true });
  assert.deepEqual(historyOf({ draft: d, log, revision: 5 }).steps.map((s) => s.both), [true, false]);

  // Taken back whole (the table at revision 6 then), then saved: Redo makes both halves again on the saved map.
  const taken = next(log, "Undo", 5, d)!;
  d = withoutGesture(d, taken);
  stepped(log, "Undo", taken, 6, d.undone?.length ?? 0);
  assert.deepEqual(d.ops, [op(1)]);
  savedOver(log, d.ops.length, 2);
  d = afterSave(d, 2);
  const again = next(log, "Redo", 6, d);
  assert.equal(again?.from, 0, "it begins where the tab's list begins now");
  d = withGesture(d, again!);
  assert.deepEqual([d.ops, d.joined, d.past?.map((s) => s.step)], [[op(2), op(3)], [1], [2]]);
  // Stepping back over that save puts the undone gesture at its old place again.
  const log2: Log = { done: [], undone: [{ ...g, revision: 6, redos: 0 }] };
  savedOver(log2, 1, 3);
  assert.equal(log2.undone[0]?.from, 0);
  steppedBackOver(log2, 3);
  assert.equal(log2.undone[0]?.from, 1);
  // A save that was not kept ends the saves kept before it; one that staged nothing leaves them.
  const log3: Log = { done: [g], undone: [], saved: [{ done: [], count: 2, step: 4 }] };
  savedOver(log3, 3, "same");
  assert.deepEqual([log3.done, log3.saved?.length], [[], 1]);
  savedOver(log3, 0, null);
  assert.equal(log3.saved, undefined);
  steppedBackOver(log3, 4);
  assert.deepEqual(log3.done, []);
  // Stepping back over an older save than the log's last (the studio let the later ones go): they leave with it.
  const log4: Log = { done: [], undone: [], saved: [{ done: [g], count: 3, step: 5 }, { done: [], count: 1, step: 6 }] };
  steppedBackOver(log4, 5);
  assert.deepEqual([log4.done, log4.saved], [[g], []]);
});

test("the history memory is a whole number of megabytes the studio takes, set in Settings and said in words", () => {
  assert.deepEqual(typedMb(" 512 "), { mb: 512 });
  assert.deepEqual(typedMb("0"), { mb: 0 });
  assert.deepEqual(typedMb(String(MOST_MB)), { mb: MOST_MB });
  for (const bad of ["", "-1", "1.5", "12 MB", "1e3", "0x10"]) assert.ok("why" in typedMb(bad), bad);
  assert.match((typedMb(String(MOST_MB + 1)) as { why: string }).why, /The most is 16,384 MB/);
  // The studio's own numbers, as map_edit_steps.rs has them.
  const steps = read("src-tauri/src/legacy/map_edit_steps.rs");
  assert.match(steps, new RegExp(`pub\\(crate\\) const DEFAULT_MB: u32 = ${DEFAULT_MB};`));
  assert.match(steps, new RegExp(`pub\\(crate\\) const MOST_MB: u32 = ${MOST_MB.toLocaleString("en-US").replace(",", "_")};`));
  assert.equal(heldWords({ saves: 0, bytes: 0, budgetMb: 0 }), "The history memory is set to 0 MB: no save is kept, so Undo stops at each save.");
  assert.match(heldWords({ saves: 1, bytes: 0, budgetMb: 256 }), /holds 1 save of the open clients' maps: 0 MB of 256 MB\. When it is full/);
  assert.match(heldWords({ saves: 3, bytes: 5 * 1048576 + 600000, budgetMb: 256 }), /holds 3 saves .*: 5\.6 MB of 256 MB/);
  assert.match(heldWords({ saves: 2, bytes: 2000, budgetMb: 64 }), /under 0\.1 MB of 64 MB/);
  // Settings shows it, and the size is in force at once. The History panel has the field too, beside what the
  // memory holds, and the words of a save not kept point there.
  assert.match(read("src/features/Settings.tsx"), /<Panel title="Undo after a save">\s*<HistoryMemorySetting \/>\s*<\/Panel>/);
  assert.match(read("src/features/servermap/HistoryPanel.tsx"), /\{memory && <HistoryMemorySetting compact \/>\}/);
  assert.match(steps, /the history memory is set to 0 MB \(in the \\\s+History panel\)\./);
  assert.ok(!/in Settings\)/.test(steps), "no words send the user to a page that may not open");
  const setting = read("src/features/servermap/HistoryMemorySetting.tsx");
  assert.match(setting, /if \("why" in typed\) return setWhy\(typed\.why\);/, "a size that is not one is not sent, and stays in the field");
  assert.match(setting, /await api\.prefsSetHistoryMb\(typed\.mb\);\s+memoryChanged\(\);\s+await read\(true\);/);
  // A size being typed is not replaced by a reading another tab's save set off.
  assert.match(setting, /if \(over \|\| !typing\.current\) \(setText\(String\(h\.budgetMb\)\), \(typing\.current = false\)\);/);
  assert.match(setting, /const stop = onMemoryChanged\(\(\) => void read\(false\)\);/);
  // Those shown what the memory holds are told, and read it again: a History panel left open said the old size.
  let told = 0;
  const stop = onMemoryChanged(() => told++);
  memoryChanged();
  stop();
  memoryChanged();
  assert.equal(told, 1);
  const heldHook = read("src/features/servermap/useHistoryHeld.ts");
  assert.match(heldHook, /useEffect\(\(\) => onMemoryChanged\(\(\) => setTold\(\(n\) => n \+ 1\)\), \[\]\);/);
  assert.match(heldHook, /\}, \[on, steps, tabKey, told\]\);/);
  // A save and a step back tell them too: another tab's save may have needed the room of this tab's.
  const mapApi = read("src/lib/legacy/mapEditApi.ts");
  assert.match(mapApi, /invoke<MapSaved>\("legacy_map_save", \{[^}]+\}\)\.then\(telling\),/);
  assert.match(mapApi, /invoke<MapBack>\("legacy_map_step_back", \{[^}]+\}\)\.then\(telling\),/);
  assert.match(read("src-tauri/src/commands/prefs.rs"), /crate::legacy::map_edit::steps::fit\(mb\);/);
  assert.ok(read("src-tauri/src/lib.rs").includes("prefs_cmd::prefs_set_history_mb,"));
});

test("an edit after a step back goes to the file the save's edits began on", async () => {
  const saved = afterSave({ base: "b0", seen: "s0", ops: [op(1), op(2)], list: null }, 1);
  const t = tab(saved);
  await backInTurn("u3", t.store, async (s) => back(s.base));
  const sent: [string | null, number][] = [];
  const call = async (d: MapDraft) => (sent.push([d.base, d.ops.length]), { base: d.base ?? "?", seen: "s1", ops: d.ops }) as MapEdit;
  await editInTurn("u3", t.store, undoStep, call);
  assert.deepEqual(sent, [["b0", 1]], "the file is asked for the save's edits without the last");
  assert.deepEqual([t.kept().ops, t.kept().undone], [[op(1)], [[op(2)]]]);
});

test("the pages step back over a save before the ordinary Undo, and say what they did", () => {
  const map = read("src/features/servermap/MapPage.tsx");
  assert.match(map, /const undoHalf = halfOf\(cp\.mv\.edits > 0 \|\| cp\.mv\.back > 0, !!state\?\.canUndo, /, "Undo is on while a save can be stepped back over");
  assert.match(map, /verb === "Undo" \? cp\.mv\.ready\(\)\.then\(\(ok\) => ok && t\.step\(verb\)\.then\(\(both\) => both \|\| cp\.mv\.undo\(\)\)\)/, "the step back first, then a gesture of both halves whole, else the client's own");
  assert.match(map, /const clientMark = `\$\{cp\.mv\.edits\}:\$\{cp\.mv\.redos\}:\$\{cp\.mv\.back\}`/);
  const move = read("src/features/legacy/useMove3D.ts");
  assert.match(move, /backInTurn\(tabKey, store, \(s, d\) => \(\(over = s\.step\), mapEditApi\.stepBack\(archiveId, entry, d\.name \?\? null, s\.step\)\)\)/);
  assert.match(move, /if \(mapTable !== null\) steppedBackOver\(logOf\(mapTable\), over\);/, "the tab's table, also where the view pairs no ladders (the map page)");
  // A gesture of both halves is known by the tab's list as it is kept that instant: the picture's own is a render
  // behind right after the step back, and the gesture would be stepped by its client half alone.
  const tools = read("src/features/servermap/tools/useMapTools.ts");
  assert.match(tools, /return nextGesture\(logOf\(l\.tableId\), verb, revisionOf\(l\.tableId\), l\.client\.now\(\)\);/);
  assert.match(move, /now: \(\) => store\.get\(\),/);
  assert.match(map, /edit: cp\.mv\.edit, now: cp\.mv\.now, ready: cp\.mv\.ready,/);
  // The table's own Undo (its buttons, its keys, the server's list in History) steps back over the save too, when
  // the step it would take is the server half of a gesture the save holds. Refused, nothing changes, the server's
  // half included, and it is said; asked again over the same save, the table steps alone, which is said too.
  assert.match(tools, /if \(!\(await l\.client\.ready\(\)\)\) \{\s+const again = over !== null && refusedOver\.current === over;\s+\/\/ Taken alone once[^\n]+\s+refusedOver\.current = again \? null : over;/);
  assert.match(tools, /else l\.say\(`Undo did not step back over the last save of the client's map, so "\$\{saved\.about\}" was not taken back and nothing changed\. Undo again takes back its server half alone: its client half then stays as it was saved`\);\s+return !again;/);
  // Stepped back, and the gesture is not among the save's edits after all: said, and the table does not step alone.
  assert.match(tools, /if \(!g\) \{[^}]*if \(saved\) l\.say\(`Undo stepped back over the last save of the client's map: [^`]+`\);\s+return !!saved;\s+\}/);
  assert.match(tools, /stepLinks\.set\(id, \(verb\) => \(linked\(verb\) \? \(\) => stepWhole\(verb\) : null\)\);/);
  assert.match(tools, /stepBoth\(verb\)\.then\(\(both\) => both \|\| latest\.current\.run\(\(\) => \(verb === "Undo" \? api\.tableUndo : api\.tableRedo\)\(latest\.current\.tableId\)\)\)/);
  // The Terrain tools' own Undo and Redo are the page's: a gesture of both halves is whole there too.
  assert.match(map, /undo=\{\(\) => void stepClient\("Undo"\)\} edits=\{cp\.mv\.edits\} back=\{cp\.mv\.back\} redo=\{\(\) => void stepClient\("Redo"\)\}/);
  assert.match(move, /keepChanges\(\{ \.\.\.b\.changes, replaced: \[\] \}\);\s+toast\("info", b\.message, "message"\)/, "the change list is drawn again, and the step back is said");
  assert.match(move, /return \(async \(\) => \(await ready\(\)\) && /, "Undo waits for the step back");
  const half = read("src/features/servermap/clientHalf.ts");
  assert.match(half, /const left = afterSave\(d, stepOf\(r\)\);/);
  assert.match(half, /savedOver\(logOf\(tableId\), d\.ops\.length, stepOf\(r\)\);/);
  const edit = read("src/features/legacy/LegacyMapEdit.tsx");
  assert.match(edit, /const undo = async \(\) => \(!canStepBack\(store\.get\(\)\) \|\| \(await stepBack\(\)\)\) && /);
  // The backend names the commands the page calls.
  const lib = read("src-tauri/src/lib.rs");
  for (const c of ["legacy_map_step_back", "legacy_map_history_held"]) assert.ok(lib.includes(`legacy::map_edit::${c},`), c);
  const api = read("src/lib/legacy/mapEditApi.ts");
  assert.match(api, /invoke<MapBack>\("legacy_map_step_back", \{ archiveId, entry, name, step \}\)/);
  assert.match(api, /invoke<HistoryHeld>\("legacy_map_history_held", \{ steps \}\)/);
});
