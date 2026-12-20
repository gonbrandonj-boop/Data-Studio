// The map tab's Client map view, and an old client's .wld page opened on its own, move places as the server map's 3D view
// does: in 3D and in the 2D Map view, with the same rules (move3d.ts) and the tab's own edit list (the server map tab's
// client half, clientKey). Boxes (portals, sound and music zones, named boxes) move and are sized there too. The rules are
// run; the hook and the pages reach React, three.js and Tauri, so their wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { MapDraft, MapOp } from "../../src/lib/legacy/mapEditApi.ts";
import type { V3, WorldDoc } from "../../src/features/world/mapModel.ts";
import { BOX_LISTS, boxPlace, boxShift, moveInTurn, NOT_MOVED, OTHER_READING, sizeBase, sizedInTurn, SIZED_MEANWHILE, TAKEN_OUT, whyNot, withBoxes } from "../../src/features/legacy/move3d.ts";
import { grabsOutline, grabsRing } from "../../src/components/mapGrab.ts";
import { BOX_LISTS as TOOL_BOXES, cornerTo, sizeOf } from "../../src/features/servermap/tools/clientRows.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const v = (x: number, y: number, z: number): V3 => ({ x, y, z });
const none: MapDraft = { base: null, seen: null, ops: [], list: null };

/** A field with a portal, a sound zone, a music zone, a named box and an ambient sound. */
function doc(): WorldDoc {
  return {
    kind: "world", field: true, extent: 4, layers: [], water: "", layout: "",
    placements: [], maniAssets: [], maniRows: [], effectFile: "", effects: [], objects: [],
    musicAssets: ["town.mp3"], musicZones: [{ minimum: v(0, 0, 0), maximum: v(8, 4, 8), angle: 0, asset: 0, originalValue: 0 }],
    soundAssets: ["bird.wav"], soundZones: [{ minimum: v(10, 0, 10), maximum: v(14, 2, 14), names: ["bird.wav"] }],
    sounds: [{ asset: 0, center: v(6, 0, 6), radius: 3 }],
    portals: [{ minimum: v(0, 0, 0), maximum: v(4, 4, 4), radius: 1, destinationMap: 7, faction: 2, destination: v(1, 2, 3) }],
    namedBoxes: [{ minimum: v(20, 1, 20), maximum: v(30, 5, 24), angle: 0, name: "Gate", type: 0 }],
    npcs: [], skyClouds: [], colors: [], fogStart: 10, fogEnd: 200,
  } as unknown as WorldDoc;
}

test("boxes are moved only where the page asks for them (the .wld page's own views); a server map's 3D view keeps its pairs", () => {
  const ok = { editable: true, refused: null, base: null, read: "aa", ops: [] as MapOp[] };
  for (const layer of ["portals", "soundZones", "music", "labels", "boxes"]) {
    assert.equal(whyNot(layer, ok), NOT_MOVED, layer);
    assert.equal(whyNot(layer, { ...ok, boxes: true }), null, layer);
  }
  assert.equal(TOOL_BOXES, BOX_LISTS, "one list of the boxes, for the tool row and the handles");
  // A box's handle stands in the middle of its floor.
  assert.deepEqual(boxPlace(doc(), { layer: "portals", row: 0 }), { position: v(2, 0, 2) });
  assert.deepEqual(boxPlace(doc(), { layer: "boxes", row: 0 }), { position: v(25, 1, 22) });
  assert.equal(boxPlace(doc(), { layer: "pl:0", row: 0 }), null);
});

test("a box moved is one set of its six corner cells, as the tab's edits leave it, and every page draws it", () => {
  const d = doc(), step = { dx: 1, dy: 2, dz: -1, turn: 0.5 };
  const portal = moveInTurn(d, "aa", { layer: "portals", row: 0 }, step)(none);
  assert.deepEqual(portal.ops, [{ op: "set", list: "portals", row: 0, column: "minX", value: "1", also: [{ column: "minY", value: "2" }, { column: "minZ", value: "-1" }, { column: "maxX", value: "5" }, { column: "maxY", value: "6" }, { column: "maxZ", value: "3" }] }]);
  assert.equal(portal.base, "aa");
  // A named box is the list "areas"; the move after another is made on the box as the first left it.
  const named = moveInTurn(d, "aa", { layer: "labels", row: 0 }, step)(moveInTurn(d, "aa", { layer: "labels", row: 0 }, step)(none));
  assert.equal(named.ops.length, 2);
  assert.deepEqual(withBoxes(d, named.ops).namedBoxes[0]!.minimum, v(22, 5, 18));
  // Sound and music zones are drawn as the server map's 3D view draws them (atmosphereOf).
  const zone = moveInTurn(d, "aa", { layer: "soundZones", row: 0 }, { ...step, dy: 0 })(none);
  assert.equal((zone.ops[0] as Extract<MapOp, { op: "set" }>).list, "soundZones");
  assert.deepEqual(withBoxes(d, zone.ops).soundZones[0]!.maximum, v(15, 2, 13));
  const music = boxShift(d, "aa", 0, v(-2, 0, 0), "music")(none);
  assert.deepEqual(withBoxes(d, music.ops).musicZones[0]!.minimum, v(-2, 0, 0));
  // Nothing changes: no edit.
  assert.equal(moveInTurn(d, "aa", { layer: "portals", row: 0 }, { dx: 0, dy: 0, dz: 0, turn: 1 })(none).ops.length, 0);
  // Another reading: refused, as a placement's move is.
  assert.throws(() => moveInTurn(d, "aa", { layer: "portals", row: 0 }, step)({ ...none, base: "bb" }));
});

test("the Size handles: a box's corners, a turned box's far corner, a sound's ring; a corner dragged sets the box", () => {
  const d = doc();
  assert.equal(sizeOf(d, { layer: "portals", row: 0 })!.corners.length, 4);
  assert.deepEqual(sizeOf(d, { layer: "sounds", row: 0 })!.ring, { center: v(6, 0, 6), radius: 3 });
  assert.equal(sizeOf(d, { layer: "pl:0", row: 0 }), null);
  const box = { minimum: v(0, 0, 0), maximum: v(4, 4, 4), angle: 0 };
  assert.deepEqual(cornerTo(box, [1, 1], { x: 6, z: 7 }), { min: { x: 0, z: 0 }, max: { x: 6, z: 7 }, spot: v(6, 0, 7) });
  assert.deepEqual(cornerTo(box, [0, 0], { x: -1, z: -2 }), { min: { x: -1, z: -2 }, max: { x: 4, z: 4 }, spot: v(-1, 0, -2) });
  const turned = cornerTo({ ...box, angle: Math.PI / 2 }, [1, 1], { x: 3, z: -2 });
  assert.ok(Math.abs(turned.max.x - 2) < 1e-9 && Math.abs(turned.max.z - 3) < 1e-9, "set in the box's own frame");
});

test("a size is kept only on the row and reading it was worked out on: a move queued before it, another reading or a file taken out refuse it", () => {
  const d = doc(), sel = { layer: "portals", row: 0 }, was = sizeBase(d, sel);
  const op: MapOp = { op: "set", list: "portals", row: 0, column: "maxX", value: "9" };
  let read = "aa";
  const size = sizedInTurn(d, () => read, sel, was, op);
  assert.deepEqual(size(none).ops, [op]);
  assert.equal(size(none).base, "aa");
  // An arrow step queued before it moved the box: its absolute cells would undo the step, so it is refused.
  const stepped = moveInTurn(d, "aa", sel, { dx: 1, dy: 0, dz: 0, turn: 0 })(none);
  assert.throws(() => size(stepped), { message: SIZED_MEANWHILE });
  // Another box's step does not stand in its way.
  assert.deepEqual(size(moveInTurn(d, "aa", { layer: "boxes", row: 0 }, { dx: 1, dy: 0, dz: 0, turn: 0 })(none)).ops.length, 2);
  // The tab's edits on another reading than the one shown when it is kept (not when it was pressed).
  assert.throws(() => size({ ...none, base: "bb" }), { message: OTHER_READING });
  read = "bb";
  assert.equal(size({ ...none, base: "bb" }).ops.length, 1);
  assert.throws(() => size({ ...none, ops: [{ op: "delete" } as unknown as MapOp] }), { message: TAKEN_OUT });
  // A sound's ring: its radius changed before the size is kept.
  const sound = { layer: "sounds", row: 0 }, ring = sizedInTurn(d, () => "aa", sound, sizeBase(d, sound), { op: "set", list: "sounds", row: 0, column: "radius", value: "5" });
  assert.throws(() => ring({ ...none, ops: [{ op: "set", list: "sounds", row: 0, column: "radius", value: "4" }] }), { message: SIZED_MEANWHILE });
});

test("the Client map view is the .wld page on the server map tab's own client edits, the ones its 3D view makes", () => {
  const tab = read("src/features/servermap/MapTab.tsx");
  assert.match(tab, /<LegacyMap archiveId=\{archiveId\} entry=\{wld\} tabKey=\{clientKey\(tableId\)\} \/>/);
  const places = read("src/features/servermap/useClientPlaces.ts");
  assert.match(places, /const tabKey = read && archiveId !== null \? clientKey\(tableId\) : undefined;/);
  // The server map's 3D view moves no client box alone: a portal goes with its server half there.
  assert.doesNotMatch(places.match(/useMove3D\(\{[\s\S]*?\}\);/)![0], /boxes/);
});

test("the .wld page's 3D view moves and sizes boxes, and picks the boxes switched on", () => {
  const page = read("src/features/legacy/LegacyMap3D.tsx");
  assert.match(page, /useMove3D\(\{ archiveId, entry, tabKey, editable, read, file: asRead, doc: view\.doc, layers: view\.layers, visible, selection: view\.selection, onSelect, stage, floor, boxes: true \}\)/);
  assert.match(page, /free\.current = mv\.pick\(x, down\.current, true\);/);
  const hook = read("src/features/legacy/useMove3D.ts");
  assert.match(hook, /read, ops: draft\.ops, boxes \}/, "the handles' rule says boxes move here");
  assert.match(hook, /sizeOf\(shown, \{ layer, row \}\)/);
  assert.match(hook, /resizedBox\(sel\.layer, sel\.row, b, min, max\)/);
  assert.match(hook, /radiusSet\(sel\.row, grip\.ring\.radius, /);
  // A size is kept in the tab's own list, in turn after the other edits, checked then on the latest file and reading.
  assert.match(hook, /run\(editInTurn\(tabKey, store, sizedInTurn\(now\.current\.file, \(\) => now\.current\.read, sel, was, op\), call\), "The size was not kept: "\)/);
  assert.match(hook, /sizedFrom = sizeBase\(doc, sel\)/, "worked out on the row the press saw");
  // A drag's ghost is the move worked out as the edit would be, a box's too.
  assert.match(hook, /moveInTurn\(doc, read, sel, change\)\(NO_DRAFT\)\.ops\[0\]/);
  assert.match(hook, /ghost \? withBoxes\(doc, \[ghost\]\) : doc/);
  assert.match(read("src/features/servermap/tools/gestures.ts"), /import \{ cornerTo, radiusSet, resizedBox, sizeOf \} from "\.\/clientRows";/, "the Size tool's own rules");
});

test("the .wld page's 2D Map view moves the selected place with the same hook, the tab's own list and Undo", () => {
  const map = read("src/features/legacy/LegacyMap.tsx");
  assert.match(map, /const flat = useMove3D\(\{\n\s+archiveId, entry, tabKey, editable: edits && kind === "world" && current === "map", /);
  assert.match(map, /stage: NO_STAGE, floor, boxes: true,/);
  assert.match(map, /onMove=\{doc\.kind === "world" && flat\.movable \? \(dx, dz, snap\) => void flat\.move\(\{ dx, dy: 0, dz, turn: 0, \.\.\.\(snap && \{ snap \}\) \}\) : undefined\}/);
  assert.match(map, /onKey=\{doc\.kind === "world" \? \(e\) => \(flat\.movable \|\| e\.ctrlKey \|\| e\.metaKey\) && flat\.key\(e\) : undefined\}/);
  assert.match(map, /<Button icon=\{Undo2\} disabled=\{!flat\.edits \|\| flat\.busy\} onClick=\{flat\.undo\}/);
  const view = read("src/features/world/map2d.tsx");
  assert.match(view, /onMove=\{onMove\}\n\s+onKey=\{onKey\}/);
  const canvas = read("src/components/WorldMap2D.tsx");
  // A press on the selected shape drags it, not the view; the step is given once, when the button is let go.
  assert.match(canvas, /shape: !!onMove && onSelected\(e\.clientX - r\.left, e\.clientY - r\.top\)/);
  assert.match(canvas, /if \(d\.moved && d\.shape\) setShift\(/);
  assert.match(canvas, /if \(d\?\.moved && d\.shape && view\) onMove\?\.\(/);
  assert.match(canvas, /if \(!view \|\| onKey\?\.\(e\)\) return;/, "the page's keys come before the view's own");
  assert.match(canvas, /e\.key === "Escape" && \(drag\.current\?\.shape/, "Escape drops the drag");
  // The hook's keys, without a stage: the same steps as in 3D, told whether they were taken.
  const hook = read("src/features/legacy/useMove3D.ts");
  assert.match(hook, /const key = \(x: KeyboardEvent<Element>\): boolean => \{/);
  assert.match(hook, /move: \(change: Change \| \(\(was: Place\) => Change \| null\)\) => \(selection && movable \? send\(selection, change\) : Promise\.resolve\(false\)\)/);
});

test("a large selected box or polygon is dragged only by its edge, corners or middle handle: a press inside it otherwise pans", () => {
  const box: [number, number][] = [[0, 0], [400, 0], [400, 300], [0, 300]];
  assert.ok(grabsOutline(box, 200, 150), "the middle handle");
  assert.ok(grabsOutline(box, 0, 0) && grabsOutline(box, 403, 300), "a corner");
  assert.ok(grabsOutline(box, 120, 4) && grabsOutline(box, 395, 200), "an edge");
  assert.ok(!grabsOutline(box, 100, 100) && !grabsOutline(box, 300, 60), "inside, away from them");
  assert.ok(!grabsOutline(box, 500, 150) && !grabsOutline([], 0, 0));
  assert.ok(grabsRing(50, 50, 80, 50, 50) && grabsRing(50, 50, 80, 130, 50) && !grabsRing(50, 50, 80, 90, 50));
  const canvas = read("src/components/WorldMap2D.tsx");
  assert.match(canvas, /return grabsOutline\(\(s\.kind === "rect" \? rotatedCorners\(s\) : s\.points\)\.map\(\(\[x, z\]\) => toScreen\(x, z\)\), sx, sy\);/);
  assert.match(canvas, /if \(movable\) g\.fillRect\(mx - GRAB \/ 2, my - GRAB \/ 2, GRAB, GRAB\);/, "the middle handle is drawn");
});
