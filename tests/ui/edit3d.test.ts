// The editing view's own arithmetic (src/features/legacy/edit3d): the mesh as the studio sends it, what a click or a
// dragged box picks, what is selected by id, and what a dragged handle gives. The view itself reaches WebGL and is
// checked in the real window.
import { test } from "node:test";
import assert from "node:assert/strict";
import * as THREE from "three";
import { drawnOf, readMesh, type SourceMesh } from "../../src/features/legacy/edit3d/wire.ts";
import { facing, inBox, pickEdge, pickFace, pickPoint, toScreen, uvAt, type V3, type View } from "../../src/features/legacy/edit3d/pick.ts";
import { NOTHING, bounds, edgesOf, everything, facesOf, grown, islands, kept, linked, oneWords, middle, pick, pointsOf, shrunk, sizeWords, words } from "../../src/features/legacy/edit3d/select.ts";
import { asPairs, cornerAtUv, cornerIndex, cornerPair, cornersOf, faceAtUv, facesInUvBox, fitted, matesOf, outside, resized, toPixel, toUv, uvMiddle, uvMove, uvScaleAbout, uvSet, uvThrough, uvTurnAbout, withMates, zoomed } from "../../src/features/legacy/edit3d/uv.ts";
import { budget, cut, extrude, faceOp, typedTransform, uvAsked, uvCornerAsked, weld } from "../../src/features/legacy/edit3d/ops.ts";
import { bonesOffered, bonesUsed,heatColour, heatOf, normalizeAsked, skinOf, sumsOf, sumsWords, weightsAsked } from "../../src/features/legacy/edit3d/skin.ts";
import { dragged, handleSize, hitHandle, isIdentity, moveBy, scaleAbout, snapped, through, turnAbout } from "../../src/features/legacy/edit3d/gizmo.ts";

type Corner = [point: number, u: number, v: number, normal: V3];
interface Made { points: [id: number, at: V3][]; skin?: [bones: V3, weights: V3][]; faces: [id: number, corners: Corner[]][]; bones?: number }

/** A mesh as edit/wire.rs packs it, behind the document's revision and ids number. */
function packed(m: Made, revision = 7, ids = 2): ArrayBuffer {
  const corners = m.faces.flatMap((f) => f[1]);
  const size = 16 + 28 + m.points.length * (m.skin ? 32 : 16) + m.faces.length * 12 + corners.length * 24;
  const v = new DataView(new ArrayBuffer(size));
  let at = 0;
  const u = (n: number) => (v.setUint32(at, n, true), (at += 4));
  const f = (n: number) => (v.setFloat32(at, n, true), (at += 4));
  [revision % 2 ** 32, Math.floor(revision / 2 ** 32), ids, 0, 1, m.skin ? 1 : 0, m.points.length, m.faces.length, corners.length, m.bones ?? 0, 0].forEach(u);
  for (const [id, p] of m.points) (u(id), p.forEach(f));
  for (const [bones, weights] of m.skin ?? []) {
    bones.forEach((b, k) => v.setUint8(at + k, b));
    at += 4;
    weights.forEach(f);
  }
  let first = 0;
  for (const [id, own] of m.faces) ([id, first, own.length].forEach(u), (first += own.length));
  for (const [point, cu, cv, n] of corners) (u(point), f(cu), f(cv), n.forEach(f));
  return v.buffer;
}

const UP: V3 = [0, 0, -1];
/** A square in the plane z = 0 (ids 10..13, one face of four corners, id 5) and a triangle a unit behind it, at
 *  z = 1 in the file (ids 20..22, face 6): the page looks down the file's +Z, so the square is in front. */
const SCENE: Made = {
  points: [[10, [-1, -1, 0]], [11, [1, -1, 0]], [12, [1, 1, 0]], [13, [-1, 1, 0]], [20, [-0.5, -0.5, 1]], [21, [0.5, -0.5, 1]], [22, [0, 0.5, 1]]],
  faces: [
    [5, [[10, 0, 0, UP], [11, 1, 0, UP], [12, 1, 1, UP], [13, 0, 1, UP]]],
    [6, [[20, 0, 0, UP], [21, 1, 0, UP], [22, 0.5, 1, UP]]],
  ],
};
const mesh = (): SourceMesh => readMesh(packed(SCENE));

/** The page's view of the file: z mirrored, the eye 10 back on the page's +Z, 400 by 400 pixels. */
function view(): View {
  const camera = new THREE.PerspectiveCamera(30, 1, 0.1, 100);
  camera.position.set(0, 0, 10);
  camera.lookAt(0, 0, 0);
  camera.updateMatrixWorld();
  camera.updateProjectionMatrix();
  const mvp = new THREE.Matrix4().multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse).multiply(new THREE.Matrix4().makeScale(1, 1, -1));
  return { mvp: mvp.elements, inv: mvp.clone().invert().elements, width: 400, height: 400 };
}
const pixel = (v: View, p: V3) => toScreen(v, p)!;
const near = (a: number, b: number, by = 1e-6) => assert.ok(Math.abs(a - b) <= by, `${a}, not ${b}`);

test("the mesh is read with every id, and bytes that are no mesh are refused in words", () => {
  const m = mesh();
  assert.deepEqual([m.revision, m.ids, m.kind], [7, 2, "item"]);
  assert.deepEqual([...m.pointIds], [10, 11, 12, 13, 20, 21, 22]);
  assert.deepEqual([...m.faceIds], [5, 6]);
  assert.deepEqual([...m.cornerPoint], [0, 1, 2, 3, 4, 5, 6]);
  assert.deepEqual([m.pointIndex.get(22), m.faceIndex.get(6)], [6, 1]);
  assert.equal(m.skinBones, null);
  const body = readMesh(packed({ points: [[0, [0, 0, 0]], [1, [1, 0, 0]], [2, [0, 1, 0]]], skin: [[[0, 1, 0], [0.75, 0.25, 0]], [[1, 0, 0], [1, 0, 0]], [[0, 0, 0], [1, 0, 0]]], faces: [[0, [[0, 0, 0, UP], [1, 1, 0, UP], [2, 0, 1, UP]]]], bones: 2 }, 2 ** 32 + 5));
  assert.deepEqual([body.kind, body.bones, body.revision], ["character", 2, 2 ** 32 + 5]);
  assert.deepEqual([[...body.skinBones!.slice(0, 3)], [...body.skinWeights!.slice(0, 3)]], [[0, 1, 0], [0.75, 0.25, 0]]);

  const whole = packed(SCENE);
  assert.throws(() => readMesh(whole.slice(0, 20)), /ends before its counts/);
  assert.throws(() => readMesh(whole.slice(0, whole.byteLength - 4)), /bytes long where its counts say/);
  const missing = packed({ ...SCENE, faces: [[5, [[10, 0, 0, UP], [11, 0, 0, UP], [99, 0, 0, UP]]]] });
  assert.throws(() => readMesh(missing), /names point 99/);
  const later = packed(SCENE);
  new DataView(later).setUint32(16, 2, true);
  assert.throws(() => readMesh(later), /layout 2/);
});

test("a face of four corners is drawn as two triangles and each edge once", () => {
  const d = drawnOf(mesh());
  assert.deepEqual([...d.triangles], [0, 1, 2, 0, 2, 3, 4, 5, 6]);
  assert.deepEqual([...d.triangleFace], [0, 0, 1]);
  assert.equal(d.edges.length / 2, 7, "four of the square, three of the triangle; the fan's diagonal is no edge");
  assert.deepEqual([...d.edgeFaces.slice(0, 2)], [0, -1]);
});

test("a click picks what is drawn under it, and what a face hides only when asked to", () => {
  const [m, v] = [mesh(), view()];
  const d = drawnOf(m);
  const corner = pixel(v, [1, 1, 0]);
  assert.equal(pickPoint(v, m, d, corner[0] + 3, corner[1] - 2, 8, true), 2);
  assert.equal(pickPoint(v, m, d, corner[0] + 30, corner[1], 8, true), null);
  // The triangle's top lies behind the square.
  const behind = pixel(v, [0, 0.5, 1]);
  assert.equal(pickPoint(v, m, d, behind[0], behind[1], 8, true), null);
  assert.equal(pickPoint(v, m, d, behind[0], behind[1], 8, false), 6);
  assert.equal(pickFace(v, m, d, behind[0], behind[1]), 0, "the square is the first face the ray meets");
  assert.equal(pickFace(v, m, d, 5, 5), null);

  const [a, b] = [pixel(v, [-1, -1, 0]), pixel(v, [1, -1, 0])];
  const bottom = pickEdge(v, m, d, (a[0] + b[0]) / 2, a[1] + 3, 6, true)!;
  assert.deepEqual([d.edges[bottom * 2], d.edges[bottom * 2 + 1]], [0, 1]);
  const hiddenEdge = [pixel(v, [-0.5, -0.5, 1]), pixel(v, [0.5, -0.5, 1])];
  assert.equal(pickEdge(v, m, d, (hiddenEdge[0]![0] + hiddenEdge[1]![0]) / 2, hiddenEdge[0]![1], 4, true), null);
  assert.notEqual(pickEdge(v, m, d, (hiddenEdge[0]![0] + hiddenEdge[1]![0]) / 2, hiddenEdge[0]![1], 4, false), null);
});

test("a dragged box takes what lies wholly in it, and only what faces the eye when asked to", () => {
  const [m, v] = [mesh(), view()];
  const d = drawnOf(m);
  const all = { left: 0, top: 0, right: 400, bottom: 400 };
  assert.deepEqual(inBox(v, m, d, all, "point", false), [0, 1, 2, 3, 4, 5, 6]);
  assert.deepEqual(inBox(v, m, d, all, "face", false), [0, 1]);
  assert.equal(inBox(v, m, d, all, "edge", false).length, 7);
  // The right half: two points of the square and one of the triangle; no face has every corner there.
  const right = { left: pixel(v, [0.2, 0, 0])[0], top: 0, right: 400, bottom: 400 };
  assert.deepEqual(inBox(v, m, d, right, "point", false), [1, 2, 5]);
  assert.deepEqual(inBox(v, m, d, right, "face", false), []);
  assert.equal(inBox(v, m, d, right, "edge", false).length, 1);
  // Its normals point at the eye (the page looks down the file's +Z, they point down its -Z).
  assert.ok(facing(v, m, 0));
  const away = readMesh(packed({ ...SCENE, faces: [SCENE.faces[0]!, [6, SCENE.faces[1]![1].map((c) => [c[0], c[1], c[2], [0, 0, 1]] as Corner)]] }));
  assert.ok(!facing(v, away, 1));
  assert.deepEqual(inBox(v, away, drawnOf(away), all, "face", true), [0]);
  assert.deepEqual(inBox(v, away, drawnOf(away), all, "point", true), [0, 1, 2, 3]);
});

test("a selection is ids: it is added to, switched, and loses what the mesh no longer has", () => {
  const m = mesh();
  let s = pick(NOTHING, "point", [10, 11], "replace");
  s = pick(s, "point", [11, 12], "toggle");
  assert.deepEqual(s.points, [10, 12]);
  s = pick(s, "point", [13], "add");
  assert.deepEqual(pointsOf(s, "point", m), [10, 12, 13]);
  assert.equal(words(s, "point"), "3 points selected");
  assert.equal(words(NOTHING, "face"), "No face selected");
  assert.deepEqual(pick(s, "face", [5], "replace"), { points: [], edges: [], faces: [5] });
  assert.deepEqual(pick(NOTHING, "edge", [[11, 10]], "replace").edges, [[10, 11]]);

  assert.deepEqual(pointsOf({ ...NOTHING, faces: [6] }, "face", m), [20, 21, 22]);
  assert.deepEqual(pointsOf({ ...NOTHING, edges: [[10, 11], [11, 12]] }, "edge", m), [10, 11, 12]);
  assert.deepEqual(facesOf({ ...NOTHING, points: [20, 21, 22, 10] }, "point", m), [6]);
  assert.deepEqual(edgesOf({ ...NOTHING, faces: [6] }, "face", m), [[20, 21], [21, 22], [20, 22]]);
  assert.deepEqual(edgesOf({ ...NOTHING, points: [10, 11, 22] }, "point", m), [[10, 11]]);
  assert.equal(everything("edge", m).edges.length, 7);
  assert.deepEqual(middle(m, [10, 12]), [0, 0, 0]);
  assert.equal(middle(m, [99]), null);

  // The triangle is gone (a step undone, say): what named it goes, the rest stays, and an untouched selection is the same object.
  const less = readMesh(packed({ points: SCENE.points.slice(0, 4), faces: [SCENE.faces[0]!] }));
  const was = { points: [10, 20], edges: [[10, 11], [20, 21]] as [number, number][], faces: [5, 6] };
  assert.deepEqual(kept(was, less), { points: [10], edges: [[10, 11]], faces: [5] });
  const same = { points: [10], edges: [], faces: [5] };
  assert.equal(kept(same, less), same);
});

test("a dragged handle gives the move, turn or scale it was dragged by, on the step when one is set", () => {
  const v = view();
  const pivot: V3 = [0, 0, 0];
  const size = handleSize(v, pivot, 80);
  near(Math.hypot(pixel(v, [size, 0, 0])[0] - 200), 80, 0.5);
  const tip = pixel(v, [size * 0.8, 0, 0]);
  assert.equal(hitHandle(v, "move", pivot, size, tip[0], tip[1] + 2, 6), 0);
  assert.equal(hitHandle(v, "move", pivot, size, tip[0], tip[1] + 30, 6), null);
  assert.equal(hitHandle(v, "select", pivot, size, tip[0], tip[1], 6), null);
  assert.equal(hitHandle(v, "scale", pivot, size, 200, 200, 6), "all");
  // The ring about Z is the one seen face on; the other two are seen edge on, as lines through the middle.
  const up = pixel(v, [size * Math.SQRT1_2, size * Math.SQRT1_2, 0]);
  assert.equal(hitHandle(v, "turn", pivot, size, up[0], up[1], 6), 2);

  const none = { move: null, turnDegrees: null, scale: null };
  const [from, to] = [pixel(v, [0.2, 0, 0]), pixel(v, [0.7, 0, 0])];
  const moved = dragged(v, { tool: "move", handle: 0, pivot, size, x: from[0], y: from[1] }, to[0], to[1], none)!;
  near(moved.m[0][3], 0.5, 1e-4);
  // The pointer need not stay on the handle: off it, the move is still along X and nearly as far.
  near(dragged(v, { tool: "move", handle: 0, pivot, size, x: from[0], y: from[1] }, to[0], to[1] + 40, none)!.m[0][3], 0.5, 0.01);
  assert.deepEqual([moved.m[1][3], moved.m[2][3]], [0, 0], "a move along X moves nothing else");
  const stepped = dragged(v, { tool: "move", handle: 0, pivot, size, x: from[0], y: from[1] }, to[0], to[1], { ...none, move: 0.3 })!;
  assert.equal(stepped.m[0][3], 0.6, "the nearest multiple of the step, without the noise of the multiplication");
  assert.equal(stepped.words, "X +0.6");

  // A quarter turn about Z, from the page's right to its top; on the step of 15 degrees it is 90 to the bit.
  const [right, top] = [pixel(v, [1, 0, 0]), pixel(v, [0, 1, 0])];
  const turned = dragged(v, { tool: "turn", handle: 2, pivot: [0, 0, 0], size, x: right[0], y: right[1] }, top[0], top[1], { ...none, turnDegrees: 15 })!;
  assert.equal(turned.words, "Z 90°");
  const [x, y] = through(turned.m, [1, 0, 0]);
  near(x, 0, 1e-12);
  near(y, 1, 1e-12);

  const scaled = dragged(v, { tool: "scale", handle: 1, pivot, size, x: pixel(v, [0, 0.5, 0])[0], y: pixel(v, [0, 0.5, 0])[1] }, pixel(v, [0, 1, 0])[0], pixel(v, [0, 1, 0])[1], none)!;
  near(scaled.m[1][1], 2, 1e-4);
  assert.deepEqual([scaled.m[0][0], scaled.m[2][2]], [1, 1]);
  // Dragged through the middle and out the other side, a scale stops short of turning the mesh inside out.
  const through0 = dragged(v, { tool: "scale", handle: 1, pivot, size, x: pixel(v, [0, 0.5, 0])[0], y: pixel(v, [0, 0.5, 0])[1] }, pixel(v, [0, -1, 0])[0], pixel(v, [0, -1, 0])[1], none)!;
  assert.equal(through0.m[1][1], 0.01);
});

test("a turn and a scale keep their pivot where it is, and numbers snap to their step", () => {
  const pivot: V3 = [2, -1, 3];
  for (const m of [turnAbout(pivot, 0, 1.1), turnAbout(pivot, 1, -0.3), scaleAbout(pivot, [2, 0.5, 3])]) through(m, pivot).forEach((c, k) => near(c, pivot[k]!, 1e-12));
  assert.deepEqual(through(scaleAbout([1, 0, 0], [2, 2, 2]), [2, 1, 0]), [3, 2, 0]);
  assert.deepEqual(through(moveBy([1, 2, 3]), [1, 1, 1]), [2, 3, 4]);
  assert.ok(isIdentity(moveBy([0, 0, 0])) && !isIdentity(moveBy([0, 1e-9, 0])));
  assert.deepEqual([snapped(0.26, 0.25), snapped(0.26, null), snapped(-0.4, 0.25), snapped(7, 0), snapped(0.29, 0.1)], [0.25, 0.26, -0.5, 7, 0.3]);
});

test("a UV is drawn where the client samples it, and a zoom keeps the UV under the pointer", () => {
  const f = fitted(600, 400);
  assert.deepEqual(toPixel(f, [0, 0]), [128, 28]);
  assert.deepEqual(toPixel(f, [1, 1]), [472, 372]);
  assert.deepEqual(toUv(f, 300, 200), [0.5, 0.5]);
  const z = zoomed(f, 214, 114, 2);
  assert.equal(z.scale, f.scale * 2);
  toUv(z, 214, 114).forEach((c, k) => near(c, toUv(f, 214, 114)[k]!, 1e-12));
  assert.equal(zoomed(f, 0, 0, 1e-9).scale, 16, "never smaller than can be seen");
});

test("a UV view that was not placed by hand stays fitted when its size changes, and a placed one stays as put", () => {
  // The sizes of the recorded failure: the view was told 492 by 761, and 492 by 798 once the toolbar had settled.
  const first = resized(null, false, false, 492, 761);
  assert.deepEqual(first, { scale: 436, x: 28, y: 162.5 });
  const settled = resized(first, false, false, 492, 798);
  assert.deepEqual(settled, { scale: 436, x: 28, y: 181 }, "fitted to the size it has now, not to the first one told");
  // Told the same size again, the frame is the same object: nothing is drawn anew.
  assert.equal(resized(settled, false, false, 492, 798), settled);
  // Placed by the wheel or a pan, it is the user's: a new size leaves it.
  const placed = zoomed(settled!, 100, 100, 2);
  assert.equal(resized(placed, true, false, 600, 600), placed);
  // While a press is held the frame stays, placed or not: a drag counts from where it began.
  assert.equal(resized(first, false, true, 492, 798), first);
  // No size yet: nothing to fit to, and a frame there is stays.
  assert.equal(resized(null, false, false, 0, 0), null);
  assert.equal(resized(first, false, false, 0, 761), first);
  // A view with no frame gets one even while something is held or placed.
  assert.deepEqual(resized(null, true, true, 492, 798), { scale: 436, x: 28, y: 181 });
});

test("the faces under a UV and in a UV box are found, and joined corners move together", () => {
  const m = mesh();
  // The square's UVs fill the picture; the triangle's lie over its lower middle, drawn on top.
  assert.equal(faceAtUv(m, [0.5, 0.2]), 1);
  assert.equal(faceAtUv(m, [0.05, 0.9]), 0);
  assert.equal(faceAtUv(m, [1.5, 0.5]), null);
  assert.deepEqual(facesInUvBox(m, [-0.1, -0.1], [1.1, 1.1]), [0, 1]);
  assert.deepEqual(facesInUvBox(m, [0.9, 0.9], [0.1, 0.1]), []);
  assert.deepEqual(cornersOf(m, [6], false), [4, 5, 6]);
  assert.deepEqual(asPairs(m, [4, 6]), [[6, 0], [6, 2]]);
  assert.deepEqual(uvMiddle(m, [4, 5, 6]), [0.5, 0.5]);
  assert.equal(uvMiddle(m, []), null);
  assert.equal(outside(m), null);

  // Two triangles that share an edge: one selected, the shared corners of the other go with it; a corner at the
  // same point with another UV (a seam) does not.
  const pair = readMesh(packed({
    points: [[1, [0, 0, 0]], [2, [1, 0, 0]], [3, [1, 1, 0]], [4, [0, 1, 0]]],
    faces: [[1, [[1, 0, 0, UP], [2, 1, 0, UP], [3, 1, 1, UP]]], [2, [[1, 0, 0, UP], [3, 2, 2, UP], [4, 0, 1, UP]]]],
  }));
  assert.deepEqual(cornersOf(pair, [1], false), [0, 1, 2]);
  assert.deepEqual(cornersOf(pair, [1], true), [0, 1, 2, 3]);
  assert.match(outside(pair) ?? "", /^1 of 6 corners/);
});

test("a UV change keeps its middle where it is, and the buttons ask for what the document takes", () => {
  const c: [number, number] = [0.25, 0.75];
  for (const m of [uvScaleAbout(c, 2, -1), uvTurnAbout(c, 1.2)]) uvThrough(m, c).forEach((x, k) => near(x, c[k]!, 1e-12));
  assert.deepEqual(uvThrough(uvMove(0.5, -0.25), [0.25, 0.5]), [0.75, 0.25]);
  const quarter = uvThrough(uvTurnAbout([0, 0], Math.PI / 2), [1, 0]);
  near(quarter[0], 0, 1e-12);
  near(quarter[1], 1, 1e-12);

  const m = mesh();
  const faces = { ...NOTHING, faces: [6] };
  const flipped = uvAsked(faces, "face", m, "flipU", [], false);
  assert.ok("op" in flipped && flipped.op.op === "uv");
  if ("op" in flipped && flipped.op.op === "uv") {
    assert.deepEqual(flipped.op.corners, [[6, 0], [6, 1], [6, 2]]);
    assert.deepEqual(uvThrough(flipped.op.m, [0, 0]), [1, 0]);
  }
  assert.deepEqual(uvAsked(NOTHING, "face", m, "move", ["0.1", ""], true), { why: "Select the faces whose UVs to change first." });
  assert.deepEqual(uvAsked(faces, "face", m, "move", ["", ""], true), { why: "A move by 0 changes nothing." });
  assert.deepEqual(uvAsked(faces, "face", m, "scale", ["0", "1"], true), { why: "A scale by 0 would put every UV on one line." });
  assert.deepEqual(uvAsked(faces, "face", m, "turn", ["x"], true), { why: "The angle is no number." });
});

test("the shape buttons ask for what the document takes, or say what they need", () => {
  const m = mesh();
  const square = { ...NOTHING, faces: [5] };
  const lifted = extrude(square, "face", m, "0,5");
  assert.ok("op" in lifted && lifted.op.op === "extrude");
  if ("op" in lifted && lifted.op.op === "extrude") assert.deepEqual(lifted.op.by, [0, 0, -0.5], "the way its normals look, by the distance typed with a comma");
  assert.deepEqual(extrude(NOTHING, "face", m, "1"), { why: "Select the faces to extrude first." });
  assert.deepEqual(cut({ ...NOTHING, edges: [[10, 11]] }, "edge", m, ""), { op: { op: "cut", edges: [[10, 11]], at: 0.5 } });
  assert.match((cut({ ...NOTHING, edges: [[10, 11]] }, "edge", m, "1") as { why: string }).why, /above 0 and below 1/);
  assert.deepEqual(weld({ ...NOTHING, points: [10] }, "point", m, true), { why: "Select two points or more first." });
  assert.deepEqual(faceOp(square, "face", m, "flat"), { op: { op: "normals", faces: [5], smooth: false } });
  // Points selected: the faces whose every point is selected are the ones a face tool takes.
  assert.deepEqual(faceOp({ ...NOTHING, points: [20, 21, 22] }, "point", m, "delete"), { op: { op: "delete", faces: [6] } });
  const turned = typedTransform(square, "face", m, "turn", ["90"], 2);
  assert.ok("op" in turned && turned.op.op === "transform" && turned.op.points.length === 4 && turned.op.how === "turn");
  assert.deepEqual(typedTransform(square, "face", m, "scale", ["1", "-1", "1"], 0), { why: "A scale is above 0: a mesh is not mirrored or made flat here." });
  assert.deepEqual(typedTransform(square, "face", m, "move", ["", "", ""], 0), { why: "A move by 0 changes nothing." });
  assert.equal(budget(65_536, 10).over, false);
  assert.equal(budget(65_537, 10).over, true);
  assert.match(budget(1200, 800).words, /^1,200 of 65,536 vertices, 800 of 200,000 triangles/);
});

test("a character mesh's points say what they follow, and a weights edit adds up to 1 or says why not", () => {
  const body = readMesh(packed({
    points: [[0, [0, 0, 0]], [1, [1, 0, 0]], [2, [0, 1, 0]]],
    skin: [[[0, 1, 0], [0.75, 0.25, 0]], [[1, 0, 0], [1, 0, 0]], [[0, 1, 0], [0.75, 0.25, 0]]],
    faces: [[0, [[0, 0, 0, UP], [1, 1, 0, UP], [2, 0, 1, UP]]]],
    bones: 2,
  }));
  assert.deepEqual(skinOf(body, [0, 2]), { bones: [0, 1, 0], weights: [0.75, 0.25, 0], same: true, points: 2 });
  assert.equal(skinOf(body, [0, 1])?.same, false);
  assert.equal(skinOf(body, []), null);
  assert.equal(skinOf(mesh(), [10]), null, "an item mesh has no bones");
  assert.deepEqual([...heatOf(body, 1)], [0.25, 1, 0.25]);
  assert.deepEqual(bonesUsed(body), [{ bone: 0, points: 2 }, { bone: 1, points: 3 }]);
  // The bone shown as colours stays on offer when no point follows it any more: the list never says "no bone" then.
  const used = [{ bone: 0, points: 2 }, { bone: 4, points: 3 }];
  assert.deepEqual(bonesOffered(used, 2), [{ bone: 0, points: 2 }, { bone: 2, points: 0 }, { bone: 4, points: 3 }]);
  assert.equal(bonesOffered(used, 4), used);
  assert.equal(bonesOffered(used, null), used);
  assert.deepEqual(heatColour(0), [0.09, 0.13, 0.36]);
  assert.deepEqual(heatColour(7), [0.9, 0.2, 0.15]);
  heatColour(0.625).forEach((c, k) => near(c, [0.6, 0.8, 0.25][k]!, 1e-9));

  const chosen = { ...NOTHING, points: [0, 1] };
  assert.deepEqual(weightsAsked(chosen, "point", body, ["1", "0", ""], ["0.5", "0.5", ""], false), { op: { op: "weights", points: [0, 1], bones: [1, 0, 0], weights: [0.5, 0.5, 0] } });
  // A bone that is given no weight is not followed, whatever number stands there.
  assert.deepEqual(weightsAsked(chosen, "point", body, ["1", "9", "9"], ["1", "", ""], false), { op: { op: "weights", points: [0, 1], bones: [1, 0, 0], weights: [1, 0, 0] } });
  assert.match((weightsAsked(chosen, "point", body, ["0", "1", ""], ["0.5", "0.25", ""], false) as { why: string }).why, /^The three weights add up to 0\.75/);
  const evened = weightsAsked(chosen, "point", body, ["0", "1", ""], ["3", "1", ""], true);
  assert.ok("op" in evened && evened.op.op === "weights");
  if ("op" in evened && evened.op.op === "weights") assert.deepEqual(evened.op.weights, [0.75, 0.25, 0]);
  assert.deepEqual(weightsAsked(chosen, "point", body, ["2", "", ""], ["1", "", ""], false), { why: "Bone 2 is not in this mesh: it has 2 bones, numbered from 0." });
  assert.deepEqual(weightsAsked(chosen, "point", body, ["0", "", ""], ["", "", ""], false), { why: "Give at least one bone a weight above 0." });
  assert.deepEqual(weightsAsked(NOTHING, "point", body, ["0"], ["1"], false), { why: "Select the points to weight first." });
  assert.deepEqual(weightsAsked({ ...NOTHING, points: [10] }, "point", mesh(), ["0"], ["1"], false), { why: "Only a character mesh has bones and weights." });
});

test("the place on the mesh under a pixel names its UV, between its face's corners", () => {
  const [m, v] = [mesh(), view()];
  const d = drawnOf(m);
  // The square's corners run (0,0), (1,0), (1,1), (0,1): three quarters across and a quarter down.
  const [x, y] = pixel(v, [0.5, -0.5, 0]);
  const hit = uvAt(v, m, d, x, y)!;
  assert.equal(hit.face, 0);
  near(hit.uv[0], 0.75, 1e-4);
  near(hit.uv[1], 0.25, 1e-4);
  // In its second triangle too (the fan's other half).
  const [x2, y2] = pixel(v, [-0.5, 0.75, 0]);
  const other = uvAt(v, m, d, x2, y2)!;
  near(other.uv[0], 0.25, 1e-4);
  near(other.uv[1], 0.875, 1e-4);
  assert.equal(uvAt(v, m, d, 2, 2), null);
});

test("a selection grows by a ring, shrinks by one and takes the whole of each piece it touches", () => {
  const m = mesh();
  const points = (ids: number[]) => ({ ...NOTHING, points: ids });
  // Points: the other points of every face a selected point is on.
  assert.deepEqual(grown(points([10]), "point", m).points, [10, 11, 12, 13]);
  // Edges: every edge that has an end on the selection. The square's far edge, 12 to 13, has none.
  assert.deepEqual(grown({ ...NOTHING, edges: [[10, 11]] }, "edge", m).edges, [[10, 11], [11, 12], [10, 13]]);
  // Faces: the triangle shares no point with the square, so the square alone stays alone.
  assert.deepEqual(grown({ ...NOTHING, faces: [5] }, "face", m).faces, [5]);
  // Less: a point on a face with a point that is not selected goes; the whole square stays.
  assert.deepEqual(shrunk(points([10, 11, 12, 13, 20]), "point", m).points, [10, 11, 12, 13]);
  assert.deepEqual(shrunk({ ...NOTHING, edges: [[10, 11], [11, 12]] }, "edge", m).edges, []);
  assert.deepEqual(shrunk({ ...NOTHING, faces: [5, 6] }, "face", m).faces, [5, 6]);
  assert.deepEqual(shrunk(points([10, 999]), "point", m).points, []);
  // Linked: the piece, and no more than the piece.
  assert.deepEqual(linked(points([20]), "point", m).points, [20, 21, 22]);
  assert.deepEqual(linked({ ...NOTHING, edges: [[10, 11]] }, "edge", m).edges.length, 4);
  assert.deepEqual(linked({ ...NOTHING, faces: [6] }, "face", m).faces, [6]);
  assert.deepEqual(linked(NOTHING, "face", m), NOTHING);
});

test("the box around what is selected, or around the whole mesh, and a typed turn or scale about the origin", () => {
  const m = mesh();
  assert.deepEqual(bounds(m, []), { min: [-1, -1, 0], max: [1, 1, 1] });
  assert.deepEqual(bounds(m, [20, 21, 22]), { min: [-0.5, -0.5, 1], max: [0.5, 0.5, 1] });
  // An id the mesh does not have counts for nothing; only such ids is no box.
  assert.deepEqual(bounds(m, [20, 999]), { min: [-0.5, -0.5, 1], max: [-0.5, -0.5, 1] });
  assert.equal(bounds(m, [999]), null);
  assert.equal(sizeWords(m, [20, 21, 22]), "What is selected is 1 wide (X), 1 high (Y) and 0 deep (Z).");
  assert.equal(sizeWords(m, []), "The whole mesh is 2 wide (X), 2 high (Y) and 1 deep (Z).");
  // The triangle is a unit behind the origin: scaled about its own middle and about the origin are two matrices.
  const triangle = { ...NOTHING, faces: [6] };
  const own = typedTransform(triangle, "face", m, "scale", ["2", "2", "2"], 0);
  const origin = typedTransform(triangle, "face", m, "scale", ["2", "2", "2"], 0, true);
  assert.ok("op" in own && own.op.op === "transform" && "op" in origin && origin.op.op === "transform");
  assert.notDeepEqual(own.op.m, origin.op.m);
  // About the origin nothing is added: every number of the matrix that is not a scale is 0.
  assert.deepEqual(origin.op.m, [[2, 0, 0, 0], [0, 2, 0, 0], [0, 0, 2, 0]]);
  // A move does not ask where it is about.
  assert.deepEqual(typedTransform(triangle, "face", m, "move", ["1", "", ""], 0, true), typedTransform(triangle, "face", m, "move", ["1", "", ""], 0));
});

test("a UV island ends where the picture is cut, and one point or face is said in the file's numbers", () => {
  // A square (face 1), a triangle on its right edge with the same UVs there (face 2), and a triangle on its top
  // edge whose UVs are elsewhere in the picture (face 3): joined in the mesh, cut in the picture.
  const m = readMesh(packed({
    points: [[1, [0, 0, 0]], [2, [1, 0, 0]], [3, [1, 1, 0]], [4, [0, 1, 0]], [5, [2, 0.5, 0]], [6, [0.5, 2, 0]]],
    faces: [
      [1, [[1, 0, 0, UP], [2, 0.5, 0, UP], [3, 0.5, 0.5, UP], [4, 0, 0.5, UP]]],
      [2, [[2, 0.5, 0, UP], [5, 1, 0.25, UP], [3, 0.5, 0.5, UP]]],
      [3, [[4, 0.75, 0.75, UP], [3, 1, 0.75, UP], [6, 0.875, 1, UP]]],
    ],
  }));
  const faces = (ids: number[]) => ({ ...NOTHING, faces: ids });
  assert.deepEqual(linked(faces([1]), "face", m).faces, [1, 2, 3]);
  assert.deepEqual(islands(faces([1]), "face", m).faces, [1, 2]);
  assert.deepEqual(islands(faces([2]), "face", m).faces, [1, 2]);
  assert.deepEqual(islands(faces([3]), "face", m).faces, [3]);
  assert.deepEqual(islands(faces([2, 3]), "face", m).faces, [1, 2, 3]);
  assert.deepEqual(islands(NOTHING, "face", m), NOTHING);
  assert.equal(oneWords({ ...NOTHING, points: [5] }, "point", m), "The point is at X 2, Y 0.5, Z 0.");
  assert.equal(oneWords(faces([2]), "face", m), "The face has 3 corners, at the UVs (0.5, 0), (1, 0.25), (0.5, 0.5).");
  assert.equal(oneWords(faces([1, 2]), "face", m), null);
  assert.equal(oneWords({ ...NOTHING, points: [999] }, "point", m), null);
});

test("More takes one ring and no further, whatever order the faces are in; Linked takes a long strip at once", () => {
  // A strip of four squares in a row, its faces in the order the strip runs: points 0..4 below, 10..14 above.
  const strip = (n: number): Made => ({
    points: Array.from({ length: n + 1 }, (_, i): [number, V3][] => [[i, [i, 0, 0]], [100 + i, [i, 1, 0]]]).flat(),
    faces: Array.from({ length: n }, (_, i): [number, Corner[]] => [i + 1, [[i, 0, 0, UP], [i + 1, 0, 0, UP], [101 + i, 0, 0, UP], [100 + i, 0, 0, UP]]]),
  });
  const m = readMesh(packed(strip(4)));
  assert.deepEqual(grown({ ...NOTHING, points: [0] }, "point", m).points, [0, 1, 100, 101]);
  assert.deepEqual(grown({ ...NOTHING, points: [4] }, "point", m).points, [3, 4, 103, 104]);
  assert.deepEqual(grown({ ...NOTHING, faces: [1] }, "face", m).faces, [1, 2]);
  assert.equal(linked({ ...NOTHING, points: [0] }, "point", m).points.length, 10);
  const long = readMesh(packed(strip(3000)));
  const t0 = Date.now();
  assert.equal(linked({ ...NOTHING, faces: [3000] }, "face", long).faces.length, 3000);
  assert.ok(Date.now() - t0 < 2000, "a long strip is not walked once a ring");
});

test("one UV corner is taken hold of, named, and moved alone or with the corners joined to it", () => {
  // Two triangles that share an edge. Point 1 is a corner of both at one UV; point 3 is a corner of both with two
  // UVs (the picture is cut there already).
  const m = readMesh(packed({
    points: [[1, [0, 0, 0]], [2, [1, 0, 0]], [3, [1, 1, 0]], [4, [0, 1, 0]]],
    faces: [[1, [[1, 0, 0, UP], [2, 1, 0, UP], [3, 1, 1, UP]]], [2, [[1, 0, 0, UP], [3, 0.5, 0.5, UP], [4, 0, 1, UP]]]],
  }));
  // A corner as the document names it, and back; one that is gone is none.
  assert.deepEqual(cornerPair(m, 4), [2, 1]);
  assert.equal(cornerIndex(m, [2, 1]), 4);
  assert.equal(cornerIndex(m, [2, 3]), null);
  assert.equal(cornerIndex(m, [9, 0]), null);
  assert.equal(cornerPair(m, 6), null);
  // Under the pointer: the nearest corner of the selected faces within reach; of two at one UV, the face on top.
  assert.equal(cornerAtUv(m, [0], [0.98, 0.03], 0.05), 1);
  assert.equal(cornerAtUv(m, [0], [0.5, 0.5], 0.05), null);
  assert.equal(cornerAtUv(m, [0, 1], [0.5, 0.52], 0.05), 4);
  assert.equal(cornerAtUv(m, [0, 1], [0.01, 0], 0.05), 3);
  assert.equal(cornerAtUv(m, [0], [0.01, 0], 0.05), 0);
  // Joined: the corner of the other face at the same point and UV goes with it. Cut already, or not kept joined:
  // it moves alone.
  assert.deepEqual(matesOf(m, 0), [3]);
  assert.deepEqual(matesOf(m, 2), []);
  assert.deepEqual(withMates(m, 3, true), [0, 3]);
  assert.deepEqual(withMates(m, 3, false), [3]);
  assert.deepEqual(withMates(m, 2, true), [2]);

  // Set by numbers: exactly the UV typed, an empty box keeping its number to the bit.
  assert.deepEqual(uvThrough(uvSet(0.25, null), [0.7, 0.3]), [0.25, 0.3]);
  assert.deepEqual(uvSet(null, 0.5), [[1, 0, 0], [0, 0, 0.5]]);
  const alone = uvCornerAsked(m, [2, 0], ["0.25", ""], false);
  assert.deepEqual(alone, { op: { op: "uv", corners: [[2, 0]], m: [[0, 0, 0.25], [0, 1, 0]] } });
  const joined = uvCornerAsked(m, [2, 0], ["0.25", "0,125"], true);
  assert.deepEqual(joined, { op: { op: "uv", corners: [[1, 0], [2, 0]], m: [[0, 0, 0.25], [0, 0, 0.125]] } });
  // What cannot be asked says why.
  assert.deepEqual(uvCornerAsked(m, [2, 0], ["", ""], true), { why: "Type the U or the V the corner shall have." });
  assert.deepEqual(uvCornerAsked(m, [2, 1], ["0.5", "0.5"], true), { why: "The corner has that UV already." });
  assert.deepEqual(uvCornerAsked(m, [2, 1], ["half", ""], true), { why: "A box holds what is no number." });
  assert.deepEqual(uvCornerAsked(m, [7, 0], ["0", "0"], true), { why: "That corner is no longer in the model: click it again." });
});

test("weights that do not add up to 1 are counted, and the button asks to scale them or says why it cannot", () => {
  const made = (skin: [V3, V3][]): SourceMesh => readMesh(packed({
    points: [[1, [0, 0, 0]], [2, [1, 0, 0]], [3, [0, 1, 0]]],
    skin,
    faces: [[1, [[1, 0, 0, UP], [2, 1, 0, UP], [3, 0, 1, UP]]]],
    bones: 2,
  }));
  const all = { ...NOTHING, points: [1, 2, 3] };
  // One point adds up to 0.8, one to 4, one to 1.
  const uneven = made([[[0, 1, 0], [0.4, 0.2, 0.2]], [[1, 0, 1], [2, 1, 1]], [[1, 0, 0], [0.5, 0.5, 0]]]);
  const seen = sumsOf(uneven, [1, 2, 3])!;
  assert.deepEqual([seen.points, seen.off, seen.none, seen.bad], [3, 2, 0, 0]);
  near(seen.least, 0.8, 1e-6);
  assert.equal(seen.most, 4);
  assert.equal(sumsWords(seen), "2 of the selected points add up to something else (0.8 to 4).");
  // Only the two that are off are asked for: the third keeps its weights as they are.
  assert.deepEqual(normalizeAsked(all, "point", uneven), { op: { op: "normalize", points: [1, 2] } });
  assert.equal(sumsWords(sumsOf(uneven, [1])!), "1 of the selected points adds up to something else (0.8).");
  // Already 1: nothing is asked, and it is said.
  assert.deepEqual(normalizeAsked({ ...NOTHING, points: [3] }, "point", uneven), { why: "The weights of 1 selected point add up to 1 already." });
  // A point that follows no bone has no ratio to keep: nothing is asked for any of them.
  const empty = made([[[0, 1, 0], [0.4, 0.2, 0.2]], [[0, 0, 0], [0, 0, 0]], [[1, 0, 0], [0.5, 0.5, 0]]]);
  const why = normalizeAsked(all, "point", empty);
  assert.ok("why" in why && /^1 point follows no bone at all/.test(why.why), JSON.stringify(why));
  const bent = made([[[0, 1, 0], [1.5, -0.5, 0]], [[0, 0, 0], [1, 0, 0]], [[1, 0, 0], [0.5, 0.5, 0]]]);
  assert.match(sumsWords(sumsOf(bent, [1, 2, 3])!), /^1 point has a weight that is no number from 0 up/);
  // Nothing selected, and a mesh without bones.
  assert.deepEqual(normalizeAsked(NOTHING, "point", uneven), { why: "Select the points whose weights to make add up to 1 first." });
  assert.deepEqual(normalizeAsked(all, "point", mesh()), { why: "Only a character mesh has bones and weights." });
  assert.equal(sumsOf(mesh(), [10]), null);
});
