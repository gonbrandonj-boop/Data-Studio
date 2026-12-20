// The picking hierarchy over a model's triangles: it must give what a test of every triangle gives (same hit or miss, the
// same distance), and picking must stay fast with a great many placed rows.
import { test } from "node:test";
import assert from "node:assert/strict";
import type { PlacingDoc } from "../../src/features/servermap/clientModels.ts";
import { Places } from "../../src/features/servermap/livePlaces.ts";
import { buildBvh, nearestHit } from "../../src/features/servermap/pickBvh.ts";
import { hitShape, hitShapeLinear, hitTriangle, shapeOf, type Box, type Ray, type Shape } from "../../src/features/servermap/modelPick.ts";

/** A seeded generator in [0, 1). */
function rng(seed: number): () => number {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
type Part = { positions: ArrayLike<number>; indices: ArrayLike<number> };
const v = (x: number, y: number, z: number) => ({ x, y, z });

/** The 12 triangles of a box. */
function boxPart(b: Box): Part {
  const positions: number[] = [];
  for (let c = 0; c < 8; c++) positions.push(b[c & 1 ? 3 : 0], b[c & 2 ? 4 : 1], b[c & 4 ? 5 : 2]);
  const faces = [[0, 1, 3, 2], [4, 6, 7, 5], [0, 4, 5, 1], [2, 3, 7, 6], [0, 2, 6, 4], [1, 5, 7, 3]];
  return { positions, indices: faces.flatMap(([a, b2, c, d]) => [a!, b2!, c!, a!, c!, d!]) };
}
/** A wavy sheet of n by n cells (2 n n triangles) in x and z. */
function sheetPart(n: number, size: number, rand: () => number): Part {
  const positions: number[] = [], indices: number[] = [];
  for (let i = 0; i <= n; i++) for (let j = 0; j <= n; j++) positions.push((i / n - 0.5) * size, Math.sin(i * 0.3) * Math.cos(j * 0.2) * size * 0.05 + rand() * 0.01, (j / n - 0.5) * size);
  for (let i = 0; i < n; i++)
    for (let j = 0; j < n; j++) {
      const a = i * (n + 1) + j, b = a + 1, c = a + n + 1, d = c + 1;
      indices.push(a, b, c, b, d, c);
    }
  return { positions, indices };
}
/** A lat-long sphere of about `tris` triangles. */
function spherePart(tris: number, radius: number): Part {
  const rings = Math.max(2, Math.round(Math.sqrt(tris / 2))), segs = rings * 2 > 0 ? rings : 2, positions: number[] = [], indices: number[] = [];
  for (let r = 0; r <= rings; r++)
    for (let s = 0; s <= segs; s++) {
      const th = (r / rings) * Math.PI, ph = (s / segs) * Math.PI * 2;
      positions.push(radius * Math.sin(th) * Math.cos(ph), radius + radius * Math.cos(th), radius * Math.sin(th) * Math.sin(ph));
    }
  for (let r = 0; r < rings; r++)
    for (let s = 0; s < segs; s++) {
      const a = r * (segs + 1) + s, b = a + 1, c = a + segs + 1, d = c + 1;
      indices.push(a, c, b, b, c, d);
    }
  return { positions, indices };
}
/** `n` random small triangles in a cube of side `size`. */
function soupPart(n: number, size: number, rand: () => number): Part {
  const positions: number[] = [], indices: number[] = [];
  for (let t = 0; t < n; t++) {
    const cx = (rand() - 0.5) * size, cy = (rand() - 0.5) * size, cz = (rand() - 0.5) * size;
    for (let k = 0; k < 3; k++) positions.push(cx + (rand() - 0.5) * 0.8, cy + (rand() - 0.5) * 0.8, cz + (rand() - 0.5) * 0.8);
    indices.push(t * 3, t * 3 + 1, t * 3 + 2);
  }
  return { positions: Float32Array.from(positions), indices: Uint32Array.from(indices) };
}
/** Degenerate triangles (a point, a line, repeated vertices, huge ones) around two real ones. */
function degeneratePart(): Part {
  const positions = [0, 0, 0, 1, 0, 0, 0, 1, 0, 2, 2, 2, 3, 3, 3, 4, 4, 4, 1e6, 1e6, 1e6, -1e6, 2, 0, 0, -1e6, 5, 0.5, 0.5, 0.5, 0.5, 0.5, 0.5, 1, 1, 1];
  return { positions, indices: [0, 1, 2, 3, 3, 3, 3, 4, 5, 0, 0, 1, 1, 1, 1, 6, 7, 8, 9, 9, 9, 9, 10, 11, 2, 1, 0, 0, 2, 1] };
}
const shapeFrom = (...parts: Part[]): Shape => shapeOf(parts)!;

const named = (shape: Shape, label: string) => ({ shape, label });
const SHAPES = (() => {
  const r = rng(7);
  const empty: Shape = { box: [-1, -1, -1, 1, 1, 1], parts: [] };
  const emptyPart: Shape = { box: [-1, -1, -1, 1, 1, 1], parts: [{ positions: [0, 0, 0], indices: [] }] };
  return [
    named(shapeFrom(boxPart([-1, 0, -1, 1, 2, 1])), "box"),
    named(shapeFrom(sheetPart(40, 20, r)), "sheet of 3200"),
    named(shapeFrom(sheetPart(60, 30, r)), "sheet of 7200"),
    named(shapeFrom(soupPart(3000, 20, r)), "soup of 3000"),
    named(shapeFrom(degeneratePart()), "degenerate"),
    named(shapeFrom(boxPart([-1, 0, -1, 1, 2, 1]), spherePart(300, 1.5), sheetPart(8, 6, r), degeneratePart(), soupPart(200, 8, r)), "several parts"),
    named(shapeFrom(spherePart(500, 2)), "sphere"),
    named(empty, "empty"),
    named(emptyPart, "empty part"),
  ];
})();

/** A random affine matrix (column after column): turned, scaled by `scale` per axis (sometimes mirrored) and moved. */
function randomMatrix(r: () => number): number[] {
  const [x, y, z, w] = [r() - 0.5, r() - 0.5, r() - 0.5, r() - 0.5], n = Math.hypot(x, y, z, w) || 1, q = [x / n, y / n, z / n, w / n] as const;
  const [a, b, c, d] = [q[3], q[0], q[1], q[2]];
  const rot = [1 - 2 * (c * c + d * d), 2 * (b * c + a * d), 2 * (b * d - a * c), 2 * (b * c - a * d), 1 - 2 * (b * b + d * d), 2 * (c * d + a * b), 2 * (b * d + a * c), 2 * (c * d - a * b), 1 - 2 * (b * b + c * c)];
  const sc = [0.2 + r() * 3, 0.2 + r() * 3, 0.2 + r() * 3].map((s) => (r() < 0.15 ? -s : s));
  const kind = r();
  const useRot = kind < 0.2 ? [1, 0, 0, 0, 1, 0, 0, 0, 1] : rot, useSc = kind > 0.8 ? [1, 1, 1] : sc;
  const m = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, (r() - 0.5) * 40, (r() - 0.5) * 40, (r() - 0.5) * 40, 1];
  for (let col = 0; col < 3; col++) for (let row = 0; row < 3; row++) m[col * 4 + row] = useRot[col * 3 + row]! * useSc[col]!;
  return m;
}
function randomRay(r: () => number, aim: V): Ray {
  const mode = r();
  if (mode < 0.15) { // along an axis: zero components in the way
    const axis = Math.floor(r() * 3), sign = r() < 0.5 ? -1 : 1, way = [0, 0, 0];
    way[axis] = sign;
    const from = [aim.x + (r() - 0.5) * 6, aim.y + (r() - 0.5) * 6, aim.z + (r() - 0.5) * 6];
    from[axis] = (aim as unknown as Record<string, number>)[["x", "y", "z"][axis]!]! - sign * (5 + r() * 30);
    return { from: v(from[0]!, from[1]!, from[2]!), way: v(way[0]!, way[1]!, way[2]!) };
  }
  const from = v(aim.x + (r() - 0.5) * 80, aim.y + (r() - 0.5) * 80, aim.z + (r() - 0.5) * 80);
  const at = mode < 0.85 ? v(aim.x + (r() - 0.5) * 8, aim.y + (r() - 0.5) * 8, aim.z + (r() - 0.5) * 8) : v(r() - 0.5, r() - 0.5, r() - 0.5);
  const len = 0.1 + r() * 5;
  const way = mode < 0.85 ? v((at.x - from.x) * len / 50, (at.y - from.y) * len / 50, (at.z - from.z) * len / 50) : v(at.x * len, at.y * len, at.z * len);
  return { from, way };
}
type V = { x: number; y: number; z: number };

test("the hierarchy gives what the test of every triangle gives: the same hit or miss, the same distance", () => {
  const totals = { rays: 0, hits: 0 };
  for (const { shape, label } of SHAPES) {
    const r = rng(label.length * 977 + 13);
    let hits = 0;
    const N = 4000;
    for (let i = 0; i < N; i++) {
      const m = randomMatrix(r), ray = randomRay(r, v(m[12]!, m[13]!, m[14]!));
      const a = hitShape(shape, m, ray), b = hitShapeLinear(shape, m, ray);
      assert.equal(a === null, b === null, `${label} #${i}: hit/miss differs (${a} vs ${b})`);
      if (a !== null && b !== null) {
        hits++;
        assert.equal(a, b, `${label} #${i}: distance differs (${a} vs ${b})`); // exactly equal: the same arithmetic per triangle
      }
    }
    totals.rays += N;
    totals.hits += hits;
    if (shape.parts.some((p) => p.indices.length >= 3) && label !== "degenerate") assert.ok(hits > 100, `${label}: only ${hits} of ${N} rays hit, the test is too weak`);
  }
  console.log(`differential: ${totals.rays} rays over ${SHAPES.length} shapes, ${totals.hits} hits, all equal`);
});

test("rays straight through a shape's vertices and along its edges agree with the linear test", () => {
  const shape = SHAPES[0]!.shape, id = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
  for (let c = 0; c < 8; c++) {
    const x = c & 1 ? 1 : -1, y = c & 2 ? 2 : 0, z = c & 4 ? 1 : -1;
    for (const way of [v(0, 0, 1), v(0, 0, -1), v(0, 1, 0), v(1, 0, 0), v(-x, -y + 1, -z)]) {
      const ray = { from: v(x - way.x * 5, y - way.y * 5, z - way.z * 5), way };
      assert.equal(hitShape(shape, id, ray), hitShapeLinear(shape, id, ray));
    }
  }
});

test("a shape is built on its first pick and kept; a shape whose parts grew is built again", () => {
  const part = boxPart([0, 0, 0, 1, 1, 1]);
  const shape: Shape = { box: [0, 0, 0, 1, 1, 1], parts: [part] }, id = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
  const ray = { from: v(0.5, 5, 0.5), way: v(0, -1, 0) };
  assert.equal(hitShape(shape, id, ray), 4);
  shape.parts.push({ positions: [0, 2, 0, 1, 2, 0, 0, 2, 1], indices: [0, 1, 2] });
  shape.box = [0, 0, 0, 1, 2, 1];
  assert.equal(hitShape(shape, id, { from: v(0.2, 5, 0.2), way: v(0, -1, 0) }), 3, "the new triangle is met");
  assert.equal(buildBvh([]), null);
  assert.equal(buildBvh([{ positions: [0, 0, 0, 1, 0, 0, NaN, 1, 0], indices: [0, 1, 2] }]), null, "a triangle with a non-finite vertex is left out");
});

test("a ray that goes through a model's box and meets none of it tries few triangles, not all", () => {
  // Two sheets far apart, 20,000 triangles each: a ray down between them is inside the box around both and meets
  // neither. (Before the first hit there is no nearest distance to compare a box with: a missed box is passed by
  // for being missed.)
  const rand = rng(5), part = (dx: number): Part => {
    const p = sheetPart(100, 10, rand), positions = Array.from(p.positions);
    for (let i = 0; i < positions.length; i += 3) positions[i]! += dx;
    return { positions, indices: p.indices };
  };
  const bvh = buildBvh([part(-50), part(50)])!;
  assert.equal(bvh.triangles, 40000);
  let tried = 0;
  const count = (p: ArrayLike<number>, a: number, b: number, c: number, o: ArrayLike<number>, d: ArrayLike<number>) => (tried++, hitTriangle(p, a, b, c, o, d));
  assert.equal(nearestHit(bvh, [0, 5, 0], [0, -1, 0], count), null);
  assert.ok(tried <= 64, `${tried} triangles tried for a ray that meets none`);
  // One that meets a sheet tries few as well, and finds it.
  tried = 0;
  const t = nearestHit(bvh, [50, 5, 0], [0, -1, 0], count);
  assert.ok(t !== null && t > 4 && t < 6);
  assert.ok(tried <= 64, `${tried} triangles tried for a ray that meets one sheet`);
});

const ms = (f: () => void) => {
  const t0 = performance.now();
  f();
  return performance.now() - t0;
};

test("timing: one shape of 50,000 triangles, 10,000 rays, every triangle versus the hierarchy", () => {
  const r = rng(99), shape = shapeFrom(sheetPart(158, 300, r)), tris = shape.parts[0]!.indices.length / 3;
  assert.ok(tris >= 49_000 && tris <= 51_000, `${tris} triangles`);
  const id = [1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1];
  const rays: Ray[] = Array.from({ length: 10_000 }, () => ({ from: v((r() - 0.5) * 300, 40, (r() - 0.5) * 300), way: v((r() - 0.5) * 0.4, -1, (r() - 0.5) * 0.4) }));
  const build = ms(() => hitShape(shape, id, rays[0]!)); // the first pick builds it
  const linear: (number | null)[] = [], fast: (number | null)[] = [];
  const tLinear = ms(() => rays.forEach((ray) => linear.push(hitShapeLinear(shape, id, ray))));
  const tFast = ms(() => rays.forEach((ray) => fast.push(hitShape(shape, id, ray))));
  assert.deepEqual(fast, linear);
  console.log(`50k triangles (${tris}), 10000 rays: linear ${tLinear.toFixed(0)} ms, hierarchy ${tFast.toFixed(1)} ms (first pick, build included: ${build.toFixed(0)} ms), ${(tLinear / tFast).toFixed(0)}x, ${fast.filter((t) => t !== null).length} hits`);
  assert.ok(tFast < 2000, `the hierarchy took ${tFast} ms`);
  assert.ok(tFast * 5 < tLinear, "the hierarchy is at least 5 times faster");
  assert.ok(build < 3000, `the build took ${build} ms`);
});

test("timing: 100,000 placed rows over 2,048 by 2,048: sync, 1,000 picks, one row moved", () => {
  const r = rng(5), at = (x: number, z: number, yaw: number) => ({ position: v(x, 0, z), forward: v(Math.sin(yaw), 0, Math.cos(yaw)), up: v(0, 1, 0) });
  const rows = Array.from({ length: 70_000 }, (_, i) => ({ index: i % 4, placement: at(r() * 2048, r() * 2048, r() * 6.28) }));
  const objects = Array.from({ length: 30_000 }, () => ({ model: "box.3DO", placement: at(r() * 2048, r() * 2048, r() * 6.28) }));
  const doc = (list = rows) => ({ placements: Array.from({ length: 7 }, (_, k) => (k === 2 ? { names: ["a.3DO", "b.3DO", "c.3DO", "d.3DO"], rows: list } : { names: [], rows: [] })), objects }) as unknown as PlacingDoc;
  const places = new Places();
  let first!: ReturnType<Places["sync"]>;
  const tSync = ms(() => (first = places.sync(doc())));
  const shapes = [spherePart(200, 2), spherePart(400, 3), soupPart(300, 4, r), spherePart(800, 1.5), boxPart([-1, 0, -1, 1, 2, 1])];
  const tShapes = ms(() => first.files.forEach((f, i) => places.setShape(f, shapeFrom(shapes[i % shapes.length]!))));
  first.batches.forEach((b) => places.taken(b));
  assert.equal(first.files.length, 5);
  const picks: Ray[] = Array.from({ length: 1000 }, () => ({ from: v(r() * 2048, 80, r() * 2048), way: v((r() - 0.5) * 0.3, -1, (r() - 0.5) * 0.3) }));
  let hits = 0;
  const tPick = ms(() => picks.forEach((ray) => (hits += places.pick(ray).length)));
  const moved = rows.map((row, i) => (i === 123 ? { ...row, placement: at(10, 10, 1) } : row));
  let again!: ReturnType<Places["sync"]>;
  const tMove = ms(() => (again = places.sync(doc(moved))));
  assert.equal(again.batches.length, 1);
  const tAfter = ms(() => assert.ok(places.pick({ from: v(10, 50, 10), way: v(0, -1, 0) }).some((h) => h.row === 123)));
  console.log(`100000 rows: sync ${tSync.toFixed(0)} ms, setShape x5 ${tShapes.toFixed(0)} ms, 1000 picks ${tPick.toFixed(0)} ms (${hits} hits, ${(tPick / 1000).toFixed(2)} ms a pick), move one row and sync ${tMove.toFixed(0)} ms, pick after ${tAfter.toFixed(1)} ms`);
  assert.ok(tSync < 20_000, `sync ${tSync} ms`);
  assert.ok(tPick < 5_000, `1000 picks ${tPick} ms`);
  assert.ok(tMove < 2_000, `a move ${tMove} ms`);
});
