// The rules behind the handles' bar on a server map's 3D page: its kept settings, one change as each of many things
// takes it (a shared pivot or each its own), what a server row can take of it, lining up and spreading; and choosing by
// a rule: a box on the screen by the things' own boxes, a line drawn round them, a model's name, a kind, a distance,
// all but those chosen, with the hidden and the locked left out.
import { test } from "node:test";
import assert from "node:assert/strict";
import type { ServerMapView } from "../../src/lib/api.ts";
import type { LayerDef, WorldDoc } from "../../src/features/world/mapModel.ts";
import { layersOf } from "../../src/features/servermap/shapes.ts";
import { moveBy } from "../../src/features/legacy/move3d.ts";
import { serverPick, type Picked } from "../../src/features/servermap/tools/picked.ts";
import { aligned, ANGLE_PRESETS, changeFor, changes, cleanSettings, distributed, middleOf, serverStep, TRANSFORM_DEFAULTS, typedStep, ANGLE_RANGE } from "../../src/features/servermap/tools/transform.ts";
import { byKind, byName, everything, inLasso, inRectByBounds, insideLine, inverted, kindsOf, pickKey, rectsMeet, screenBox, shownLayers, shownServer, unhidden, withinRadius, without, type Shown } from "../../src/features/servermap/tools/selection.ts";

const v3 = (x: number, y: number, z: number) => ({ x, y, z });
const near = (a: number, b: number, why?: string) => assert.ok(Math.abs(a - b) < 1e-9, `${why ?? ""} ${a} is not ${b}`);
const NONE = { dx: 0, dy: 0, dz: 0, turn: 0 };

test("the kept settings: anything that is no setting is the default's; the presets are the prompt's six angles", () => {
  assert.deepEqual(cleanSettings(null), TRANSFORM_DEFAULTS);
  assert.deepEqual(cleanSettings({ local: true, grid: 0.5, angle: 45, surface: true, pivot: "each" }), { local: true, grid: 0.5, angle: 45, surface: true, pivot: "each" });
  assert.deepEqual(cleanSettings({ local: "yes", grid: -1, angle: NaN, surface: 1, pivot: "mine" }), TRANSFORM_DEFAULTS);
  assert.deepEqual(cleanSettings({ grid: 5000, angle: 720 }), TRANSFORM_DEFAULTS, "out of range is not kept");
  assert.deepEqual([...ANGLE_PRESETS], [1, 5, 15, 30, 45, 90]);
  assert.equal(typedStep("22.5", ANGLE_RANGE), 22.5);
  assert.equal(typedStep("", ANGLE_RANGE), null);
  assert.equal(typedStep("0", ANGLE_RANGE), null);
  assert.equal(typedStep("abc", ANGLE_RANGE), null);
});

test("one turn of many: round the shared pivot each is carried, with its own pivot each stays where it stands", () => {
  const quarter = { ...NONE, turn: Math.PI / 2 }, pivot = v3(10, 0, 10), place = { position: v3(12, 0, 10), forward: v3(0, 0, 1), up: v3(0, 1, 0) };
  const shared = moveBy(place, changeFor(quarter, pivot, "shared")), each = moveBy(place, changeFor(quarter, pivot, "each"));
  near(shared.position.x, 10, "x"), near(shared.position.z, 8, "z"); // clockwise seen from above: +x goes to -z
  near(shared.forward!.x, 1), near(shared.forward!.z, 0);
  assert.deepEqual(each.position, place.position);
  near(each.forward!.x, 1);
  assert.equal(changeFor({ ...NONE, dx: 3 }, pivot, "shared").about, undefined, "a move has no pivot");
  assert.equal(changes(NONE), false);
  assert.equal(changes({ ...NONE, spin: { axis: v3(1, 0, 0), angle: 0.1 } }), true);
  assert.equal(changes({ ...NONE, facing: { forward: v3(0, 0, 1), up: v3(0, 1, 0) } }), true);
});

test("a server row takes the step over the ground and the turn about the vertical; a lift or a tilt is not flat", () => {
  const spot = v3(12, 0, 10);
  const round = serverStep(spot, { ...NONE, turn: Math.PI / 2, about: v3(10, 0, 10) });
  near(round.dx, -2), near(round.dz, -2), near(round.turn, Math.PI / 2);
  assert.equal(round.flat, true);
  assert.equal(serverStep(spot, { ...NONE, dy: 2 }).flat, false);
  assert.equal(serverStep(spot, { ...NONE, spin: { axis: v3(1, 0, 0), angle: 0.5 } }).flat, false);
  // A lift is not flat but leaves a step over the ground; a turn about a level axis is tilted: no step of it is taken.
  assert.equal(serverStep(spot, { ...NONE, dx: 3, dy: 2 }).tilted, false);
  assert.equal(serverStep(spot, { ...NONE, spin: { axis: v3(1, 0, 0), angle: 0.5 }, about: v3(0, 0, 50) }).tilted, true);
  assert.equal(serverStep(spot, { ...NONE, spin: { axis: v3(0, -3, 0), angle: 0.5 } }).tilted, false);
  const upright = serverStep(spot, { ...NONE, spin: { axis: v3(0, 2, 0), angle: 0.5 } });
  assert.equal(upright.flat, true);
  near(upright.turn, 0.5);
  near(serverStep(spot, { ...NONE, dx: 0.4, snap: true }).dx, 0.4, "the snap is the caller's: the step is as given");
});

test("lining up takes each to the least, the middle or the most; spreading keeps the ends and evens the rest", () => {
  const spots = [v3(0, 0, 5), v3(10, 2, 1), v3(4, 8, 9)];
  assert.deepEqual(aligned(spots, "x", "min").map((c) => c.dx), [0, -10, -4]);
  assert.deepEqual(aligned(spots, "y", "max").map((c) => c.dy), [8, 6, 0]);
  assert.deepEqual(aligned(spots, "z", "middle").map((c) => c.dz), [0, 4, -4]);
  assert.deepEqual(aligned(spots, "x", "min").map((c) => [c.dy, c.dz, c.turn]), [[0, 0, 0], [0, 0, 0], [0, 0, 0]], "the other axes stay");
  assert.deepEqual(distributed(spots, "x").map((c) => c.dx), [0, 0, 1], "0, 4, 10 becomes 0, 5, 10");
  assert.deepEqual(distributed([v3(0, 0, 0), v3(9, 0, 0), v3(1, 0, 0), v3(2, 0, 0)], "x").map((c) => c.dx), [0, 0, 2, 4]);
  assert.deepEqual(distributed(spots.slice(0, 2), "x").map((c) => c.dx), [0, 0], "two stay");
  assert.deepEqual(middleOf(spots), v3(5, 4, 5));
  assert.equal(middleOf([]), null);
});

// ---- choosing ----
const mark = (x: number, z: number) => ({ text: "", x, y: 0, z });
function view(): ServerMapView {
  return {
    size: 100, number: 1, editable: [],
    areas: [{ text: "", box: { x0: 10, z0: 10, x1: 20, z1: 20, y0: 0, y1: 5 }, count: 1, monsters: [[1, 7]] }],
    npcs: [{ ...mark(30, 30), angle: 0, guard: false, path: [[30, 0, 30]], kind: 1, id: 2 }, { ...mark(70, 70), angle: 0, guard: false, path: [[70, 0, 70]], kind: 1, id: 3 }],
    portals: [], respawns: [], ladders: [], named: [], issues: [],
  } as unknown as ServerMapView;
}
const at = (x: number, z: number) => ({ position: v3(x, 0, z), forward: v3(0, 0, 1), up: v3(0, 1, 0) });
function doc(): WorldDoc {
  return {
    kind: "world", field: true, extent: 100, layers: [], water: "", layout: "", maniAssets: [], maniRows: [], effectFile: "", effects: [],
    placements: [{ names: ["House_A.smod", "tree01.smod"], rows: [{ index: 0, placement: at(31, 30) }, { index: 1, placement: at(50, 50) }, { index: 1, placement: at(90, 90) }] }],
    objects: [], musicAssets: [], musicZones: [], soundAssets: [], soundZones: [], sounds: [], portals: [], namedBoxes: [], npcs: [], skyClouds: [], colors: [], fogStart: 0, fogEnd: 0,
  } as unknown as WorldDoc;
}
const layer = (rows: number[]): LayerDef => ({ id: "pl:0", label: "Buildings", group: "", color: "", shapes: rows.map(() => ({}) as never), rows, total: 3, note: "" });
const all = (): Shown => ({ server: layersOf(view(), new Set(["npcs", "monster_areas"])), client: { doc: doc(), layers: [layer([0, 1, 2])] } });
const screen = (s: { x: number; z: number }) => ({ x: s.x, y: s.z });
const client = (row: number): Picked => ({ half: "client", layer: "pl:0", row });
const keys = (picks: Picked[]) => picks.map(pickKey);

test("a box on the screen takes a thing when the box of its model meets it, also when its place is outside", () => {
  const shown = all();
  // The tree at (50, 50) has a wide model: its corners reach x 40..60. A box at x 38..42 meets the model, not the place.
  const corners = (s: { layer: string; row: number }) => (s.row === 1 ? [v3(40, 0, 45), v3(60, 0, 45), v3(40, 9, 55), v3(60, 9, 55)] : null);
  assert.deepEqual(keys(inRectByBounds({ x0: 38, y0: 44, x1: 42, y1: 46 }, screen, shown, corners)), ["c:pl:0:1"]);
  assert.deepEqual(keys(inRectByBounds({ x0: 38, y0: 44, x1: 42, y1: 46 }, screen, shown, () => null)), [], "by its place alone it is outside");
  assert.deepEqual(keys(inRectByBounds({ x0: 29, y0: 29, x1: 32, y1: 31 }, screen, shown, () => null)), ["s:npcs:0", "c:pl:0:0"]);
  // A corner behind the camera: the box is not known, and the thing is not taken.
  assert.deepEqual(inRectByBounds({ x0: 0, y0: 0, x1: 100, y1: 100 }, (s) => (s.x === 60 ? null : screen(s)), shown, corners).some((p) => pickKey(p) === "c:pl:0:1"), false);
  assert.deepEqual(screenBox([{ x: 1, y: 5 }, { x: 4, y: 2 }]), { x0: 1, y0: 2, x1: 4, y1: 5 });
  assert.equal(screenBox([]), null);
  assert.equal(rectsMeet({ x0: 0, y0: 0, x1: 2, y1: 2 }, { x0: 2, y0: 2, x1: 3, y1: 3 }), true);
  assert.equal(rectsMeet({ x0: 0, y0: 0, x1: 2, y1: 2 }, { x0: 3, y0: 0, x1: 4, y1: 2 }), false);
});

test("a line drawn round things takes those inside it, by a shape a box cannot make", () => {
  // An L: (0,0) (100,0) (100,40) (40,40) (40,100) (0,100). (31,30) and (30,30) are in it; (50,50) is in its notch.
  const line = [{ x: 0, y: 0 }, { x: 100, y: 0 }, { x: 100, y: 40 }, { x: 40, y: 40 }, { x: 40, y: 100 }, { x: 0, y: 100 }];
  assert.equal(insideLine({ x: 30, y: 30 }, line), true);
  assert.equal(insideLine({ x: 50, y: 50 }, line), false);
  assert.deepEqual(keys(inLasso(line, screen, all())), ["s:monster_areas:0", "s:npcs:0", "c:pl:0:0"]);
  assert.deepEqual(inLasso(line.slice(0, 2), screen, all()), [], "two points hold nothing");
});

test("by a model's name, by a kind, within a distance, and all but those chosen", () => {
  const shown = all();
  assert.deepEqual(keys(byName("TREE", shown)), ["c:pl:0:1", "c:pl:0:2"], "whatever the case");
  assert.deepEqual(keys(byName("house_a", shown)), ["c:pl:0:0"]);
  assert.deepEqual(byName("  ", shown), []);
  assert.deepEqual(kindsOf(shown, { npcs: "NPCs", monster_areas: "Monster areas" }), [
    { key: "s:monster_areas", name: "Monster areas (server)", count: 1 }, { key: "s:npcs", name: "NPCs (server)", count: 2 }, { key: "c:pl:0", name: "Buildings (client)", count: 3 },
  ]);
  assert.deepEqual(keys(byKind("s:npcs", shown)), ["s:npcs:0", "s:npcs:1"]);
  assert.deepEqual(keys(byKind("c:pl:0", shown)), ["c:pl:0:0", "c:pl:0:1", "c:pl:0:2"]);
  assert.deepEqual(keys(withinRadius(v3(30, 99, 30), 1, shown)), ["s:npcs:0", "c:pl:0:0"], "over the ground: the height does not count");
  assert.deepEqual(withinRadius(v3(30, 0, 30), NaN, shown), []);
  assert.deepEqual(keys(inverted([serverPick("npcs", 0), client(1)], shown)), ["s:monster_areas:0", "s:npcs:1", "c:pl:0:0", "c:pl:0:2"]);
  assert.equal(everything(shown).length, 6);
});

test("the hidden are not there to be chosen, and the locked are left out of what is chosen", () => {
  const shown = all(), hidden = new Set(["s:npcs:1", "c:pl:0:1"]);
  const left = unhidden(shown, hidden);
  assert.deepEqual(keys(everything(left).map((e) => e.pick)), ["s:monster_areas:0", "s:npcs:0", "c:pl:0:0", "c:pl:0:2"]);
  assert.deepEqual(keys(byName("tree", left)), ["c:pl:0:2"]);
  assert.equal(unhidden(shown, new Set()), shown, "nothing hidden: the same things");
  const layers = shownLayers([layer([0, 1, 2])], hidden);
  assert.deepEqual(layers[0]!.rows, [0, 2]);
  assert.equal(layers[0]!.shapes.length, 2, "a row's shape goes with it");
  assert.equal(layers[0]!.total, 3, "the file still has it");
  assert.deepEqual(shownServer(shown.server, hidden).find((l) => l.list === "npcs")!.shapes.map((s) => s.row), [0]);
  assert.deepEqual(keys(without([serverPick("npcs", 0), client(2)], new Set(["c:pl:0:2"]))), ["s:npcs:0"]);
});
