// The History panel's other two lists. The server map's own steps, in the words its table gives each
// (session/step_words.rs), with where its last save stands and how many it keeps. And the list's folders and labels
// (the editor's own record, outline.ts): every change of them is a step Undo takes back and Redo makes again, on the
// page's own Undo and Redo, which step whichever of the three changed last.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { MOST_GESTURES, historyOf, listHistory, tableHistory, walkNext, walkTo } from "../../src/features/servermap/historySteps.ts";
import { NO_STEPS, STEPS_MOST, folderAdded, folderName, folderSet, layerWords, stepMade, stepTaken, type Folder, type Kept, type OutlineSteps } from "../../src/features/servermap/outline.ts";
import type { Log } from "../../src/features/servermap/tools/gestureLog.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("the server map's steps are listed in its table's words, with the save's place and the most it keeps", () => {
  const h = tableHistory({ undo: ["Changed x of row 3 of ladders", "Added row 7 to npcs"], redo: ["Removed row 1 of portals", "Changed row 0 of ladders: x, z"], undoCount: 2, redoCount: 2, most: 500, savedAt: 1 });
  assert.deepEqual(h.steps.map((s) => [s.words, s.at, s.undone]), [
    ["Changed row 0 of ladders: x, z", 4, true],
    ["Removed row 1 of portals", 3, true],
    ["Changed x of row 3 of ladders", 2, false],
    ["Added row 7 to npcs", 1, false],
  ]);
  assert.deepEqual([h.done, h.savedAt], [2, [1]], "the next Redo stands right above now; the save under the newer step");
  assert.deepEqual(h.notes, ["The server map keeps its last 500 steps: past that the oldest is let go, and Undo stops there."]);
  // A click on a step walks there by the table's own Undo and Redo.
  assert.deepEqual(walkTo(4, h.done), { goal: 4, verb: "Redo", from: null });
  assert.equal(walkNext({ goal: 0, verb: "Undo", from: 2 }, 1), "step");

  // More steps than are listed, the cap reached, and a save no step leads back to: each is said.
  const full = tableHistory({ undo: ["a", "b"], redo: ["c"], undoCount: 500, redoCount: 3, most: 500, savedAt: null });
  assert.deepEqual(full.notes, [
    "498 older steps are not listed; “Before these steps” still takes every one back.",
    "2 more steps to redo are not listed.",
    "The server map keeps its last 500 steps: past that the oldest is let go, and Undo stops there. It holds that many now.",
    "No step here leads back to the map as it was last saved.",
  ]);
  assert.deepEqual([full.done, full.savedAt, full.steps.at(-1)?.at], [500, [], 499]);
  // No steps at all: saved where it stands.
  assert.deepEqual(tableHistory({ undo: [], redo: [], undoCount: 0, redoCount: 0, most: 500, savedAt: 0 }), { steps: [], done: 0, savedAt: [0], notes: ["The server map keeps its last 500 steps: past that the oldest is let go, and Undo stops there."] });

  // With the server's list beside it the client's list says nothing of the server's steps; the gesture cap is said once reached.
  assert.deepEqual(historyOf({ draft: null, serverListed: true }).notes, []);
  const g = { revision: 1, from: 0, ops: [], about: "x" };
  const log: Log = { done: Array.from({ length: MOST_GESTURES }, () => g), undone: [] };
  assert.match(historyOf({ draft: null, log, serverListed: true }).notes[0] ?? "", /the last 100 are stepped whole; an older one steps each half alone/);
  assert.match(read("src/features/servermap/tools/gestureLog.ts"), new RegExp(`const MOST = ${MOST_GESTURES};`));

  const panel = read("src/features/servermap/HistoryPanel.tsx");
  assert.match(panel, /api\.tableSteps\(tableId, SERVER_STEPS\)/);
  assert.match(panel, /busy=\{busy \|\| server\.stale\}/, "a walk waits for the steps of the table as it is now");
  // A save moves no step, only the line "saved": the steps are read again at it too.
  assert.match(panel, /useTableSteps\(listed \? tableId : undefined, `\$\{held\.revision\}:\$\{held\.server\?\.dirty\}:\$\{held\.server\?\.unsaved\}`\)/);
  // The walk asks for the next step once the table's Undo answered: that is when its step is done and shown, not
  // when it was asked for (a walk that did not wait took the old count for a step that changed nothing, and stopped).
  const acts = read("src/features/table/useTableActions.ts");
  assert.match(acts, /const stepHistory = \(op: typeof api\.tableUndo, done: string, said\?: string\): Promise<unknown> => \{\s+let same = true, told = true;\s+return run\(/);
  assert.match(acts, /const undo = \(\): Promise<unknown> => linked\("Undo"\) \?\? stepHistory\(api\.tableUndo, "Undone"\);/);
  assert.match(read("src/features/servermap/MapPage.tsx"), /onServerUndo=\{e\.undo\} onServerRedo=\{e\.redo\}/);
  // The client's Redo is answered at its end too: a walk of 205 steps stopped at the third with "Redo changed nothing".
  const move = read("src/features/legacy/useMove3D.ts");
  assert.match(move, /const redo = \(\): Promise<boolean> => \{\s+if \(!tabKey\) return Promise\.resolve\(false\);\s+const h = halves\(\);\s+return \(async \(\) =>/);
  assert.match(read("src/features/servermap/MapPage.tsx"), /: t\.step\(verb\)\.then\(\(both\) => both \|\| cp\.mv\.redo\(\)\);/);
  assert.match(read("src-tauri/src/lib.rs"), /tables::table_steps,/);
  assert.match(read("src/lib/api.ts"), /invoke<TableSteps>\("table_steps", \{ tableId, most \}\)/);
});

test("a change of the folders or of a label is a step: Undo takes it back, Redo makes it again", () => {
  const thing = (row: number, folder: number | null, label = ""): Kept => ({ list: "client:objects", row, name: `t${row}`, at: null, folder, label, of: 9, gone: false });
  const f0: Folder[] = [], f1 = folderAdded(f0, "Trees") as Folder[], f2 = folderSet(f1, 1, { hidden: true });
  const t0: Kept[] = [], t1 = [thing(4, 1)];
  let steps: OutlineSteps = NO_STEPS;
  steps = stepMade(steps, { folders: f0, things: t0 }, 'Folder "Trees" added');
  steps = stepMade(steps, { folders: f1, things: t0 }, '1 thing put in folder "Trees"');
  steps = stepMade(steps, { folders: f1, things: t1 }, 'Folder "Trees" hidden');
  assert.deepEqual(steps.undo.map((s) => s.about), ['Folder "Trees" added', '1 thing put in folder "Trees"', 'Folder "Trees" hidden']);

  // Undo: the record as it was before the newest step; Redo then holds the record as it was after it.
  const back = stepTaken(steps, "Undo", { folders: f2, things: t1 })!;
  assert.deepEqual([back.about, back.to.folders, back.to.things], ['Folder "Trees" hidden', f1, t1]);
  assert.deepEqual([back.steps.undo.length, back.steps.redo.map((s) => s.about)], [2, ['Folder "Trees" hidden']]);
  const again = stepTaken(back.steps, "Redo", back.to)!;
  assert.deepEqual([again.to.folders, again.steps.undo.length, again.steps.redo.length], [f2, 3, 0], "exactly as it was");
  // All the way back, and all the way again.
  let now = { folders: f2 as readonly Folder[], things: t1 as readonly Kept[] }, s = steps;
  for (let i = 0; i < 3; i++) ({ steps: s, to: now } = stepTaken(s, "Undo", now)!);
  assert.deepEqual([now.folders, now.things, s.undo.length, s.redo.length], [f0, t0, 0, 3]);
  assert.equal(stepTaken(s, "Undo", now), null, "nothing more to take back");
  for (let i = 0; i < 3; i++) ({ steps: s, to: now } = stepTaken(s, "Redo", now)!);
  assert.deepEqual([now.folders, now.things], [f2, t1]);
  assert.equal(stepTaken(s, "Redo", now), null);
  // A new change ends what Redo could make again.
  assert.deepEqual(stepMade(back.steps, back.to, "x").redo, []);

  // A label typed in two goes is one step, back to before the first; another thing's is its own.
  let l = stepMade(NO_STEPS, { folders: f1, things: t0 }, '"t4" labelled "Oak"', "label c:objects:4");
  l = stepMade(l, { folders: f1, things: [thing(4, null, "Oak")] }, '"t4" labelled "Old oak"', "label c:objects:4");
  assert.deepEqual(l.undo.map((x) => [x.about, x.things]), [['"t4" labelled "Old oak"', t0]]);
  l = stepMade(l, { folders: f1, things: [thing(4, null, "Old oak")] }, '"t5" labelled "Elm"', "label c:objects:5");
  assert.equal(l.undo.length, 2);
  // After an Undo and a Redo the step merges with nothing: a later label is a new step.
  const t = stepTaken(stepTaken(l, "Undo", { folders: f1, things: t0 })!.steps, "Redo", { folders: f1, things: t0 })!.steps;
  assert.equal(stepMade(t, { folders: f1, things: t0 }, "more", "label c:objects:5").undo.length, 3);

  // The most kept: the oldest is let go.
  let many: OutlineSteps = NO_STEPS;
  for (let i = 0; i < STEPS_MOST + 5; i++) many = stepMade(many, { folders: f0, things: t0 }, `step ${i}`);
  assert.deepEqual([many.undo.length, many.undo[0]?.about, many.undo.at(-1)?.about], [STEPS_MOST, "step 5", `step ${STEPS_MOST + 4}`]);

  // The words of a layer's change, and of a folder.
  assert.equal(layerWords(f1, 1, { hidden: true }), 'Folder "Trees" hidden');
  assert.equal(layerWords(f2, 1, { hidden: false, locked: true }), 'Folder "Trees" shown and locked');
  assert.equal(layerWords(f2, 1, { hidden: true }), null, "nothing changes: no step");
  assert.equal(layerWords(f1, 9, { locked: true }), null);
  assert.deepEqual([folderName(f1, 1), folderName(f1, 9)], ["Trees", "folder 9"]);
});

test("the list's steps are a history of their own, and the page's Undo steps whichever changed last", () => {
  const h = listHistory({ undo: [{ about: "a" }, { about: "b" }], redo: [{ about: "d" }, { about: "c" }] }, STEPS_MOST);
  assert.deepEqual(h.steps.map((s) => [s.words, s.at, s.undone]), [["d", 4, true], ["c", 3, true], ["b", 2, false], ["a", 1, false]]);
  assert.deepEqual([h.done, h.savedAt], [2, []]);
  assert.match(h.notes[0] ?? "", /never in the game's files: there is nothing to save\. The last 200 steps/);

  const hook = read("src/features/servermap/useOutline.ts");
  // Every change of folders, of what is in them and of labels says what it is; grouping and closed groups do not.
  for (const words of ['`Folder "${name.trim()}" added`', "(r) => layerWords(r.folders, id, say)", '(r) => `Folder "${folderName(r.folders, id)}" taken out`', "`label ${thingKey(thing.kind, thing.kind.rows[thing.i] ?? -1)}`"]) assert.ok(hook.includes(words), words);
  assert.match(hook, /setGroup: \(by: GroupBy\) => change\(\(r\) => \(\{ \.\.\.r, group: by \}\)\),/);
  assert.match(hook, /steps: words && !same \? stepMade\(h\.steps, h\.rec, words, merge\) : h\.steps/);
  assert.match(hook, /stamp: h\.stamp \+ 1, steps: taken\.steps/, "a step taken is kept on the disk like any change");

  const map = read("src/features/servermap/MapPage.tsx");
  assert.match(map, /type StepHalf = "client" \| "server" \| "list";/);
  assert.match(map, /\{ client, server, list \}\[changed\.half\] \? changed\.half : client \? "client" : server \? "server" : list \? "list" : null/);
  assert.match(map, /half === "list" \? stepList\(verb\) : stepClient\(verb\)/);
  assert.match(map, /announce\(`\$\{verb === "Undo" \? "Undone" : "Redone"\}: \$\{about\}`\)/);
  assert.match(map, /list=\{outline\.ready \? \{ steps: outline\.steps, onUndo: \(\) => stepList\("Undo"\), onRedo: \(\) => stepList\("Redo"\) \} : undefined\}/);
  // The buttons name the step they take, whichever half it is of.
  assert.match(map, /stepName\(undoHalf, nextClient\.undo, state\?\.undoName, outline\.steps\.undo\.at\(-1\)\?\.about, !!nextClient\.bothUndo\)/);
  assert.match(map, /half === "list" \? list : half === "server" && !both \? server : client/, "a gesture of both halves is named by its own words");
});
