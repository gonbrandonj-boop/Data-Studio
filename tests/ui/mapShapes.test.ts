import { test } from "node:test";
import assert from "node:assert/strict";
import type { MapBox, ServerMapView } from "../../src/lib/api.ts";
import { after, beside, blockSize, cornersOf, footOf, gripOf, hitsOf, layersOf, monstersOf, moved, onLevel, resized, shapeOf, spawnMarks, spawnText, spots, standsAt, sunk, under, type Kind } from "../../src/features/servermap/shapes.ts";

const box = (x0: number | null, z0: number, x1: number, z1: number, y0 = 0, y1 = 0): MapBox => ({ x0, z0, x1, z1, y0, y1 });
const area = (b: MapBox, text = "") => ({ text, box: b, count: 1, monsters: [[1, 0]] as [number, number][] });
const at = (x: number | null, y: number, z: number, text = "") => ({ text, x, y, z });
const npc = (x: number | null, y: number, z: number, text = "") => ({ ...at(x, y, z, text), angle: 0, guard: false, path: [] });
const view = (v: Partial<ServerMapView>): ServerMapView => ({ size: 64, number: 1, editable: [], areas: [], npcs: [], portals: [], respawns: [], ladders: [], named: [], issues: [], ...v });
const all = new Set<Kind>(["monster_areas", "npcs", "portals", "respawn_areas", "ladders", "named_areas"]);

test("every kind has its count and its switch, and a row that has no place is left out without moving the others", () => {
  const layers = layersOf(
    view({
      areas: [area(box(1, 1, 5, 5), "a"), area(box(null, 1, 5, 5), "b"), area(box(9, 9, 12, 12), "c")],
      respawns: [{ text: "Light", boxes: [] }, { text: "Fury", boxes: [box(null, 0, 1, 1), box(1, 1, 2, 2), box(3, 3, 4, 4)] }],
      npcs: [npc(null, 0, 1), npc(2, 0, 3, "Guard")],
    }),
    new Set<Kind>(["npcs", "monster_areas"]),
  );
  assert.deepEqual(layers.map((l) => [l.list, l.count, l.on, l.shapes.length]), [
    ["monster_areas", 3, true, 2], ["npcs", 2, true, 1], ["portals", 0, false, 0], ["respawn_areas", 2, false, 1], ["ladders", 0, false, 0], ["named_areas", 0, false, 0],
  ]);
  // A row to its shape and back, also behind the row that is left out.
  const areas = layers[0]!.shapes;
  assert.equal(shapeOf(areas, 0)!.text, "a");
  assert.equal(shapeOf(areas, 1), null);
  assert.equal(shapeOf(areas, 2)!.text, "c");
  assert.deepEqual([shapeOf(areas, 2)!.list, shapeOf(areas, 2)!.row], ["monster_areas", 2]);
  assert.equal(shapeOf(layers[1]!.shapes, 1)!.text, "Guard");
  assert.deepEqual(shapeOf(layers[3]!.shapes, 1)!.boxes.map((b) => b.x0), [1, 3]);
});

test("a box is drawn the right way round, whatever its corners", () => {
  const [shape] = layersOf(view({ areas: [area(box(9, 8, 2, 3, 7, 1))] }), all)[0]!.shapes;
  assert.deepEqual(shape!.boxes, [{ x0: 2, z0: 3, x1: 9, z1: 8, y0: 1, y1: 7 }]);
});

/** Walls of an 8 x 8 map with these cells blocked; cell (x, z) is bit x + z * 8. */
const walls = (...blocked: [number, number][]) => {
  const bits = new Uint8Array(8);
  for (const [x, z] of blocked) bits[z]! |= 1 << x;
  return { size: 8, bits };
};
const square = (x0: number, z0: number, x1: number, z1: number) => {
  const cells: [number, number][] = [];
  for (let z = z0; z < z1; z++) for (let x = x0; x < x1; x++) cells.push([x, z]);
  return cells;
};

test("monsters stand at the same open places every time", () => {
  const a = { x0: 1.5, z0: 1, x1: 5.5, z1: 4 };
  const open = walls(...square(0, 0, 8, 8).filter(([x, z]) => !((x === 2 && z === 2) || (x === 4 && z === 3))));
  const first = spots(a, open, 12);
  assert.equal(first.length, 12);
  assert.deepEqual(spots(a, open, 12), first);
  // As the server does: a whole number of steps from the corner, so the halves stay.
  for (const [x, z] of first) assert.ok((x === 2.5 && z === 2) || (x === 4.5 && z === 3), `${x}, ${z}`);
  // More monsters leave the first ones where they are; another area moves them.
  assert.deepEqual(spots(a, open, 20).slice(0, 12), first);
  const free = walls(), wide = { x0: 0, z0: 0, x1: 8, z1: 8 };
  assert.notDeepEqual(spots(wide, free, 12), spots({ ...wide, x1: 7.5 }, free, 12));
});

test("no monster stands in a walled-in area, outside the map, or past a count that is nonsense", () => {
  assert.deepEqual(spots({ x0: 1, z0: 1, x1: 5, z1: 4 }, walls(...square(1, 1, 5, 4)), 3), []);
  assert.deepEqual(spots({ x0: 20, z0: 1, x1: 25, z1: 4 }, walls(), 3), []);
  assert.ok(spots({ x0: 1, z0: 1, x1: 5, z1: 4 }, walls(), 4_000_000_000).length <= 1000);
  // Thinner than a step, or its corners the wrong way round: one cell wide.
  for (const a of [{ x0: 3.2, z0: 2, x1: 3.4, z1: 2 }, { x0: 3.2, z0: 2, x1: 1, z1: 0 }]) assert.deepEqual(spots(a, walls(), 1), [[Math.fround(3.2), 2]]);
});

test("a coordinate that no map has hangs nothing and puts nothing in the map", () => {
  // Past 2^53 a number stays what it is when 1 is added: a loop over an area's cells must not start there.
  for (const far of [-3e9, -9.1e15, -1e16, -2e16, -1e17, -3.4e38, 1e16, 3.4e38])
    for (const a of [{ x0: 0, z0: far, x1: 1, z1: 10 }, { x0: far, z0: 0, x1: 10, z1: 1 }, { x0: 0, z0: 0, x1: far, z1: 1 }, { x0: far, z0: far, x1: -far, z1: -far }])
      assert.deepEqual(spots(a, walls(), 3), [], JSON.stringify(a));
  // What the server still takes, however wide: only the map's own cells are looked at.
  const wide = spots({ x0: -1e9, z0: -2e9, x1: 1e9, z1: 1e8 }, walls(), 9);
  assert.equal(wide.length, 9);
  for (const [x, z] of wide) assert.ok(x > -1 && z > -1 && x < 8 && z < 8, `${x}, ${z}`);
  // The same numbers leave any row without a shape and without a model, and the other rows where they are.
  const far = 2 ** 31, floor = { field: false, floor: () => null };
  const v = view({
    areas: [area(box(0, 0, 8, 8, -far)), area(box(0, 0, 8, 8)), area(box(-far, 0, 8, 8))],
    npcs: [npc(1, far, 1), npc(1, 0, 1), { ...npc(2, 0, 2), path: [[2, 0, 2], [far, 0, 2]] }],
    portals: [at(1, 0, -1e17)], ladders: [at(-3.4e38, 0, 1)], respawns: [{ text: "", boxes: [box(1, 1, 2, 1e30), box(1, 1, 2, 2)] }], named: [area(box(1, 1, 2, 2, 0, 1e30))],
  });
  assert.deepEqual(layersOf(v, all).map((l) => [l.count, l.shapes.map((s) => s.row)]), [[3, [1]], [3, [1, 2]], [1, []], [1, [0]], [1, []], [1, []]]);
  assert.deepEqual(layersOf(v, all)[1]!.shapes[1]!.path, []);
  assert.deepEqual([monstersOf(v, walls(), floor).all.length, monstersOf(v, walls(), floor).wanted], [1, 1]);
});

test("an area is as wide as the server counts it, from numbers of 32 bits", () => {
  // 5.2 - 3.2 is just under 2 there: one column.
  const columns = (x0: number, x1: number) => new Set(spots({ x0, z0: 0, x1, z1: 8 }, walls(), 200).map(([x]) => x));
  assert.deepEqual(columns(3.2, 5.2), new Set([Math.fround(3.2)]));
  assert.equal(columns(4, 6).size, 2);
  // One too wide for its number is 1 wide there.
  assert.deepEqual(columns(-2e9, 2e9), new Set());
  assert.deepEqual(columns(3, 2 ** 31 - 128).size, 5);
});

test("a click takes the smallest, and on the same spot the next one, round and round", () => {
  const hit = (list: Kind, row: number, size: number) => ({ list, row, size });
  const hits = [hit("monster_areas", 4, 900), hit("npcs", 4, 0), hit("monster_areas", 7, 25)];
  assert.equal(under([]), null);
  let now = under(hits);
  const taken = [now];
  for (let i = 0; i < 3; i++) taken.push((now = under(hits, now)));
  assert.deepEqual(taken.map((h) => h && [h.list, h.row]), [["npcs", 4], ["monster_areas", 7], ["monster_areas", 4], ["npcs", 4]]);
  assert.equal(under(hits, { list: "npcs", row: 9 })!.row, 4); // what was selected is not here: the smallest
});

test("the pointer finds what stands on the ground it points at, and not what a hill hides", () => {
  const layers = layersOf(view({ areas: [area(box(10, 10, 20, 20)), area(box(12, 12, 14, 14)), area(box(40, 10, 50, 20))], npcs: [npc(13, 0, 13)], portals: [at(45, 0, 15)] }), all);
  const flat = { field: true, floor: () => 0 };
  const down = (x: number, z: number) => ({ from: [x, 100, z] as const, way: [0, -1, 0] as const });
  const rows = (h: ReturnType<typeof hitsOf>) => h.map((s) => `${s.list} ${s.row}`).sort();
  assert.deepEqual(rows(hitsOf(down(11, 11), layers, flat, 0.001)), ["monster_areas 0"]);
  assert.deepEqual(rows(hitsOf(down(13, 13), layers, flat, 0.001)), ["monster_areas 0", "monster_areas 1", "npcs 0"]);
  assert.deepEqual(rows(hitsOf(down(30, 13), layers, flat, 0.001)), []);
  // Along the ground at the height of the fences: the near one, the ones in it and the far one.
  const along = { from: [0, 3, 13] as const, way: [1, 0, 0] as const };
  assert.deepEqual(rows(hitsOf(along, layers, flat, 0.001)).filter((r) => r.startsWith("monster")), ["monster_areas 0", "monster_areas 1", "monster_areas 2"]);
  const hill = { field: true, floor: (x: number) => (x > 25 && x < 35 ? 30 : 0) };
  assert.deepEqual(rows(hitsOf(along, layers, hill, 0.001)).filter((r) => r.startsWith("monster")), ["monster_areas 0", "monster_areas 1"]);
  // A kind that is switched off is not there.
  assert.deepEqual(rows(hitsOf(down(13, 13), layers.map((l) => ({ ...l, on: l.list === "npcs" })), flat, 0.001)), ["npcs 0"]);
});

test("in a dungeon a box counts at its own height", () => {
  const layers = layersOf(view({ areas: [area(box(10, 10, 20, 20, 0, 0)), area(box(10, 10, 20, 20, 50, 60))] }), all);
  const dungeon = { field: false, floor: () => null };
  const rows = (y: number) => hitsOf({ from: [0, y, 15], way: [1, 0, 0] }, layers, dungeon, 0.001).map((h) => h.row);
  assert.deepEqual([rows(1), rows(55), rows(30)], [[0], [1], []]);
});

test("with a dungeon's storey shown alone, only the boxes and marks that reach into its heights are met", () => {
  // Two areas one over the other, and an NPC standing on each floor: its mark hangs over its place.
  const layers = layersOf(view({ areas: [area(box(10, 10, 20, 20, 0, 0)), area(box(10, 10, 20, 20, 50, 60))], npcs: [npc(15, 0, 15), npc(15, 50, 15)] }), all);
  const down = (band: readonly [number, number] | null) =>
    hitsOf({ from: [15, 1000, 15], way: [0, -1, 0] }, layers, { field: false, floor: () => null, band }, 0.001).map((h) => `${h.list} ${h.row}`).sort();
  assert.deepEqual(down(null), ["monster_areas 0", "monster_areas 1", "npcs 0", "npcs 1"]);
  assert.deepEqual(down([-1, 10]), ["monster_areas 0", "npcs 0"]);
  assert.deepEqual(down([45, 70]), ["monster_areas 1", "npcs 1"]);
  assert.deepEqual(down([20, 40]), []);
});

test("from far away the pointer only has to be near: the nearest mark, or the nearest area where it is on none", () => {
  const layers = layersOf(view({ areas: [area(box(10, 10, 12, 12)), area(box(14, 10, 15, 11)), area(box(30, 10, 50, 30))], npcs: [npc(60, 0, 60), npc(62, 0, 60)] }), all);
  const flat = { field: true, floor: () => 0 };
  // A pixel is one step wide down there.
  const hit = (x: number, z: number) => hitsOf({ from: [x, 1000, z], way: [0, -1, 0] }, layers, flat, 0.001).map((h) => `${h.list} ${h.row}`);
  assert.deepEqual(hit(11, 7), ["monster_areas 0"]);
  assert.deepEqual(hit(16, 10), ["monster_areas 1"]);
  assert.deepEqual(hit(11.5, 11), ["monster_areas 0"]); // on one, however near the other is
  assert.deepEqual(hit(11, 30), []);
  assert.deepEqual([under(hitsOf({ from: [61.5, 1000, 60], way: [0, -1, 0] }, layers, flat, 0.001))!.row, hit(59, 60)[0]], [1, "npcs 0"]);
});

test("a click on an NPC's body takes it, however near it is", () => {
  const layers = layersOf(view({ npcs: [npc(10, 0, 10)] }), all), flat = { field: true, floor: () => 0 };
  // A pixel is 1/100 of a step at a distance of 10.
  const hit = (y: number, z: number) => hitsOf({ from: [0, y, z], way: [1, 0, 0] }, layers, flat, 0.001).length;
  assert.deepEqual([hit(0.5, 10), hit(1.5, 10.4), hit(3, 9.6)], [1, 1, 1]);
  assert.deepEqual([hit(1.5, 11), hit(4.5, 10)], [0, 0]);
});

test("of two NPCs one behind the other a click takes the nearer one, whichever row it is, and the next click the other", () => {
  const layers = layersOf(view({ npcs: [npc(14, 0, 10.2), npc(10, 0, 10)] }), all), flat = { field: true, floor: () => 0 };
  const rows = (x: number, way: 1 | -1) => hitsOf({ from: [x, 1.5, 10], way: [way, 0, 0] }, layers, flat, 0.001).map((h) => h.row);
  assert.deepEqual([rows(0, 1), rows(30, -1)], [[1, 0], [0, 1]]);
  const hits = hitsOf({ from: [0, 1.5, 10], way: [1, 0, 0] }, layers, flat, 0.001), first = under(hits);
  assert.deepEqual([first!.row, under(hits, first)!.row], [1, 0]);
});

test("every monster of an area stands in it on its floor", () => {
  const v = view({ areas: [area(box(null, 0, 1, 1)), { ...area(box(0, 0, 8, 8, 2, 5)), count: 6 }, { ...area(box(0, 0, 8, 8)), count: 4_000_000_000 }] });
  const below: number[] = [], map = { field: false, floor: (x: number, _z: number, y: number) => (below.push(y), x < 4 ? 1 : null) };
  const { all } = monstersOf(v, walls(), map), first = all.slice(0, 6);
  assert.deepEqual(first.map(([x, , z]) => [x, z]), spots(box(0, 0, 8, 8), walls(), 6));
  assert.equal(below[0], 10); // the floor under the area's top, not the one above it
  for (const [x, y] of first) assert.equal(y, x < 4 ? 1 : 2);
  assert.equal(all.length, 1006);
  assert.deepEqual(monstersOf(v, walls(), map).all, all);
});

test("odd files: the page says how many monsters it draws, and a guard's endless path stops nothing", () => {
  const map = { field: true, floor: () => 0 }, crowded = (count: number) => ({ ...area(box(0, 0, 8, 8)), count });
  const of = (...areas: ReturnType<typeof crowded>[]) => {
    const { all, wanted } = monstersOf(view({ areas }), walls(), map);
    return [all.length, wanted];
  };
  assert.deepEqual(of(crowded(12), crowded(3)), [15, 15]);
  assert.deepEqual(of(crowded(130_000), crowded(3)), [1003, 130_003]);
  assert.deepEqual(of(...Array.from({ length: 130 }, () => crowded(1000))), [20_000, 130_000]);
  // The server makes none of these either.
  assert.deepEqual(of({ ...crowded(5), box: box(20, 20, 30, 30) }, crowded(3)), [3, 3]);
  const path = Array.from({ length: 45_000 }, (_, i): [number, number, number] => [i % 60, 0, 1]);
  const [guard] = layersOf(view({ npcs: [{ ...npc(0, 0, 1), guard: true, path }] }), all)[1]!.shapes;
  assert.deepEqual(guard!.path, path.slice(0, 500));
});

test("a guard stands on the ground and anyone else at the file's height, also under it, where the mark still shows it", () => {
  // The game's own pose advance.
  const path: [number | null, number, number][] = [[2, 40, 3], [9, 0, 3]];
  const v = view({ npcs: [npc(null, 0, 1), { ...npc(2, 40, 3), angle: 1.5, guard: true, path }, { ...npc(4, 9, 4), angle: null, path: [[null, 0, 0], [1, 1, 1]] }, npc(6, -33, 6)] });
  const field = { field: true, floor: () => 5 };
  const [guard, over, below] = layersOf(v, all)[1]!.shapes;
  const stands = (map: Parameters<typeof standsAt>[0]) => [guard, over, below].map((s) => standsAt(map, s!.at!, s!.guard));
  assert.deepEqual(stands(field), [[2, 5, 3], [4, 9, 4], [6, -33, 6]]);
  assert.deepEqual([guard!.path, over!.path], [path, []]);
  assert.deepEqual([guard, over, below].map((s) => footOf(field, s!.at!, s!.guard)[1]), [5, 9, 5]);
  assert.deepEqual([guard, over, below].map((s) => sunk(field, s!)), [0, 0, 38]);
  // A dungeon's floor is looked for from 200 down, and is 0 where there is none. No one is under it.
  const dungeon = { field: false, floor: (x: number, _z: number, from: number) => (x < 4 ? from / 100 : null) };
  assert.deepEqual(stands(dungeon).map((p) => p[1]), [2, 9, -33]);
  assert.equal(footOf(dungeon, [5, 7, 5], true)[1], 0);
  assert.equal(sunk(dungeon, below!), 0);
});

test("a copy lies beside its area and inside the map", () => {
  assert.equal(beside({ x0: 10, z0: 0, x1: 14.5, z1: 5 }, 64), 6);
  assert.equal(beside({ x0: 50, z0: 0, x1: 60, z1: 5 }, 64), -11);
  assert.equal(beside({ x0: 60, z0: 0, x1: 50, z1: 5 }, 64), -11); // corners the wrong way round
  assert.equal(beside({ x0: 1, z0: 0, x1: 63, z1: 5 }, 64), 1); // no room on either side: it still must not hide the first
  assert.equal(beside({ x0: 0, z0: 0, x1: 64, z1: 5 }, 64), 0);
});

// ---- moving and resizing -------------------------------------------------------------------------------------------

const flat = { field: true, floor: () => 0 };
const editable = [...all];
/** A change as its values: "x0" or "boxes.0.x0" to the number that is written. */
const values = (c: ReturnType<typeof moved>) => c && Object.fromEntries(c.edits.map((e) => [e.path.join("."), Number(e.text)]));
const f = Math.fround;

test("a move adds the same whole step to both sides and keeps what is behind the point, as an exact number of 32 bits", () => {
  const v = view({ size: 2048, editable, areas: [area(box(1063.9, 354.1, 1089.2, 374.6, 7, 7))] }), sel = { list: "monster_areas", row: 0 } as const;
  const there = moved(v, sel, 12.4, -3.6, flat)!;
  assert.deepEqual(there.row, ["monster_areas", 0]);
  assert.deepEqual(values(there), { x0: f(1075.9), x1: f(1101.2), z0: f(350.1), z1: f(370.6) });
  for (const e of there.edits) assert.equal(String(f(Number(e.text))), e.text);
  // A side that does not move is not written, and a hand that only trembles writes nothing.
  assert.deepEqual(values(moved(v, sel, 0.4, 2, flat)), { z0: f(356.1), z1: f(376.6) });
  assert.equal(moved(v, sel, 0.4, -0.49, flat), null);
  // Far away and back again in numbers of fewer decimals: 3.2 is 3.2 again.
  const near = (x0: number, x1: number) => view({ size: 2048, editable, areas: [area(box(x0, 1, x1, 5))] });
  assert.deepEqual(values(moved(near(503.2, 508.2), sel, -500, 0, flat)), { x0: f(3.2), x1: f(8.2) });
  // Corners the wrong way round stay so, and an area thinner than a step keeps its size.
  assert.deepEqual(values(moved(near(9, 2), sel, 5, 0, flat)), { x0: 14, x1: 7 });
  assert.deepEqual(values(moved(near(9.5, 9.75), sel, 5, 0, flat)), { x0: 14.5, x1: 14.75 });
});

test("the height follows the floor under the middle, and stays where there is none", () => {
  const v = view({ editable, areas: [area(box(10, 10, 20, 20, 3, 8))], ladders: [at(15, 3, 15)] }), sel = { list: "monster_areas", row: 0 } as const;
  const slope = { field: true, floor: (x: number, z: number) => x / 2 + z / 4 };
  assert.deepEqual(values(moved(v, sel, 4, 2, slope)), { x0: 14, x1: 24, z0: 12, z1: 22, y0: 5.5, y1: 10.5 });
  assert.deepEqual(values(moved(v, { list: "ladders", row: 0 }, -4, 0, slope)), { x: 11, y: 1 });
  for (const hole of [(x: number) => (x > 16 ? null : 1), (x: number) => (x < 16 ? null : 1), () => null])
    assert.deepEqual(values(moved(v, sel, 4, 0, { field: false, floor: hole })), { x0: 14, x1: 24 });
  // In a dungeon the floor is the first one under the top of the box as it is drawn, also for one without a height.
  const below: number[] = [], dungeon = { field: false, floor: (_x: number, _z: number, y: number) => (below.push(y), 0) };
  moved(v, sel, 1, 0, dungeon);
  moved(view({ editable, areas: [area(box(10, 10, 20, 20, 3, 3))] }), sel, 1, 0, dungeon);
  assert.deepEqual(below, [8, 8, 8, 8]);
  // Resizing never changes it.
  assert.deepEqual(values(resized(v, sel, 2, 24, 25)), { x1: 24, z1: 25 });
});

test("a respawn area moves by its first box, an NPC by its first point", () => {
  const people = [npc(1, 0, 1), { ...npc(5.5, 2, 6), guard: true, path: [[5.5, 2, 6], [9, 0, 9]] as [number, number, number][] }];
  const v = view({ editable, respawns: [{ text: "", boxes: [box(1, 1, 5, 5), box(20, 20, 30, 30)] }], npcs: people, portals: [at(8, 1, 8)], named: [area(box(2, 2, 4, 4))] });
  const move = moved(v, { list: "respawn_areas", row: 0 }, 2, 0, flat);
  assert.deepEqual(move, { row: ["respawn_areas", 0], edits: [{ path: ["boxes", 0, "x0"], text: "3" }, { path: ["boxes", 0, "x1"], text: "7" }] });
  assert.deepEqual(values(resized(v, { list: "respawn_areas", row: 0 }, 0, 0, 1)), { "boxes.0.x0": 0 });
  const walk = moved(v, { list: "npcs", row: 1 }, 1, -2, flat);
  assert.deepEqual([walk!.row, values(walk)], [["npcs", 1], { "points.0.x": 6.5, "points.0.z": 4 }]);
  assert.deepEqual(values(moved(v, { list: "portals", row: 0 }, 1, 0, flat)), { x: 9 });
  assert.deepEqual(values(moved(v, { list: "named_areas", row: 0 }, 1, 0, flat)), { x0: 3, x1: 5 });
  assert.equal(resized(v, { list: "npcs", row: 1 }, 0, 1, 1), null);
  // What is drawn meanwhile is what will be written.
  const shapes = layersOf(v, all), drawn = after(v, shapes[3]!.shapes[0]!, move!), guard = after(v, shapes[1]!.shapes[1]!, walk!);
  assert.deepEqual(drawn.boxes.map((b) => [b.x0, b.x1]), [[3, 7], [20, 30]]);
  assert.deepEqual([guard.at, guard.path], [[6.5, 2, 4], [[6.5, 2, 4], [9, 0, 9]]]);
});

test("a corner stops one step before the other one, and at the map's edge", () => {
  const sel = { list: "monster_areas", row: 0 } as const, of = (b: MapBox) => view({ size: 64, editable, areas: [area(b)] });
  const v = of(box(10.25, 10, 20.25, 20));
  assert.deepEqual(values(resized(v, sel, 0, 40, 12.2)), { x0: 19.25, z0: 12 });
  assert.deepEqual(values(resized(v, sel, 2, -40, 1)), { x1: 11.25, z1: 11 });
  assert.deepEqual(values(resized(v, sel, 1, 500, -500)), { x1: 63.25, z0: 0 });
  assert.deepEqual(values(resized(v, sel, 3, -500, 500)), { x0: 0.25, z1: 64 });
  assert.equal(resized(v, sel, 3, 10.6, 19.6), null); // back where it was
  // Corners the wrong way round: the side that is held is the one that moves.
  assert.deepEqual(values(resized(of(box(20, 10, 10, 20)), sel, 0, 5, 10)), { x1: 5 });
  // Numbers of 32 bits: 5 wide, so 4 off are left.
  assert.deepEqual(values(resized(of(box(3.2, 0, 8.2, 9)), sel, 2, 0, 9)), { x1: f(4.2) });
  // One thinner than a step only gets wider, and only on the side that is pulled.
  const thin = of(box(10, 10, 10.2, 20));
  assert.deepEqual(values(resized(thin, sel, 2, 5, 22)), { z1: 22 });
  assert.deepEqual(values(resized(thin, sel, 2, 11.2, 20)), { x1: f(11.2) });
});

test("nothing moves off the map, and what is outside already only comes in", () => {
  const sel = { list: "monster_areas", row: 0 } as const, of = (b: MapBox) => view({ size: 64, editable, areas: [area(b)], portals: [at(63.5, 0, 0.5)] });
  const v = of(box(10.5, 10, 20.5, 20));
  assert.deepEqual(values(moved(v, sel, 500, -500, flat)), { x0: 53.5, x1: 63.5, z0: 0, z1: 10 });
  assert.equal(moved(of(box(0.5, 0, 63.5, 64)), sel, 9, -9, flat), null);
  assert.equal(moved(v, { list: "portals", row: 0 }, 1, -1, flat), null);
  const outside = of(box(-5, 60, 3, 70));
  assert.equal(moved(outside, sel, -1, 1, flat), null);
  assert.deepEqual(values(moved(outside, sel, 2, -3, flat)), { x0: -3, x1: 5, z0: 57, z1: 67 });
});

test("a locked list, a row that is gone and a place that is none move nowhere", () => {
  const v = view({ editable: ["monster_areas"], areas: [area(box(null, 1, 5, 5)), area(box(1, 1, 5, 5, 0, 2 ** 31))], named: [area(box(1, 1, 5, 5))], npcs: [npc(5, 0, 5)] });
  for (const [list, row] of [["named_areas", 0], ["npcs", 0], ["monster_areas", 0], ["monster_areas", 1], ["monster_areas", 9]] as [Kind, number][]) {
    assert.equal(moved(v, { list, row }, 1, 1, flat), null, `${list} ${row}`);
    assert.equal(resized(v, { list, row }, 2, 9, 9), null, `${list} ${row}`);
  }
});

test("the pointer holds a corner block or the inside, and slides over the level of the point it holds", () => {
  const [shape] = layersOf(view({ areas: [area(box(10, 10, 30, 30))] }), all)[0]!.shapes, b = shape!.boxes[0]!, hill = { field: true, floor: (x: number) => (x > 20 ? 8 : 2) };
  assert.deepEqual(cornersOf(hill, b), [[10, 7, 10], [30, 13, 10], [30, 13, 30], [10, 7, 30]]);
  assert.deepEqual(cornersOf({ field: false, floor: () => null }, { ...b, y0: 4, y1: 24 }).map((c) => c[1]), [24, 24, 24, 24]);
  const down = (x: number, z: number) => ({ from: [x, 100, z] as const, way: [0, -1, 0] as const });
  const hold = (x: number, z: number, corners = true) => gripOf(down(x, z), shape!, hill, 0.001, corners);
  assert.deepEqual(hold(30.3, 9.8), { corner: 1, at: [30.3, 13, 9.8] });
  assert.equal(hold(30.3, 9.8, false), null); // a locked area has no blocks
  assert.deepEqual([hold(29.7, 10.2, false)!.corner, hold(40, 20)], [null, null]);
  const inside = hold(15, 20)!;
  assert.equal(inside.corner, null);
  assert.ok(Math.abs(inside.at[1] - 2) < 0.01, `${inside.at}`);
  // A dungeon's box is held where the pointer meets it.
  assert.deepEqual(gripOf({ from: [0, 3, 20], way: [1, 0, 0] }, shape!, { field: false, floor: () => null }, 0.001, true), { corner: null, at: [10, 3, 20] });
  assert.deepEqual(gripOf({ from: [20, 3, 20], way: [1, 0, 0] }, shape!, { field: false, floor: () => null }, 0.001, true), { corner: null, at: [30, 3, 20] }); // from inside it
  assert.deepEqual(onLevel({ from: [0, 10, 0], way: [0.6, -0.8, 0] }, 2), [6, 0]);
  for (const way of [[1, 0, 0], [0.6, 0.8, 0], [1, -1e-9, 0]] as const) assert.equal(onLevel({ from: [0, 10, 0], way }, 2), null); // over the horizon
});

test("the blocks can be held from far away, and a small area keeps an inside", () => {
  const b = (x1: number, z1: number) => ({ x0: 0, z0: 0, x1, z1, y0: 0, y1: 0 });
  assert.equal(blockSize(b(20, 20), 100, 0.001), 1.2);
  assert.equal(blockSize(b(400, 400), 2000, 0.001), 24); // 12 pixels
  assert.equal(blockSize(b(3, 20), 60, 0.001), 1);
  assert.equal(blockSize(b(0.2, 20), 40, 0.001), 1 / 3);
  assert.equal(blockSize(b(20, 20), 2000, 0.001), 0); // too small to hold: there is none
});

test("each point of an NPC moves on its own, in one edit", () => {
  const guard = { ...npc(5.5, 2, 6), guard: true, path: [[5.5, 2, 6], [9, 0, 9], [12, 0, 3]] as [number, number, number][] };
  const v = view({ editable, npcs: [guard] });
  const second = moved(v, { list: "npcs", row: 0 }, 1, 2, flat, 1)!;
  assert.deepEqual(second, { row: ["npcs", 0], edits: [{ path: ["points", 1, "x"], text: "10" }, { path: ["points", 1, "z"], text: "11" }] });
  const shape = layersOf(v, all)[1]!.shapes[0]!;
  assert.deepEqual([after(v, shape, second).at, after(v, shape, second).path], [[5.5, 2, 6], [[5.5, 2, 6], [10, 0, 11], [12, 0, 3]]]);
  // The pointer holds the point it is on; on the NPC itself, its first point.
  const down = (x: number, z: number) => ({ from: [x, 100, z] as const, way: [0, -1, 0] as const });
  assert.equal(gripOf(down(12, 3), shape, flat, 0.001, true)?.point, 2);
  assert.equal(gripOf(down(5.5, 6), shape, flat, 0.001, true)?.point ?? 0, 0);
});

test("a spawn's mark names its first monster and how many other kinds the area lists", () => {
  assert.equal(spawnText("", 0), "No monsters");
  assert.equal(spawnText("Wolf x2", 1), "Wolf x2");
  assert.equal(spawnText("Wolf x2, Boar x1, Bear x40", 3), "Wolf x2 +2 more");
  // A name with a comma or an x and a number in it is not cut there.
  assert.equal(spawnText("Kanos, the Guard x1, Boar x3", 2), "Kanos, the Guard x1 +1 more");
  assert.equal(spawnText("Wolf x2 Elite x1, Boar x1", 2), "Wolf x2 Elite x1 +1 more");
  // A line that is not the view's form is said whole.
  assert.equal(spawnText("monster 7", 1), "monster 7");
  // No words for an area that lists monsters: how many kinds, never an empty label.
  assert.equal(spawnText("", 1), "1 kind of monster");
  assert.equal(spawnText(" ", 3), "3 kinds of monster");
});

test("each monster area with a shape has one mark, over the ground at the middle of its box", () => {
  const hill = { field: true, floor: (x: number) => x };
  const areas = [{ ...area(box(10, 10, 20, 30), "Wolf x2, Boar x1"), monsters: [[2, 1], [1, 2]] as [number, number][] }, area(box(null, 0, 0, 0), "Bear x1"), { ...area(box(40, 40, 44, 44)), monsters: [] }];
  const v = view({ areas });
  const marks = spawnMarks(layersOf(v, new Set<Kind>(["monster_areas"])), v, hill);
  assert.deepEqual(marks.map((m) => [m.row, m.text]), [[0, "Wolf x2 +1 more"], [2, "No monsters"]]);
  const [first] = marks;
  assert.deepEqual([first!.at[0], first!.at[2]], [15, 20]);
  assert.ok(first!.at[1] > 15, "over the ground there, which is 15 high");
  // Without the monster areas' layer there are no marks.
  assert.deepEqual(spawnMarks(layersOf(v, new Set<Kind>(["monster_areas"])).filter((l) => l.list !== "monster_areas"), v, hill), []);
});
