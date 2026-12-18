// New sound zones and named boxes of the client's map (servermap/library/added.ts, world_write/added_boxes.rs): drawn on
// the ground by the tool row or made by a command, one edit each, drawn over the page's document as the backend writes
// them, and taken out again: a sound zone or a named box from anywhere (the save re-points the label files that name a box by its row).
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { ServerMapView } from "../../src/lib/api.ts";
import { NO_DRAFT, opWords, type MapOp } from "../../src/lib/legacy/mapEditApi.ts";
import { readMapValue, type V3, type WorldDoc } from "../../src/features/world/mapModel.ts";
import { withMoves } from "../../src/features/legacy/move3d.ts";
import { atmosphereOf } from "../../src/features/servermap/atmosphere/atmosphere.ts";
import { boxAdded, soundNames, ZONE_SOUNDS } from "../../src/features/servermap/library/added.ts";
import { removedMany } from "../../src/features/servermap/tools/clientRows.ts";
import { checkCommand, type Catalog, type Command } from "../../src/features/servermap/commands/registry.ts";
import { compile, type Ctx } from "../../src/features/servermap/commands/compile.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const catalog = JSON.parse(read("src/features/servermap/commands/catalog.json")) as Catalog;
const v = (x: number, y: number, z: number): V3 => ({ x, y, z });
const BOX = { x0: 10, z0: 20, x1: 30, z1: 40 };

function doc(): WorldDoc {
  const d = readMapValue("world", {}) as WorldDoc;
  return {
    ...d,
    soundAssets: ["bird.wav"],
    soundZones: [{ minimum: v(0, 0, 0), maximum: v(5, 5, 5), sounds: [0] }, { minimum: v(6, 0, 6), maximum: v(9, 5, 9), sounds: [0] }],
    namedBoxes: [{ minimum: v(0, 0, 0), maximum: v(8, 8, 8), angle: 0.25, name: "Town", type: 0 }, { minimum: v(1, 0, 1), maximum: v(2, 2, 2), angle: 0, name: "Gate", type: 2 }],
  };
}

test("a box drawn on the ground is one edit from 50 below the ground to 200 above, refused as the backend refuses it", () => {
  const zone = boxAdded("soundZones", BOX, 7, soundNames(" wind.wav, BIRD.WAV ,, "));
  assert.deepEqual(zone, { op: "addBox", list: "soundZones", names: ["wind.wav", "BIRD.WAV"], minimum: [10, -43, 20], maximum: [30, 207, 40] });
  assert.deepEqual(boxAdded("areas", BOX, 0, ["Harbour"], 2), { op: "addBox", list: "areas", names: ["Harbour"], minimum: [10, -50, 20], maximum: [30, 200, 40], kind: 2 });
  assert.equal(ZONE_SOUNDS, 4);
  assert.match(String(boxAdded("soundZones", BOX, 0, ["a", "b", "c", "d", "e"])), /1 to 4/);
  assert.match(String(boxAdded("soundZones", BOX, 0, [])), /1 to 4/);
  assert.match(String(boxAdded("soundZones", BOX, 0, ["a\u0001.wav"])), /control/);
  assert.match(String(boxAdded("areas", BOX, 0, ["   "])), /needs a name/);
  assert.match(String(boxAdded("areas", BOX, 0, ["a", "b"])), /one name/);
  assert.match(String(boxAdded("areas", BOX, 0, ["x".repeat(256)])), /255/);
  assert.match(String(boxAdded("areas", { ...BOX, x1: 10 }, 0, ["Town"])), /size/);
  assert.match(String(boxAdded("areas", BOX, Number.NaN, ["Town"])), /numbers only/);
  assert.match(String(boxAdded("areas", BOX, 0, ["Town"], -1)), /type/);
  assert.match(opWords(zone as MapOp), /Sound|soundZones/);
});

test("a new sound zone is drawn with its sounds, a new name after the last, and set and taken out like the others", () => {
  const d = doc(), add = boxAdded("soundZones", BOX, 0, ["bird.wav", "wind.wav"]) as MapOp;
  const out = atmosphereOf(d, [add, { op: "set", list: "soundZones", row: 2, column: "maxX", value: "33" }]);
  assert.deepEqual(out.soundAssets, ["bird.wav", "wind.wav"]);
  assert.deepEqual(out.soundZones[2], { minimum: v(10, -50, 20), maximum: v(33, 200, 40), sounds: [0, 1] });
  // From anywhere: the later zones move up, the names stay.
  const gone = atmosphereOf(d, [add, { op: "removeRow", list: "soundZones", row: 0 }]);
  assert.deepEqual(gone.soundZones.map((z) => z.sounds), [[0], [0, 1]]);
  assert.deepEqual(gone.soundAssets, ["bird.wav", "wind.wav"]);
  // withMoves leaves the zone to the atmosphere: it is not drawn twice.
  assert.equal(withMoves(out, [add]).soundZones.length, 3);
});

test("a new named box is drawn after the last, and any one is taken out", () => {
  const d = doc(), add = boxAdded("areas", BOX, 0, ["Harbour"]) as MapOp;
  const out = withMoves(d, [add]);
  assert.deepEqual(out.namedBoxes[2], { minimum: v(10, -50, 20), maximum: v(30, 200, 40), angle: 0, name: "Harbour", type: 0 });
  assert.equal(withMoves(d, [add, { op: "removeRow", list: "areas", row: 2 }]).namedBoxes.length, 2);
  assert.deepEqual(withMoves(d, [{ op: "removeRow", list: "areas", row: 0 }]).namedBoxes, d.namedBoxes.slice(1), "the rows after it move up");
  assert.equal(withMoves(d, [{ op: "removeRow", list: "areas", row: 9 }]), d, "no such row");
});

test("Delete takes sound zones and named boxes from anywhere, as one step", () => {
  const d = doc();
  const zones = removedMany(d, "abc", [{ layer: "soundZones", row: 0 }])(NO_DRAFT);
  assert.deepEqual(zones.ops, [{ op: "removeRow", list: "soundZones", row: 0 }]);
  assert.equal(zones.base, "abc");
  const last = removedMany(d, "abc", [{ layer: "boxes", row: 1 }])(NO_DRAFT);
  assert.deepEqual(last.ops, [{ op: "removeRow", list: "areas", row: 1 }]);
  const both = removedMany(d, "abc", [{ layer: "labels", row: 0 }, { layer: "boxes", row: 1 }])(NO_DRAFT);
  assert.deepEqual(both.ops, [{ op: "removeRow", list: "areas", row: 1 }, { op: "removeRow", list: "areas", row: 0 }], "the last first, so each row names its box");
  assert.deepEqual(both.joined, [1]);
});

function ctx(more: Partial<Ctx> = {}): Ctx {
  const view = { size: 100, number: 1, editable: [], areas: [], npcs: [], portals: [], respawns: [], ladders: [], named: [], issues: [] } as unknown as ServerMapView;
  return { view, revision: 1, found: () => true, floor: { field: true, floor: () => 4 }, doc: doc(), file: doc(), read: "abc", draft: NO_DRAFT, terrain: null, walls: null, stamps: [], ...more };
}
const cmd = (name: string, args: Record<string, unknown>): Command => {
  const c = checkCommand(catalog, { name, args });
  assert.ok(c.ok, c.ok ? "" : c.why);
  return c.command;
};
const why = (name: string, args: Record<string, unknown>) => {
  const c = checkCommand(catalog, { name, args });
  return c.ok ? "" : c.why;
};

test("add_sound_zone and add_named_box are commands, checked at the boundary and made into the tool's one edit", () => {
  const zone = compile(ctx(), cmd("add_sound_zone", { box: BOX, sound: "wind.wav", sound3: "bird.wav" }));
  assert.ok(zone.ok && zone.effect.kind === "rows" && zone.effect.next);
  assert.deepEqual(zone.effect.next(NO_DRAFT).ops, [{ op: "addBox", list: "soundZones", names: ["wind.wav", "bird.wav"], minimum: [10, -46, 20], maximum: [30, 204, 40] }]);
  const named = compile(ctx(), cmd("add_named_box", { box: BOX, name: "Harbour", type: 2 }));
  assert.ok(named.ok && named.effect.kind === "rows");
  assert.deepEqual(named.effect.next!(NO_DRAFT).ops[0], { op: "addBox", list: "areas", names: ["Harbour"], minimum: [10, -46, 20], maximum: [30, 204, 40], kind: 2 });
  // The boundary: control characters, lengths, ranges and unknown arguments.
  assert.match(why("add_named_box", { box: BOX, name: "a\nb" }), /control/);
  assert.match(why("add_named_box", { box: BOX, name: "x".repeat(256) }), /longer than 255/);
  assert.match(why("add_named_box", { box: BOX, name: "Town", type: -1 }), /from 0/);
  assert.match(why("add_named_box", { box: BOX, name: "Town", type: 1.5 }), /whole/);
  assert.match(why("add_sound_zone", { box: BOX }), /sound is missing/);
  assert.match(why("add_sound_zone", { box: BOX, sound: "a", sound5: "e" }), /no argument "sound5"/);
  assert.match(why("add_sound_zone", { box: { x0: 0, z0: 0, x1: 9000, z1: 5 }, sound: "a" }), /from 0 to 8192/);
  // Against the map: off it, or with no client map open.
  const off = compile(ctx(), cmd("add_sound_zone", { box: { x0: 0, z0: 0, x1: 500, z1: 5 }, sound: "a.wav" }));
  assert.ok(!off.ok && /on the map/.test(off.why));
  const closed = compile(ctx({ doc: null }), cmd("add_named_box", { box: BOX, name: "Town" }));
  assert.ok(!closed.ok && /not open/.test(closed.why));
});

test("the tool row draws both on the ground, with the names typed beside it", () => {
  const row = read("src/features/servermap/tools/ToolRow.tsx"), gestures = read("src/features/servermap/tools/gestures.ts"), tools = read("src/features/servermap/tools/useMapTools.ts");
  assert.match(row, /\["soundZone", "New sound zone"/);
  assert.match(row, /\["namedBox", "New named box"/);
  assert.match(row, /t\.setBoxText\(e\.target\.value\)/);
  assert.match(gestures, /soundZone: "soundZones", namedBox: "areas"/);
  assert.match(tools, /boxAdded\(list, box, y/);
  assert.match(tools, /both\(\[\], withOp\(c\.read, op\)/, "one edit of the client's draft, one undo step");
});
