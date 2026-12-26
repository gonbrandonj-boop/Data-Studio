// The scene page's rules (src/features/legacy/scene/sceneRules.ts): what is listed, drawn and selected, what a drag
// of a handle asks, and what the boxes of numbers ask.

import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { moveBy, scaleAbout, turnAbout } from "../../src/features/legacy/edit3d/gizmo.ts";
import type { Pose, SceneKept, SceneObject, SceneView } from "../../src/lib/legacy/sceneApi.ts";
import { PRIM_START, cannotHang, changeOf, drawnIds, frameOf, howPicked, keptSceneLine, listed, meshViewOf, meshWanted, nameStep, numberTexts, numbersMade, picked, pictureWanted, pivotOf, placeAsked, placedWords,placeTexts, pointAsked, primAsked, refKey, rowStep, selectionWords, stillThere, stopOf, turnOf, typeNumbers, typedHeld, typedMark, typedNotMade, typedSince, withUnder } from "../../src/features/legacy/scene/sceneRules.ts";

const source = (file: string) => readFileSync(`src/features/legacy/scene/${file}`, "utf8");

const SAME: Pose = [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0]];
const object = (id: number, name: string, parent: number | null, depth: number, over: Partial<SceneObject> = {}): SceneObject => ({
  id, name, parent, depth, mesh: id, kind: "item", stamp: 1, linked: [], place: { moved: [0, 0, 0], turned: [0, 0, 0, 1], scaled: [1, 1, 1], pivot: [0, 0, 0] }, degrees: [0, 0, 0], world: SAME,
  hidden: false, locked: false, exported: true, picture: null, vertices: 24, triangles: 12, frames: 0, bones: 0, from: "A box", modifiers: [], curve: null, built: null, ...over,
});
// Sword > (Blade, Guard > Gem), Shield. In tree order, as the studio lists them.
const TREE = [object(0, "Sword", null, 0, { mesh: null }), object(1, "Blade", 0, 1), object(2, "Guard", 0, 1), object(3, "Gem", 2, 2), object(4, "Shield", null, 0)];

test("what hangs on an object goes with it, and a hidden or left-out object is not drawn with what hangs on it", () => {
  assert.deepEqual([...withUnder(TREE, [2])], [2, 3]);
  assert.deepEqual([...withUnder(TREE, [0])].sort(), [0, 1, 2, 3]);
  const hidden = TREE.map((o) => (o.id === 2 ? { ...o, hidden: true } : o));
  assert.deepEqual([...drawnIds(hidden, null)], [0, 1, 4]);
  // Shown alone: it and what hangs on it; hiding still hides.
  assert.deepEqual([...drawnIds(TREE, [2])], [2, 3]);
  assert.deepEqual([...drawnIds(hidden, [0])], [0, 1]);
  assert.deepEqual([...drawnIds(TREE, [])], []);
});

test("the search lists what matches and what it hangs on, and nothing else", () => {
  assert.equal(listed(TREE, "  ").rows, TREE);
  assert.equal(listed(TREE, "").found, null);
  const gem = listed(TREE, "gEm");
  assert.deepEqual(gem.rows.map((o) => o.name), ["Sword", "Guard", "Gem"]);
  assert.deepEqual([...gem.found!], [3]);
  assert.deepEqual(listed(TREE, "s").rows.map((o) => o.name), ["Sword", "Shield"]);
  assert.deepEqual(listed(TREE, "axe").rows, []);
});

test("a click selects one, Shift adds, Ctrl switches, and the last one clicked is the active one", () => {
  assert.deepEqual(picked([1, 2], 4, "only"), [4]);
  assert.deepEqual(picked([1, 2], 4, "add"), [1, 2, 4]);
  assert.deepEqual(picked([1, 2], 1, "add"), [2, 1]);
  assert.deepEqual(picked([1, 2], 1, "switch"), [2]);
  assert.deepEqual(picked([1, 2], 4, "switch"), [1, 2, 4]);
  assert.deepEqual(stillThere([9, 1, 4], TREE), [1, 4]);
  assert.equal(selectionWords(TREE, []), "Nothing selected");
  assert.equal(selectionWords([], []), "An empty scene");
  assert.equal(selectionWords(TREE, [3]), "Gem");
  assert.equal(selectionWords(TREE, [1, 3]), "2 objects, Gem last");
});

test("an object is not offered a parent that hangs on it", () => {
  assert.equal(cannotHang(TREE, [4], 0), null);
  assert.equal(cannotHang(TREE, [4], null), null);
  assert.match(cannotHang(TREE, [], 0)!, /Select what to move/);
  assert.match(cannotHang(TREE, [2], 2)!, /on itself/);
  assert.match(cannotHang(TREE, [0], 3)!, /hang on each other/);
});

test("degrees become the turn the studio makes of them", () => {
  // The same numbers as crates/studio-art/src/scene/place_tests.rs pins for `turned_by`.
  const near = (got: number[], want: number[]) => got.forEach((v, k) => assert.ok(Math.abs(v - want[k]!) < 1e-6, `${got} is not ${want}`));
  near(turnOf([30, 45, 60]), [0.022260027, 0.43967974, 0.36042342, 0.8223632]);
  near(turnOf([-90, 0, 12.5]), [-0.70290399, -0.07698051, 0.07698051, 0.70290399]);
  assert.deepEqual(turnOf([0, 0, 0]), [0, 0, 0, 1]);
});

test("the handles stand at the pivot, along the scene's axes or the object's own", () => {
  // Turned a quarter about Y, twice as large, moved, hanging on something mirrored in X; pivot off its origin.
  const world: Pose = [[0, 0, -2, 5], [0, 2, 0, 1], [-2, 0, 0, 3]];
  const o = object(7, "Guard", null, 0, { world, place: { moved: [5, 1, 3], turned: [0, 0.7071068, 0, 0.7071068], scaled: [2, 2, -2], pivot: [1, 0, 0] } });
  assert.deepEqual(pivotOf(o), [5, 1, 1]);
  assert.deepEqual(frameOf(o, "world"), [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 5, 1, 1, 1]);
  // Its own X stands along the scene's -Z; its own Z, scaled by a negative number, is drawn the way its points go.
  // (Adding 0 makes a -0 a 0: the two are told apart by deepEqual and mean the same here.)
  assert.deepEqual(frameOf(o, "local").map((v) => v + 0), [0, 0, -1, 0, 0, 1, 0, 0, 1, 0, 0, 0, 5, 1, 1, 1]);
});

test("the editing view is told when the scene turns, scales or mirrors the object whose mesh it edits", () => {
  const at = (world: Pose) => placedWords(object(7, "Guard", null, 0, { world }));
  // Only moved: the mesh's own axes are the scene's, and nothing is said.
  assert.equal(at(SAME), null);
  assert.equal(at([[1, 0, 0, 5], [0, 1, 0, -2], [0, 0, 1, 0.5]]), null);
  const own = "The numbers, the grid and the snaps here are the mesh's own axes, as it is before the scene places it.";
  // A sixth of a turn about Y.
  const [c, s] = [Math.cos(Math.PI / 6), Math.sin(Math.PI / 6)];
  assert.equal(at([[c, 0, s, 0], [0, 1, 0, 0], [-s, 0, c, 0]]), `"Guard" stands turned in the scene. ${own}`);
  // A half turn about Y has no number beside the diagonal, and is a turn all the same.
  assert.equal(at([[-1, 0, 0, 0], [0, 1, 0, 0], [0, 0, -1, 0]]), `"Guard" stands turned in the scene. ${own}`);
  assert.equal(at([[2, 0, 0, 0], [0, 2, 0, 0], [0, 0, 2, 0]]), `"Guard" stands scaled in the scene. ${own}`);
  // Mirrored in X alone: every length stays, the winding is seen from the other side.
  assert.equal(at([[-1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0]]), `"Guard" stands mirrored in the scene. ${own}`);
  // Turned a quarter about Y, twice as large, on something mirrored (the object of the handles test above).
  assert.equal(at([[0, 0, -2, 5], [0, 2, 0, 1], [-2, 0, 0, 3]]), `"Guard" stands turned, scaled and mirrored in the scene. ${own}`);
});

test("a drag of a handle asks the studio for a move, a turn or a scale, and for nothing when it moved nothing", () => {
  const o = object(7, "Guard", null, 0, { world: [[0, 0, -2, 5], [0, 2, 0, 1], [-2, 0, 0, 3]], place: { moved: [5, 1, 3], turned: [0, 0.7071068, 0, 0.7071068], scaled: [2, 2, -2], pivot: [0, 0, 0] } });
  assert.deepEqual(changeOf("move", 0, moveBy([0.25, 0, 0]), o, "world"), { how: "move", by: [0.25, 0, 0] });
  // Along its own axis, on something twice as large: the studio counts in the numbers of what it hangs on.
  assert.deepEqual(changeOf("move", 1, moveBy([0, 3, 0]), TREE[1]!, "local"), { how: "move", by: [0, 3, 0] });
  assert.deepEqual(changeOf("move", 0, moveBy([4, 0, 0]), o, "local"), { how: "move", by: [4, 0, 0] });
  const half = { ...o, place: { ...o.place, scaled: [1, 1, 1] as [number, number, number] } };
  assert.deepEqual(changeOf("move", 0, moveBy([4, 0, 0]), half, "local"), { how: "move", by: [2, 0, 0] });
  assert.equal(changeOf("move", 0, moveBy([0, 0, 0]), o, "world"), null);
  assert.deepEqual(changeOf("turn", 1, turnAbout([0, 0, 0], 1, Math.PI / 6), o, "world"), { how: "turn", degrees: [0, 30, 0] });
  assert.deepEqual(changeOf("turn", 2, turnAbout([0, 0, 0], 2, -Math.PI / 2), o, "local"), { how: "turn", degrees: [0, 0, -90] });
  assert.equal(changeOf("turn", 0, turnAbout([0, 0, 0], 0, 0), o, "world"), null);
  assert.deepEqual(changeOf("scale", "all", scaleAbout([0, 0, 0], [1.5, 1.5, 1.5]), o, "local"), { how: "scale", by: [1.5, 1.5, 1.5] });
  assert.deepEqual(changeOf("scale", 2, scaleAbout([0, 0, 0], [1, 1, 0.5]), o, "world"), { how: "scale", by: [1, 1, 0.5] });
  assert.equal(changeOf("scale", 2, scaleAbout([0, 0, 0], [1, 1, 1]), o, "world"), null);
  assert.equal(changeOf("select", 0, moveBy([1, 0, 0]), o, "world"), null);
});

test("the boxes of a place ask for exactly what was typed, and keep a turn that was not retyped", () => {
  const turned: [number, number, number, number] = [0.0222600270062685, 0.43967974185943604, 0.36042341589927673, 0.8223631978034973];
  const o = object(5, "Blade", null, 0, { place: { moved: [1, 2, 3], turned, scaled: [1, 1, 1], pivot: [0, 0.5, 0] }, degrees: [30, 45, 60] });
  const texts = placeTexts(o);
  assert.deepEqual(texts, { moved: ["1", "2", "3"], degrees: ["30", "45", "60"], scaled: ["1", "1", "1"] });
  assert.deepEqual(placeAsked(o, texts), { why: "These are the numbers it has." });
  const moved = placeAsked(o, { ...texts, moved: ["1", "2,5", ""] });
  assert.ok("op" in moved && moved.op.op === "place");
  // An empty box keeps the number the object has; the turn is the object's own, not one made again from degrees.
  assert.deepEqual(moved.op.place, { moved: [1, 2.5, 3], turned, scaled: [1, 1, 1], pivot: [0, 0.5, 0] });
  const again = placeAsked(o, { ...texts, degrees: ["0", "90", "0"] });
  assert.ok("op" in again && again.op.op === "place");
  assert.deepEqual(again.op.place.turned.map((v) => Number(v.toFixed(6))), [0, 0.707107, 0, 0.707107]);
  assert.match((placeAsked(o, { ...texts, scaled: ["1", "0", "1"] }) as { why: string }).why, /press the object flat/);
  assert.match((placeAsked(o, { ...texts, moved: ["a", "0", "0"] }) as { why: string }).why, /A position is three numbers/);
  assert.deepEqual(pointAsked(o, "pivot", ["0", "1", "0"]), { op: { op: "pivot", object: 5, pivot: [0, 1, 0] } });
  assert.match((pointAsked(o, "pivot", ["", "", ""]) as { why: string }).why, /where its pivot is/);
  assert.deepEqual(pointAsked(o, "origin", ["0", "-1", "0"]), { op: { op: "origin", object: 5, to: [0, -1, 0] } });
  assert.match((pointAsked({ ...o, mesh: null }, "origin", ["0", "-1", "0"]) as { why: string }).why, /no mesh/);
});

test("a number typed over an object's stays until it is made, whatever else changes the object", () => {
  const o = object(5, "Blade", null, 0, { place: { moved: [1, 2, 3], turned: [0, 0, 0, 1], scaled: [1, 1, 1], pivot: [0, 0, 0] } });
  assert.deepEqual(numberTexts(o, null).moved, ["1", "2", "3"]);
  let typed = typeNumbers(o, null, "moved", ["12", "2", "3"]);
  typed = typeNumbers(o, typed, "origin", ["", "0.5", ""]);
  // A drag moved it and the pivot was set: the box typed in keeps its text, the others show the object.
  const later = { ...o, place: { ...o.place, moved: [7, 8, 9] as [number, number, number], pivot: [0, 1, 0] as [number, number, number] } };
  assert.deepEqual(numberTexts(later, typed), { moved: ["12", "8", "9"], degrees: ["0", "0", "0"], scaled: ["1", "1", "1"], pivot: ["0", "1", "0"], origin: ["", "0.5", ""] });
  // Another box typed in now does not take the first one's text, nor count the shown numbers as typed.
  assert.deepEqual(typeNumbers(later, typed, "moved", ["12", "8", "4"]).boxes.moved, ["12", null, "4"]);
  // Another object shows its own numbers, and typing there starts anew.
  const other = object(6, "Guard", null, 0);
  assert.deepEqual(numberTexts(other, typed).moved, ["0", "0", "0"]);
  assert.deepEqual(typeNumbers(other, typed, "pivot", ["1", "0", "0"]), { object: 6, boxes: { pivot: ["1", null, null] } });
  // Back to the object's own number: nothing is typed.
  assert.deepEqual(typeNumbers(o, typed, "moved", ["1", "2", "3"]).boxes.moved, [null, null, null]);
});

test("what was typed and not made a step is named, so that a closing tab can ask before it drops it", () => {
  const blade = object(5, "Blade", null, 0, { place: { moved: [1, 2, 3], turned: [0, 0, 0, 1], scaled: [1, 1, 1], pivot: [0, 0, 0] } });
  const objects = [blade, object(6, "Guard", null, 0)];
  const none = { checkpoint: "", collection: "" };
  // Nothing typed, boxes that show the object's own numbers again, and names of spaces only: nothing to ask about.
  assert.equal(typedNotMade(objects, null, none, new Map()), null);
  assert.equal(typedNotMade(objects, typeNumbers(blade, typeNumbers(blade, null, "moved", ["9", "2", "3"]), "moved", ["1", "2", "3"]), { checkpoint: "  ", collection: "" }, null), null);
  // A number typed over an object; a name the studio refused; a checkpoint and a collection name not used yet.
  const numbers = typeNumbers(blade, null, "moved", ["12", "2", "3"]);
  assert.equal(typedNotMade(objects, numbers, none, null), 'numbers typed for "Blade"');
  assert.equal(
    typedNotMade(objects, numbers, { checkpoint: " Before the bevel ", collection: "Hilt" }, new Map([[6, "Cross guard"]])),
    'numbers typed for "Blade", the name "Cross guard" typed for "Guard", the checkpoint name "Before the bevel", the collection name "Hilt"',
  );
  // An object that is no longer in the scene is not named as another one.
  assert.equal(typedNotMade([blade], null, none, new Map([[6, "Cross guard"]])), 'the name "Cross guard" typed for an object');

  // As the tab holds it while the studio runs: by the tab's key, and nothing for a tab that holds nothing.
  const held = new Map<string, unknown>([["scene:3:numbers", numbers], ["scene:3:names", none], ["scene:3:notGiven", new Map()], ["scene:4:names", { checkpoint: "Mark", collection: "" }]]);
  assert.equal(typedHeld(held, "scene:3", objects), 'numbers typed for "Blade"');
  assert.equal(typedHeld(held, "scene:4", objects), 'the checkpoint name "Mark"');
  assert.equal(typedHeld(held, "scene:5", objects), null);
});

test("once a step is made its boxes show the object again, except one typed in since", () => {
  const o = object(5, "Blade", null, 0);
  const sent = typeNumbers(o, typeNumbers(o, null, "moved", ["4", "5", "0"]), "pivot", ["1", "0", "0"]);
  const made = numbersMade(sent, sent, ["moved", "degrees", "scaled"]);
  assert.deepEqual([made?.boxes.moved, made?.boxes.pivot], [[null, null, null], ["1", null, null]]);
  const since = typeNumbers(o, sent, "moved", ["4", "6", "0"]);
  assert.deepEqual(numbersMade(since, sent, ["moved"])?.boxes.moved, [null, "6", null]);
  const other = { object: 9, boxes: {} };
  assert.equal(numbersMade(other, sent, ["moved"]), other);
  assert.equal(numbersMade(null, sent, ["moved"]), null);
});

test("a mesh or picture read while the scene changed is used if the scene still has it, and dropped if not", () => {
  assert.equal(meshWanted(TREE, 1, 1), true);
  assert.equal(meshWanted(TREE, 1, 2), false, "read at another state than the page shows");
  assert.equal(meshWanted(TREE, 9, 1), false, "no object shows it any more");
  const refs = [{ id: 3, path: "a.dds", size: 10, users: 0 }];
  assert.equal(pictureWanted(refs, 3, refKey(refs[0]!)), true);
  assert.equal(pictureWanted([{ ...refs[0]!, path: "b.dds" }], 3, refKey(refs[0]!)), false, "it is another file now");
  assert.equal(pictureWanted([], 3, refKey(refs[0]!)), false);
  const view = source("SceneViewport.tsx");
  // No change of the scene throws an answer away by itself: only the view that asked being gone does.
  assert.doesNotMatch(view, /gone = true/);
  assert.match(view, /if \(here\(\) && meshWanted\(now\.current\.objects, mesh, read\.revision\)\) s\.setMesh/);
  assert.match(view, /if \(pictureWanted\(now\.current\.refs, ref\.id, key\)\) s\.setPicture\(ref\.id, picture\);\s+else pictured\.current\.delete\(ref\.id\);/);
});

test("the outliner is one stop of Tab; the arrow keys go from row to row, Enter and Space select as a click does", () => {
  const rows = [0, 1, 2, 3];
  assert.deepEqual([stopOf(rows, 2, 1), stopOf(rows, 9, 1), stopOf(rows, null, 1), stopOf(rows, null, 9), stopOf(rows, null, undefined), stopOf([], null, 1)], [2, 1, 1, 0, 0, null]);
  assert.deepEqual([rowStep(rows, 1, "ArrowDown"), rowStep(rows, 1, "ArrowUp"), rowStep(rows, 3, "ArrowDown"), rowStep(rows, 0, "ArrowUp"), rowStep(rows, 1, "Tab"), rowStep(rows, 9, "ArrowDown")], [2, 0, 3, 0, null, null]);
  const held = (over: object) => howPicked({ shiftKey: false, ctrlKey: false, metaKey: false, ...over });
  assert.deepEqual([held({}), held({ shiftKey: true }), held({ ctrlKey: true }), held({ metaKey: true })], ["only", "add", "switch", "switch"]);
  const tree = source("Outliner.tsx");
  assert.match(tree, /const tabIndex = o\.id === stop \? 0 : -1;/);
  assert.match(tree, /role="treeitem"[\s\S]*?aria-selected=\{selected\}\s+tabIndex=\{tabIndex\}\s+onFocus=[\s\S]*?onKeyDown=\{\(e\) => onRowKey\(e, o\.id\)\}/);
  // Every button of a row but the box of its name is reached from its row only, and the hidden ones show then.
  assert.equal(tree.match(/<IconButton tabIndex=\{tabIndex\} className=\{FLAG\}/g)?.length, 5);
  assert.match(tree, /group-focus-within:flex group-hover:flex/);
  assert.doesNotMatch(tree, /outline-none"?, selected/);
  // A row picked with the mouse hands the keyboard to the drawn view, so Tab goes into the mesh of what was picked;
  // a row picked with the keyboard keeps it, and Tab goes on to the next control.
  assert.match(tree, /if \(e\.detail > 0\) e\.currentTarget\.closest\("\[data-scene-tab\]"\)\?\.querySelector<HTMLElement>\("\[data-scene-viewport\]"\)\?\.focus\(\{ preventScroll: true \}\);/);
});

test("a typed name stays until its step is made, and a change that cannot start says so", () => {
  const [tab, tree, panel] = [source("SceneTab.tsx"), source("Outliner.tsx"), source("ScenePanel.tsx")];
  // A new name waits its turn and holds no button back; any other change asked for meanwhile is said not to be made.
  assert.match(tab, /if \(!name\) \{\s+if \(working\.current\) return \(say\(NOT_YET\), Promise\.resolve\(false\)\);/);
  assert.match(tab, /const made = line\.current\.then\(async \(\) => \{/);
  assert.match(tab, /\}, op\.op === "rename"\),/);
  assert.match(tab, /sceneApi\.step\(docId, op, latest\.current\?\.revision\)/, "a step that waited is made on the scene as it is by then");
  // The box of a name goes once the step is made, and one name is given once.
  assert.match(tree, /if \(what === "wait"\) return;/);
  assert.match(tree, /if \(made && typed\.current === name\) shut\(\);/);
  assert.match(panel, /ask\(\{ op: "collectionAdd"[^\n]*\.then\(\(ok\) => ok && setNames\(named\("collection", name\)\)\)/);
  assert.match(panel, /sceneApi\.checkpoint\(view\.docId, asked\)\)\.then\(\(ok\) => ok && setNames\(named\("checkpoint", name\)\)\)/);
  // What is typed is the tab's, so the other side of the panel does not lose it.
  for (const kept of ["typed={numbers} setTyped={setNumbers}", "adding={adding} setAdding={setAdding}", "names={names} setNames={setNames}"]) assert.ok(tab.includes(kept), kept);
  assert.doesNotMatch(source("ObjectPanel.tsx"), /useState/);
  // A file question that fails is said.
  assert.match(panel, /"Model project"\)\.catch\(\(e: unknown\) => \(say\(`The scene was not saved: \$\{errorMessage\(e\)\}`\), null\)\)/);
});

test("what is typed in a scene's tab is there again after another tab was shown, and goes when the tab is closed", () => {
  const tab = source("SceneTab.tsx");
  // By the tab's key, which is the scene's document: two scenes never share what is typed.
  assert.match(source("actions.ts"), /sceneKey = \(docId: number\) => `scene:\$\{docId\}`;/);
  assert.match(tab, /const key = `\$\{tabKey\}:\$\{part\}`;\s+const \[value, setValue\] = useHeld\(key, initial\);/);
  for (const part of ["selection", "numbers", "adding", "names"]) assert.match(tab, new RegExp(`= useSceneHeld<[^\\n]*>\\(tabKey, "${part}", `), part);
  // A step made after the tab went off the screen empties the box it was typed in there too.
  assert.match(tab, /shown\.current \? setValue\(next\) : changeHeld\(key, next\)/);
  const store = readFileSync("src/stores/app.ts", "utf8");
  assert.match(store, /async function closeScene\([\s\S]*?delete pending\[key\];\s+useApp\.setState\([^\n]*\);\s+dropHeld\(key\);/);
});

test("a project that opens or closes closes each scene in the studio too, and gives up only what was asked about", () => {
  const store = readFileSync("src/stores/app.ts", "utf8");
  // The studio closes it first, and its tab goes only then: a refused close leaves the tab, and is said.
  assert.match(store, /async function closeScene\([\s\S]*?await invoke<string\[\]>\("scene_close", \{ docId, discard, seen \}\)\.catch\([\s\S]*?"invalid_input"\) return \[\];\s+throw e;[\s\S]*?useApp\.setState\(\{ tabs: next, pending,/);
  assert.match(store, /await closeScene\(t\.key, t\.scene\?\.docId, given\.has\(t\.key\), given\.get\(t\.key\)\)\.catch\([^\n]*`The scene \$\{t\.title\} was not closed: \$\{errorMessage\(e\)\}`/);
  assert.match(store, /\|\| t\.kind === "scene"\);\s+const has = /, "a scene that was not closed keeps its tab");
  // After the project opened, so that one that does not open gives nothing up. What was unsaved is noted when the
  // question is put, each scene with the revision the yes is given to, and after the step being made is in: a scene
  // that changes under the question or while the project opens is refused by the studio and keeps its tab.
  assert.match(store, /const scenesAsked = \(\): Map<string, number \| undefined> => \{\s+const \{ tabs, pending \} = useApp\.getState\(\);\s+return new Map\(tabs\.filter\(\(t\) => t\.kind === "scene" && t\.key in pending\)\.map\(\(t\) => \[t\.key, sceneView\(t\.key\)\?\.revision\]\)\);/);
  assert.match(store, /await Promise\.allSettled\(beingMade\(\)\);\s+if \(busy\(\)\) return false;\s+given = scenesAsked\(\);\s+typed = scenesTyped\(\);\s+if \(!\(await mayDiscard\(\)\) \|\| busy\(\)\) return false;\s+\}\s+const run = next\(\)\.then\(async \(p\) => \{\s+if \(startsOver\(p, fresh\)\) await closeScenes\(given, typed\);\s+get\(\)\.setProject\(p, fresh\);/);
  // What is typed is in no step, so the studio cannot refuse over it: the page does. Text typed after the question,
  // in a scene that was asked about or in one that had nothing to ask about, keeps its tab and is said.
  // What is compared is the values typed, not the words for them: "5" and "1234" in one box are worded alike.
  const heldNow = new Map<string, unknown>();
  const none = typedMark(heldNow, "s1");
  heldNow.set("s1:numbers", { object: 5, boxes: { moved: ["5", null, null] } });
  const five = typedMark(heldNow, "s1");
  heldNow.set("s1:numbers", { object: 5, boxes: { moved: ["1234", null, null] } });
  const more = typedMark(heldNow, "s1");
  heldNow.set("s1:notGiven", new Map([[7, "Blade"]]));
  const named = typedMark(heldNow, "s1");
  assert.equal(new Set([none, five, more, named]).size, 4);
  assert.equal(typedMark(heldNow, "s1"), named, "the same values, the same mark");
  assert.equal(typedMark(heldNow, "s2"), none, "another tab's text is not this tab's");
  assert.deepEqual([typedSince(undefined, null, none), typedSince(none, null, none), typedSince(five, "numbers", five)], [false, false, false]);
  assert.deepEqual([typedSince(undefined, "numbers", five), typedSince(none, "numbers", five), typedSince(five, "numbers", more)], [true, true, true]);
  assert.match(store, /const now = typedIn\(t\.key\);\s+if \(typedSince\(typed\.get\(t\.key\), now, typedMark\(heldByTabs, t\.key\)\)\) \{\s+useApp\.getState\(\)\.toast\("warn", `The scene \$\{t\.title\} was not closed: it has \$\{now\}, typed meanwhile and not made a step\. It stays open with what was typed\.`, true\);\s+continue;/);
  // Closing the project asks the same way: no second question of its own that a step could land under unseen.
  assert.match(store, /await get\(\)\.switchProject\(async \(\) => \(await api\.projectClose\(\), null\), undefined, true\);/);
  assert.equal(store.match(/mayDiscard\(\)/g)?.length, 2, "its definition, and the one place that asks");
  // One tab's own close goes the same way.
  assert.match(store, /const close = \(discard: boolean, seen\?: number\) => closeScene\(key, tab\.scene\?\.docId, discard, seen\);/);
  assert.match(store, /const go = \(\) =>\s+void close\(false\)\.catch\(\(e: unknown\) => \{\s+if \(\(e as \{ code\?: string \}\)\.code !== "unsaved"\) return failed\(e\);/);
  assert.equal(store.match(/"scene_close"/g)?.length, 1);
});

test("a scene's tab closes only after the change being made is in, and never over a yes given to an earlier scene", () => {
  const store = readFileSync("src/stores/app.ts", "utf8");
  // The name given by the very click on × is a step before the studio is asked whether anything is unsaved.
  assert.match(store, /void Promise\.allSettled\(beingMade\(\)\)\.then\(\(\) => \{\s+if \(!get\(\)\.tabs\.some\(\(t\) => t\.key === key\)\) return;/);
  // What was typed and not made is asked about first: no file of kept steps has it.
  assert.match(store, /const typed = typedHeld\(heldByTabs, key, sceneView\(key\)\?\.objects \?\? \[\]\);\s+if \(!typed\) return go\(\);\s+get\(\)\.askConfirm\(\{ title: "Close and drop what was typed\?"/);
  // The yes to discarding carries the revision the question was put to; the studio refuses a scene that changed since.
  assert.match(store, /const seen = sceneView\(key\)\?\.revision;\s+get\(\)\.askConfirm\(\{ title: "Discard unsaved work\?"[^\n]*onYes: \(\) => void close\(true, seen\)\.catch\(failed\) \}\);/);
  assert.match(readFileSync("src-tauri/src/legacy/scene_doc.rs", "utf8"), /if doc\.changed\(\) && seen\.is_some_and\(\|seen\| seen != doc\.revision\) \{\s+return Err\(CommandError::new\(\s+"stale",/);
  // The tab's own state is read by another name than the table code's `held` further down in the same function.
  assert.match(store, /import \{ beingMade, dropHeld, held as heldByTabs \} from "\.\.\/lib\/held";/);
});

test("a refusal is said where it is seen, also when its tab went off the screen, and typed settings stay with the tab", () => {
  const tab = source("SceneTab.tsx");
  assert.match(tab, /\(why: string\) => \(here\.current \? setSaid\(why\) : void toast\("error", `\$\{latest\.current\?\.title \?\? "The scene"\}: \$\{why\}`, true\)\)/);
  assert.match(tab, /inTurn\(async \(\) => took\(await what\(\)\), tell, name\)/);
  for (const part of ["axes", "renaming"]) assert.match(tab, new RegExp(`= useSceneHeld<[^\\n]*>\\(tabKey, "${part}", `), part);
  assert.match(tab, /= useSceneHeld\(tabKey, "snap", \{ move: "", turn: "", scale: "" \}\);/);
  // Numbers typed for an object that an undo took are dropped with it: they are never put on another object.
  assert.match(tab, /setNumbers\(\(typed\) => \(typed && !next\.objects\.some\(\(o\) => o\.id === typed\.object\) \? null : typed\)\);/);
  // Steps that are in memory only are said when that starts, on whatever tab the user is, and stay named beside
  // the scene's title: no place speaks of bringing them back.
  assert.match(tab, /if \(next\.unkept && next\.unkept !== latest\.current\?\.unkept\) toast\("warn", `\$\{next\.title\}: \$\{next\.unkept\}`, true\);\s+latest\.current = next;/);
  assert.match(tab, /\{view\.unkept && <span role="alert" data-scene-unkept [^\n]*title=\{view\.unkept\}>Not kept on disk<\/span>\}/);
  // The list of unsaved scenes a studio left: one that cannot be read is said, not shown as nothing left.
  const offer = source("SceneKeptOffer.tsx");
  assert.match(offer, /sceneApi\.kept\(\)\.then\(\(k\) => \(setKept\(k\), setUnread\(null\)\), \(e\) => \(setKept\(\[\]\), setUnread\(errorMessage\(e\)\)\)\)/);
  assert.match(offer, /if \(unread\)\s+return \(\s+<div aria-label="Unsaved scenes" data-scene-kept data-unread>/);
});

test("a scene's tab shown again while a change is being made waits for it, and then shows what it made", () => {
  const tab = source("SceneTab.tsx");
  assert.match(tab, /heldOnce\(`\$\{tabKey\}:turn`/);
  assert.match(tab, /useState\(\(\) => turnOf\(tabKey\)\);\s+const \[busy, setBusy\] = useState\(working\.current\);/);
  assert.match(tab, /void turnOf\(tabKey\)\.line\.current\.then\(\(\) => shown\.current && held\.has\(key\) && setValue\(held\.get\(key\) as T\)\);/, "a box whose text was used meanwhile is empty");
  assert.match(tab, /void line\.current\.then\(\(\) => \{\s+if \(gone\) return;\s+setBusy\(working\.current\);\s+if \(latest\.current\) took\(latest\.current\);/);
});

test("after a name the keyboard is on the row again only when Enter or Escape ended it", () => {
  const tree = source("Outliner.tsx");
  // A box left for another control must not take the keyboard from it.
  assert.match(tree, /was\.current !== null && byKey\.current && document\.activeElement === document\.body\) toRow/);
  assert.match(tree, /onBlur=\{\(\) => \(\(byKey\.current = false\), rename\(o\)\)\} onKeyDown=\{\(e\) => onNameKey\(e, o\)\}/);
  assert.match(tree, /if \(e\.key !== "Enter" && e\.key !== "Escape"\) return;\s+byKey\.current = true;/);
});

test("a name typed while another is being given is given after it, and one that was not given is not lost", () => {
  assert.equal(nameStep("  ", "Blade", undefined), "none");
  assert.equal(nameStep(" Blade ", "Blade", undefined), "same");
  assert.equal(nameStep("foo", "Blade", undefined), "give");
  // "foo" is on its way: again it is not asked twice, and the old name typed again is a change back.
  assert.equal(nameStep("foo", "Blade", "foo"), "wait");
  assert.equal(nameStep("Blade", "Blade", "foo"), "give");
  const tree = source("Outliner.tsx");
  assert.match(tree, /if \(last && !made\) notGiven\.set\(o\.id, name\);/);
  assert.match(tree, /setName\(giving\.current\.get\(p\.renaming\) \?\? notGiven\.get\(p\.renaming\) \?\?/, "its box opens with it again");
  // The tab keeps the names that were not given, so one refused while another tab was in front is still there.
  assert.match(tree, /const notGiven = p\.notGiven;/);
  assert.match(source("SceneTab.tsx"), /heldOnce\(`\$\{tabKey\}:notGiven`, \(\) => new Map<number, string>\(\)\)/);
});

test("an unsaved scene is unsaved work of its tab, noted also when the tab went off the screen meanwhile", () => {
  const [tab, actions] = [source("SceneTab.tsx"), source("actions.ts")];
  assert.match(tab, /latest\.current = next;\s+noteScene\(next\);\s+setView\(next\);/);
  assert.equal(tab.match(/setView\(/g)?.length, 1, "every answer goes the one way");
  assert.match(actions, /noteSteps\(key, view\.changed\);/);
  assert.match(actions, /if \(!tab\) return;[\s\S]*?noteTyped\(key, view\.changed, typedHeld\(held, key, view\.objects\)\);/);
  // What was typed and not made counts first: no file of kept steps has it, so it is not "steps that stay on disk".
  assert.match(actions, /setPending\(key, typed \? `typed and not made a step: \$\{typed\}` : changed \? SCENE_UNSAVED : null\);/);
  assert.match(tab, /if \(view\) noteTyped\(tabKey, changedNow, typedWords\);/);
  // Save all saves it to its project file, and never asks where.
  assert.match(tab, /useSaver\(view && !busy \? tabKey : null,[\s\S]*?if \(!latest\.current\.file\) return \(say\("warn", `[^`]*\$\{ASKS\}`\), false\);\s+return inTurn\(async \(\) => took\(await sceneApi\.save\(docId\)\)/);
  const store = readFileSync("src/stores/app.ts", "utf8");
  assert.match(store, /async function closeScene\([\s\S]*?delete pending\[key\];\s+useApp\.setState\(\{ tabs: next, pending,/, "a closed scene is unsaved work no more");
  assert.match(store, /!!t\.asset \|\| t\.kind === "scene"/, "a project's opening asks about it");
});

test("a shape's boxes ask for that shape, and say which box is no size or count", () => {
  assert.deepEqual(primAsked(PRIM_START.box, null), { op: { op: "addPrimitive", prim: { shape: "box", size: [1, 1, 1] }, name: null, parent: null } });
  assert.deepEqual(primAsked({ ...PRIM_START.plane, size: ["2", "0.5"], counts: ["4", "1"] }, 3), { op: { op: "addPrimitive", prim: { shape: "plane", size: [2, 0.5], squares: [4, 1] }, name: null, parent: 3 } });
  assert.deepEqual(primAsked({ ...PRIM_START.cylinder, ends: false }, null), { op: { op: "addPrimitive", prim: { shape: "cylinder", radius: 0.5, height: 1, sides: 16, ends: false }, name: null, parent: null } });
  assert.deepEqual(primAsked(PRIM_START.sphere, null), { op: { op: "addPrimitive", prim: { shape: "sphere", radius: 0.5, around: 16, rings: 8 }, name: null, parent: null } });
  assert.deepEqual(primAsked({ ...PRIM_START.box, size: ["1", "-1", "1"] }, null), { why: "Height (Y) is a number above 0." });
  assert.deepEqual(primAsked({ ...PRIM_START.box, size: ["1", "", "1"] }, null), { why: "Height (Y) is a number above 0." });
  assert.deepEqual(primAsked({ ...PRIM_START.sphere, counts: ["16", "2.5"] }, null), { why: "Rings is a whole number, 1 or more." });
});

test("an object's mesh is read again by the editing view only when that mesh changed", () => {
  const view = { docId: 7, title: "Sword", revision: 40, steps: ["Box added", "Box moved"], done: 2, notes: [], unkept: null } as unknown as SceneView;
  const blade = object(1, "Blade", null, 0, { stamp: 3, vertices: 24, triangles: 12 });
  const made = meshViewOf(view, blade);
  assert.deepEqual([made.docId, made.title, made.kind, made.revision, made.vertices, made.done, made.steps.length], [7, "Blade", "item", 3, 24, 2, 2]);
  // The scene's revision moved (an object was moved): the mesh's own did not.
  assert.equal(meshViewOf({ ...view, revision: 41 }, blade).revision, 3);
  assert.equal(meshViewOf(view, { ...blade, stamp: 4 }).revision, 4);
  // Nothing here says the mesh is in a client's change list or not: a scene belongs to no client.
  assert.equal(made.changed, false);
});

test("unsaved steps a studio left say how they were left, what they hold and where the scene was saved", () => {
  const at = new Date(2026, 11, 20, 9, 5).getTime();
  const kept = (over: Partial<SceneKept>): SceneKept => ({ file: "scene-1-2-3.shmodel", title: "Sword", at, steps: 6, done: 5, objects: 3, project: null, how: "stopped", damage: null, why: null, ...over });
  const stopped = keptSceneLine(kept({}));
  assert.match(stopped, /^A studio that stopped left unsaved changes of "Sword" \(6 steps, 5 in effect, 3 objects; begun on /);
  assert.match(stopped, /It was never saved to a project file\.$/);
  const closed = keptSceneLine(kept({ how: "closed", steps: 1, done: 1, objects: 1, project: "D:\\work\\sword.shmodel" }));
  assert.match(closed, /^The studio was closed with unsaved changes of "Sword" \(1 step, 1 object; begun on /);
  assert.match(closed, /It was last saved to D:\\work\\sword\.shmodel\.$/);
  assert.doesNotMatch(closed, /stopped/);
  assert.match(keptSceneLine(kept({ how: "aside", damage: "Record 9 is cut off." })), /set aside when not all of them could be read.*The kept file is not whole\. Record 9 is cut off\.$/);
  assert.match(keptSceneLine(kept({ at: 0, why: "It is no source project of the studio." })), /^Unsaved steps of a scene were not read\. It is no source project/);
  assert.match(keptSceneLine(kept({ title: " " })), /of "A scene"/);
});

test("the rows on offer for a link are the single rows selected in open tables of open clients", async () => {
  const { linkRows, linkFileWords, linkHeld } = await import("../../src/features/legacy/scene/sceneRules.ts");
  const tables = { 3: { archiveId: 1, title: "EP6 · Item.SData" }, 4: { archiveId: 1, title: "EP6 · Monster.SData" }, 5: { archiveId: 0, title: "loose.SData" }, 6: { archiveId: 9, title: "closed · Item.SData" } };
  const one = (index: number, name: string, revision = 7) => ({ list: [{ field: "items" }], index, name, revision });
  const kept = { 3: one(12, "Blade"), 4: one(2, "#2", 6), 5: one(1, "Loose"), 6: one(1, "Gone"), 8: one(1, "Closed table") };
  const { rows, old } = linkRows(tables, kept, { 1: {} }, 7);
  // A file that belongs to no client, a client that is closed and a table that is closed are not on offer; a row
  // selected before a table changed is counted, and not offered.
  assert.deepEqual(rows.map((r) => [r.tableId, r.archiveId, r.row, r.words]), [[3, 1, 12, "EP6 · Item.SData · row 12: Blade"]]);
  assert.equal(old, 1);
  assert.deepEqual(linkRows(tables, {}, { 1: {} }, 7), { rows: [], old: 0 });
  assert.equal(linkRows(tables, { 4: one(2, "#2") }, { 1: {} }, 7).rows[0]?.words, "EP6 · Monster.SData · row 2: #2");

  assert.equal(linkFileWords({ path: "Item\\3DO\\a.3DO", what: "mesh", added: false, size: 1234 }), "Item\\3DO\\a.3DO: replaced (the mesh, 1,234 bytes)");
  assert.match(linkFileWords({ path: "Item\\DDS\\a.dds", what: "picture", added: true, size: 9 }), /added, the client has no file there \(the picture/);

  const looked = { client: "C", list: "L", record: 1, parts: [], part: 0, files: [{ path: "p", what: "mesh" as const, added: false, size: 1 }], notes: [], stops: [], base: "b", changes: null };
  assert.equal(linkHeld(null, false), "Look at the link first");
  assert.match(linkHeld(looked, true) ?? "", /look again/);
  assert.match(linkHeld({ ...looked, stops: ["no"] }, false) ?? "", /stops the link/);
  assert.match(linkHeld({ ...looked, files: [] }, false) ?? "", /as the scene gives them/);
  assert.equal(linkHeld(looked, false), null);
});
