// The tool row of a server map's 3D page: many things chosen, moved, copied and taken out as one step of each half, a
// new area drawn on the ground, a guard's points, a client box resized. The rules are run; the page's wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { ServerMapView } from "../../src/lib/api.ts";
import { NO_DRAFT, undoStep, type MapDraft, type MapOp } from "../../src/lib/legacy/mapEditApi.ts";
import { serverStillHolds } from "../../src/features/servermap/halves.ts";
import { OTHER_READING, TAKEN_OUT, withMoves } from "../../src/features/legacy/move3d.ts";
import { withObjects } from "../../src/features/servermap/tools/ladders.ts";
import type { WorldDoc } from "../../src/features/world/mapModel.ts";
import { layersOf } from "../../src/features/servermap/shapes.ts";
import { boundsOf, grabbable, inRect, likeThis, npcHalves, serverPick, toggled, unpaired, withHalves, type Picked } from "../../src/features/servermap/tools/picked.ts";
import { copiedRows, groundBox, movedRows, newArea, pointAdded, pointRemoved, removedRows, usualHeight } from "../../src/features/servermap/tools/serverRows.ts";
import { copiedMany, joinedFrom, movedMany, radiusSet, removedMany, resizedBox } from "../../src/features/servermap/tools/clientRows.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const flat = { field: true, floor: () => 0 };
const mark = (x: number, z: number) => ({ text: "", x, y: 0, z });

function view(): ServerMapView {
  return {
    size: 100, number: 1, editable: ["monster_areas", "npcs", "portals", "respawn_areas", "ladders", "named_areas"],
    areas: [{ text: "", box: { x0: 10, z0: 10, x1: 20, z1: 20, y0: 0, y1: 5 }, count: 1, monsters: [[1, 7]] }],
    npcs: [{ ...mark(30, 30), angle: 0, guard: true, path: [[30, 0, 30], [40, 0, 30]], kind: 1, id: 2 }],
    portals: [mark(50, 50)], respawns: [{ text: "", boxes: [{ x0: 0, z0: 0, x1: 4, z1: 4, y0: 0, y1: 0 }] }], ladders: [mark(60, 60)], named: [], issues: [],
  } as unknown as ServerMapView;
}

const v3 = (x: number, y: number, z: number) => ({ x, y, z });
const at = (x: number) => ({ position: v3(x, 0, x), forward: v3(0, 0, 1), up: v3(0, 1, 0) });
function doc(): WorldDoc {
  return {
    kind: "world", field: true, extent: 100, layers: [], water: "", layout: "", maniAssets: [], maniRows: [], effectFile: "", effects: [{ position: v3(1, 0, 1), forward: v3(0, 0, 1), up: v3(0, 1, 0), sequence: 0 }],
    placements: [{ names: ["house.smod"], rows: [{ index: 0, placement: at(1) }, { index: 0, placement: at(2) }] }],
    objects: [{ model: "ladder.smod", placement: at(60) }], musicAssets: [], musicZones: [], soundAssets: [], soundZones: [], sounds: [{ asset: 0, center: v3(5, 0, 5), radius: 1 }],
    portals: [{ minimum: v3(49, 0, 49), maximum: v3(51, 2, 51), radius: 0, destinationMap: 0, faction: 0, destination: v3(0, 0, 0) }],
    namedBoxes: [], npcs: [{ type: 1, id: 2, position: v3(30, 0, 30) }], skyClouds: [], colors: [], fogStart: 0, fogEnd: 0,
  };
}

test("Ctrl+click puts a thing in and takes it out; F looks at the middle of them all", () => {
  let all: Picked[] = [];
  all = toggled(all, serverPick("npcs", 0));
  all = toggled(all, { half: "client", layer: "pl:0", row: 1 });
  assert.equal(all.length, 2);
  assert.deepEqual(toggled(all, serverPick("npcs", 0)), [{ half: "client", layer: "pl:0", row: 1 }]);
  assert.deepEqual(boundsOf([v3(0, 1, 0), v3(10, 3, 4), null]), { x: 5, y: 1, z: 2, size: 10 });
  assert.equal(boundsOf([null]), null);
});

test("a box on the screen takes what is shown inside it, and all like this takes the same model", () => {
  const layers = layersOf(view(), new Set(["npcs", "portals"]));
  const screen = (s: { x: number; z: number }) => ({ x: s.x, y: s.z });
  const client = { doc: doc(), layers: [{ id: "pl:0", rows: [0, 1] }] as never };
  const found = inRect({ x0: 0, y0: 0, x1: 35, y1: 35 }, screen, layers, client);
  assert.deepEqual(found, [serverPick("npcs", 0), { half: "client", layer: "pl:0", row: 0 }, { half: "client", layer: "pl:0", row: 1 }]);
  assert.equal(likeThis({ half: "client", layer: "pl:0", row: 0 }, layers, client).length, 2);
});

test("many server rows move by whole steps, a guard with every point, as one gesture", () => {
  const parts = movedRows(view(), [{ list: "npcs", row: 0 }, { list: "monster_areas", row: 0 }], 2.4, 0, flat);
  assert.equal(parts.length, 2);
  const npc = parts[0]!;
  assert.equal(npc.kind, "set");
  assert.deepEqual(npc.kind === "set" && npc.edits.map((e) => [e.path.join("/"), e.text]), [["points/0/x", "32"], ["points/1/x", "42"]]);
});

test("copies go after the last; portals and ladders only go from the end", () => {
  const copies = copiedRows(view(), [{ list: "portals", row: 0 }], 3, 0, flat);
  assert.ok(Array.isArray(copies));
  assert.deepEqual(copies[0], { kind: "add", list: ["portals"], duplicate: 0, edits: [{ path: ["x"], text: "53" }] });
  const v = { ...view(), portals: [mark(1, 1), mark(2, 2)] } as ServerMapView;
  assert.match(String(removedRows(v, [{ list: "portals", row: 0 }])), /Only the last portals/);
  assert.deepEqual(removedRows(v, [{ list: "portals", row: 1 }, { list: "npcs", row: 0 }]), [
    { kind: "remove", list: ["portals"], rows: [1] },
    { kind: "remove", list: ["npcs"], rows: [0] },
  ]);
});

test("a new area is a box on the ground in whole steps; a respawn area needs one to copy", () => {
  assert.equal(groundBox({ x: 3, z: 3 }, { x: 3.2, z: 9 }, 100), null);
  const box = groundBox({ x: 9.6, z: 2 }, { x: 2.2, z: -5 }, 100)!;
  assert.deepEqual(box, { x0: 2, z0: 0, x1: 10, z1: 2 });
  const area = newArea(view(), "monster_areas", box, null, flat);
  assert.ok(typeof area !== "string" && area.kind === "add" && area.duplicate === null);
  // An empty new area is as high as most of the map's own areas (the one there is 5 high); in a map with none, 2.
  const heights = (v: ServerMapView) => {
    const made = newArea(v, "monster_areas", box, null, { field: true, floor: () => 3 });
    return typeof made === "string" ? [] : ["y0", "y1"].map((key) => made.edits.find((e) => e.path[0] === key)?.text);
  };
  assert.deepEqual(heights(view()), ["3", "8"]);
  assert.deepEqual(heights({ ...view(), areas: [] } as ServerMapView), ["3", "5"]);
  const three = view().areas[0]!, flatOne = { ...three, box: { ...three.box, y1: 0 } };
  assert.equal(usualHeight({ ...view(), areas: [three, flatOne, flatOne] } as ServerMapView), 0);
  // Heights that differ in their last places only are one height: the file's are differences of two short numbers.
  const high = (y0: number, y1: number) => ({ ...three, box: { ...three.box, y0: Math.fround(y0), y1: Math.fround(y1) } });
  const nearlyTwo = [high(10, 12.0000038), high(20, 21.9999905), high(1, 3)], seven = [high(1, 8), high(2, 9)];
  assert.notEqual(nearlyTwo[0]!.box.y1! - nearlyTwo[0]!.box.y0!, nearlyTwo[1]!.box.y1! - nearlyTwo[1]!.box.y0!);
  assert.equal(usualHeight({ ...view(), areas: [...seven, ...nearlyTwo] } as ServerMapView), 2);
  // A respawn area copies the row it is like; it never takes the monster areas' height.
  const lost = newArea(view(), "respawn_areas", box, 7, { field: true, floor: () => 3 });
  assert.deepEqual(typeof lost === "string" ? [] : lost.edits.filter((e) => /^y/.test(String(e.path.at(-1)))).map((e) => e.text), ["3", "3"]);
  assert.match(String(newArea({ ...view(), respawns: [] } as ServerMapView, "respawn_areas", box, null, flat)), /copy of one/);
  const respawn = newArea(view(), "respawn_areas", box, 0, flat);
  assert.ok(typeof respawn !== "string" && respawn.kind === "add" && respawn.edits.every((e) => e.path[0] === "boxes"));
});

test("a guard's point is added after the last, and the first point stays", () => {
  assert.deepEqual(pointAdded(view(), 0, 100), { kind: "add", list: ["npcs", 0, "points"], duplicate: 1, edits: [{ path: ["x"], text: "42" }] });
  assert.match(String(pointRemoved(view(), 0, 0)), /first point/);
  assert.deepEqual(pointRemoved(view(), 0, 1), { kind: "remove", list: ["npcs", 0, "points"], rows: [1] });
});

test("client rows added and taken out are drawn as the backend makes them", () => {
  const d = doc();
  const added = withMoves(d, [{ op: "add", list: "place0", name: "HOUSE.smod", like: null, place: [7, 1, 7, 0, 0, 1, 0, 1, 0] }, { op: "removeRow", list: "place0", row: 0 }]);
  assert.deepEqual(added.placements[0]!.rows.map((r) => [r.index, r.placement.position.x]), [[0, 2], [0, 7]]);
  assert.equal(added.placements[0]!.names.length, 1);
  const npc = withMoves(d, [{ op: "appendRow", list: "npcs", like: 0 }]);
  assert.equal(npc.npcs.length, 2);
});

test("a client gesture of many is one Undo; copies and deletes keep the client's rules", () => {
  const d = doc(), base: MapDraft = { ...NO_DRAFT, ops: [{ op: "set", list: "place0", row: 0, column: "x", value: "9" }] };
  const moved = movedMany(d, "sha", [{ layer: "pl:0", row: 0 }, { layer: "pl:0", row: 1 }, { layer: "portals", row: 0 }], { x: 2, y: 0, z: 0 })(base);
  assert.equal(moved.ops.length, 4);
  assert.deepEqual(moved.joined, [2, 3]);
  assert.deepEqual(undoStep(moved).ops, base.ops);
  assert.equal(undoStep(undoStep(moved)).ops.length, 0);
  assert.deepEqual(joinedFrom(base, 0), base);
  const copied = copiedMany(d, "sha", d, [{ layer: "pl:0", row: 1 }, { layer: "npcs", row: 0 }], { x: 3, y: 0, z: 0 }, () => 0)(NO_DRAFT);
  assert.deepEqual(copied.ops.map((o) => o.op), ["add", "appendRow", "set"]);
  assert.deepEqual(copied.ops[0], { op: "add", list: "place0", name: "house.smod", like: null, place: [5, 0, 2, 0, 0, 1, 0, 1, 0] });
  // An effect's copy plays its sequence at the new place; a row of a list the client keeps the count of is refused.
  const effect = copiedMany(d, "sha", d, [{ layer: "effects", row: 0 }], { x: 1, y: 0, z: 0 })(NO_DRAFT);
  assert.deepEqual(effect.ops, [{ op: "add", list: "effects", name: "0", like: null, place: [2, 0, 1, 0, 0, 1, 0, 1, 0] }]);
  assert.equal(withMoves(d, effect.ops).effects.length, 2);
  assert.throws(() => copiedMany(d, "sha", d, [{ layer: "effects", row: 7 }], { x: 1, y: 0, z: 0 })(NO_DRAFT), /no effect 7/);
  assert.throws(() => copiedMany(d, "sha", d, [{ layer: "mani", row: 0 }], { x: 1, y: 0, z: 0 })(NO_DRAFT), /keep their count/);
  // An effect is taken out from anywhere, and the map is drawn without it.
  const three = withMoves(d, [...effect.ops, { op: "add", list: "effects", name: "4", like: null, place: [9, 0, 9, 0, 0, 1, 0, 1, 0] }]);
  const less = removedMany(three, "sha", [{ layer: "effects", row: 1 }, { layer: "effects", row: 0 }])(NO_DRAFT);
  assert.deepEqual(less.ops, [{ op: "removeRow", list: "effects", row: 1 }, { op: "removeRow", list: "effects", row: 0 }]);
  assert.deepEqual(withMoves(three, less.ops).effects.map((e) => e.sequence), [4]);
  assert.equal(undoStep(less).ops.length, 0);
  assert.throws(() => removedMany(d, "sha", [{ layer: "mani", row: 0 }]), /keep their count/);
  const gone = removedMany(d, "sha", [{ layer: "pl:0", row: 0 }, { layer: "pl:0", row: 1 }])(NO_DRAFT);
  assert.deepEqual(gone.ops.map((o) => o.op === "removeRow" && o.row), [1, 0]);
  assert.throws(() => removedMany({ ...d, npcs: [...d.npcs, ...d.npcs] }, "sha", [{ layer: "npcs", row: 0 }]), /Only the last NPCs/);
});

test("an NPC leaves the middle of the client's list only with its row of the server's map", () => {
  const npc = (id: number, x: number) => ({ type: 1, id, position: v3(x, 0, x) });
  const d: WorldDoc = { ...doc(), npcs: [npc(2, 30), npc(3, 40), npc(4, 50)] };
  const v = { ...view(), npcs: [30, 40, 50].map((x, i) => ({ ...view().npcs[0]!, ...mark(x, x), kind: 1, id: i + 2 })) } as ServerMapView;
  // Both halves chosen (the delete adds each thing's other half): the client's rows that go with a server row.
  const picks: Picked[] = [serverPick("npcs", 1), { half: "client", layer: "npcs", row: 1 }];
  const withServer = npcHalves(picks, v, d);
  assert.deepEqual([...withServer], [[1, { kind: 1, id: 3, x: 40, z: 40 }]]);
  const gone = removedMany(d, "sha", [{ layer: "npcs", row: 1 }], withServer)(NO_DRAFT);
  assert.deepEqual(gone.ops, [{ op: "removeRow", list: "npcs", row: 1, withServer: { kind: 1, id: 3, x: 40, z: 40 } }]);
  assert.deepEqual(withMoves(d, gone.ops).npcs.map((n) => n.id), [2, 4]);
  assert.equal(undoStep(gone).ops.length, 0);
  // The client's row alone is not in it, and is still refused, in words that say what would take it out.
  assert.equal(npcHalves([{ half: "client", layer: "npcs", row: 1 }], v, d).size, 0);
  assert.throws(() => removedMany(d, "sha", [{ layer: "npcs", row: 1 }]), /Only the last NPCs.*with its row of the server's map/);
  assert.throws(() => removedMany(d, "sha", [{ layer: "npcs", row: 1 }], new Map()), /Only the last NPCs/);
  // The last goes without one, and a middle one with it, in one step: from the last row back.
  const two = removedMany(d, "sha", [{ layer: "npcs", row: 0 }, { layer: "npcs", row: 2 }], npcHalves([serverPick("npcs", 0), { half: "client", layer: "npcs", row: 0 }], v, d))(NO_DRAFT);
  assert.deepEqual(two.ops, [{ op: "removeRow", list: "npcs", row: 2 }, { op: "removeRow", list: "npcs", row: 0, withServer: { kind: 1, id: 2, x: 30, z: 30 } }]);
  assert.deepEqual(two.joined, [1]);
  // Another row's server half does not let a row go: 2 goes with its own, and 0 is still not the last.
  assert.throws(() => removedMany(d, "sha", [{ layer: "npcs", row: 0 }, { layer: "npcs", row: 2 }], npcHalves([serverPick("npcs", 2), { half: "client", layer: "npcs", row: 2 }], v, d)), /Only the last NPCs/);
  // The two last ones go without any, as before.
  assert.deepEqual(removedMany(d, "sha", [{ layer: "npcs", row: 2 }, { layer: "npcs", row: 1 }])(NO_DRAFT).ops, [{ op: "removeRow", list: "npcs", row: 2 }, { op: "removeRow", list: "npcs", row: 1 }]);
  // A portal is not an NPC: its other half does not let it leave the middle.
  assert.equal(npcHalves([serverPick("portals", 0), { half: "client", layer: "portals", row: 0 }], v, d).size, 0);
});

test("the client's map is not saved while the server's map still holds an NPC taken out with it", () => {
  const v = view();
  const gone: MapOp = { op: "removeRow", list: "npcs", row: 0, withServer: { kind: 1, id: 2, x: 30, z: 30 } };
  // The server's map as saved still holds the NPC (its delete was undone alone): refused, in words.
  const why = serverStillHolds([gone], v);
  assert.match(why ?? "", /type 1, id 2/);
  assert.match(why ?? "", /still holds/);
  assert.match(why ?? "", /was not saved/);
  // Gone from the server's map, moved away, or another NPC there: saved.
  assert.equal(serverStillHolds([gone], { ...v, npcs: [] } as ServerMapView), null);
  assert.equal(serverStillHolds([gone], { ...v, npcs: [{ ...v.npcs[0]!, x: 31 }] } as ServerMapView), null);
  assert.equal(serverStillHolds([gone], { ...v, npcs: [{ ...v.npcs[0]!, id: 9 }] } as ServerMapView), null);
  // Edits without such a row ask nothing of the server's map.
  assert.equal(serverStillHolds([{ op: "removeRow", list: "npcs", row: 0 }, { op: "appendRow", list: "npcs", like: null }], v), null);
  // Two of a kind taken out at one place while one is still there: said once for the one that is left.
  const twin = serverStillHolds([gone, gone], v);
  assert.match(twin ?? "", /type 1, id 2/);
  // One of that type and id with no place cannot be told from the one that went: the save waits, in words.
  const unplaced = serverStillHolds([gone], { ...v, npcs: [{ ...v.npcs[0]!, x: null }] } as ServerMapView);
  assert.match(unplaced ?? "", /with no place, its row 0/);
  assert.match(unplaced ?? "", /was not saved/);
  assert.equal(serverStillHolds([gone], { ...v, npcs: [{ ...v.npcs[0]!, id: 9, x: null }] } as ServerMapView), null, "another NPC's missing place is not asked about");
  // The save asks before it writes, on the server's map as it is saved: not while the server's map has an edit of its
  // own (asked in the store, as it is now), and then on the map itself.
  const half = read("src/features/servermap/clientHalf.ts");
  assert.match(half, /serverStillHolds\(d\.ops, await api\.serverMapView\(tableId\)\)/);
  assert.ok(half.indexOf("serverStillHolds(") < half.indexOf("mapEditApi.save("), "asked before the save");
  assert.match(half, /if \(useApp\.getState\(\)\.tables\[tableId\]\?\.state\.dirty !== false\)\s+throw new Error\("These edits take an NPC out/);
  assert.ok(half.indexOf("state.dirty !== false") < half.indexOf("serverStillHolds("), "the server's map is saved first");
  assert.match(read("src/features/table/useSave.ts"), /const dirty = useApp\.getState\(\)\.tables\[tableId\]\?\.state\.dirty \?\? info\.state\.dirty;\s+if \(half && !dirty\) return saveHalf\(\);/);
  // The Edit view's own Save writes the client's map alone: held until the server's map is saved, and asked the same;
  // its copy is asked too, and neither is written with no server map open.
  const edit = read("src/features/legacy/LegacyMapEdit.tsx");
  assert.match(edit, /if \(d\.ops\.some\(\(op\) => op\.op === "removeRow" && op\.withServer\)\) \{\s+if \(table === null\) throw new Error\("[^"]*no server map is open[^"]*"\);\s+if \(!asNew && useApp\.getState\(\)\.tables\[table\]\?\.state\.dirty !== false\)\s+throw new Error/);
  assert.ok(edit.indexOf("serverStillHolds(d.ops, await api.serverMapView(table))") < edit.indexOf("mapEditApi.save(archiveId, entry"), "asked before the Edit view's save");
  assert.ok(edit.indexOf("serverStillHolds(d.ops, await api.serverMapView(table))") > 0);
  // "Save as…" writes both copies or neither: asked before the server's copy is written.
  const copy = read("src/features/servermap/saveAs.ts");
  assert.ok(copy.indexOf("serverStillHolds(d.ops, await api.serverMapView(tableId))") > 0);
  // (The first `tableSaveCopy` is the map with no client half known: it has no client edits to ask about.)
  assert.ok(copy.indexOf("serverStillHolds(d.ops") < copy.lastIndexOf("api.tableSaveCopy("), "asked before either copy is written");
  assert.ok(copy.indexOf("serverStillHolds(d.ops") < copy.indexOf("mapEditApi.targetFree("), "and before the copy's own name is asked about");
});

test("a copy of a portal or ladder takes its other half, and waits while the halves' counts differ", () => {
  const halves = withHalves([serverPick("portals", 0), serverPick("ladders", 0), serverPick("npcs", 0)], view(), doc());
  assert.deepEqual(halves.slice(3), [{ half: "client", layer: "portals", row: 0 }, { half: "client", layer: "objects", row: 0 }, { half: "client", layer: "npcs", row: 0 }]);
  assert.equal(unpaired(halves, view(), doc()), null);
  assert.match(String(unpaired(halves, view(), { ...doc(), portals: [] })), /1 portals and the client's 0/);
});

test("a move of many is held only by a thing the user chose, never by a half that moves along with it", () => {
  const chosen = [serverPick("portals", 0), serverPick("npcs", 0)], halves = withHalves(chosen, view(), doc());
  assert.ok(halves.length > chosen.length);
  assert.deepEqual(grabbable(chosen, chosen, false), chosen);
  assert.ok(!grabbable(chosen, halves, false).some((p) => p.half === "client"), "the client portal is not a handle");
  // One thing chosen: no move of many, unless it moves alone (a ladder's client object).
  assert.deepEqual(grabbable([], [serverPick("npcs", 0)], false), []);
  assert.deepEqual(grabbable([], [{ half: "client", layer: "objects", row: 0 }], true), [{ half: "client", layer: "objects", row: 0 }]);
  assert.match(read("src/features/servermap/tools/gestures.ts"), /grabbable\(a\.many, a\.picks, a\.alone\)/);
});

test("a ladder's client object is refused before the server's half is written when the tab's edits are on another reading", () => {
  const op = { op: "set" as const, list: "objects", row: 0, column: "x", value: "61" };
  assert.deepEqual(withObjects("aa", [op])(NO_DRAFT).ops, [op]);
  assert.equal(withObjects("aa", [op])(NO_DRAFT).base, "aa");
  assert.throws(() => withObjects("aa", [op])({ ...NO_DRAFT, base: "bb" }), { message: OTHER_READING });
  assert.throws(() => withObjects("aa", [op])({ ...NO_DRAFT, base: "aa", ops: [{ op: "delete", list: "objects", at: 0 }] }), { message: TAKEN_OUT });
  // Both gestures that move a ladder's object use it, and `both` tries the client's step before it writes the server's.
  const tools = read("src/features/servermap/tools/useMapTools.ts");
  assert.match(tools, /withObjects\(c\.read, objects\)\(out\)/);
  assert.match(tools, /withObjects\(c\.read, \[op\]\), `Ladder/);
  assert.match(tools, /\|\| \(next && clientTry\(next\)\);\n\s+if \(why\) return \(l\.say\(why\), false\);/);
});

test("a client box is resized in its own cells, and a sound by its radius", () => {
  const was = { minimum: v3(0, 0, 0), maximum: v3(4, 2, 4) };
  assert.deepEqual(resizedBox("music", 3, was, { x: 0, z: 0 }, { x: 6, z: 4 }), { op: "set", list: "music", row: 3, column: "maxX", value: "6" });
  assert.equal(resizedBox("effects", 0, was, { x: 0, z: 0 }, { x: 6, z: 4 }), null);
  assert.deepEqual(radiusSet(0, 1, 2.5), { op: "set", list: "sounds", row: 0, column: "radius", value: "2.5" });
  assert.equal(radiusSet(0, 1, -1), null);
});

test("the page wires the tool row: one command for many server rows, keys before the others", () => {
  const page = read("src/features/servermap/MapPage.tsx");
  assert.match(page, /if \(t\.onKey\(x\)\) return;/);
  assert.match(page, /x\.isPropagationStopped\(\) \|\| t\.onPointerDownCapture\(x\)/);
  assert.match(page, /lazy\(\(\) => import\("\.\/tools\/ToolRow"\)\)/);
  assert.match(read("src-tauri/src/lib.rs"), /map_rows::table_edit_rows/);
  assert.match(read("src/features/legacy/useMove3D.ts"), /edit\(undoStep, "The last edit was not taken back: "\)/);
});
