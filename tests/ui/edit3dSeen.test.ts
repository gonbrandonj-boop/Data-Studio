// What the editing view reads of an edit that is only looked at and of a check of the mesh
// (src/features/legacy/edit3d/seen.ts), where a click of the knife lands (knife.ts), and how the tools are wired into
// the editing view.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import * as THREE from "three";
import { AT_END, knifePlace, knifeWords, pathPlaces, placeAt, placeWords } from "../../src/features/legacy/edit3d/knife.ts";
import type { View } from "../../src/features/legacy/edit3d/pick.ts";
import { findingPicks, findingShown, newEdges, readLooked, reportWords, type Finding, type Report } from "../../src/features/legacy/edit3d/seen.ts";
import { startRadius } from "../../src/features/legacy/edit3d/tools.ts";
import { drawnOf, readMesh, type SourceMesh } from "../../src/features/legacy/edit3d/wire.ts";

type V3 = [number, number, number];
type Points = [id: number, at: V3][];
type Faces = [id: number, points: number[]][];

/** A mesh as edit/wire.rs packs it, behind the revision and the ids number a mesh is sent with. */
function packed(points: Points, faces: Faces, revision = 1, ids = 1): ArrayBuffer {
  // A corner names its point by the point's id.
  const corners = faces.flatMap((f) => f[1]);
  const v = new DataView(new ArrayBuffer(44 + points.length * 16 + faces.length * 12 + corners.length * 24));
  let at = 0;
  const u = (n: number) => (v.setUint32(at, n, true), (at += 4));
  const f = (n: number) => (v.setFloat32(at, n, true), (at += 4));
  [revision, 0, ids, 0, 1, 0, points.length, faces.length, corners.length, 0, 0].forEach(u);
  for (const [id, p] of points) (u(id), p.forEach(f));
  let first = 0;
  for (const [id, own] of faces) ([id, first, own.length].forEach(u), (first += own.length));
  corners.forEach((p) => (u(p), [0, 0, 0, 0, -1].forEach(f)));
  return v.buffer;
}
const made = (points: Points, faces: Faces) => readMesh(packed(points, faces));

/** A square of four points (1 to 4) and one face (7), two units wide, about the origin. */
const SQUARE: Points = [[1, [-1, -1, 0]], [2, [1, -1, 0]], [3, [1, 1, 0]], [4, [-1, 1, 0]]];
const square = () => made(SQUARE, [[7, [1, 2, 3, 4]]]);

/** What the studio answers of an edit that is only looked at: the length of the text, the text, the mesh. */
function answered(said: unknown, mesh: ArrayBuffer, lie = 0): ArrayBuffer {
  const text = new TextEncoder().encode(typeof said === "string" ? said : JSON.stringify(said));
  const body = new Uint8Array(mesh, 16);
  const out = new Uint8Array(4 + text.length + body.length);
  new DataView(out.buffer).setUint32(0, text.length + lie, true);
  out.set(text, 4);
  out.set(body, 4 + text.length);
  return out.buffer;
}

function view(from: V3 = [0, 0, 10], to: V3 = [0, 0, 0]): View {
  const camera = new THREE.PerspectiveCamera(30, 1, 0.1, 100);
  camera.position.set(...from);
  camera.lookAt(...to);
  camera.updateMatrixWorld();
  camera.updateProjectionMatrix();
  const mvp = new THREE.Matrix4().multiplyMatrices(camera.projectionMatrix, camera.matrixWorldInverse).multiply(new THREE.Matrix4().makeScale(1, 1, -1));
  return { mvp: mvp.elements, inv: mvp.clone().invert().elements, width: 400, height: 400 };
}
/** The pixel a place of the file is drawn at. */
function pixel(v: View, p: V3): [number, number] {
  const m = v.mvp;
  const w = m[3]! * p[0] + m[7]! * p[1] + m[11]! * p[2] + m[15]!;
  const x = (m[0]! * p[0] + m[4]! * p[1] + m[8]! * p[2] + m[12]!) / w;
  const y = (m[1]! * p[0] + m[5]! * p[1] + m[9]! * p[2] + m[13]!) / w;
  return [(x + 1) * 0.5 * v.width, (1 - y) * 0.5 * v.height];
}

test("an edit that is only looked at is read as what is said of it and the mesh it would leave", () => {
  const after = packed([...SQUARE, [9, [0, 0, 0]]], [[8, [1, 2, 9]], [10, [2, 3, 9]]], 99, 99);
  const got = readLooked(answered({ points: [9], faces: [8, 10], notes: ["a note"], review: ["Faces: 1 before, 2 now"] }, after), 5, 3);
  assert.deepEqual(got.said, { points: [9], faces: [8, 10], notes: ["a note"], review: ["Faces: 1 before, 2 now"] });
  // The mesh is of the revision and the ids number it was asked under, whatever was packed.
  assert.deepEqual([got.mesh.revision, got.mesh.ids, got.mesh.pointIds.length, Array.from(got.mesh.faceIds)], [5, 3, 5, [8, 10]]);
  assert.deepEqual(Array.from(got.mesh.positions.slice(12, 15)), [0, 0, 0]);
  // What is not a list of whole ids or of lines is left out, not shown as it came.
  const odd = readLooked(answered({ points: [1, -2, 1.5, "3"], faces: "no", notes: [1, "kept"], review: null }, after), 1, 1);
  assert.deepEqual(odd.said, { points: [1], faces: [], notes: ["kept"], review: [] });
});

test("an answer that is cut off or is no text is said so, and nothing is read of it", () => {
  const after = packed(SQUARE, [[7, [1, 2, 3, 4]]]);
  assert.throws(() => readLooked(new ArrayBuffer(3), 1, 1), /cut off/);
  assert.throws(() => readLooked(answered({ points: [] }, after, 100_000), 1, 1), /cut off/);
  assert.throws(() => readLooked(answered("{ not json", after), 1, 1), /does not read/);
  // The text is whole and the mesh behind it is short of its counts.
  const whole = new Uint8Array(answered({ points: [], faces: [], notes: [], review: [] }, after));
  assert.throws(() => readLooked(whole.slice(0, whole.length - 8).buffer, 1, 1), /The model's mesh was not understood/);
});

test("what an edit would add or move is drawn, and what stays as it is is not", () => {
  const before = square();
  assert.equal(newEdges(before, before).length, 0, "the same mesh has nothing new");
  // The square cut across: one new edge, between two points that were there.
  const cut = made(SQUARE, [[8, [1, 2, 3]], [9, [1, 3, 4]]]);
  assert.deepEqual(Array.from(newEdges(before, cut)), [1, 1, 0, -1, -1, 0]);
  // A point moved: both edges at it are drawn where they would be, once each, and the other two are not.
  const moved = made(SQUARE.map(([id, at]) => [id, id === 3 ? [2, 2, 0] : at]), [[7, [1, 2, 3, 4]]]);
  const lines = Array.from(newEdges(before, moved));
  assert.equal(lines.length, 12);
  assert.deepEqual([lines.slice(0, 6), lines.slice(6)], [[1, -1, 0, 2, 2, 0], [2, 2, 0, -1, 1, 0]]);
  // A point with a new id in the place of an old one is new: its edges are drawn.
  const renamed = made(SQUARE.map(([id, at]) => [id === 3 ? 30 : id, at]), [[7, [1, 2, 30, 4]]]);
  assert.equal(newEdges(before, renamed).length, 12);
});

const finding = (over: Partial<Finding>): Finding => ({ kind: "openEdges", level: "note", count: 0, points: [], faces: [], edges: [], borders: null, extra: null, words: "", ...over });

test("a finding selects what it is about: its edges, else its faces, else its points, and only what is still there", () => {
  const m = square();
  assert.deepEqual(findingPicks(finding({ edges: [[2, 1], [3, 4], [4, 99]], faces: [7], points: [1] }), m), { mode: "edge", selection: { points: [], faces: [], edges: [[1, 2], [3, 4]] } });
  assert.deepEqual(findingPicks(finding({ kind: "noArea", faces: [7, 70], points: [1] }), m), { mode: "face", selection: { points: [], edges: [], faces: [7] } });
  assert.deepEqual(findingPicks(finding({ kind: "unusedPoints", points: [4, 44] }), m), { mode: "point", selection: { edges: [], faces: [], points: [4] } });
  // A count over the limit is about the mesh as a whole, and so is a finding whose things are all gone.
  assert.equal(findingPicks(finding({ kind: "tooManyTriangles", level: "stop", count: 200_001 }), m), null);
  assert.equal(findingPicks(finding({ faces: [70] }), m), null);
});

test("a finding that names fewer than it counts says how many selecting shows", () => {
  assert.equal(findingShown(finding({ count: 2, edges: [[1, 2], [3, 4]] })), null);
  assert.equal(findingShown(finding({ count: 12_345, points: Array.from({ length: 1000 }, (_, i) => i) })), "Selecting shows the first 1,000 of 12,345.");
  assert.equal(findingShown(finding({ kind: "tooManyVertices", count: 70_000 })), null, "nothing to select, nothing to say of it");
});

test("the check is said in one line: what stops the file first, then the notes, then that nothing was found", () => {
  const report = (findings: Finding[]): Report => ({ points: 4, faces: 1, triangles: { count: 2, most: 200_000 }, vertices: { count: 4, most: 65_536 }, findings });
  const stop = finding({ kind: "noSkin", level: "stop" });
  assert.deepEqual(reportWords(report([])), { words: "Nothing found: every edge has two faces, every face looks one way, and the file takes it.", stops: false });
  assert.deepEqual(reportWords(report([finding({})])), { words: "Nothing stops the game's file. 1 note worth a look.", stops: false });
  assert.deepEqual(reportWords(report([finding({}), finding({ kind: "uvSeams" })])), { words: "Nothing stops the game's file. 2 notes worth a look.", stops: false });
  assert.deepEqual(reportWords(report([stop])), { words: "1 thing stops the game's file from being written.", stops: true });
  assert.deepEqual(reportWords(report([stop, finding({})])), { words: "1 thing stops the game's file from being written, and there is 1 note.", stops: true });
  assert.deepEqual(reportWords(report([stop, { ...stop, kind: "brokenFaces" }, finding({}), finding({ kind: "uvSeams" })])), { words: "2 things stop the game's file from being written, and there are 2 notes.", stops: true });
});

test("a click of the knife is the point under it, else the spot on the edge under it, as far along as it is drawn", () => {
  const m = square(), d = drawnOf(m), v = view();
  const at = (p: V3, middle = false) => knifePlace(v, m, d, ...pixel(v, p), 9, false, middle);
  assert.deepEqual(at([1, 1, 0]), { on: "point", point: 3 });
  assert.equal(at([0, 0, 0]), null, "the middle of a face is no place of a cut");
  assert.equal(at([3, 3, 0]), null, "nor is a place off the mesh");
  // A quarter of the way along the edge from point 1 to point 2, whichever end the mesh draws it from.
  const quarter = at([-0.5, -1, 0]);
  assert.ok(quarter && quarter.on === "edge");
  const fromOne = quarter.edge[0] === 1 ? quarter.t : 1 - quarter.t;
  assert.deepEqual([[...quarter.edge].sort(), Math.abs(fromOne - 0.25) < 0.005], [[1, 2], true]);
  // With Ctrl the spot is the middle of the edge, wherever on it the click was.
  const mid = at([-0.5, -1, 0], true);
  assert.ok(mid && mid.on === "edge" && mid.t === 0.5);
  // Seen from the side the square is foreshortened: the spot is where it is on the edge, not where it is on the screen.
  const side = view([8, 0, 6]);
  const far = knifePlace(side, m, d, ...pixel(side, [0.6, -1, 0]), 9, false);
  assert.ok(far && far.on === "edge");
  assert.ok(Math.abs((far.edge[0] === 1 ? far.t : 1 - far.t) - 0.8) < 0.01, `${far.t}`);
});

test("a click of the knife right beside the end of an edge is the point at that end", () => {
  // A long edge, so that a spot within the end's share of it is still farther from the point than the reach.
  const m = made([[1, [-4, -1, 0]], [2, [4, -1, 0]], [3, [4, 1, 0]], [4, [-4, 1, 0]]], [[7, [1, 2, 3, 4]]]), d = drawnOf(m), v = view([0, 0, 24]);
  const at = (x: number) => knifePlace(v, m, d, ...pixel(v, [x, -1, 0]), 3, false);
  const shares = (x: number) => (x + 4) / 8;
  assert.ok(shares(-3.9) < AT_END && shares(3.9) > 1 - AT_END);
  const [low, high] = [at(-3.9), at(3.9)];
  assert.ok(low && low.on === "point" && high && high.on === "point" && low.point !== high.point);
  assert.deepEqual([low.point, high.point].sort(), [1, 2]);
  const inside = at(-3.5);
  assert.ok(inside && inside.on === "edge", "past the end's share it is a spot on the edge");
});

test("the places of a cut are drawn where they lie in the mesh as it is, or not at all when one is gone", () => {
  const m = square();
  assert.deepEqual(placeAt(m, { on: "point", point: 3 }), [1, 1, 0]);
  assert.deepEqual(placeAt(m, { on: "edge", edge: [1, 2], t: 0.25 }), [-0.5, -1, 0]);
  assert.deepEqual(placeAt(m, { on: "edge", edge: [2, 1], t: 0.25 }), [0.5, -1, 0]);
  assert.equal(placeAt(m, { on: "point", point: 30 }), null);
  assert.equal(placeAt(m, { on: "edge", edge: [1, 30], t: 0.5 }), null);
  assert.deepEqual(Array.from(pathPlaces(m, [{ on: "point", point: 1 }, { on: "edge", edge: [3, 4], t: 0.5 }])!), [-1, -1, 0, 0, 1, 0]);
  assert.equal(pathPlaces(m, [{ on: "point", point: 1 }, { on: "point", point: 30 }]), null);
  assert.equal(pathPlaces(m, [])!.length, 0);
});

test("the cut being drawn says what it has and what is asked next", () => {
  assert.equal(placeWords({ on: "point", point: 12 }), "point 12");
  assert.equal(placeWords({ on: "edge", edge: [3, 4], t: 0.251 }), "25% along the edge 3-4");
  assert.equal(knifeWords([]), "Click a point or an edge where the cut begins.");
  assert.equal(knifeWords([{ on: "point", point: 1 }]), "The cut begins at point 1. Click the next place, across one face.");
  assert.equal(knifeWords([{ on: "point", point: 1 }, { on: "edge", edge: [3, 4], t: 0.5 }]), "2 places, the last at 50% along the edge 3-4. Enter cuts, Backspace takes the last place back, Esc drops the cut.");
});

test("a soft move starts with a radius of a quarter of the mesh from corner to corner", () => {
  assert.equal(startRadius(square()), "0.707");
  assert.equal(startRadius(made([[1, [0, 0, 0]], [2, [300, 400, 0]], [3, [0, 400, 0]]], [[7, [1, 2, 3]]])), "125");
  assert.equal(startRadius(made([[1, [2, 2, 2]]], [])), "1", "a mesh of no size has no quarter");
});

test("a tool that is taken up is shown before it is made, and one press makes or drops it", () => {
  const hook = readFileSync("src/features/legacy/edit3d/useMeshTools.ts", "utf8");
  // What is shown is asked of the studio after a rest, and an answer to what is no longer shown is dropped.
  assert.match(hook, /const timer = setTimeout\(\(\) => \{[\s\S]*?\.seen\(mesh\.ids, shown\.op\)[\s\S]*?if \(gone\) return;[\s\S]*?\}, LOOK_AFTER_MS\);\s+return \(\) => \{\s+gone = true;\s+clearTimeout\(timer\);/);
  // What cannot be asked is said and not sent.
  assert.match(hook, /if \("why" in shown\) return setLooked\(\{ \.\.\.NOT_LOOKED, why: shown\.why \}\);/);
  // Applying makes one step through the editing view's own `make`; a tool is then put down, the knife starts anew.
  assert.match(hook, /void make\(asked\.op, then\)\.then\(\(ok\) => \{\s+if \(!ok\) return;[\s\S]*?if \(taken === "knife"\) setPath\(\[\]\);\s+else setTaken\(null\);/);
  assert.equal(hook.match(/\bmake\(/g)!.length, 1, "nothing else here makes a step");
  // Escape drops one thing at a time; another step or an undo drops the cut being drawn.
  assert.match(hook, /if \(taken === "knife" && path\.length\) return \(setPath\(\[\]\), true\);\s+if \(taken\) return \(setTaken\(null\), true\);\s+return false;/);
  assert.match(hook, /useEffect\(\(\) => setPath\(\[\]\), \[mesh\]\);/);
  // A drag is followed only while soft editing is on.
  assert.match(hook, /if \(softOn\.current \|\| !step\) setDrag\(step\);/);

  const editor = readFileSync("src/features/legacy/edit3d/MeshEditor.tsx", "utf8");
  // The same edit is looked at and made: through the scene when the mesh is a scene's, else the model document.
  assert.match(editor, /seen: \(ids, op\) => \(from\.current \? from\.current\.editSeen\(ids, op\) : meshDocApi\.editSeen\(view\.docId, ids, op\)\)/);
  assert.match(editor, /check: \(\) => \(from\.current \? from\.current\.check\(\) : meshDocApi\.check\(view\.docId\)\)/);
  // A handle let go and a typed move both take their surroundings along while soft editing is on.
  assert.match(editor, /const now = tools\.soften\(\{ op: "transform", points, m, how \}\);\s+if \("why" in now\) return \(setSaid\(now\.why\), Promise\.resolve\(false\)\);\s+return make\(now\.op\);/);
  assert.match(editor, /const now = "op" in asked && asked\.op\.op === "transform" \? tools\.soften\(asked\.op\) : asked;/);
  // Escape: a held press first, then the tools, then the selection.
  assert.match(editor, /if \(layer\.current\?\.querySelector\("\[data-pressed\]"\)\) return;[\s\S]*?if \(!k\.tools\.escape\(\)\) setSelection\(NOTHING\);/);
  // What the last edit said is shown only while the document is as that edit left it.
  assert.match(editor, /last=\{last && last\.revision === view\.revision \? last : null\}/);
  // With the brush taken up there is no tool, no preview and no knife in the view.
  assert.match(editor, /would=\{painting \? null : tools\.looked\.lines\} knife=\{painting \? null : tools\.knife\}/);

  const viewport = readFileSync("src/features/legacy/edit3d/EditViewport.tsx", "utf8");
  // The knife's click selects nothing and drags nothing; a drag with the knife is no place.
  assert.match(viewport, /if \(was\.knife\) \{\s+if \(was\.away \|\| busy\) return showKnife\(s, null\);\s+return now\.current\.onKnife\?\.\(knifePlace\(/);
  assert.match(viewport, /if \(press\?\.drag\) now\.current\.onDragStep\?\.\(null\);/);

  const scene = readFileSync("src/features/legacy/scene/SceneTab.tsx", "utf8");
  assert.match(scene, /editSeen: \(_ids, op\) => sceneApi\.editSeen\(docId, edited\.id, op, latest\.current\?\.revision\),\s+check: \(\) => sceneApi\.meshCheck\(docId, edited\.mesh!\),/);
});
