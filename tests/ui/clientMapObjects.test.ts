// The map tab's Client map view has no limits left: objects (a ladder's client half) move and turn there in 2D and 3D,
// a ladder's object takes its server ladder with it as one undo step, boxes and sounds are sized on the 2D map too, and
// the server map's NPC ring and End work in the game's look as in the studio's. The rules are run; the hooks and pages
// reach React, three.js and Tauri, so their wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { MapDraft, MapOp } from "../../src/lib/legacy/mapEditApi.ts";
import type { V3, WorldDoc } from "../../src/features/world/mapModel.ts";
import { moveInTurn, movedList, OBJECTS, whyNot, withMoves } from "../../src/features/legacy/move3d.ts";
import { objectFileRow, objectShownRow } from "../../src/features/world/mapModel.ts";
import { objectFollows, objectsShifted } from "../../src/features/servermap/tools/ladders.ts";
import { removedMany } from "../../src/features/servermap/tools/clientRows.ts";
import { ladderAloneWhy, ladderFollows } from "../../src/features/servermap/tools/ladders.ts";
import { unmoved } from "../../src/features/servermap/tools/clientRows.ts";
import { Turner, type TurnerArgs } from "../../src/features/servermap/useGizmo.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const v = (x: number, y: number, z: number): V3 => ({ x, y, z });
const none: MapDraft = { base: null, seen: null, ops: [], list: null };
const placement = (x: number, z: number) => ({ position: v(x, 0, z), forward: v(0, 0, 1), up: v(0, 1, 0) });

function doc(): WorldDoc {
  return {
    kind: "world", field: true, extent: 4, layers: [], water: "", layout: "", placements: [], maniAssets: [], maniRows: [], effectFile: "", effects: [],
    objects: [{ model: "ladder_01.smod", placement: placement(10, 20) }, { model: "ladder_02.smod", placement: placement(30, 40) }],
    musicAssets: [], musicZones: [], soundAssets: [], soundZones: [], sounds: [], portals: [], namedBoxes: [], npcs: [], skyClouds: [], colors: [], fogStart: 0, fogEnd: 0,
  } as unknown as WorldDoc;
}

test("an object moves and turns on the .wld page's own views, rows the client passes over or not", () => {
  const ok = { editable: true, refused: null, base: null, read: "aa", ops: [] as MapOp[] };
  assert.equal(whyNot("objects", { ...ok, boxes: true }), null);
  assert.equal(whyNot("objects", ok), OBJECTS, "the server map's 3D page moves it with its ladder, by the tool row");
  assert.deepEqual(movedList("objects"), { list: "objects", turns: true });
  // A gesture of many on the server map still moves an object only with its ladder (ladders.ts), never twice.
  assert.notEqual(unmoved("objects"), null);
});

test("an object's move is one set of its own cells; a turn turns its facing", () => {
  const d = doc(), sel = { layer: "objects", row: 1 };
  const moved = moveInTurn(d, "aa", sel, { dx: 2, dy: 1, dz: -3, turn: 0 })(none);
  assert.deepEqual(moved.ops, [{ op: "set", list: "objects", row: 1, column: "x", value: "32", also: [{ column: "y", value: "1" }, { column: "z", value: "37" }] }]);
  assert.deepEqual(withMoves(d, moved.ops).objects[1]!.placement.position, v(32, 1, 37));
  const turned = moveInTurn(d, "aa", sel, { dx: 0, dy: 0, dz: 0, turn: Math.PI / 2 })(none);
  const cells = turned.ops[0] as Extract<MapOp, { op: "set" }>;
  assert.equal(cells.list, "objects");
  assert.deepEqual([cells.column, ...(cells.also ?? []).map((c) => c.column)], ["forwardX", "forwardZ"]);
});

test("a ladder's object moved alone takes its server ladder by the same step; alone, with words, while they do not pair", () => {
  const view = { ladders: [{ text: "", x: 10, y: 0, z: 20 }, { text: "", x: 30, y: 5, z: 40 }], editable: ["ladders"] };
  assert.deepEqual(ladderFollows(view, 1, v(30, 0, 40), v(32, 1, 37)), { kind: "set", row: ["ladders", 1], edits: [{ path: ["x"], text: "32" }, { path: ["y"], text: "6" }, { path: ["z"], text: "37" }] });
  assert.equal(ladderFollows(view, 1, v(30, 0, 40), v(30, 0, 40)), null, "a turn: the ladder has no facing");
  assert.equal(ladderFollows({ ladders: [{ text: "", x: null, y: 0, z: 0 }] }, 0, v(0, 0, 0), v(1, 0, 0)), null);
  assert.equal(ladderAloneWhy(view, doc(), 1), null);
  assert.match(ladderAloneWhy({ ...view, editable: [] }, doc(), 1)!, /cannot be edited/);
  assert.match(ladderAloneWhy({ ...view, ladders: view.ladders.slice(0, 1) }, doc(), 0)!, /1 ladders and the client's 2 objects/);
});

test("the Client map view's hook sends an object's move with its ladder and undoes both halves as one step", () => {
  const hook = read("src/features/legacy/useMove3D.ts"), pair = read("src/features/legacy/ladderPair.ts");
  assert.doesNotMatch(hook, /objectRows/, "no refusal for a file whose object rows the client passes over");
  assert.match(hook, /pairTableOf\(tabKey \?\? null\)/);
  assert.match(pair, /isClientHalf\(tabKey\)/);
  assert.match(hook, /sel\.layer === "objects"( \|\| sel\.layer === "portals")? \? halves\(\) : null/);
  assert.match(hook, /moveWithLadder\(h, sel\.row, next\)/);
  assert.match(hook, /await undoBoth\(h\)/);
  // The server's half after the client's, the client's taken back on a refusal, and the gesture kept for one Undo.
  assert.match(pair, /editRows\(h\.tableId, \[client\.part\], seen\)/);
  assert.match(pair, /withoutGesture\(d, client, client\.redo\)/);
  assert.match(pair, /recorded\(logOf\(h\.tableId\)/);
  assert.match(pair, /\(verb === "Undo" \? api\.tableUndo : api\.tableRedo\)\(h\.tableId\)/);
  // Redo of both halves is tried before the client's own: the gesture of both was taken back last.
  assert.match(hook, /\(!!h && \(await redoBoth\(h\)\)\) \|\| \(!!store\.get\(\)\.undone\?\.length && \(await edit\(redoStep,/);
});

test("the 2D map sizes a box by its gold corner dots and a sound by its ring, as the 3D view does", () => {
  const map = read("src/components/WorldMap2D.tsx"), page = read("src/features/legacy/LegacyMap.tsx"), hook = read("src/features/legacy/useMove3D.ts");
  assert.match(map, /const gripAt = \(sx: number, sy: number\)/);
  assert.match(map, /onSize\?\.\(d\.size, \{ x, z \}, false\)/, "drawn while it is dragged");
  assert.match(map, /onSize\?\.\(d\.size, d\.moved \? \{ x, z \} : null, true\)/, "kept once let go");
  assert.match(map, /dropSize\(\);/, "Escape and a lost pointer drop it");
  assert.match(page, /grips=\{doc\.kind === "world" \? flat\.grips : null\}/);
  assert.match(page, /buildLayers\(flat\.doc, lists, zoneMap\)/, "the size is drawn as it goes");
  // The same maths as the 3D handles and the Size tool (clientRows.ts).
  assert.match(hook, /cornerTo\(b, grip\.corner, to\)/);
  assert.match(hook, /radiusSet\(sel\.row, grip\.ring\.radius/);
  assert.match(hook, /sizeKept\(sel, sizeBase\(doc, sel\), op\)/);
});

test("the NPC ring and End work in the game's look: no tool asks to switch to the studio's", () => {
  const writes: unknown[] = [], said: string[] = [];
  let turning = false;
  const args: TurnerArgs = {
    map: { floor: () => 3 }, server: { list: "npcs", row: 2, at: [1, 9, 1], angle: 1, free: true, name: "NPC 2" }, setTurning: (on) => void (turning = on),
    typing: () => false, refuse: () => undefined, say: (w) => void said.push(w), lockedServer: () => undefined, write: async (c) => (writes.push(c), true), reset: () => undefined,
  };
  const t = new Turner(() => args), key = (code: string) => ({ key: code, code, ctrlKey: false, altKey: false, metaKey: false, preventDefault: () => undefined });
  assert.equal(t.key(key("KeyE")), true);
  assert.equal(turning, true);
  assert.deepEqual(t.aim(), { at: [1, 9, 1], who: "npcs:2" });
  assert.equal(t.key(key("End")), true);
  assert.deepEqual(writes, [{ row: ["npcs", 2], edits: [{ path: ["points", 0, "y"], text: "3" }] }]);
  assert.deepEqual(said, []);
  for (const path of ["src/features/servermap/useGizmo.ts", "src/features/servermap/MapPage.tsx", "src/features/legacy/LegacyMap3D.tsx", "src/features/legacy/useMove3D.ts", "src/features/legacy/move3d.ts"])
    assert.doesNotMatch(read(path), /studio's look|switch to it|look only shows/i, path);
});

// File rows 0 and 3 are passed over by the client: shown 0 is file row 1, shown 1 is file row 2, shown 2 is file row 4.
function passedOver(): WorldDoc {
  const d = doc();
  return { ...d, objects: [...d.objects, { model: "ladder_03.smod", placement: placement(50, 60) }], skippedObjects: [0, 3] };
}

test("a shown object and its file row: the rows the client passes over are counted in the file only", () => {
  const d = passedOver();
  assert.deepEqual([0, 1, 2].map((i) => objectFileRow(d, i)), [1, 2, 4]);
  assert.deepEqual([0, 1, 2, 3, 4].map((r) => objectShownRow(d, r)), [null, 0, 1, null, 2]);
  assert.equal(objectFileRow(doc(), 1), 1, "none passed over: the same row");
});

test("a move, a ladder's step and a copy's source go to the object's file row, and are drawn on the object shown", () => {
  const d = passedOver(), sel = { layer: "objects", row: 2 };
  const moved = moveInTurn(d, "aa", sel, { dx: 1, dy: 0, dz: 0, turn: 0 })(none);
  assert.equal((moved.ops[0] as Extract<MapOp, { op: "set" }>).row, 4);
  const drawn = withMoves(d, moved.ops);
  assert.deepEqual(drawn.objects.map((o) => o.placement.position.x), [10, 30, 51], "only the object shown moved");
  assert.deepEqual(drawn.skippedObjects, [0, 3]);
  // An edit of a passed-over row (the Edit view's) moves nothing shown.
  assert.deepEqual(withMoves(d, [{ op: "set", list: "objects", row: 3, column: "x", value: "99" }]).objects, d.objects);
  // An added object copies the file row it names, and goes after every file row.
  const added = withMoves(d, [{ op: "add", list: "objects", name: "rope.smod", like: 1 }]);
  assert.deepEqual(added.objects[3]!.placement.position, v(10, 0, 20), "file row 1 is shown object 0");
  assert.equal(objectFileRow(added, 3), 5);
  const view = { ladders: [{ text: "", x: 10, y: 0, z: 20 }, { text: "", x: 30, y: 0, z: 40 }, { text: "", x: 50, y: 0, z: 60 }], editable: ["ladders"], areas: [], named: [], respawns: [], npcs: [], portals: [] } as never;
  const follows = objectFollows(view, d, 1, { kind: "set", row: ["ladders", 1], edits: [{ path: ["x"], text: "33" }] } as never);
  assert.equal(follows?.op === "set" && follows.row, 2);
  const flat = { floor: () => null } as never;
  assert.deepEqual(objectsShifted(d, [0, 2], 1, 0, flat).map((o) => (o.op === "set" ? o.row : -1)), [1, 4]);
});

test("the last object shown is taken out by its file row; the passed-over rows after it move up, the others stay", () => {
  const d = passedOver();
  const out = removedMany(d, "aa", [{ layer: "objects", row: 2 }])(none);
  assert.deepEqual(out.ops, [{ op: "removeRow", list: "objects", row: 4 }]);
  const gone = withMoves(d, out.ops);
  assert.deepEqual([gone.objects.length, gone.skippedObjects], [2, [0, 3]]);
  const middle = withMoves(d, [{ op: "removeRow", list: "objects", row: 3 }]);
  assert.deepEqual([middle.objects.length, middle.skippedObjects], [3, [0]], "a passed-over row taken out in the Edit view");
  assert.throws(() => removedMany(d, "aa", [{ layer: "objects", row: 1 }]), /Only the last/);
});
