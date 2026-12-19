// A portal's two halves, moved together: the server map's portal row and the client's portal box of the same row. On the
// server map's 3D page a press on the client's box used to select a half that could not move there (no gesture took it,
// useMove3D leaves boxes alone on that page). The rules are run; the hooks'
// wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { ServerMapView } from "../../src/lib/api.ts";
import { NO_DRAFT } from "../../src/lib/legacy/mapEditApi.ts";
import type { WorldDoc } from "../../src/features/world/mapModel.ts";
import { boxPlace, withBoxes } from "../../src/features/legacy/move3d.ts";
import { grabbable, movesAlone, serverPick, type Picked } from "../../src/features/servermap/tools/picked.ts";
import { portalAloneWhy, portalFollows, portalHalves, portalHeld, portalsMoved, portalsOutOfPair, portalStep } from "../../src/features/servermap/tools/portals.ts";
import { moved } from "../../src/features/servermap/shapes.ts";
import { Turner, type TurnerArgs } from "../../src/features/servermap/useGizmo.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const flat = { field: true, floor: () => 0 };
const v3 = (x: number, y: number, z: number) => ({ x, y, z });

function view(): ServerMapView {
  return {
    size: 100, number: 1, editable: ["monster_areas", "npcs", "portals", "respawn_areas", "ladders", "named_areas"],
    areas: [], npcs: [], portals: [{ text: "", x: 50, y: 0, z: 50 }, { text: "", x: 70, y: 0, z: 70 }], respawns: [], ladders: [], named: [], issues: [],
  } as unknown as ServerMapView;
}
function doc(): WorldDoc {
  const box = (x: number) => ({ minimum: v3(x - 1, 0, x - 1), maximum: v3(x + 1, 2, x + 1), radius: 0, destinationMap: 0, faction: 0, destination: v3(0, 0, 0) });
  return {
    kind: "world", field: true, extent: 100, layers: [], water: "", layout: "", maniAssets: [], maniRows: [], effectFile: "", effects: [], placements: [],
    objects: [], musicAssets: [], musicZones: [], soundAssets: [], soundZones: [], sounds: [], portals: [box(50), box(70)],
    namedBoxes: [], npcs: [], skyClouds: [], colors: [], fogStart: 0, fogEnd: 0,
  } as unknown as WorldDoc;
}
const clientPortal: Picked = { half: "client", layer: "portals", row: 1 };

test("the cause: a client portal box chosen on the server map's page is a thing a press and the arrows move", () => {
  assert.equal(movesAlone([clientPortal]), true, "before, only a ladder's object moved alone, so the box chosen held no press");
  assert.deepEqual(grabbable([], [clientPortal], movesAlone([clientPortal])), [clientPortal]);
  assert.equal(movesAlone([{ half: "client", layer: "objects", row: 0 }]), true);
  assert.equal(movesAlone([{ half: "client", layer: "npcs", row: 0 }]), false, "an NPC moves by useMove3D's own handles");
  assert.equal(movesAlone([serverPick("portals", 0)]), false, "a server portal moves by useDrag");
  // A press anywhere in the chosen box holds it, not only on its middle: the box is what is seen.
  const down = { from: [60, 30, 60] as [number, number, number], way: [10, -30, 10].map((v) => v / Math.hypot(10, 30, 10)) as [number, number, number] };
  assert.equal(portalHeld(doc(), 1, down), true);
  assert.equal(portalHeld(doc(), 0, down), false);
  assert.equal(portalHeld(doc(), 9, down), false);
});

test("the page sends a server portal's drag, arrow step and End through both halves, and its client box through the tool row", () => {
  const page = read("src/features/servermap/MapPage.tsx"), tools = read("src/features/servermap/tools/useMapTools.ts"), gestures = read("src/features/servermap/tools/gestures.ts");
  assert.match(page, /list === "portals" && selected \? t\.movePortal\(selected\.row, change\)/);
  assert.match(page, /onPointerDown=\{\(x\) => \(\(down\.current = \{ x: x\.clientX, y: x\.clientY \}\), leave\(\), g\.dragging\(\) \|\| t\.mode === "select" \|\| drag\.onDown\(x\)\)\}/);
  assert.match(tools, /const alonePick = movesAlone\(picks\);/);
  assert.match(tools, /portalHalves\(ladderHalves\(all, l\.view, c\.doc\), l\.view, c\.doc\)/);
  assert.match(gestures, /portalHeld\(/);
});

test("End puts a server portal on the ground (the page has one Turner for both looks)", () => {
  const writes: unknown[] = [], said: string[] = [];
  const args: TurnerArgs = {
    map: { floor: () => 3 }, server: { list: "portals", row: 0, at: [50, 0, 50], angle: null, free: true, name: "Portal 0" } as NonNullable<TurnerArgs["server"]>,
    setTurning: () => undefined, typing: () => false, refuse: () => undefined, say: (w) => void said.push(w), lockedServer: () => undefined,
    write: async (c) => (writes.push(c), true), reset: () => undefined,
  };
  const t = new Turner(() => args), key = (k: string) => ({ key: k, code: k, ctrlKey: false, altKey: false, metaKey: false, preventDefault: () => undefined });
  assert.equal(t.key(key("End")), true);
  assert.deepEqual(writes, [{ row: ["portals", 0], edits: [{ path: ["y"], text: "3" }] }]);
  assert.deepEqual(said, []);
});

test("a portal's halves pair by row while both lists have as many; else the half moved moves alone", () => {
  assert.equal(portalsOutOfPair(view(), doc()), null);
  assert.match(String(portalsOutOfPair(view(), { portals: doc().portals.slice(1) })), /2 portals and the client's 1/);
  assert.deepEqual(portalHalves([serverPick("portals", 1)], view(), doc()), [serverPick("portals", 1), clientPortal]);
  assert.deepEqual(portalHalves([clientPortal], view(), doc()), [clientPortal, serverPick("portals", 1)]);
  assert.deepEqual(portalHalves([clientPortal], view(), { portals: doc().portals.slice(1) }), [clientPortal]);
  assert.deepEqual(portalHalves([clientPortal, serverPick("portals", 1)], view(), doc()), [clientPortal, serverPick("portals", 1)], "no half twice");
});

test("the client box follows the server portal's own step, and the server portal the client box's", () => {
  const ground = { field: true, floor: (x: number) => (x > 55 ? 2 : 0) };
  const change = moved(view(), { list: "portals", row: 1 }, 3, -2, ground)!;
  assert.deepEqual(portalStep(view(), 1, change), { x: 3, y: 0, z: -2 });
  const d = portalsMoved(view(), doc(), "aa", [1], 3, -2, ground)(NO_DRAFT);
  assert.equal(d.ops.length, 1);
  assert.deepEqual(boxPlace(withBoxes(doc(), d.ops), { layer: "portals", row: 1 })?.position, v3(73, 0, 68));
  assert.deepEqual(portalFollows(view(), 0, v3(1.5, 0, -1)), { kind: "set", row: ["portals", 0], edits: [{ path: ["x"], text: "51.5" }, { path: ["z"], text: "49" }] });
  assert.equal(portalFollows(view(), 0, v3(0, 0, 0)), null);
  assert.equal(portalFollows({ ...view(), editable: [] }, 0, v3(1, 0, 0)), null);
  assert.equal(portalsMoved(view(), doc(), "aa", [1], 0, 0, flat)(NO_DRAFT).ops.length, 0);
});

test("the Client map view moves the server portal with its box as one step, and its Undo takes both", () => {
  assert.equal(portalAloneWhy(view(), doc(), 1), null);
  assert.match(String(portalAloneWhy({ ...view(), editable: [] }, doc(), 1)), /cannot be edited/);
  assert.match(String(portalAloneWhy(view(), { portals: doc().portals.slice(1) }, 0)), /2 portals and the client's 1/);
  const move = read("src/features/legacy/useMove3D.ts"), pair = read("src/features/legacy/portalPair.ts");
  assert.match(move, /if \(h && sel\.layer === "portals"\) return moveWithPortal\(h, sel\.row, next\);/);
  assert.match(move, /undoBoth\(h\)/, "one Undo takes a gesture of both halves");
  assert.match(pair, /recorded\(logOf\(h\.tableId\)/);
  assert.match(pair, /withoutGesture\(d, client, client\.redo\)/, "the box's move is taken back when the server refuses");
});
