// The editing view's lasso, loops and rings, snapping of a move and lines of the normals (src/features/legacy/edit3d),
// as plain arithmetic. What is drawn, and the pointer itself, are checked in the real window.
import { test } from "node:test";
import assert from "node:assert/strict";
import * as THREE from "three";
import { drawnOf, readMesh, type SourceMesh } from "../../src/features/legacy/edit3d/wire.ts";
import { firstHit, inBox, inLasso, insideOutline, rayAt, toScreen, underPixels, type Outline, type V3, type View } from "../../src/features/legacy/edit3d/pick.ts";
import { NOTHING, snappedPlace, walked, walkedFrom } from "../../src/features/legacy/edit3d/select.ts";
import { movingOf, onGrid, snapTarget, snappedMove, towards, type Drag, type MoveSnap, type SnapTo } from "../../src/features/legacy/edit3d/gizmo.ts";
import { normalLength, normalLines } from "../../src/features/legacy/edit3d/scene.ts";

const UP: V3 = [0, 0, -1];
type Points = [id: number, at: V3][];
type Faces = [id: number, points: number[]][];

/** A mesh as edit/wire.rs packs it, every corner with the normal `normal` gives it. */
function made(points: Points, faces: Faces, normal: (corner: number) => V3 = () => UP): SourceMesh {
  const corners = faces.flatMap((f) => f[1]);
  const v = new DataView(new ArrayBuffer(44 + points.length * 16 + faces.length * 12 + corners.length * 24));
  let at = 0;
  const u = (n: number) => (v.setUint32(at, n, true), (at += 4));
  const f = (n: number) => (v.setFloat32(at, n, true), (at += 4));
  [1, 0, 1, 0, 1, 0, points.length, faces.length, corners.length, 0, 0].forEach(u);
  for (const [id, p] of points) (u(id), p.forEach(f));
  let first = 0;
  for (const [id, own] of faces) ([id, first, own.length].forEach(u), (first += own.length));
  corners.forEach((p, c) => (u(p), f(0), f(0), normal(c).forEach(f)));
  return readMesh(v.buffer);
}

/** `w` by `h` squares in the plane z = 0. The point at column x and row y is `at(x, y)`; the faces are numbered from 1,
 *  row by row. `split`: each square is two triangles. `less`: these faces are left out. */
const at = (x: number, y: number) => 1 + y * 10 + x;
function grid(w: number, h: number, { split = (_: number) => false, less = [] as number[] } = {}): SourceMesh {
  const points: Points = [], faces: Faces = [];
  for (let y = 0; y <= h; y++) for (let x = 0; x <= w; x++) points.push([at(x, y), [x, y, 0]]);
  for (let y = 0; y < h; y++)
    for (let x = 0; x < w; x++) {
      const id = 1 + y * w + x, [a, b, c, d] = [at(x, y), at(x + 1, y), at(x + 1, y + 1), at(x, y + 1)];
      if (less.includes(id)) continue;
      if (split(id)) faces.push([id, [a, b, c]], [id + 1000, [a, c, d]]);
      else faces.push([id, [a, b, c, d]]);
    }
  return made(points, faces);
}

/** A band of `n` squares round, `rows` high, closed: the point at place x and row y is `at(x, y)`. */
function band(n: number, rows: number): SourceMesh {
  const points: Points = [], faces: Faces = [];
  for (let y = 0; y <= rows; y++) for (let x = 0; x < n; x++) points.push([at(x, y), [Math.cos((x / n) * Math.PI * 2), y, Math.sin((x / n) * Math.PI * 2)]]);
  for (let y = 0; y < rows; y++) for (let x = 0; x < n; x++) faces.push([1 + y * n + x, [at(x, y), at((x + 1) % n, y), at((x + 1) % n, y + 1), at(x, y + 1)]]);
  return made(points, faces);
}

/** `n` sectors of two by two squares about the point 1. The spoke `s` goes out over the points 10 + s and 20 + s. */
function pole(n: number): SourceMesh {
  const points: Points = [[1, [0, 0, 0]]], faces: Faces = [];
  const way = (s: number): [number, number] => [Math.cos((s / n) * Math.PI * 2), Math.sin((s / n) * Math.PI * 2)];
  for (let s = 0; s < n; s++) {
    const [p, q] = [way(s), way(s + 1)], t = (s + 1) % n;
    const put = (id: number, a: number, b: number) => points.push([id, [p[0] * a + q[0] * b, p[1] * a + q[1] * b, 0]]);
    [[10 + s, 1, 0], [20 + s, 2, 0], [30 + s, 1, 1], [40 + s, 2, 1], [50 + s, 1, 2], [60 + s, 2, 2]].forEach(([id, a, b]) => put(id!, a!, b!));
    faces.push([s * 4 + 1, [1, 10 + s, 30 + s, 10 + t]], [s * 4 + 2, [10 + s, 20 + s, 40 + s, 30 + s]], [s * 4 + 3, [30 + s, 40 + s, 60 + s, 50 + s]], [s * 4 + 4, [10 + t, 30 + s, 50 + s, 20 + t]]);
  }
  return made(points, faces);
}

type Edge = [number, number];
const sorted = (edges: Edge[]) => [...edges].sort((a, b) => a[0] - b[0] || a[1] - b[1]);
const loop = (m: SourceMesh, ...from: Edge[]) => sorted(walked(from, "loop", "edge", m).edges);
const ring = (m: SourceMesh, ...from: Edge[]) => sorted(walked(from, "ring", "edge", m).edges);

/** The page's view of the file, z mirrored: the eye `from` (the page's axes) looks at `to`, 400 by 400 pixels. */
function view(from: V3 = [0, 0, 10], to: V3 = [0, 0, 0]): View {
  const camera = new THREE.PerspectiveCamera(30, 1, 0.1, 100);
  camera.position.set(...from);
  camera.lookAt(...to);
  camera.updateMatrixWorld();
  camera.updateProjectionMatrix();
  const mvp = new THREE.Matrix4().multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse).multiply(new THREE.Matrix4().makeScale(1, 1, -1));
  return { mvp: mvp.elements, inv: mvp.clone().invert().elements, width: 400, height: 400 };
}
const near = (a: ArrayLike<number> | null, b: ArrayLike<number>, by = 1e-4) => assert.ok(a && a.length === b.length && Array.from(a).every((v, k) => Math.abs(v - b[k]!) <= by), `${a && Array.from(a)}, not ${Array.from(b)}`);

/** A square at z = 0 (points 10 to 13, face 5) and a smaller triangle behind it at z = 1 (20 to 22, face 6), both
 *  turned to the eye. */
const twoLayers = () => made([[10, [-1, -1, 0]], [11, [1, -1, 0]], [12, [1, 1, 0]], [13, [-1, 1, 0]], [20, [-0.5, -0.5, 1]], [21, [0.5, -0.5, 1]], [22, [0, 0.5, 1]]], [[5, [10, 11, 12, 13]], [6, [20, 21, 22]]]);

test("a pixel is inside a drawn outline by the odd crossings, also where the outline turns in on itself", () => {
  const square: Outline = [[0, 0], [10, 0], [10, 10], [0, 10]];
  assert.ok(insideOutline(square, 5, 5) && insideOutline(square, 0.001, 9.999));
  assert.ok(!insideOutline(square, 15, 5) && !insideOutline(square, 5, -1) && !insideOutline(square, -5, 10));
  assert.ok(insideOutline([...square].reverse(), 5, 5), "drawn the other way round it is the same outline");
  // A U: between its arms is outside; level with a corner is no crossing too many.
  const u: Outline = [[0, 0], [10, 0], [10, 10], [7, 10], [7, 4], [3, 4], [3, 10], [0, 10]];
  assert.ok(insideOutline(u, 1, 8) && insideOutline(u, 8, 8) && insideOutline(u, 5, 2) && insideOutline(u, 1, 4));
  assert.ok(!insideOutline(u, 5, 8) && !insideOutline(u, -1, 4) && !insideOutline(u, 12, 4));
  // Two squares that touch in a corner, drawn in one go: both are inside, the corner is on the outline.
  const eight: Outline = [[0, 0], [5, 0], [5, 5], [10, 5], [10, 10], [5, 10], [5, 5], [0, 5]];
  assert.ok(insideOutline(eight, 2, 2) && insideOutline(eight, 7, 7));
  assert.ok(!insideOutline(eight, 7, 2) && !insideOutline(eight, 5, 5));
  // Gone round twice, the middle is crossed an even number of times.
  assert.ok(!insideOutline([...square, ...square], 5, 5));
});

test("a pixel on the outline is outside, on its closing side too, and an outline round nothing has no inside", () => {
  const square: Outline = [[0, 0], [10, 0], [10, 10], [0, 10]];
  for (const [x, y] of [[0, 0], [10, 10], [5, 0], [10, 5], [5, 10], [0, 5]] as const) assert.ok(!insideOutline(square, x, y), `${x}, ${y}`);
  assert.ok(!insideOutline([[0, 0], [9, 3], [0, 6]], 3, 1), "on a slanted side");
  for (const flat of [[], [[5, 5]], [[0, 0], [10, 10]], [[0, 0], [10, 10], [5, 5]], [[3, 3], [3, 3], [3, 3]]] as Outline[]) for (const [x, y] of [[5, 5], [5, 4], [3, 3]] as const) assert.ok(!insideOutline(flat, x, y));
});

test("a lasso takes what lies wholly inside it, by the box's rule, and nothing without an area", () => {
  const [m, v] = [twoLayers(), view()];
  const d = drawnOf(m);
  const all: Outline = [[1, 1], [399, 1], [399, 399], [1, 399]];
  for (const mode of ["point", "edge", "face"] as const) assert.deepEqual(inLasso(v, m, d, all, mode, false), inBox(v, m, d, { left: 1, top: 1, right: 399, bottom: 399 }, mode, false), mode);
  // The right half: the square's right side and one point of the triangle; no face has every corner there.
  const x = toScreen(v, [0.2, 0, 0])![0];
  const right: Outline = [[x, 0], [400, 0], [400, 400], [x, 400]];
  assert.deepEqual(inLasso(v, m, d, right, "point", false), [1, 2, 5]);
  assert.equal(inLasso(v, m, d, right, "edge", false).length, 1);
  assert.deepEqual(inLasso(v, m, d, right, "face", false), []);
  for (const flat of [[], [[0, 0], [400, 400]], [[0, 0], [400, 400], [200, 200]]] as Outline[]) assert.deepEqual(inLasso(v, m, d, flat, "point", false), []);
});

test("a lasso of only what is seen leaves out what a nearer face hides, though it is turned to the eye", () => {
  const [m, v] = [twoLayers(), view()];
  const d = drawnOf(m);
  const box = { left: 0, top: 0, right: 400, bottom: 400 };
  const all: Outline = [[0, 0], [400, 0], [400, 400], [0, 400]];
  assert.deepEqual(inBox(v, m, d, box, "face", true), [0, 1], "turned to the eye is all the box asks");
  assert.deepEqual(inLasso(v, m, d, all, "face", true), [0]);
  assert.deepEqual(inLasso(v, m, d, all, "point", true), [0, 1, 2, 3]);
  assert.deepEqual(inLasso(v, m, d, all, "edge", true).map((e) => [d.edges[e * 2], d.edges[e * 2 + 1]]), [[0, 1], [1, 2], [2, 3], [0, 3]]);
  // Faces side by side hide none of each other.
  const flat = grid(3, 3), fd = drawnOf(flat), fv = view([1.5, 1.5, 12], [1.5, 1.5, 0]);
  assert.equal(inLasso(fv, flat, fd, all, "face", true).length, 9);
  assert.equal(inLasso(fv, flat, fd, all, "point", true).length, 16);
  assert.equal(inLasso(fv, flat, fd, all, "edge", true).length, 24);
});

test("the triangles sorted by where they are drawn give every ray the hit that all of them give", () => {
  const m = band(9, 3), d = drawnOf(m);
  // From outside, and from within, where some triangles reach behind the eye.
  for (const v of [view([3, 4, 9], [0, 1.5, 0]), view([0.2, 1.4, 0.1], [1, 1.5, 0.4])]) {
    const under = underPixels(v, m, d);
    let hits = 0;
    for (let x = -30; x <= 430; x += 23)
      for (let y = -30; y <= 430; y += 19) {
        const whole = firstHit(m, d, rayAt(v, x, y));
        assert.deepEqual(firstHit(m, d, rayAt(v, x, y), undefined, under(x, y)), whole, `${x}, ${y}`);
        if (whole) hits++;
      }
    assert.ok(hits > 20);
  }
});

test("a loop runs across a grid of squares from border to border, and a ring beside it", () => {
  const m = grid(3, 3);
  assert.deepEqual(loop(m, [at(1, 1), at(1, 2)]), [[at(1, 0), at(1, 1)], [at(1, 1), at(1, 2)], [at(1, 2), at(1, 3)]]);
  assert.deepEqual(loop(m, [at(1, 1), at(1, 0)]), loop(m, [at(1, 1), at(1, 2)]), "from any of its edges, named either way round");
  assert.deepEqual(ring(m, [at(1, 1), at(1, 2)]), [0, 1, 2, 3].map((x) => [at(x, 1), at(x, 2)]));
  // Several edges: each its own, together.
  assert.equal(loop(m, [at(1, 1), at(1, 2)], [at(1, 1), at(2, 1)]).length, 6);
  assert.equal(ring(m, [at(1, 1), at(1, 2)], [at(2, 1), at(2, 2)]).length, 4, "two edges of one ring are one ring");
  assert.deepEqual(loop(m, [1, 999]), []);
  assert.deepEqual(loop(m, [at(0, 0), at(1, 1)]), [], "two points with no edge between them");
});

test("on a closed band a loop and a ring close, with each edge once", () => {
  const m = band(6, 2);
  const round = (y: number) => sorted(Array.from({ length: 6 }, (_, x): Edge => { const [a, b] = [at(x, y), at((x + 1) % 6, y)]; return a < b ? [a, b] : [b, a]; }));
  assert.deepEqual(loop(m, [at(2, 1), at(3, 1)]), round(1));
  assert.deepEqual(loop(m, [at(0, 0), at(5, 0)]), round(0), "along the open rim");
  assert.deepEqual(ring(m, [at(4, 0), at(4, 1)]), Array.from({ length: 6 }, (_, x): Edge => [at(x, 0), at(x, 1)]));
  assert.deepEqual(ring(m, [at(0, 1), at(1, 1)]).length, 3, "the other way it ends at both rims");
});

test("a loop stops at a point where three or five edges meet, and goes on where four do", () => {
  for (const n of [3, 5]) assert.deepEqual(loop(pole(n), [10, 20]), [[1, 10], [10, 20]], `${n} edges`);
  assert.deepEqual(loop(pole(4), [10, 20]), [[1, 10], [1, 12], [10, 20], [12, 22]]);
});

test("a ring stops at a triangle, and a mesh of triangles has neither loops nor rings", () => {
  // Four squares in a row, the third of them two triangles.
  const m = grid(4, 1, { split: (id) => id === 3 });
  assert.deepEqual(ring(m, [at(0, 0), at(0, 1)]), [0, 1, 2].map((x) => [at(x, 0), at(x, 1)]));
  assert.deepEqual(ring(m, [at(4, 0), at(4, 1)]), [3, 4].map((x) => [at(x, 0), at(x, 1)]));
  const triangles = grid(3, 3, { split: () => true });
  for (const e of [[at(1, 1), at(1, 2)], [at(1, 1), at(2, 2)], [at(0, 0), at(1, 1)], [at(0, 1), at(1, 1)]] as Edge[]) assert.deepEqual([loop(triangles, e), ring(triangles, e)], [[e], [e]]);
  // Eight triangles about a middle, four edges at every point: triangles only, so nothing is straight across.
  const eight = made([[1, [1, 0, 0]], [2, [0, 1, 0]], [3, [-1, 0, 0]], [4, [0, -1, 0]], [5, [0, 0, 1]], [6, [0, 0, -1]]], [[1, 2], [2, 3], [3, 4], [4, 1]].flatMap(([a, b], k): Faces => [[k + 1, [a!, b!, 5]], [k + 11, [b!, a!, 6]]]));
  assert.deepEqual([loop(eight, [1, 2]), ring(eight, [1, 2])], [[[1, 2]], [[1, 2]]]);
});

test("a loop from a border edge goes round the hole, or round the outside, and stops where two borders touch", () => {
  const m = grid(3, 3, { less: [5] });
  assert.deepEqual(loop(m, [at(1, 1), at(2, 1)]), sorted([[at(1, 1), at(2, 1)], [at(2, 1), at(2, 2)], [at(1, 2), at(2, 2)], [at(1, 1), at(1, 2)]]));
  assert.equal(loop(m, [at(0, 0), at(1, 0)]).length, 12);
  // Two squares that touch in one point only: neither border goes on through it.
  const touching = grid(2, 2, { less: [2, 3] });
  assert.equal(loop(touching, [at(0, 0), at(1, 0)]).length, 4);
  assert.ok(loop(touching, [at(0, 0), at(1, 0)]).every((e) => e[1] <= at(1, 1)));
});

test("at an edge of three faces a ring stops, and a loop or ring from it is the edge alone", () => {
  // Three squares on the edge 1 to 2, like the pages of a book.
  const m = made([[1, [0, 0, 0]], [2, [0, 1, 0]], [3, [1, 0, 0]], [4, [1, 1, 0]], [5, [-1, 0, 0]], [6, [-1, 1, 0]], [7, [0, 0, 1]], [8, [0, 1, 1]]], [[1, [1, 3, 4, 2]], [2, [1, 2, 6, 5]], [3, [1, 7, 8, 2]]]);
  assert.deepEqual(ring(m, [7, 8]), [[1, 2], [7, 8]]);
  assert.deepEqual([loop(m, [1, 2]), ring(m, [1, 2])], [[[1, 2]], [[1, 2]]]);
  assert.deepEqual(walked([[7, 8]], "loop", "face", m).faces, [3]);
});

test("points take a loop's points, and two faces side by side the strip they lie in", () => {
  const m = grid(3, 3);
  const points = walkedFrom({ ...NOTHING, points: [at(1, 1), at(1, 2), at(3, 3)] }, "point", m);
  assert.deepEqual(points, [[at(1, 1), at(1, 2)]]);
  assert.deepEqual(walked(points, "loop", "point", m).points, [0, 1, 2, 3].map((y) => at(1, y)));
  const between = walkedFrom({ ...NOTHING, faces: [4, 5] }, "face", m);
  assert.deepEqual(between, [[at(1, 1), at(1, 2)]]);
  assert.deepEqual(walked(between, "loop", "face", m), { ...NOTHING, faces: [4, 5, 6] });
  assert.deepEqual(walkedFrom({ ...NOTHING, faces: [1, 5] }, "face", m), [], "two faces that share only a point");
  assert.deepEqual(walked([[at(0, 0), at(0, 1)]], "loop", "face", m).faces, [1, 2, 3], "from a border edge, across and not along it");
  assert.deepEqual(walked([[at(1, 1), at(1, 2)]], "loop", "face", grid(3, 3, { split: () => true })).faces, []);
});

/** What is snapped to under `p`, moved a little on the screen, with the points `moved` (indices) dragged. */
const target = (m: SourceMesh, v: View, to: Exclude<SnapTo, "off" | "grid">, p: V3, moved: number[] = [], off: [number, number] = [0, 0]) => {
  const s = toScreen(v, p)!;
  return snapTarget(v, m, drawnOf(m), to, movingOf(m, drawnOf(m), moved), s[0] + off[0], s[1] + off[1], 9);
};

test("a move is brought to the nearest point within reach, and of two as near to the lower id", () => {
  const [m, v] = [twoLayers(), view()];
  near(target(m, v, "points", [1, 1, 0], [], [4, -3]), [1, 1, 0]);
  assert.equal(target(m, v, "points", [1, 1, 0], [], [9, 9]), null);
  // Two points as far from the pointer, the higher id first in the file: the lower one is taken, whichever side it is on.
  for (const [left, right] of [[8, 3], [3, 8]] as const) {
    const pair = made([[Math.max(left, right), [left > right ? -0.05 : 0.05, 0, 0]], [Math.min(left, right), [left > right ? 0.05 : -0.05, 0, 0]], [9, [0, 3, 0]]], [[1, [3, 8, 9]]]);
    near(target(pair, v, "points", [0, 0, 0]), [left < right ? -0.05 : 0.05, 0, 0]);
  }
  // Two edges as far from the pointer: the one with the lower points.
  const rails = made([[7, [-1, 0.05, 0]], [8, [1, 0.05, 0]], [9, [0, 2, 0]], [1, [-1, -0.05, 0]], [2, [1, -0.05, 0]], [3, [0, -2, 0]]], [[1, [7, 8, 9]], [2, [1, 2, 3]]]);
  near(target(rails, v, "edges", [0, 0, 0]), [0, -0.05, 0]);
});

test("what a nearer face hides is not snapped to, and neither is anything that moves", () => {
  const [m, v] = [twoLayers(), view()];
  assert.equal(target(m, v, "points", [0, 0.5, 1]), null);
  assert.equal(target(m, v, "edges", [0, -0.5, 1]), null);
  near(target(m, v, "faces", [0.1, 0.1, 0]), [0.1, 0.1, 0]);
  // The square is dragged: it is no target, and it hides nothing, since it is not where it was.
  const square = [0, 1, 2, 3];
  assert.equal(target(m, v, "points", [1, 1, 0], square), null);
  assert.equal(target(m, v, "edges", [1, 0, 0], square), null);
  near(target(m, v, "points", [0, 0.5, 1], square), [0, 0.5, 1]);
  near(target(m, v, "edges", [0.1, -0.5, 1], square), [0.1, -0.5, 1]);
  near(target(m, v, "faces", [0, 0, 1], square), [0, 0, 1]);
  // One corner dragged: its face counts as moving, and so do the two edges at it; the other two edges do not.
  assert.equal(target(m, v, "faces", [0.8, -0.8, 0], [0]), null);
  assert.equal(target(m, v, "edges", [0, -1, 0], [0]), null);
  near(target(m, v, "edges", [1, 0.3, 0], [0]), [1, 0.3, 0]);
  // The nearest point moves: the next one within reach is taken.
  const close = made([[1, [0, 0, 0]], [2, [0.05, 0, 0]], [3, [0, 2, 0]], [4, [2, 0, 0]], [5, [2, 2, 0]]], [[1, [1, 3, 5]], [2, [2, 4, 5]]]);
  near(target(close, v, "points", [0, 0, 0], [0]), [0.05, 0, 0]);
});

test("on an edge that runs away from the eye the place is the one drawn under the pointer, in a turned view too", () => {
  const m = made([[1, [0, 0, -4]], [2, [1, 0, 6]], [3, [0, 3, 0]]], [[1, [1, 2, 3]]]);
  for (const v of [view(), view([6, 5, 9]), view([-7, 2, -8], [0, 1, 0])])
    for (const t of [0.2, 0.5, 0.9]) {
      const on: V3 = [t, 0, -4 + 10 * t];
      near(target(m, v, "edges", on), on, 1e-3);
    }
  // Past its end the edge gives its end.
  const v = view([6, 5, 9]);
  const [a, b] = [toScreen(v, [0, 0, -4])!, toScreen(v, [1, 0, 6])!];
  const long = Math.hypot(b[0] - a[0], b[1] - a[1]);
  near(target(m, v, "edges", [1, 0, 6], [], [((b[0] - a[0]) / long) * 5, ((b[1] - a[1]) / long) * 5]), [1, 0, 6], 1e-3);
});

test("the reference place goes straight to a target, or along one axis as far as the target lies", () => {
  assert.deepEqual(towards([1, 2, 3], [4, 0, 3.5], "all"), [3, -2, 0.5]);
  assert.deepEqual(towards([1, 2, 3], [4, 0, 3.5], 0), [3, 0, 0]);
  assert.deepEqual(towards([1, 2, 3], [4, 0, 3.5], 1), [0, -2, 0]);
});

test("a grid takes the reference place to its nearest multiple, below 0 and between, on the dragged axis only", () => {
  const put = (ref: V3, by: V3, size: number, handle: 0 | 1 | 2 | "all") => onGrid(ref, by, size, handle).map((v, k) => v + ref[k]!);
  near(put([0.3, 0.3, 0.3], [1, 0, 0], 0.5, 0), [1.5, 0.3, 0.3], 1e-12);
  near(put([-0.3, 0, 0], [-1, 0, 0], 0.5, 0), [-1.5, 0, 0], 1e-12);
  near(put([0.07, -0.26, 5], [0, -0.5, 0], 0.25, 1), [0.07, -0.75, 5], 1e-12);
  near(put([0.07, -0.26, 5.2], [0.1, 0, 0.2], 0.1, "all"), [0.2, -0.3, 5.4], 1e-12);
  near(put([0.1, 0, 0], [0.01, 0, 0], 1 / 3, 0), [0, 0, 0], 1e-9);
});

test("a dragged move is snapped as one amount, and is an ordinary drag where nothing is to snap to", () => {
  const [m, v] = [twoLayers(), view([3, 4, 9])];
  const d = drawnOf(m);
  // The triangle's first point, dragged along X with the pointer over the square's corner at X 1.
  const moving = movingOf(m, d, [4, 5, 6]);
  const ref = snappedPlace({ ...NOTHING, points: [20, 21, 22] }, "point", m)!;
  assert.deepEqual(ref, [-0.5, -0.5, 1], "the first selected point, not the middle");
  const begun = toScreen(v, [0.2, 0, 0])!;
  const drag: Drag = { tool: "move", handle: 0, pivot: [0, 0, 0], size: 1, x: begun[0], y: begun[1] };
  const over = (p: V3, to: SnapTo, size: number | null = null, how: Drag = drag) => {
    const s = toScreen(v, p)!;
    const snap: MoveSnap = { to, grid: size, ref, moving };
    return snappedMove(v, m, d, how, s[0], s[1], snap, 9);
  };
  const made1 = over([1, 1, 0], "points")!;
  near(made1.m.map((row) => row[3]), [1.5, 0, 0]);
  assert.equal(made1.words, "X +1.5, on a point");
  near(over([1, 1, 0], "points", null, { ...drag, handle: "all" })!.m.map((row) => row[3]), [1.5, 1.5, -1]);
  // Dragged by 0.72 the point is at 0.22: the grid of 0.25 has it at 0.25.
  const gridded = over([0.92, 0, 0], "grid", 0.25)!;
  near(gridded.m.map((row) => row[3]), [0.75, 0, 0], 1e-9);
  assert.equal(gridded.words, "X +0.75, on the grid");
  assert.equal(over([0.92, 0, 0], "grid", null), null, "no size is typed");
  assert.equal(over([3, 3, 0], "points"), null);
  assert.equal(over([1, 1, 0], "off"), null);
  assert.equal(over([1, 1, 0], "points", null, { ...drag, tool: "scale" }), null);
  // Edges and faces are brought by their middle, and nothing selected has no place.
  near(snappedPlace({ ...NOTHING, edges: [[10, 11]] }, "edge", m), [0, -1, 0]);
  near(snappedPlace({ ...NOTHING, faces: [5] }, "face", m), [0, 0, 0]);
  assert.equal(snappedPlace(NOTHING, "face", m), null);
});

test("each face corner has a line along its normal, as long as asked, and a normal of no length has none", () => {
  const normals: V3[] = [[0, 0, -1], [0, 0, -4], [0, 0, 0], [3, 0, 4], [Number.NaN, 0, 1], [0, 1, 0]];
  const m = made([[1, [0, 0, 0]], [2, [3, 0, 0]], [3, [0, 4, 0]], [4, [3, 4, 0]]], [[1, [1, 2, 3]], [2, [2, 4, 3]]], (c) => normals[c]!);
  const { at: lines, corners } = normalLines(m, 0.5);
  assert.deepEqual([...corners], [0, 1, 3, 5]);
  assert.equal(lines.length, 4 * 6);
  near([...lines], [0, 0, 0, 0, 0, -0.5, 3, 0, 0, 3, 0, -0.5, 3, 0, 0, 3.3, 0, 0.4, 0, 4, 0, 0, 4.5, 0], 1e-6);
  // Their length goes with the mesh's size, 5 from corner to corner here, and with what is typed.
  assert.equal(normalLength(m, 1), 0.1);
  assert.equal(normalLength(m, 2.5), 0.25);
  assert.equal(normalLength(made([], []), 1), 0);
});
