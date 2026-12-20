// The generator (generate/generate.ts): each kind's plan on a small field, that the same ask gives the same plan, and
// that the limits asked for (slope, heights, what stands there, paths) hold for every place.
import assert from "node:assert/strict";
import { test } from "node:test";
import { eased, FIRST_ASK, GEN_KINDS, generate, heightAt, mostUsed, nameOf, opsOf, route, thinned, type Ask, type Plan, type World } from "../../src/features/servermap/generate/generate.ts";
import { pathOf } from "../../src/features/servermap/terrain/along.ts";
import { STEP } from "../../src/features/servermap/terrain/brush.ts";
import { slopeAt } from "../../src/features/servermap/terrain/measure.ts";

const SIDE = 257, EDGE = 512; // samples 2 units apart
/** A field `at` gives the height of. */
function world(at: (x: number, z: number) => number, more: Partial<World> = {}): World {
  const heights = new Float32Array(SIDE * SIDE);
  for (let r = 0; r < SIDE; r++) for (let c = 0; c < SIDE; c++) heights[r * SIDE + c] = at(c * 2, r * 2);
  const field = { side: SIDE, heights, materials: new Uint8Array(SIDE * SIDE) };
  return { field, floor: (x, z) => heightAt(SIDE, heights, x, z), obstacles: [], lines: [], taken: [], ...more };
}
const flat = () => world(() => 10);
const tree = { list: "place2", name: "oak.smod" }, pine = { list: "place2", name: "pine.smod" }, house = { list: "place0", name: "house.smod" }, crate = { list: "place1", name: "crate.smod" }, fence = { list: "place1", name: "fence.smod" };
const ask = (part: Partial<Ask>): Ask => ({ ...FIRST_ASK, x: 256, z: 256, ...part });
const plan = (a: Ask, w: World): Plan => {
  const p = generate(a, w);
  assert.equal(typeof p, "object", String(p));
  return p as Plan;
};
const places = (p: Plan, rule: string) => p.rules.find((r) => r.rule === rule)?.places ?? [];

test("the same ask on the same map gives the same plan, another seed another one", () => {
  for (const kind of ["forest", "mountain", "village", "camp"] as const) {
    const a = ask({ kind, radius: 80, models: { trees: [tree, pine], houses: [house], things: [crate] } });
    const one = plan(a, flat()), again = plan(a, flat()), other = plan({ ...a, seed: 2 }, flat());
    assert.deepEqual(opsOf(one, true, flat().floor), opsOf(again, true, flat().floor), kind);
    assert.notDeepEqual(opsOf(one, true, flat().floor), opsOf(other, true, flat().floor), kind);
  }
  assert.equal(nameOf("forest", []), "forest 1");
  assert.equal(nameOf("village", ["village 1 street", "village 2 houses", "forest 1"]), "village 3");
});

test("a forest stands within its reach, off steep ground, clear of what stands there and off the paths", () => {
  // Level ground with a steep bank across the middle, a hut, and a road.
  const w = world((x) => (x < 250 ? 10 : x < 262 ? 10 + (x - 250) * 2 : 34), {
    obstacles: [{ x: 220, z: 256, r: 6 }],
    lines: [{ op: "line", line: "road 1", points: [[180, 200], [240, 320]], width: 10, depth: 0, slot: null, follow: true }],
    taken: ["road 1"],
  });
  const p = plan(ask({ kind: "forest", radius: 70, density: 150, spacing: 8, models: { trees: [tree, pine] }, steepest: 20, clearBy: 3, pathClear: 4 }), w);
  const made = places(p, "forest 1");
  assert.ok(made.length > 100, `${made.length} trees`);
  assert.deepEqual(p.rules[0]!.models, [tree, pine]);
  const road = pathOf(w.lines[0]!.points, false);
  for (const s of made) {
    assert.ok(Math.hypot(s.x - 256, s.z - 256) <= 70 + 2, "within its reach");
    assert.ok((slopeAt(w.floor, s.x, s.z) ?? 0) <= 20, `not on the bank (${s.x}, ${s.z})`);
    assert.ok(Math.hypot(s.x - 220, s.z - 256) >= 6 + 3 - 1e-3, "clear of the hut");
    const t = Math.min(1, Math.max(0, ((s.x - road[0]![0]) * 60 + (s.z - road[0]![1]) * 120) / (60 * 60 + 120 * 120)));
    assert.ok(Math.hypot(s.x - (180 + 60 * t), s.z - (200 + 120 * t)) >= 5 + 4 - 0.5, "off the road");
  }
  for (const [i, s] of made.entries()) for (const q of made.slice(i + 1)) assert.ok(Math.hypot(s.x - q.x, s.z - q.z) >= 4 - 1e-3, "no two nearer than half the spacing");
  // Both models are taken, as often as each other to within one.
  const second = made.filter((s) => s.of === 1).length;
  assert.ok(Math.abs(made.length - 2 * second) <= 1);
  assert.deepEqual(opsOf(p, true, w.floor).map((o) => o.op), ["scatter"]);
  // Heights asked for that no ground has: nothing is made, and it says so.
  assert.equal(String(generate(ask({ kind: "forest", models: { trees: [tree] }, heights: [500, 600] }), w)), "No trees could be placed: 100% of the ground it scatters over takes no place (100% is too steep, too high or too low)");
  // What of its ground takes no tree is said with the plan: the bank, the hut and the road.
  assert.match(p.words.at(-1)!, /^\d+% of the ground it scatters over takes no place \(\d+% is too steep, too high or too low, \d+% is where something stands, \d+% is by a road or a river\)$/);
  assert.ok(p.unfit.all > 3000 && p.unfit.steep > 0 && p.unfit.taken > 0 && p.unfit.path > 0 && p.unfit.off === 0);
});

test("a mountain only raises, a valley only lowers, and neither reaches further than asked", () => {
  const w = flat(), m = plan(ask({ kind: "mountain", radius: 60, amount: 50 }), w), v = plan(ask({ kind: "valley", radius: 30, amount: 20, to: [356, 256] }), w);
  const by = (p: Plan, x: number, z: number) => heightAt(SIDE, p.heights!, x, z)! - 10;
  let top = 0;
  for (let x = 0; x <= EDGE; x += 2) for (let z = 0; z <= EDGE; z += 2) {
    const d = Math.hypot(x - 256, z - 256), up = by(m, x, z), down = by(v, x, z);
    assert.ok(up >= 0 && (d < 60 || up === 0), "the mountain");
    assert.ok(down <= 0 && (x >= 226 - 2 && x <= 386 + 2 && Math.abs(z - 256) <= 30 ? true : down === 0), "the valley");
    top = Math.max(top, up);
  }
  assert.ok(top > 25 && top <= 50 * 1.06, `its top is ${top} of 50`);
  assert.ok(by(v, 300, 256) < -12 && by(v, 300, 256) >= -20.01, "deep along its middle");
  // The ground stroke is what the plan's heights differ by, in the file's steps.
  const g = m.ground!;
  assert.deepEqual([g.op, g.follow, g.rise.length], ["ground", true, m.box!.w * m.box!.h]);
  const k = (256 / 2 - g.z) * g.w + (256 / 2 - g.x);
  assert.ok(Math.abs(g.rise[k]! * STEP - by(m, 256, 256)) <= STEP);
  assert.deepEqual(opsOf(m, true, w.floor), [g]);
  assert.match(m.words[0]!, /^The ground is shaped over \d+ by \d+ units: raised by up to \d+\.\d$/);
});

test("an island rises from its middle and the ground round it is lowered for the water", () => {
  const w = flat(), p = plan(ask({ kind: "island", radius: 50, amount: 20 }), w), at = (x: number, z: number) => heightAt(SIDE, p.heights!, x, z)!;
  assert.ok(at(256, 256) > 10 + 15 && at(256 + 20, 256) > 10);
  assert.ok(at(256 + 66, 256) < 10 - 4 && at(256, 256 - 66) < 10 - 4, "the bed round it");
  assert.equal(at(256 + 82, 256), 10);
});

test("an arena has a level floor, a rim and four gates, the same from every side", () => {
  const w = world((x, z) => 10 + x * 0.02 + z * 0.01), p = plan(ask({ kind: "arena", radius: 40, amount: 8, slot: 3, spacing: 8, models: { walls: [fence] } }), w);
  const at = (x: number, z: number) => heightAt(SIDE, p.heights!, x, z)!, base = w.floor(256, 256)!;
  for (const [x, z] of [[256, 256], [280, 256], [256, 230], [230, 270]]) assert.ok(Math.abs(at(x!, z!) - base) < 1e-4, "its floor is level");
  // On a flat field a quarter turn about the middle changes nothing.
  const f = plan(ask({ kind: "arena", radius: 40, amount: 8 }), flat());
  let high = 0, gates = 0;
  for (let dx = -52; dx <= 52; dx += 2) for (let dz = -52; dz <= 52; dz += 2) {
    const h = heightAt(SIDE, f.heights!, 256 + dx, 256 + dz)!;
    assert.ok(Math.abs(h - heightAt(SIDE, f.heights!, 256 - dz, 256 + dx)!) < 1e-4, "a quarter turn");
    high = Math.max(high, h - 10);
  }
  assert.ok(high > 7 && high <= 8 + 1e-4, `the rim is ${high} high`);
  // Round the rim's top: raised but for the four gates.
  const rimAt = (k: number) => heightAt(SIDE, f.heights!, 256 + Math.sin((k / 180) * Math.PI) * 45, 256 + Math.cos((k / 180) * Math.PI) * 45)! - 10;
  for (let k = 0; k < 360; k++) if (rimAt(k) < 4 && rimAt(k + 1) >= 4) gates++;
  assert.ok(Array.from({ length: 360 }, (_, k) => rimAt(k)).some((h) => h < 0.5), "a gate is open to the floor's height");
  assert.equal(gates, 4);
  assert.deepEqual(opsOf(p, true, w.floor).map((o) => o.op), ["ground", "paint", "scatter"]);
  assert.ok(p.paint!.slots.includes(3) && p.paint!.slots.includes(255));
  const walls = places(p, "arena 1 walls");
  assert.ok(walls.length >= 16);
  for (const s of walls) assert.ok(Math.abs(Math.hypot(s.x - 256, s.z - 256) - 45) < 0.6 && at(s.x, s.z) - base > 2, "on the rim's top, not in a gate");
});

test("a road goes round ground it would have to climb, and a river runs down to the lowest ground", () => {
  // A hill between the two ends.
  const hill = world((x, z) => 10 + 60 * Math.max(0, 1 - Math.hypot(x - 256, z - 256) / 70) ** 2);
  assert.match(String(generate(ask({ kind: "road", x: 150, z: 256, amount: 0.5 }), hill)), /needs the place it runs to/);
  const p = plan(ask({ kind: "road", x: 150, z: 256, to: [362, 256], amount: 0.5, width: 10, slot: 2, steepest: 15 }), hill);
  const road = p.lines[0]!, path = pathOf(road.points, false);
  assert.deepEqual([road.line, road.width, road.depth, road.slot, road.follow], ["road 1", 10, 0.5, 2, true]);
  assert.ok(road.points.length >= 3 && road.points.length <= 256);
  assert.deepEqual([road.points[0], road.points.at(-1)], [[150, 256], [362, 256]]);
  assert.ok(Math.max(...path.map(([x, z]) => hill.floor(x, z)!)) < 30, "it does not go over the top, 70 high");
  // It stays on the way that was found: no stretch of it is steeper than asked for.
  for (const [i, q] of path.slice(1).entries()) assert.ok(Math.abs(hill.floor(q[0], q[1])! - hill.floor(path[i]![0], path[i]![1])!) / Math.hypot(q[0] - path[i]![0], q[1] - path[i]![1]) <= Math.tan((15 * Math.PI) / 180) + 0.02, `a stretch at ${q}`);
  // A corner is cut a little before and after it, never across: the way's own points but for its corners.
  assert.deepEqual(eased([[0, 0], [8, 0], [16, 0], [24, 8], [32, 16]], 256).map(([x, z]) => [+x.toFixed(3), +z.toFixed(3)]), [[0, 0], [12, 0], [18.828, 2.828], [32, 16]]);
  assert.ok(eased(Array.from({ length: 400 }, (_, i): [number, number] => [i * 8, (i % 2) * 8]), 256).length <= 256);
  assert.match(p.words.at(-1)!, /^It is \d+ units long and climbs \d+\.\d degrees at its steepest$/);
  // A straight way over level ground has no need of more than its two ends.
  assert.equal(plan(ask({ kind: "road", x: 100, z: 100, to: [400, 100], amount: 0 }), flat()).lines[0]!.points.length, 2);
  assert.deepEqual(thinned([[0, 0], [8, 1], [16, 0], [24, 30], [32, 60]], 2), [[0, 0], [16, 0], [32, 60]]);
  assert.equal(route(SIDE, hill.field!.heights, [10, 10], [900, 10], (l) => l), null, "an end off the field");
  // The ground falls to the east: a river with no end said runs there.
  const slope = world((x) => 60 - x * 0.1), r = plan(ask({ kind: "river", x: 200, z: 256, radius: 120, amount: 4, width: 16 }), slope);
  const end = r.lines[0]!.points.at(-1)!;
  assert.ok(end[0] > 200 + 110 && Math.abs(end[1] - 256) < 20, `it ends at ${end}`);
  assert.deepEqual([r.lines[0]!.line, r.lines[0]!.width, r.lines[0]!.depth], ["river 1", 16, 4]);
});

test("a village has a street, houses on both its sides turned to it, and things and trees that keep off it", () => {
  const w = world(() => 10, { obstacles: [{ x: 275, z: 256, r: 20 }] });
  const p = plan(ask({ kind: "village", radius: 90, to: [256, 400], width: 8, spacing: 24, density: 8, models: { houses: [house], things: [crate], trees: [tree] } }), w);
  const street = p.lines[0]!, path = pathOf(street.points, false), toStreet = (x: number, z: number) => Math.min(...path.map((q) => Math.hypot(q[0] - x, q[1] - z)));
  assert.equal(street.line, "village 1 street");
  const houses = places(p, "village 1 houses");
  assert.ok(houses.length >= 8, `${houses.length} houses`);
  assert.ok(houses.some((s) => s.x < 256) && houses.some((s) => s.x > 256), "on both sides");
  for (const s of houses) {
    assert.ok(Math.abs(toStreet(s.x, s.z) - 16) < 1.5, `16 from the street's middle: ${toStreet(s.x, s.z)}`);
    // Its forward points at the street.
    assert.ok(toStreet(s.x + Math.sin(s.turn) * 4, s.z + Math.cos(s.turn) * 4) < toStreet(s.x, s.z) - 3, "turned to the street");
    assert.ok(Math.hypot(s.x - 275, s.z - 256) >= 20 + 2 - 1e-3, "not where something stands");
  }
  assert.ok(p.left.taken >= 1, "the house that would stand on the well is left out, and counted");
  assert.ok(p.words.some((w) => /^\d+ places? left out \(\d+ where something stands\)$/.test(w)), p.words.join(" | "));
  for (const s of places(p, "village 1 things")) assert.ok(toStreet(s.x, s.z) >= 4 + 3 - 0.6 && houses.every((h) => Math.hypot(h.x - s.x, h.z - s.z) >= 12), "things keep off the street and the houses");
  for (const s of places(p, "village 1 trees")) assert.ok(Math.hypot(s.x - 256, s.z - 256) >= 90 * 0.75 - 2, "trees round it");
  assert.deepEqual(opsOf(p, true, w.floor).map((o) => o.op), ["line", "scatter", "scatter", "scatter"]);
});

test("a city levels its ground and lays streets in a grid, with houses that stand off every street", () => {
  const w = world((x, z) => 10 + x * 0.05 + Math.sin(z / 20) * 3), p = plan(ask({ kind: "city", radius: 120, width: 10, spacing: 22, models: { houses: [house, { list: "place0", name: "inn.smod" }] } }), w);
  const base = w.floor(256, 256)!;
  for (const [x, z] of [[256, 256], [300, 200], [200, 320], [256, 340]]) assert.ok(Math.abs(heightAt(SIDE, p.heights!, x!, z!)! - base) < 1e-3, "level");
  assert.equal(heightAt(SIDE, p.heights!, 256 + 130, 256), w.floor(386, 256));
  assert.equal(p.lines.length, 4);
  const houses = places(p, "city 1 houses");
  assert.ok(houses.length >= 20, `${houses.length} houses`);
  for (const [i, s] of houses.entries()) {
    for (const l of p.lines) {
      const a = l.points[0]!, b = l.points.at(-1)!;
      assert.ok(Math.hypot(a[0] - 256, a[1] - 256) <= 120 * 0.8 + 1e-3 && Math.hypot(b[0] - 256, b[1] - 256) <= 120 * 0.8 + 1e-3, "a street ends on the levelled ground");
      const d = a[1] === b[1] ? (s.x >= a[0] && s.x <= b[0] ? Math.abs(s.z - a[1]) : Infinity) : s.z >= a[1] && s.z <= b[1] ? Math.abs(s.x - a[0]) : Infinity;
      assert.ok(d >= 5 + 3 - 0.6, `a house ${d} from the middle of ${l.line}`);
    }
    for (const q of houses.slice(i + 1)) assert.ok(Math.hypot(s.x - q.x, s.z - q.z) >= 11 + 5.5 - 1e-3, "houses apart");
  }
  assert.deepEqual(opsOf(p, true, w.floor).map((o) => o.op), ["ground", "line", "line", "line", "line", "scatter"]);
});

test("a camp is a ring turned to its middle with a way in; on a map with no field its places are rows added on the floor", () => {
  const w = flat(), p = plan(ask({ kind: "camp", radius: 30, spacing: 8, models: { things: [crate, { list: "place1", name: "tent.smod" }], walls: [fence] } }), w);
  const ring = places(p, "camp 1");
  assert.deepEqual([ring[0]!.x, ring[0]!.z], [256, 256]);
  const round = ring.slice(1);
  assert.ok(round.length >= 8);
  for (const s of round) {
    assert.ok(Math.abs(Math.hypot(s.x - 256, s.z - 256) - 18) < 0.01);
    assert.ok(Math.hypot(s.x + Math.sin(s.turn) * 18 - 256, s.z + Math.cos(s.turn) * 18 - 256) < 0.01, "turned to the middle");
  }
  // The way in: an arc of the ring with nothing on it, and the fence open over the same arc.
  const angles = round.map((s) => Math.atan2(s.x - 256, s.z - 256)).sort((a, b) => a - b), gaps = angles.map((a, i) => (i ? a - angles[i - 1]! : a + Math.PI * 2 - angles.at(-1)!));
  assert.ok(Math.max(...gaps) > 0.75 && gaps.filter((g) => g > 0.75).length === 1);
  const fenced = places(p, "camp 1 fence");
  assert.ok(fenced.length > 30 && fenced.every((s) => Math.abs(Math.hypot(s.x - 256, s.z - 256) - 30) < 0.3));
  // No field: a floor with a hole, and each place a row of its own model's list standing on it.
  const floor = (x: number, z: number) => (Math.hypot(x - 100, z - 100) < 60 ? 5 : null);
  const d = plan(ask({ kind: "camp", x: 100, z: 100, radius: 20, spacing: 8, models: { things: [crate, { list: "place6", name: "pillar.smod" }] } }), { field: null, floor, obstacles: [], lines: [], taken: [] });
  const ops = opsOf(d, false, floor);
  assert.equal(ops.length, places(d, "camp 1").length);
  assert.ok(ops.every((o) => o.op === "add" && o.like === null && o.place!.length === 9 && o.place![1] === 5 && Math.abs(Math.hypot(o.place![3]!, o.place![5]!) - 1) < 1e-6));
  assert.deepEqual([...new Set(ops.map((o) => (o.op === "add" ? `${o.list}/${o.name}` : "")))].sort(), ["place1/crate.smod", "place6/pillar.smod"]);
  assert.match(String(generate(ask({ kind: "forest", x: 100, z: 100, models: { trees: [tree] } }), { field: null, floor, obstacles: [], lines: [], taken: [] })), /needs a field's ground/);
});

test("a dungeon's decoration stands on the floor, by the walls and turned into the room", () => {
  // A room 80 by 60 with its floor at 3; nothing outside it.
  const floor = (x: number, z: number) => (x >= 60 && x <= 140 && z >= 70 && z <= 130 ? 3 : null), w: World = { field: null, floor, obstacles: [{ x: 61, z: 100, r: 4 }], lines: [], taken: [] };
  const p = plan(ask({ kind: "dungeon", x: 100, z: 100, radius: 60, density: 30, spacing: 10, clearBy: 1, models: { things: [crate] } }), w), made = places(p, "dungeon 1");
  assert.ok(made.length >= 10, `${made.length} places`);
  for (const s of made) {
    assert.equal(floor(s.x, s.z), 3);
    const wall = Math.min(s.x - 60, 140 - s.x, s.z - 70, 130 - s.z);
    assert.ok(wall <= 5 + 1e-3, `by a wall: ${wall}`);
    assert.ok(Math.min(s.x + Math.sin(s.turn) * 3 - 60, 140 - s.x - Math.sin(s.turn) * 3, s.z + Math.cos(s.turn) * 3 - 70, 130 - s.z - Math.cos(s.turn) * 3) > wall, "turned into the room");
    assert.ok(Math.hypot(s.x - 61, s.z - 100) >= 5 - 1e-3);
  }
  for (const [i, s] of made.entries()) for (const q of made.slice(i + 1)) assert.ok(Math.hypot(s.x - q.x, s.z - q.z) >= 5 - 1e-3);
  // Anywhere on the floor when not by the walls only.
  const any = places(plan(ask({ kind: "dungeon", x: 100, z: 100, radius: 60, density: 30, spacing: 10, byWalls: false, models: { things: [crate] } }), w), "dungeon 1");
  assert.ok(any.some((s) => Math.min(s.x - 60, 140 - s.x, s.z - 70, 130 - s.z) > 10));
});

test("an ask that cannot be made is refused in words, and every kind says what it needs", () => {
  const w = flat();
  assert.match(String(generate(ask({ kind: "forest", radius: 2, models: { trees: [tree] } }), w)), /^It reaches 8 to 600 units/);
  assert.match(String(generate(ask({ kind: "forest" }), w)), /needs a model of the client for its trees/);
  assert.match(String(generate(ask({ kind: "village", models: { houses: [{ list: "place0", name: "  " }] } }), w)), /needs a model of the client for its houses/);
  assert.match(String(generate(ask({ kind: "mountain", x: 9000 }), w)), /not on the map's floor/);
  assert.match(String(generate(ask({ kind: "mountain", amount: 0 }), w)), /^Its height is 0\.1 to 400 units/);
  assert.match(String(generate(ask({ kind: "road", to: [300, 300], width: 900 }), w)), /1 to 512 units wide/);
  assert.match(String(generate(ask({ kind: "mountain", amount: Number.NaN }), w)), /A number of the ask is missing/);
  // The models a map uses most: the client's own, and a fence is no thing standing about.
  const lists = [{ names: ["a.smod", "b.smod"], rows: [{ index: 1 }, { index: 1 }, { index: 0 }] }, { names: ["crate.smod", "V_fence01.SMOD", "unused.smod", "well.smod"], rows: [{ index: 1 }, { index: 1 }, { index: 1 }, { index: 3 }, { index: 3 }, { index: 0 }, { index: 9 }] }, { names: [], rows: [] }];
  assert.deepEqual(mostUsed(lists, "houses", 4), [{ list: "place0", name: "b.smod" }, { list: "place0", name: "a.smod" }]);
  assert.deepEqual(mostUsed(lists, "things", 4), [{ list: "place1", name: "well.smod" }, { list: "place1", name: "crate.smod" }]);
  assert.deepEqual(mostUsed(lists, "walls", 4), [{ list: "place1", name: "V_fence01.SMOD" }]);
  assert.deepEqual([mostUsed(lists, "trees", 4), mostUsed([], "trees", 4), mostUsed(lists, "houses", 1).length], [[], [], 1]);
  assert.deepEqual(Object.keys(GEN_KINDS), ["forest", "mountain", "valley", "island", "village", "city", "road", "river", "arena", "camp", "dungeon"]);
  for (const k of Object.values(GEN_KINDS)) assert.ok(k.needs.every((r) => k.takes.includes(r)));
});

test("what a review found: the map's ground is not touched, an island has no seam, and the limits of a line and a rule hold", () => {
  // A plan is made on a copy: the field given is as it was.
  const w = world((x, z) => 10 + Math.sin(x / 30) * 4 + Math.cos(z / 40) * 3), was = w.field!.heights.slice();
  for (const kind of ["mountain", "valley", "island", "arena", "city"] as const) plan(ask({ kind, radius: 60, amount: 30, models: { houses: [house] } }), w);
  assert.deepEqual(w.field!.heights, was);
  // An island's shore is as uneven behind its middle as anywhere: no step along the line where the angle turns over.
  for (const seed of [1, 33, 77]) {
    const p = plan(ask({ kind: "island", radius: 100, amount: 30, seed }), flat()), at = (x: number, z: number) => heightAt(SIDE, p.heights!, x, z)!;
    let most = 0;
    for (let z = 60; z <= 250; z += 2) most = Math.max(most, Math.abs(at(254, z) - at(258, z)));
    assert.ok(most < 3, `seed ${seed}: ${most}`);
  }
  // An arena's wall pieces stand clear of what is on the map, and those left out are counted.
  const post = { x: 256, z: 256 + 66, r: 10 }, walled = (obstacles: World["obstacles"]) => plan(ask({ kind: "arena", radius: 60, spacing: 8, amount: 12, models: { walls: [fence] } }), world(() => 10, { obstacles }));
  const open = walled([]), shut = walled([post]), near = (p: Plan) => places(p, "arena 1 walls").filter((s) => Math.hypot(s.x - post.x, s.z - post.z) < post.r + 2).length;
  assert.ok(near(open) > 0, "the wall would run through it");
  assert.equal(near(shut), 0);
  assert.equal(shut.left.taken, near(open));
  // One too small for its four gates is refused, and so are a road to where it starts and a slot that is none.
  assert.match(String(generate(ask({ kind: "arena", radius: 10, amount: 12 }), flat())), /16 units/);
  assert.match(String(generate(ask({ kind: "road", to: [258, 256] }), flat())), /ends where it starts/);
  assert.match(String(generate(ask({ kind: "arena", radius: 40, amount: 12, slot: 255 }), flat())), /ground slot/);
  assert.match(String(generate(ask({ kind: "arena", radius: 40, amount: 12, slot: 1.5 }), flat())), /ground slot/);
  // A wide road keeps its whole width clear of what stands by its straight way, where it can go round.
  const hut = { x: 256, z: 263, r: 2 }, road = plan(ask({ kind: "road", x: 150, z: 256, to: [360, 256], width: 20, amount: 0.2 }), world(() => 10, { obstacles: [hut] }));
  const path = pathOf(road.lines[0]!.points, false);
  let nearest = Infinity;
  for (let i = 1; i < path.length; i++) for (let k = 0; k <= 20; k++) nearest = Math.min(nearest, Math.hypot(path[i - 1]![0] + ((path[i]![0] - path[i - 1]![0]) * k) / 20 - hut.x, path[i - 1]![1] + ((path[i]![1] - path[i - 1]![1]) * k) / 20 - hut.z));
  assert.ok(nearest >= hut.r + 10, `the road's edge is ${nearest} from the hut`);
  assert.ok(!road.words.some((x) => /stand on it|stands on it/.test(x)));
  // A way of more corners than a line holds points keeps both its ends.
  const zig = Array.from({ length: 2000 }, (_, i): [number, number] => [i * 3, i % 2 ? 200 : 0]), cut = eased(zig, 256);
  assert.ok(cut.length <= 256);
  assert.deepEqual([cut[0], cut[cut.length - 1]], [zig[0], zig[zig.length - 1]]);
  // A river over uneven ground is a line of 256 points at most, from its start.
  const rough = world((x, z) => 40 - z / 20 + Math.sin(x / 9) * 3 + Math.cos(z / 7) * 3), river = plan(ask({ kind: "river", x: 40, z: 30, to: [470, 480], amount: 3, width: 8 }), rough);
  assert.ok(river.lines[0]!.points.length >= 2 && river.lines[0]!.points.length <= 256, String(river.lines[0]!.points.length));
});
