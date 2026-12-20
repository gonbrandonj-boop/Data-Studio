// A dungeon's floors as the 3D view looks them up (dungeon/floors.ts) on a small dungeon made here with every kind of
// floor, the answers of the floors' commands as the page reads them (floorsApi.ts), and the wiring of the hook, the
// panel and the stage, which reach React, three.js's renderer and Tauri and so are read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { CEILING, FLAT, readFloors, readMinimap, SLOPE, WALL, type FloorLevel } from "../../src/lib/legacy/floorsApi.ts";
import { bandOf, facesDown, floorIndex, floorsHere, KIND_COLOURS, kindPicture, levelName, levelOf, nextLevel, withoutCeilings } from "../../src/features/servermap/dungeon/floors.ts";
import { groundUnder } from "../../src/features/servermap/tools/groundHit.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
type Tri = number[];
/** The two triangles of a rectangle from (x0, z0) to (x1, z1), y0 high along z0 and y1 along z1, facing up. */
const quad = (x0: number, z0: number, x1: number, z1: number, y0: number, y1 = y0): Tri[] => {
  const a = [x0, y0, z0], b = [x0, y1, z1], c = [x1, y1, z1], d = [x1, y0, z0];
  return [[...a, ...b, ...c], [...a, ...c, ...d]];
};
/** Triangles with their kinds as the backend would say them. */
function built(parts: [Tri[], number][]) {
  const tris = parts.flatMap(([t]) => t), kinds = parts.flatMap(([t, k]) => t.map(() => k));
  return { triangles: Float32Array.from(tris.flat()), kinds: Uint8Array.from(kinds) };
}
/** A ground floor at 0, an upper floor at 10 over its west half with a ceiling side, a ramp, a staircase of five
 *  treads, a bridge and a balcony at 10, a platform at 5, a room underground at -8, and a wall. */
const dungeon = () =>
  built([
    [quad(0, 0, 40, 40, 0), FLAT],
    [quad(0, 0, 20, 40, 10), FLAT],
    [quad(0, 0, 20, 40, 9.5), CEILING],
    [quad(40, 0, 44, 20, 0, 10), SLOPE],
    ...[0, 1, 2, 3, 4].map((s): [Tri[], number] => [quad(0, 40 + s * 2, 4, 42 + s * 2, s * 2 + 2), FLAT]),
    [quad(20, 18, 40, 22, 10), FLAT],
    [quad(-4, 0, 0, 40, 10), FLAT],
    [quad(30, 30, 34, 34, 5), FLAT],
    [quad(0, 0, 40, 40, -8), FLAT],
    [[[40, 0, 0, 40, 10, 0, 40, 0, 40]], WALL],
  ]);
const LEVELS: FloorLevel[] = [{ floor: -8, from: -9, to: -1, area: 1600 }, { floor: 0, from: -1, to: 9, area: 1700 }, { floor: 10, from: 9, to: 11, area: 1048 }];

test("the floor under a place is the highest at or below it, on every kind of floor", () => {
  const d = dungeon(), f = floorIndex(d.triangles, d.kinds);
  assert.equal(f.count, 2 * (1 + 1 + 5 + 4) + 2);
  // Storeys one over the other: the upper floor, the ground floor under it, the room underground.
  assert.equal(f.under(10, 20, Infinity), 10);
  assert.equal(f.under(10, 20, 10), 10);
  assert.equal(f.under(10, 20, 9.9), 0, "the ceiling side at 9.5 is no floor");
  assert.equal(f.under(10, 20, -0.5), -8);
  assert.equal(f.under(10, 20, -9), null);
  assert.deepEqual(f.at(10, 20), [-8, 0, 10]);
  // The bridge over the ground floor, the balcony past its edge, the platform on it.
  assert.deepEqual(f.at(30, 20), [-8, 0, 10]);
  assert.deepEqual(f.at(30, 10), [-8, 0]);
  assert.deepEqual(f.at(-2, 20), [10]);
  assert.deepEqual(f.at(32, 32), [-8, 0, 5]);
  // The ramp rises 10 over 20; a tread of the staircase; the wall holds nothing up.
  assert.ok(Math.abs(f.under(42, 10, Infinity)! - 5) < 1e-5);
  assert.equal(f.under(2, 45, Infinity), 6);
  assert.equal(f.under(2, 45, 5), null);
  assert.equal(f.under(60, 60, Infinity), null);
  assert.deepEqual(f.at(-50, 0), []);
  // On the edge two triangles share, the floor is one.
  assert.deepEqual(f.at(20, 20), [-8, 0, 10]);
});

test("a ray meets the first floor from above, the one in the band when a storey is shown alone, never one from under", () => {
  const d = dungeon(), f = floorIndex(d.triangles, d.kinds);
  const down = f.ray([10, 50, 20], [0, -1, 0]);
  assert.deepEqual(down && [down.x, down.y, down.z, down.t], [10, 10, 20, 40]);
  // Slanting in from the east over the bridge: the bridge first.
  const slant = f.ray([50, 30, 20], [-1, -1, 0])!;
  assert.ok(Math.abs(slant.y - 10) < 1e-4 && Math.abs(slant.x - 30) < 1e-4, JSON.stringify(slant));
  // With the ground floor's band alone, the same ray goes through the bridge to the ground floor.
  const banded = f.ray([50, 30, 20], [-1, -1, 0], [-1, 9])!;
  assert.ok(Math.abs(banded.y) < 1e-4 && Math.abs(banded.x - 20) < 1e-4, JSON.stringify(banded));
  // From under the upper floor looking up: nothing, a floor is met from above only.
  assert.equal(f.ray([10, 5, 20], [0, 1, 0]), null);
  // From far outside the dungeon at the ramp's middle: the ramp, where it is 2.5 high.
  const far = f.ray([4000, 400, 5], [42 - 4000, 2.5 - 400, 0])!;
  assert.ok(Math.abs(far.x - 42) < 1e-2 && Math.abs(far.y - 2.5) < 1e-2 && Math.abs(far.z - 5) < 1e-9, JSON.stringify(far));
  assert.equal(f.ray([10, 50, 20], [0, 1, 0]), null);
  assert.equal(f.ray([500, 50, 500], [1, -1, 1]), null);
  assert.equal(f.ray([10, 50, 20], [0, -1, 0], [100, 200]), null);
});

test("the grid finds what looking at every triangle finds", () => {
  // Floors scattered at many heights and slopes, and rays from all around: the grid against every triangle tried.
  let seed = 12345;
  const rnd = () => ((seed = (seed * 1103515245 + 12345) & 0x7fffffff), seed / 0x7fffffff);
  const parts: [Tri[], number][] = [];
  for (let i = 0; i < 300; i++) {
    const x = rnd() * 300 - 50, z = rnd() * 300 - 50, w = 1 + rnd() * 30, h = 1 + rnd() * 30, y = rnd() * 40;
    parts.push([quad(x, z, x + w, z + h, y, y + (rnd() - 0.5) * 10), rnd() < 0.8 ? FLAT : WALL]);
  }
  const d = built(parts), f = floorIndex(d.triangles, d.kinds), one = (k: number) => floorIndex(d.triangles.slice(k * 9, k * 9 + 9), d.kinds.slice(k, k + 1));
  const each = Array.from(d.kinds, (_, k) => one(k));
  for (let i = 0; i < 400; i++) {
    const from: [number, number, number] = [rnd() * 500 - 150, rnd() * 80 - 10, rnd() * 500 - 150], way: [number, number, number] = [rnd() - 0.5, -rnd(), rnd() - 0.5];
    const hits = each.map((e) => e.ray(from, way)).filter((h) => h !== null), nearest = hits.length ? Math.min(...hits.map((h) => h.t)) : null, got = f.ray(from, way);
    assert.equal(got === null, nearest === null, `ray ${i}`);
    if (got && nearest !== null) assert.ok(Math.abs(got.t - nearest) < 1e-6, `ray ${i}: ${got.t} against ${nearest}`);
    const x = rnd() * 300 - 50, z = rnd() * 300 - 50, below = rnd() * 50;
    const unders = each.map((e) => e.under(x, z, below)).filter((h) => h !== null);
    assert.equal(f.under(x, z, below), unders.length ? Math.max(...unders) : null, `place ${i}`);
  }
});

test("the ground under the pointer of a dungeon is the floor the pointer's ray meets", () => {
  const d = dungeon(), f = floorIndex(d.triangles, d.kinds);
  const aimed = { screen: [0, 0] as [number, number], ray: { from: [50, 30, 20] as [number, number, number], way: [-Math.SQRT1_2, -Math.SQRT1_2, 0] as [number, number, number] }, view: { x: 0, y: 0, z: 0 } };
  const map = { floor: f.under, rayFloor: (from: readonly [number, number, number], way: readonly [number, number, number]) => f.ray(from, way) };
  const on = groundUnder(aimed as never, map)!;
  assert.ok(Math.abs(on.y - 10) < 1e-4 && Math.abs(on.x - 30) < 1e-4, JSON.stringify(on));
  // A map that has no floors read answers with no ground, never with a guess.
  assert.equal(groundUnder(aimed as never, { floor: () => null, rayFloor: () => null }), null);
});

test("the floors at a place are told from where the selection stands, and the storeys step up and down", () => {
  assert.deepEqual(floorsHere([-8, 0, 10], 0.02, LEVELS), [
    { height: 10, where: "above", level: 2 },
    { height: 0, where: "on", level: 1 },
    { height: -8, where: "below", level: 0 },
  ]);
  assert.deepEqual(floorsHere([0, 10], 4, LEVELS).map((f) => f.where), ["above", "below"]);
  assert.deepEqual(floorsHere([], 4, LEVELS), []);
  assert.deepEqual([levelOf(LEVELS, -8), levelOf(LEVELS, 5), levelOf(LEVELS, 9), levelOf(LEVELS, 10.9), levelOf(LEVELS, 11), levelOf(LEVELS, -20)], [0, 1, 2, 2, null, null]);
  assert.deepEqual([nextLevel(LEVELS, 0, true), nextLevel(LEVELS, 0, false), nextLevel(LEVELS, 10, true), nextLevel(LEVELS, -8, false)], [2, 0, null, null]);
  assert.deepEqual([nextLevel(LEVELS, -50, true), nextLevel(LEVELS, -50, false), nextLevel(LEVELS, 50, true), nextLevel(LEVELS, 50, false)], [0, null, null, 2]);
  assert.equal(nextLevel([], 0, true), null);
  assert.equal(levelName(LEVELS, 1), "Floor 2 (height 0.0)");
  assert.deepEqual(bandOf("-1", " 9 "), [-1, 9]);
  for (const [a, b] of [["9", "-1"], ["", "3"], ["a", "3"], ["2", "2"], ["1", "Infinity"]] as const) assert.equal(bandOf(a, b), null);
});

test("the collision's picture mirrors each triangle into the scene and colours it by what it is", () => {
  const d = built([[quad(0, 0, 2, 3, 1), FLAT], [[[5, 0, 0, 5, 4, 0, 5, 0, 4]], WALL]]);
  const all = kindPicture(d.triangles, d.kinds, false), floors = kindPicture(d.triangles, d.kinds, true);
  assert.equal(all.positions.length, 27);
  assert.equal(floors.positions.length, 18);
  // Corners a, c, b with z negated: the triangle still faces up in the scene.
  assert.deepEqual([...all.positions.slice(0, 9)], [0, 1, -0, 2, 1, -3, 0, 1, -3]);
  const [ax, , az, bx, , bz, cx, , cz] = all.positions;
  assert.ok((bz! - az!) * (cx! - ax!) - (bx! - ax!) * (cz! - az!) > 0, "its normal's y is up");
  const close = (got: ArrayLike<number>, want: number[]) => want.forEach((w, i) => assert.ok(Math.abs(got[i]! - w) < 1e-6));
  close(all.colours.slice(0, 3), KIND_COLOURS[FLAT]!);
  close(all.colours.slice(18, 21), KIND_COLOURS[WALL]!);
  // Lifted, each triangle stands off the way it faces: the floor up, the wall along its own normal, in the scene's z.
  const lifted = kindPicture(d.triangles, d.kinds, false, 0.5);
  close(lifted.positions.slice(0, 9), [0, 1.5, -0, 2, 1.5, -3, 0, 1.5, -3]);
  const wall = [...lifted.positions.slice(18, 27)], moved = wall.map((v, i) => v - all.positions[18 + i]!);
  assert.ok(Math.abs(Math.hypot(moved[0]!, moved[1]!, moved[2]!) - 0.5) < 1e-6 && Math.abs(moved[1]!) < 1e-6, JSON.stringify(moved));
});

test("ceilings are the triangles whose normals face down, a dome's leaning sides with them, and are left out of what is drawn", () => {
  assert.ok(facesDown(0, -1, 0) && facesDown(0.5, -0.6, 0) && !facesDown(0, 1, 0) && !facesDown(0, 0, 0));
  // Leaning over by 11 degrees it is over the room; by 9, or upright, or leaning back, it is a wall.
  const lean = (degrees: number) => facesDown(Math.cos((degrees * Math.PI) / 180), -Math.sin((degrees * Math.PI) / 180), 0);
  assert.deepEqual([lean(11), lean(9), lean(0), lean(-30)], [true, false, false, false]);
  // Four corners: two up, two down; three triangles: floor, ceiling, wall.
  const normals = [0, 1, 0, 0, 1, 0, 0, -1, 0, 0, -1, 0, 1, 0, 0];
  assert.deepEqual([...withoutCeilings([0, 1, 1, 2, 3, 3, 4, 4, 0], normals)], [0, 1, 1, 4, 4, 0]);
  assert.deepEqual([...withoutCeilings([], normals)], []);
});

test("the floors and the small map are read from the commands' bytes, and a cut answer is refused", () => {
  const head = JSON.stringify({ title: "world\\dungeon\\a.dg", source: "collision", triangles: 2, levels: [LEVELS[1]], counts: { nodes: 1, nodesWithCollision: 1, collision: 2, collisionWalkable: 1, drawn: 0, drawnUnverified: 0 }, bounds: [[0, 0, 0], [1, 2, 3]] });
  const json = new TextEncoder().encode(head), at = 4 + json.length + ((4 - (json.length % 4)) % 4), buf = new ArrayBuffer(at + 2 * 37), view = new DataView(buf);
  view.setUint32(0, json.length, true);
  new Uint8Array(buf).set(json, 4);
  for (let i = 0; i < 18; i++) view.setFloat32(at + i * 4, i + 0.5, true);
  new Uint8Array(buf).set([FLAT, WALL], at + 72);
  const f = readFloors(buf);
  assert.equal(f.source, "collision");
  assert.deepEqual([...f.triangles.slice(0, 3), f.triangles[17]], [0.5, 1.5, 2.5, 17.5]);
  assert.deepEqual([...f.kinds], [FLAT, WALL]);
  assert.deepEqual(f.levels, [LEVELS[1]]);
  assert.throws(() => readFloors(buf.slice(0, buf.byteLength - 1)), /cut short/);

  const map = new ArrayBuffer(16 + 2 * 2 * 4), mv = new DataView(map);
  mv.setUint32(0, 2, true);
  [-3.5, 7.25, 64].forEach((v, i) => mv.setFloat32(4 + i * 4, v, true));
  new Uint8Array(map).set([1, 2, 3, 255], 16);
  const m = readMinimap(map);
  assert.deepEqual([m.side, m.x, m.z, m.size, m.rgba.length, m.rgba[3]], [2, -3.5, 7.25, 64, 16, 255]);
  assert.throws(() => readMinimap(map.slice(0, 20)), /cut short/);
  assert.equal(SLOPE, 1);
});

test("a dungeon made long and thin, or far away, still gets a grid of a bounded size, and a storey that is not there has a plain name", () => {
  // Two floors ten million steps apart along x (as far as 32-bit numbers still tell a floor's corners apart): the
  // cells grow until there are few enough.
  const d = built([[quad(0, 0, 64, 64, 1), FLAT], [quad(1e7, 0, 1e7 + 64, 64, 2), FLAT]]);
  const f = floorIndex(d.triangles, d.kinds);
  assert.equal(f.under(2, 2, 10), 1);
  assert.equal(f.under(1e7 + 32, 16, 10), 2);
  assert.equal(f.ray([2, 50, 2], [0, -1, 0])!.y, 1);
  assert.equal(levelName([], 2), "Floor 3");
  // The panel's hook lets go of the storey shown alone when other triangles are asked for.
  const hook = read("src/features/servermap/dungeon/useDungeonFloors.ts");
  assert.match(hook, /const ask = useCallback\(\(source: FloorSource \| null\) => \(setAsked\(source\), set\(\{ level: null, band: null \}\)\), \[set\]\);/);
  assert.match(hook, /kept\.open = own\(without\);/);
});
