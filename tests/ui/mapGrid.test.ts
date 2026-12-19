// The ground grid's lines: where they run, how they follow the ground, and how many there can be.

import { test } from "node:test";
import assert from "node:assert/strict";
import { BEND, FLAT_LEVEL, LIFT, MOST_LINES, MOST_PIECES, bends, fineStrength, gridLines, gridSpacing } from "../../src/features/servermap/overlays/grid.ts";

/** The ground's cell (place.ts `CELL`). */
const CELL = 2;
/** The pieces of a list of lines: two points each, as the game counts them (z back from three.js's). */
const piecesOf = (lines: number[]) => Array.from({ length: lines.length / 6 }, (_, i) => {
  const [ax, ay, az, bx, by, bz] = lines.slice(i * 6, i * 6 + 6) as [number, number, number, number, number, number];
  return { a: [ax, ay, 0 - az] as const, b: [bx, by, 0 - bz] as const };
});

test("a fine line every 10 steps and a heavy one every 100, from the map's corner to its far side", () => {
  const { spacing, fine, heavy } = gridLines({ size: 100, cell: CELL, floor: () => 7 });
  assert.equal(spacing, 10);
  // 11 lines each way; the first and the last are heavy. Level ground: a line is one piece.
  assert.equal(heavy.length / 6, 4);
  assert.equal(fine.length / 6, 18);
  assert.deepEqual(heavy.slice(0, 12), [0, 7 + LIFT, 0, 100, 7 + LIFT, 0, 0, 7 + LIFT, 0, 0, 7 + LIFT, -100], "eastward along z = 0, then northward along x = 0: north is three.js's -z");
  assert.deepEqual(piecesOf(fine).slice(0, 2), [{ a: [0, 7 + LIFT, 10], b: [100, 7 + LIFT, 10] }, { a: [10, 7 + LIFT, 0], b: [10, 7 + LIFT, 100] }]);
  assert.deepEqual(piecesOf(heavy).at(-1), { a: [100, 7 + LIFT, 0], b: [100, 7 + LIFT, 100] });
});

test("a line bends where the ground does, and nowhere else", () => {
  // A ridge along x = 50.
  const ridge = (x: number) => (x <= 50 ? x : 100 - x), { fine } = gridLines({ size: 100, cell: CELL, floor: ridge });
  const [east, north] = piecesOf(fine).reduce<[number, number]>(([e, n], p) => (p.a[2] === p.b[2] ? [e + 1, n] : [e, n + 1]), [0, 0]);
  assert.equal(east, 18, "over the ridge: up one side and down the other");
  assert.equal(north, 9, "along it: straight");
  assert.deepEqual(piecesOf(fine)[0], { a: [0, LIFT, 10], b: [50, 50 + LIFT, 10] });
});

test("no line sinks into a hill: every point of it is over the ground, at most a bend's width nearer than the lift", () => {
  const hills = (x: number, z: number) => 5 * Math.sin(x / 9) + 3 * Math.cos(z / 7), { fine, heavy } = gridLines({ size: 200, cell: CELL, floor: hills });
  const all = piecesOf([...fine, ...heavy]);
  assert.ok(all.length > 2 * 21, "the lines are in pieces");
  for (const { a, b } of all) {
    const long = Math.max(b[0] - a[0], b[2] - a[2]);
    // At every sample the piece passes, where the ground's triangles have their corners.
    for (let t = 0; t <= long; t += CELL) {
      const [x, y, z] = [0, 1, 2].map((k) => a[k]! + ((b[k]! - a[k]!) * t) / long) as [number, number, number];
      const over = y - hills(x, z);
      assert.ok(over > LIFT - BEND - 1e-4 && over < LIFT + BEND + 1e-4, `${over} over the ground at ${x}, ${z}`);
    }
  }
});

test("the pieces of a line and the lines of a map are capped", () => {
  // Ground that bends at every point a line has, so no point is left out.
  const teeth = (x: number, z: number) => (Math.round((x + z) / 4) % 2) * 5;
  const wide = gridLines({ size: 2048, cell: CELL, floor: teeth });
  assert.equal(wide.spacing, 10);
  assert.equal((wide.fine.length + wide.heavy.length) / 6, 2 * 205 * MOST_PIECES, "1,024 cells along a line, in 512 pieces");
  assert.equal(gridSpacing(1024, CELL), 10);
  assert.equal(gridSpacing(2559, CELL), 10, "256 lines each way");
  assert.equal(gridSpacing(2560, CELL), 20);
  assert.equal(gridSpacing(10000, CELL), 40);
  const huge = gridLines({ size: 10000, cell: CELL, floor: null });
  assert.equal((huge.fine.length + huge.heavy.length) / 6, 2 * 251);
  assert.ok(251 <= MOST_LINES);
});

test("a map without ground has a flat grid at the game's zero, a piece a line", () => {
  const { spacing, fine, heavy } = gridLines({ size: 300, cell: CELL, floor: null });
  assert.equal(spacing, 10);
  assert.equal(fine.length / 6, 2 * 27);
  assert.equal(heavy.length / 6, 2 * 4);
  for (const { a, b } of piecesOf([...fine, ...heavy])) assert.deepEqual([a[1], b[1]], [FLAT_LEVEL, FLAT_LEVEL]);
  assert.deepEqual(piecesOf(heavy)[2], { a: [0, FLAT_LEVEL, 100], b: [300, FLAT_LEVEL, 100] });
});

test("a map with no size, or ground without a cell, has no grid", () => {
  for (const [size, cell] of [[0, CELL], [-5, CELL], [Number.NaN, CELL], [Infinity, CELL], [100, 0], [100, Number.NaN]] as const)
    assert.deepEqual(gridLines({ size, cell, floor: () => 0 }), { spacing: 0, fine: [], heavy: [] });
});

test("ground a line does not reach leaves it as high as it was", () => {
  const { heavy } = gridLines({ size: 20, cell: CELL, floor: (x) => (x <= 10 ? 4 : null) });
  assert.deepEqual(piecesOf(heavy)[0], { a: [0, 4 + LIFT, 0], b: [20, 4 + LIFT, 0] });
});

test("the points kept are the ends and the bends, and what is left out is within a bend's width of the line", () => {
  assert.deepEqual(bends([0, 1, 2, 3, 4]), [0, 4]);
  assert.deepEqual(bends([0, 0, 5, 0, 0]), [0, 1, 2, 3, 4]);
  assert.deepEqual(bends([3, 3]), [0, 1]);
  // A gentle curve: no point alone is far off its neighbours, but the whole is.
  const curve = Array.from({ length: 60 }, (_, i) => i * i * 0.01), kept = bends(curve);
  assert.ok(kept.length > 2 && kept.length < curve.length);
  for (let k = 1; k < kept.length; k++) {
    const a = kept[k - 1]!, b = kept[k]!;
    for (let i = a + 1; i < b; i++) assert.ok(Math.abs(curve[i]! - (curve[a]! + ((curve[b]! - curve[a]!) * (i - a)) / (b - a))) <= BEND + 1e-9);
  }
});

test("the fine lines fade as they come near each other in the picture", () => {
  assert.equal(fineStrength(2), 0);
  assert.equal(fineStrength(4), 0);
  assert.equal(fineStrength(8), 0.5);
  assert.equal(fineStrength(12), 1);
  assert.equal(fineStrength(400), 1);
  assert.equal(fineStrength(Number.NaN), 0);
});
