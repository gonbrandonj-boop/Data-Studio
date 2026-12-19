// Select, move and turn in 3D on an old client's map. Only the cells the client reads as a row's position
// or facing are written, each finished move or turn as one change in the tab's own edit list; the page draws the
// edits at once. The rules are run; the hook and the page reach React, three.js and Tauri, so their wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { editInTurn, type MapDraft, type MapEdit, type MapOp } from "../../src/lib/legacy/mapEditApi.ts";
import { buildLayers, type V3, type WorldDoc } from "../../src/features/world/mapModel.ts";
import {
  angleOn,
  gripAt,
  heightOn,
  movedList,
  moveInTurn,
  nudgeOf,
  NO_FACING,
  NOT_MOVED,
  OBJECTS,
  onLevel,
  OTHER_READING,
  groundChange,
  hitsAt,
  moveBy,
  nextHit,
  throughBox,
  TURN_STEP,
  placeOf,
  placeOp,
  READ_ONLY,
  shifted,
  TAKEN_OUT,
  turned,
  typedChange,
  whyNot,
  withMoves,
} from "../../src/features/legacy/move3d.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const v = (x: number, y: number, z: number): V3 => ({ x, y, z });
const placed = (x: number) => ({ position: v(x, 0, x), forward: v(0, 0, 1), up: v(0, 1, 0) });

/** A field with two buildings, a tree, a moving building, an effect, an object, an ambient sound and an NPC. */
function doc(): WorldDoc {
  return {
    kind: "world", field: true, extent: 4, layers: [], water: "", layout: "",
    placements: [
      { names: ["house.smod", "tower.smod"], rows: [{ index: 0, placement: placed(1) }, { index: 1, placement: placed(2) }] },
      { names: [], rows: [] },
      { names: ["oak.smod"], rows: [{ index: 0, placement: placed(4) }] },
    ],
    maniAssets: ["door.mani"], maniRows: [{ building: 0, animation: 0, placement: placed(5) }],
    effectFile: "map.eft", effects: [{ ...placed(6), sequence: 3 }],
    objects: [{ model: "ladder.smod", placement: placed(7) }],
    musicAssets: [], musicZones: [], soundAssets: ["bird.wav"], soundZones: [],
    sounds: [{ asset: 0, center: v(6, 0, 6), radius: 3 }],
    portals: [{ minimum: v(0, 0, 0), maximum: v(4, 4, 4), radius: 1, destinationMap: 7, faction: 2, destination: v(1, 2, 3) }],
    namedBoxes: [], npcs: [{ type: 1, id: 5, position: v(9, 0, 9) }],
    skyClouds: [], colors: [], fogStart: 10, fogEnd: 200,
  };
}

test("the lists moved in 3D are the ones whose x, y, z the client reads as a position; facing where it reads one", () => {
  for (let k = 0; k < 7; k++) assert.deepEqual(movedList(`pl:${k}`), { list: `place${k}`, turns: true });
  assert.deepEqual(movedList("mani"), { list: "mani", turns: true });
  assert.deepEqual(movedList("effects"), { list: "effects", turns: true });
  // An ambient sound's centre and an NPC's position: no facing in the file.
  assert.deepEqual(movedList("sounds"), { list: "sounds", turns: false });
  assert.deepEqual(movedList("npcs"), { list: "npcs", turns: false });
  // An object (a ladder's client half) has a facing too.
  assert.deepEqual(movedList("objects"), { list: "objects", turns: true });
  for (const layer of ["portals", "labels", "boxes", "music", "soundZones", "terrain", "pl:7", "pl:x"]) assert.equal(movedList(layer), null, layer);
  const d = doc();
  assert.deepEqual(placeOf(d, { layer: "pl:0", row: 1 }), placed(2));
  assert.deepEqual(placeOf(d, { layer: "effects", row: 0 }), placed(6));
  assert.deepEqual(placeOf(d, { layer: "npcs", row: 0 }), { position: v(9, 0, 9) });
  assert.deepEqual(placeOf(d, { layer: "sounds", row: 0 }), { position: v(6, 0, 6) });
  assert.equal(placeOf(d, { layer: "pl:0", row: 2 }), null);
  assert.deepEqual(placeOf(d, { layer: "objects", row: 0 }), placed(7));
});

test("a move or a turn is one set of that row with only the cells it changes, each as the f32 it is", () => {
  const was = placed(1);
  assert.deepEqual(placeOp("place0", 1, was, shifted(was, 2, 0, -0.1)), {
    op: "set", list: "place0", row: 1, column: "x", value: "3", also: [{ column: "z", value: String(Math.fround(0.9)) }],
  });
  assert.deepEqual(placeOp("place0", 1, was, shifted(was, 0, 1.5, 0)), { op: "set", list: "place0", row: 1, column: "y", value: "1.5" });
  // A quarter turn clockwise seen from above: +z becomes +x (yaw atan2(x, z) grows); a vertical up is not written.
  const quarter = turned(was, Math.PI / 2);
  assert.deepEqual(quarter.up, was.up);
  assert.deepEqual(placeOp("place2", 0, was, quarter), {
    op: "set", list: "place2", row: 0, column: "forwardX", value: "1", also: [{ column: "forwardZ", value: String(Math.fround(Math.cos(Math.PI / 2))) }],
  });
  // A tilted up turns with the forward.
  const tilted = turned({ ...was, up: v(0, 1, -1) }, Math.PI / 2);
  assert.ok(Math.abs(tilted.up!.x + 1) < 1e-12 && Math.abs(tilted.up!.z) < 1e-12);
  // An NPC: its position only.
  assert.deepEqual(placeOp("npcs", 0, { position: v(9, 0, 9) }, { position: v(9, 0, 19) }), { op: "set", list: "npcs", row: 0, column: "z", value: "19" });
  assert.equal(placeOp("place0", 0, was, shifted(was, 0, 0, 0)), null, "nothing changed: no edit");
  assert.equal(placeOp("place0", 0, was, shifted(was, 1e-9, 0, 0)), null, "the same f32: no edit");
  assert.equal(placeOp("place0", 0, was, shifted(was, NaN, 0, 0)), null, "never a value that is not a number");
});

test("a number typed in a place's card is the one move or turn that takes it there; no number, no change", () => {
  const was = { position: v(1.25, -3, 40), forward: v(0, 0, 1), up: v(0, 1, 0) };
  for (const [field, text, at] of [["x", "12.5", v(12.5, -3, 40)], ["y", " 7 ", v(1.25, 7, 40)], ["z", "-0.75", v(1.25, -3, -0.75)]] as const) {
    const change = typedChange(was, field, text);
    assert.ok(change && change.turn === 0, field);
    assert.deepEqual(moveBy(was, change).position, at, field);
    assert.deepEqual(moveBy(was, change).forward, was.forward, `${field}: a move does not turn`);
  }
  // A yaw typed in degrees, as the card shows it (atan2(forward.x, forward.z)): 90 looks along +x, and nothing moves.
  const quarter = moveBy(was, typedChange(was, "yaw", "90")!);
  assert.ok(Math.abs(quarter.forward!.x - 1) < 1e-6 && Math.abs(quarter.forward!.z) < 1e-6);
  assert.deepEqual(quarter.position, was.position);
  const back = moveBy(quarter, typedChange(quarter, "yaw", "-45")!);
  assert.ok(Math.abs(Math.atan2(back.forward!.x, back.forward!.z) + Math.PI / 4) < 1e-6);
  for (const text of ["", "  ", "abc", "1,5", "NaN", "Infinity", "1e999", "1e39", "-1e39"]) assert.equal(typedChange(was, "x", text), null, JSON.stringify(text));
  assert.equal(typedChange(was, "x", "1.25"), null, "there already: no edit");
  assert.equal(typedChange({ position: v(9, 0, 9) }, "yaw", "90"), null, "an NPC has no facing to turn");
  assert.equal(typedChange({ ...was, position: v(NaN, 0, 0) }, "x", "3"), null, "never a step that is not a number");
});

test("the page draws the tab's position and facing cells over the file, up to an edit that takes a file out", () => {
  const d = doc();
  const ops: MapOp[] = [
    { op: "set", list: "place0", row: 0, column: "x", value: "4.5", also: [{ column: "z", value: "-3" }] },
    { op: "set", list: "npcs", row: 0, column: "y", value: "2" },
    { op: "set", list: "mani", row: 0, column: "forwardX", value: "1", also: [{ column: "forwardZ", value: "0" }] },
    { op: "set", list: "sounds", row: 0, column: "x", value: "8" },
    { op: "set", list: "effects", row: 0, column: "upZ", value: "0.5" },
    { op: "set", list: "place0", row: 0, column: "file", value: "1" },
    { op: "set", list: "objects", row: 0, column: "x", value: "70" },
    { op: "set", list: "portals", row: 0, column: "minX", value: "-1" },
    { op: "set", list: "place2", row: 5, column: "x", value: "1" },
    { op: "rename", names: "place0", at: 0, name: "hut.smod" },
    { op: "delete", list: "place2", at: 0 },
    { op: "set", list: "place0", row: 1, column: "x", value: "100" },
  ];
  const shown = withMoves(d, ops);
  assert.deepEqual(shown.placements[0]!.rows[0], { index: 0, placement: { position: v(4.5, 0, -3), forward: v(0, 0, 1), up: v(0, 1, 0) } });
  assert.deepEqual(shown.npcs[0]!.position, v(9, 2, 9));
  assert.deepEqual(shown.maniRows[0]!.placement.forward, v(1, 0, 0));
  assert.deepEqual(shown.sounds[0]!.center, v(8, 0, 6));
  assert.deepEqual(shown.effects[0], { position: v(6, 0, 6), forward: v(0, 0, 1), up: v(0, 1, 0.5), sequence: 3 });
  // A portal box's cells are drawn (both halves move a portal's box), and an object's place (a ladder moves with its
  // server half); not drawn: other cells, a row the file has not, and anything after a file taken out.
  assert.deepEqual(shown.objects[0]!.placement, { ...d.objects[0]!.placement, position: { ...d.objects[0]!.placement.position, x: 70 } });
  assert.deepEqual(shown.portals, [{ ...d.portals[0]!, minimum: { ...d.portals[0]!.minimum, x: -1 } }]);
  assert.deepEqual(shown.placements[0]!.rows[1], d.placements[0]!.rows[1]);
  assert.equal(shown.placements[2]!.rows.length, 1);
  // The file as read is untouched, and with no such edit it is the very same object.
  assert.deepEqual(d, doc());
  assert.equal(withMoves(d, []), d);
  assert.equal(withMoves(d, [{ op: "rename", names: "place0", at: 0, name: "hut.smod" }]), d);
});

test("keys: arrows (the way the camera looks, a quarter turn at a time, Shift ten), height and turn", () => {
  const key = (code: string, shiftKey = false) => ({ code, key: code, shiftKey });
  const east = { x: 1, z: 0 };
  assert.deepEqual(nudgeOf(key("ArrowUp"), east), { dx: 0, dy: 0, dz: 1, turn: 0 });
  assert.deepEqual(nudgeOf(key("ArrowRight", true), east), { dx: 10, dy: 0, dz: 0, turn: 0 });
  assert.deepEqual(nudgeOf(key("ArrowDown"), east), { dx: 0, dy: 0, dz: -1, turn: 0 });
  assert.deepEqual(nudgeOf(key("ArrowLeft"), east), { dx: -1, dy: 0, dz: 0, turn: 0 });
  // The camera turned a little: still the nearest axis. Looking along +x, its right is -z.
  assert.deepEqual(nudgeOf(key("ArrowUp"), { x: Math.cos(0.5), z: Math.sin(0.5) }), { dx: 0, dy: 0, dz: 1, turn: 0 });
  assert.deepEqual(nudgeOf(key("ArrowUp"), { x: 0.2, z: -0.9 }), { dx: 1, dy: 0, dz: 0, turn: 0 });
  assert.deepEqual(nudgeOf(key("PageUp"), east), { dx: 0, dy: 1, dz: 0, turn: 0 });
  assert.deepEqual(nudgeOf(key("PageDown", true), east), { dx: 0, dy: -10, dz: 0, turn: 0 });
  assert.deepEqual(nudgeOf(key("BracketRight"), east), { dx: 0, dy: 0, dz: 0, turn: Math.PI / 180 });
  assert.deepEqual(nudgeOf(key("BracketLeft", true), east), { dx: 0, dy: 0, dz: 0, turn: -Math.PI / 18 });
  assert.equal(nudgeOf(key("KeyW"), east), null);
});

test("the pointer's ray: on the ground plane, on the vertical handle, and its angle around the place", () => {
  assert.deepEqual(onLevel({ from: v(0, 10, 0), way: v(0, -1, 1) }, 0), { x: 0, z: 10 });
  assert.equal(onLevel({ from: v(0, 10, 0), way: v(1, 0, 0) }, 0), null, "never meets it");
  assert.equal(onLevel({ from: v(0, 10, 0), way: v(0, 1, 0) }, 0), null, "behind the camera");
  assert.ok(Math.abs(heightOn({ from: v(10, 5, 0), way: v(-1, 0, 0) }, v(0, 0, 0))! - 5) < 1e-9);
  assert.ok(Math.abs(heightOn({ from: v(10, 0, 3), way: v(-1, 1, 0) }, v(0, 0, 3))! - 10) < 1e-9);
  assert.equal(heightOn({ from: v(0, 50, 0), way: v(0, -1, 0) }, v(0, 0, 0)), null, "looking straight down the handle");
  assert.ok(Math.abs(angleOn({ from: v(1, 10, 0), way: v(0, -1, 0) }, v(0, 0, 0))! - Math.PI / 2) < 1e-9);
  assert.ok(Math.abs(angleOn({ from: v(0, 10, 2), way: v(0, -1, 0) }, v(0, 0, 0))!) < 1e-9);
});

test("a click picks the nearest marker shown; a press finds the handle under it", () => {
  const d = doc();
  // From above: client x right, z down the screen, ten pixels a unit.
  const top = (p: V3) => ({ x: p.x * 10, y: p.z * 10 });
  const layers = buildLayers(d, [], null);
  const down = { from: v(0, 100, 0), way: v(0, -1, 0) };
  const pickAt = (dd: WorldDoc, ls: typeof layers, at: { x: number; y: number }, screen: (p: V3) => { x: number; y: number } | null) => nextHit(hitsAt(dd, ls, at, screen, down, false), null, false);
  assert.deepEqual(pickAt(d, layers, { x: 21, y: 18 }, top), { layer: "pl:0", row: 1 });
  assert.deepEqual(pickAt(d, layers, { x: 90, y: 92 }, top), { layer: "npcs", row: 0 });
  assert.equal(pickAt(d, layers, { x: 30, y: 35 }, top), null, "nothing within 8 pixels");
  assert.equal(pickAt(d, layers.filter((l) => l.id !== "npcs"), { x: 90, y: 92 }, top), null, "a hidden layer is not picked");
  assert.equal(pickAt(d, layers, { x: 21, y: 18 }, () => null), null, "behind the camera");
  // Seen at a slant: height up the screen, z half to the right and half down.
  const slant = (p: V3) => ({ x: 10 * (p.x + 0.5 * p.z), y: 10 * (0.5 * p.z - p.y) });
  const at = v(0, 0, 0);
  assert.equal(gripAt({ x: 0, y: -100 }, at, 10, true, slant), "height");
  assert.equal(gripAt({ x: 2, y: 1 }, at, 10, true, slant), "ground");
  // Seen from straight above the vertical handle lies on the place: the press moves the place over the ground.
  const above = (p: V3) => ({ x: 10 * p.x, y: 10 * p.z });
  assert.equal(gripAt({ x: 1, y: 1 }, at, 10, true, above), "ground");
  assert.equal(gripAt({ x: 60, y: 0 }, at, 10, true, above), "turn");
  assert.equal(gripAt({ x: 60, y: 0 }, at, 10, true, slant), "turn");
  assert.equal(gripAt({ x: 60, y: 0 }, at, 10, false, slant), null, "no ring without a facing");
  assert.equal(gripAt({ x: 20, y: 5 }, at, 10, true, slant), null);
});

test("the handles are off, with words, for a read-only file, a refusal, another reading, a file taken out, or a box", () => {
  const ok = { editable: true, refused: null, base: null, read: "aa", ops: [] as MapOp[] };
  assert.equal(whyNot("pl:0", ok), null);
  assert.equal(whyNot("npcs", { ...ok, base: "aa" }), null);
  assert.equal(whyNot("pl:0", { ...ok, editable: false }), READ_ONLY);
  assert.equal(whyNot("pl:0", { ...ok, refused: "The client reads this file by Episode 8's rule, which refuses it" }), "Places cannot be moved here: The client reads this file by Episode 8's rule, which refuses it");
  assert.equal(whyNot("pl:0", { ...ok, base: "bb" }), OTHER_READING);
  assert.equal(whyNot("pl:0", { ...ok, ops: [{ op: "delete", list: "place2", at: 0 }] }), TAKEN_OUT);
  assert.equal(whyNot("objects", ok), OBJECTS);
  assert.equal(whyNot("portals", ok), NOT_MOVED);
  for (const words of [READ_ONLY, OTHER_READING, TAKEN_OUT, OBJECTS, NOT_MOVED, NO_FACING]) assert.doesNotMatch(words, /\\|key|layouts/i);
  // Closing the tab drops its edits, so the words offer the Save that keeps them first.
  assert.match(OTHER_READING, /Save them in the Edit view/);
});

test("a move waiting its turn behind a take out, or on another reading, is refused in words and the list kept", async () => {
  const d = doc(), sel = { layer: "pl:0", row: 1 }, step = { dx: 1, dy: 0, dz: 0, turn: 0 };
  const takeOut: MapOp = { op: "delete", list: "place0", at: 0 };
  let kept: MapDraft = { base: "aa", seen: "s", ops: [], list: null };
  const store = { get: () => kept, set: (x: MapDraft) => void (kept = x) };
  const sent: MapOp[][] = [];
  // A take out on a big field answers late.
  const call = async (x: MapDraft) => {
    sent.push(x.ops);
    await new Promise((r) => setTimeout(r, x.ops.includes(takeOut) ? 30 : 0));
    return { base: x.base ?? "aa", seen: "s", ops: x.ops } as unknown as MapEdit;
  };
  // The Edit view's take out is asked first; the 3D step is pressed while it is on its way (the page's draft has no
  // delete yet, so the 3D view still shows handles).
  const out = editInTurn("tab", store, (x) => ({ ...x, ops: [...x.ops, takeOut] }), call);
  const move = editInTurn("tab", store, moveInTurn(d, "aa", sel, step), call);
  await out;
  await assert.rejects(move, (e: Error) => e.message === TAKEN_OUT);
  assert.deepEqual(kept.ops, [takeOut], "the take out is kept, the step is not");
  assert.equal(sent.length, 1, "the step was never sent, so no other row moved");
  // Edits begun on another reading than the one the page shows.
  kept = { base: "bb", seen: "s", ops: [], list: null };
  await assert.rejects(editInTurn("tab", store, moveInTurn(d, "aa", sel, step), call), (e: Error) => e.message === OTHER_READING);
  assert.deepEqual(kept.ops, []);
  // On the reading shown: one set, from the row as the list leaves it when its turn comes (here x 5 by an earlier edit).
  kept = { base: null, seen: null, ops: [{ op: "set", list: "place0", row: 1, column: "x", value: "5" }], list: null };
  const [, now] = await editInTurn("tab", store, moveInTurn(d, "aa", sel, step), call);
  assert.deepEqual(now.ops.at(-1), { op: "set", list: "place0", row: 1, column: "x", value: "6" });
  assert.equal(now.base, "aa");
  // A step that changes no cell adds no edit.
  const [, same] = await editInTurn("tab", store, moveInTurn(d, "aa", sel, { ...step, dx: 0 }), call);
  assert.equal(same.ops.length, 2);
});

test("the page and the 3D view: the page's own selection, the tab's own edit list, Undo, and the file read", () => {
  const map = read("src/features/legacy/LegacyMap.tsx");
  assert.match(map, /<LegacyMap3D archiveId=\{archiveId\} entry=\{entry\} file=\{gameFile\} tabKey=\{tabKey\} editable=\{edits\} read=\{read\.sha256\} onSelect=\{setSelection\} /);
  // A file the studio cannot read: the game's picture alone, never handles.
  assert.match(map, /unread=\{unread\} editable=\{false\} /);
  // The views draw the tab's edits only on the reading they were made on.
  // The sound and music zones are drawn first, as the server map's 3D view draws them (move3d `withBoxes`).
  assert.match(map, /draft\?\.base && draft\.base !== read\?\.sha256\) \? file : withBoxes\(file, draft\?\.ops \?\? \[\]\)/);
  const page = read("src/features/legacy/LegacyMap3D.tsx");
  assert.match(page, /useMove3D\(/);
  const hook = read("src/features/legacy/useMove3D.ts");
  assert.match(hook, /editInTurn\(tabKey, store, /, "each edit in turn, into the tab's own list");
  assert.match(hook, /mapEditApi\.edit\(archiveId, entry, d\.name \?\? null, d\.base \?\? read, d\.ops, null\)/, "on the file the page read, without rows");
  assert.match(hook, /edit\(undoStep, "The last edit was not taken back: "\)/, "Undo drops the last edit, or the last gesture of many (undoStep)");
  assert.match(hook, /setDraft\(tabKey, d, markOf\(d\)\)/, "the tab is marked as the Edit view marks it");
  assert.match(read("src/features/legacy/LegacyMapEdit.tsx"), /setDraft\(tabKey, d, markOf\(d\)\)/);
  assert.match(read("src/lib/legacy/mapEditApi.ts"), /export const UNSAVED = "edits that are not saved";/);
  for (const file of [hook, page, read("src/features/legacy/move3d.ts")]) assert.doesNotMatch(file, /invoke\(/, "through mapEditApi only");
  assert.match(hook, /"Escape"/, "Escape ends a drag, nothing written");
  assert.match(hook, /setPointerCapture/);
  // The move is checked again when its turn comes.
  assert.match(hook, /next = moveInTurn\(file, read, sel, change\)/);
  assert.match(hook, /edit\(next, "The move was not kept: "\)/);
  assert.match(hook, /run\(editInTurn\(tabKey, store, next, call\), about\)/);
  // As in useDrag, no key moves a place while a press is on.
  assert.match(hook, /if \(!n \|\| !selection\) return false;\n\s+x\.preventDefault\(\);\n\s+if \(dragging\.current\) return true;/);
  // The focus stop that takes the keys has a name that says them.
  assert.match(hook, /role: "application", "aria-label": `3D view of the map\. With a place selected: \$\{keysWords\(!!floor\)\}`/);
  assert.match(hook, /\$\{shown\("up"\)\} and \$\{shown\("down"\)\} set its height, .*\$\{floor \? `, \$\{shown\("ground"\)\} puts it on the ground` : ""\}; with Ctrl the steps are whole and the turns 15 degrees\. \$\{shown\("undo"\)\} takes the last edit back`/);
  assert.match(read("src/features/world/map3d.tsx"), /"tabIndex" \| "role" \| "aria-label" \| "className"/);
});

test("what the 3D view sends is what the Rust commands take", () => {
  const api = read("src/lib/legacy/mapEditApi.ts");
  assert.match(api, /\{ op: "set"; list: string; row: number; column: string; value: string; also\?: \{ column: string; value: string \}\[\]; held\?: string \}/);
  const rust = read("src-tauri/src/legacy/map_edit.rs");
  assert.match(rust, /#\[serde\(default, skip_serializing_if = "Option::is_none"\)\]\s+held: Option<String>,/, "the row's bytes go and come back with the edit");
  assert.match(rust, /#\[serde\(default, skip_serializing_if = "Vec::is_empty"\)\]\s+also: Vec<Also>,/);
  assert.match(rust, /pub struct Also \{\s+pub column: String,\s+pub value: String,\s+\}/);
  assert.match(read("src/lib/legacy/mapsApi.ts"), /sha256: string;/);
  assert.match(read("src-tauri/src/commands/legacy_maps.rs"), /pub sha256: String,/);
});

test("Ctrl: a move ends on whole steps on the axes it moves, a turn is whole 15 degrees; End puts a place on the floor", () => {
  const was = { position: v(1.4, 2.6, 3.2), forward: v(0, 0, 1), up: v(0, 1, 0) };
  assert.deepEqual(moveBy(was, { dx: 0.3, dy: 0, dz: 0, turn: 0, snap: true }).position, v(2, 2.6, 3.2), "y and z stay");
  const t = moveBy(was, { dx: 0, dy: 0, dz: 0, turn: 0.2, snap: true });
  assert.ok(Math.abs(t.forward!.x - Math.sin(TURN_STEP)) < 1e-9, "0.2 rad is one 15-degree step");
  assert.deepEqual(moveBy(was, { dx: 0, dy: 0, dz: 0, turn: 0.1, snap: true }).forward, was.forward, "under half a step: no turn");
  assert.ok(Math.abs(Math.hypot(t.forward!.x, t.forward!.z) - 1) < 1e-12, "a turn keeps lengths");
  // Ctrl with the keys.
  const east = { x: 1, z: 0 }, key = (code: string, ctrlKey = false) => ({ code, key: code, shiftKey: false, ctrlKey });
  assert.deepEqual(nudgeOf(key("BracketRight", true), east), { dx: 0, dy: 0, dz: 0, turn: TURN_STEP, snap: true });
  assert.deepEqual(nudgeOf(key("BracketLeft", true), east), { dx: 0, dy: 0, dz: 0, turn: -TURN_STEP, snap: true });
  assert.deepEqual(nudgeOf(key("ArrowUp", true), east), { dx: 0, dy: 0, dz: 1, turn: 0, snap: true });
  // End: the floor is looked for from one step over the place, so a place standing on it finds it.
  let asked: number[] = [];
  const floor = (x: number, z: number, below: number) => ((asked = [x, z, below]), 1.5);
  assert.deepEqual(groundChange(was, floor), { dx: 0, dy: 1.5 - 2.6, dz: 0, turn: 0 });
  assert.deepEqual(asked, [1.4, 3.2, 3.6]);
  assert.equal(groundChange(was, () => null), null, "no ground: no change");
  assert.equal(groundChange(was, () => NaN), null);
});

test("End is worked out on the row as the edits before it leave it", () => {
  const d = doc(), READ = "a".repeat(64), sel = { layer: "pl:0", row: 0 };
  const first: MapDraft = { base: READ, seen: null, list: null, ops: [{ op: "set", list: "place0", row: 0, column: "y", value: "7" }] };
  const next = moveInTurn(d, READ, sel, (was) => groundChange(was, () => 2))(first);
  assert.deepEqual(next.ops[1], { op: "set", list: "place0", row: 0, column: "y", value: "2" });
  assert.equal(moveInTurn(d, READ, sel, () => null)(first), first, "no ground: the list kept");
});

test("a click takes the marks under it, nearest first, then the boxes the ray passes through, smallest first; again: the next", () => {
  const d = doc();
  d.namedBoxes = [{ name: "inn", type: 2, minimum: v(1, 0, 1), maximum: v(3, 2, 3), angle: 0 }];
  const layers = buildLayers(d, [], null), top = (p: V3) => ({ x: p.x * 10, y: p.z * 10 });
  const down = (x: number, z: number) => ({ from: v(x, 100, z), way: v(0, -1, 0) });
  const hits = hitsAt(d, layers, { x: 20, y: 20 }, top, down(2, 2), true);
  assert.deepEqual(hits, [{ layer: "pl:0", row: 1 }, { layer: "boxes", row: 0 }, { layer: "portals", row: 0 }]);
  assert.deepEqual(hitsAt(d, layers, { x: 20, y: 20 }, top, down(2, 2), false), [{ layer: "pl:0", row: 1 }], "boxes only when asked");
  assert.deepEqual(nextHit(hits, null, true), hits[0]);
  assert.deepEqual(nextHit(hits, hits[0]!, true), hits[1]);
  assert.deepEqual(nextHit(hits, hits[2]!, true), hits[0], "round again after the last");
  assert.deepEqual(nextHit(hits, hits[1]!, false), hits[0], "another spot: the first");
  assert.equal(nextHit([], hits[0]!, true), null);
  // A box turned about its minimum corner: a quarter turn puts its far side at -z.
  const turned = { minimum: v(0, 0, 0), maximum: v(4, 1, 1), angle: Math.PI / 2 };
  assert.ok(throughBox({ from: v(0.5, 10, -2), way: v(0, -1, 0) }, turned));
  assert.equal(throughBox({ from: v(2, 10, 0.5), way: v(0, -1, 0) }, turned), null);
  assert.equal(throughBox({ from: v(2, 10, 2), way: v(0, 1, 0) }, { minimum: v(1, 0, 1), maximum: v(3, 2, 3), angle: 0 }), null, "behind the camera");
});
