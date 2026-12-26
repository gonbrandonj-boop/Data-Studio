// The mesh tools of the editing view (src/features/legacy/edit3d/tools.ts): the edit each asks for from its boxes and
// the selection, and every sentence it refuses with.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readMesh, type SourceMesh } from "../../src/features/legacy/edit3d/wire.ts";
import { NOTHING, type Mode, type Selection } from "../../src/features/legacy/edit3d/select.ts";
import type { KnifeAt, MeshOp } from "../../src/features/legacy/edit3d/ops.ts";
import { MOST_PARTS, TOOLS, knifeAsked, railsOf, softened, startOf, toolAsked, toolOf, type ToolId, type Value } from "../../src/features/legacy/edit3d/tools.ts";

type V3 = [number, number, number];
type Points = [id: number, at: V3][];
type Faces = [id: number, points: number[]][];

/** A mesh as edit/wire.rs packs it. */
function made(points: Points, faces: Faces): SourceMesh {
  const corners = faces.flatMap((f) => f[1]);
  const v = new DataView(new ArrayBuffer(44 + points.length * 16 + faces.length * 12 + corners.length * 24));
  let at = 0;
  const u = (n: number) => (v.setUint32(at, n, true), (at += 4));
  const f = (n: number) => (v.setFloat32(at, n, true), (at += 4));
  [1, 0, 1, 0, 1, 0, points.length, faces.length, corners.length, 0, 0].forEach(u);
  for (const [id, p] of points) (u(id), p.forEach(f));
  let first = 0;
  for (const [id, own] of faces) ([id, first, own.length].forEach(u), (first += own.length));
  corners.forEach((p) => (u(p), [0, 0, 0, 0, -1].forEach(f)));
  return readMesh(v.buffer);
}

/** Three by three squares: the points are 1 to 4 in the first row, 11 to 14, 21 to 24 and 31 to 34; the faces 1 to 9,
 *  row by row. */
const at = (x: number, y: number) => 1 + y * 10 + x;
const GRID = (() => {
  const points: Points = [], faces: Faces = [];
  for (let y = 0; y <= 3; y++) for (let x = 0; x <= 3; x++) points.push([at(x, y), [x, y, 0]]);
  for (let y = 0; y < 3; y++) for (let x = 0; x < 3; x++) faces.push([1 + y * 3 + x, [at(x, y), at(x + 1, y), at(x + 1, y + 1), at(x, y + 1)]]);
  return made(points, faces);
})();

const points = (...ids: number[]): Selection => ({ ...NOTHING, points: ids });
const edges = (...ids: [number, number][]): Selection => ({ ...NOTHING, edges: ids });
const faces = (...ids: number[]): Selection => ({ ...NOTHING, faces: ids });

/** What the tool asks for with its first boxes, but for `boxes`. */
const ask = (id: ToolId, s: Selection, mode: Mode, boxes: Record<string, Value> = {}) => toolAsked(id, { ...startOf(toolOf(id)), ...boxes }, s, mode, GRID);
const gives = (id: ToolId, s: Selection, mode: Mode, boxes: Record<string, Value>, op: MeshOp) => assert.deepEqual(ask(id, s, mode, boxes), { op }, `${id} ${JSON.stringify(boxes)}`);
const refuses = (id: ToolId, s: Selection, mode: Mode, boxes: Record<string, Value>, why: string) => assert.deepEqual(ask(id, s, mode, boxes), { why }, `${id} ${JSON.stringify(boxes)}`);

/** Something each tool takes. */
const FITS: Record<ToolId, [Selection, Mode]> = {
  inset: [faces(5), "face"],
  bevel: [edges([12, 22]), "edge"],
  bridge: [edges([1, 2], [31, 32]), "edge"],
  fill: [edges([1, 2], [2, 3], [1, 3]), "edge"],
  face: [points(1, 2, 12), "point"],
  dissolve: [points(12), "point"],
  split: [faces(5), "face"],
  subdivide: [faces(5), "face"],
  mirror: [faces(5), "face"],
  loopCut: [edges([12, 22]), "edge"],
  slide: [edges([12, 22]), "edge"],
  hard: [edges([12, 22]), "edge"],
  softEdge: [edges([12, 22]), "edge"],
};

test("every tool is in the table once, says what it gives and needs, and its first boxes are taken", () => {
  assert.equal(TOOLS.length, 13);
  assert.deepEqual(new Set(TOOLS.map((t) => t.id)), new Set(Object.keys(FITS)));
  assert.equal(new Set(TOOLS.map((t) => t.label)).size, 13);
  for (const spec of TOOLS) {
    assert.equal(toolOf(spec.id), spec);
    assert.match(spec.title, /^[A-Z].*\.$/);
    assert.ok(spec.needs && spec.label);
    assert.equal(new Set(spec.fields.map((f) => f.key)).size, spec.fields.length);
    for (const f of spec.fields) {
      assert.equal(typeof f.start, f.kind === "check" ? "boolean" : "string");
      assert.equal(f.kind === "choice", !!f.choices);
      if (f.choices) assert.ok(f.choices.some((c) => c.value === f.start));
    }
    const [s, mode] = FITS[spec.id];
    assert.ok("op" in toolAsked(spec.id, startOf(spec), s, mode, GRID), spec.id);
    assert.deepEqual(toolAsked(spec.id, {}, s, mode, GRID), toolAsked(spec.id, startOf(spec), s, mode, GRID), "a box not there is as it starts");
  }
});

test("with nothing selected every tool says what to select, in every mode, and so for ids that are gone", () => {
  const says: Record<Exclude<ToolId, "slide">, string> = {
    inset: "Select the faces to inset first.",
    bevel: "Select the edges to bevel first.",
    bridge: "Select two runs of open edges first.",
    fill: "Select all the open edges around a hole first.",
    face: "Select three points or more in the order they go round the new face first.",
    dissolve: "Select what to dissolve first.",
    split: "Select the faces to split off first.",
    subdivide: "Select the faces to subdivide first.",
    mirror: "Select the faces to mirror first.",
    loopCut: "Select one edge across a strip of four-cornered faces first.",
    hard: "Select the edges to make hard first.",
    softEdge: "Select the edges to make soft first.",
  };
  const gone: Selection = { points: [900, 901, 902], edges: [[900, 901], [901, 902], [900, 902]], faces: [900, 901] };
  for (const [id, why] of Object.entries(says) as [ToolId, string][])
    for (const mode of ["point", "edge", "face"] as const) for (const s of [NOTHING, gone]) refuses(id, s, mode, {}, why);
  // What is selected in another mode does not count.
  refuses("inset", faces(5), "edge", {}, says.inset);
  refuses("bevel", edges([12, 22]), "face", {}, says.bevel);
  refuses("face", points(1, 2, 12), "face", {}, says.face);
});

test("inset", () => {
  gives("inset", faces(5, 2), "face", {}, { op: "inset", faces: [5, 2], by: 0.1, depth: 0, each: false });
  gives("inset", faces(5), "face", { by: "1,5", depth: "-2", each: true }, { op: "inset", faces: [5], by: 1.5, depth: -2, each: true });
  gives("inset", faces(5), "face", { by: " ", depth: "" }, { op: "inset", faces: [5], by: 0.1, depth: 0, each: false });
  // The points around a face are the face, as with the other face tools.
  gives("inset", points(12, 13, 23, 22), "point", {}, { op: "inset", faces: [5], by: 0.1, depth: 0, each: false });
  // 1e-60 is 0 in the 32 bits the studio holds it in, and 1e60 is no number there.
  for (const by of ["0", "-1", "wide", "1e-60", "1e60", "Infinity"]) refuses("inset", faces(5), "face", { by }, "How far to inset is a number above 0.");
  for (const depth of ["up", "1e60"]) refuses("inset", faces(5), "face", { depth }, "How far to lift is no number.");
});

test("bevel", () => {
  gives("bevel", edges([12, 22]), "edge", {}, { op: "bevel", edges: [[12, 22]], width: 0.1, segments: 1 });
  gives("bevel", edges([12, 22]), "edge", { width: "1,5", segments: String(MOST_PARTS) }, { op: "bevel", edges: [[12, 22]], width: 1.5, segments: 64 });
  gives("bevel", edges([12, 22]), "edge", { width: "", segments: "" }, { op: "bevel", edges: [[12, 22]], width: 0.1, segments: 1 });
  for (const width of ["0", "-1", "x", "1e-60"]) refuses("bevel", edges([12, 22]), "edge", { width }, "The width is a number above 0.");
  for (const segments of ["0", "65", "-1", "1,5", "x"]) refuses("bevel", edges([12, 22]), "edge", { segments }, "The number of segments is a whole number from 1 to 64.");
});

test("bridge", () => {
  const two = edges([1, 2], [31, 32]);
  for (const [text, twist] of [["0", 0], ["", 0], ["-0", 0], ["-3", -3], ["2147483647", 2147483647]] as const) gives("bridge", two, "edge", { twist: text }, { op: "bridge", edges: [[1, 2], [31, 32]], twist });
  for (const twist of ["1,5", "x", "2147483648", "-2147483649"]) refuses("bridge", two, "edge", { twist }, "The twist is a whole number: 0 for none, below 0 for the other way round.");
  refuses("bridge", edges([1, 2]), "edge", {}, "Select two runs of open edges first.");
});

test("fill", () => {
  gives("fill", edges([1, 2], [2, 3], [1, 3]), "edge", {}, { op: "fill", edges: [[1, 2], [2, 3], [1, 3]] });
  refuses("fill", edges([1, 2], [2, 3]), "edge", {}, "Select all the open edges around a hole first.");
});

test("a face goes through its points in the order they were picked", () => {
  gives("face", points(22, 1, 13, 2), "point", {}, { op: "face", points: [22, 1, 13, 2] });
  gives("face", points(22, 900, 1, 13), "point", {}, { op: "face", points: [22, 1, 13] });
  refuses("face", points(1, 2), "point", {}, "Select three points or more in the order they go round the new face first.");
});

test("dissolve takes what the mode selects", () => {
  const all: Selection = { points: [22, 12], edges: [[12, 22]], faces: [5, 4] };
  gives("dissolve", all, "point", {}, { op: "dissolvePoints", points: [12, 22] });
  gives("dissolve", all, "edge", {}, { op: "dissolveEdges", edges: [[12, 22]] });
  gives("dissolve", all, "face", {}, { op: "dissolveFaces", faces: [5, 4] });
  refuses("dissolve", faces(5), "face", {}, "Select two faces or more that lie side by side: they become one.");
});

test("split and subdivide", () => {
  gives("split", faces(5, 1), "face", {}, { op: "split", faces: [5, 1] });
  gives("subdivide", faces(5), "face", {}, { op: "subdivide", faces: [5], cuts: 1 });
  gives("subdivide", faces(5), "face", { cuts: "64" }, { op: "subdivide", faces: [5], cuts: 64 });
  gives("subdivide", faces(5), "face", { cuts: "" }, { op: "subdivide", faces: [5], cuts: 1 });
  for (const cuts of ["0", "65", "-1", "1,5", "x"]) refuses("subdivide", faces(5), "face", { cuts }, "The number of cuts is a whole number from 1 to 64.");
});

test("mirror", () => {
  const plain = { op: "mirror", faces: [5], axis: 0, at: 0, copy: true, weld: 0.001 } as const;
  gives("mirror", faces(5), "face", {}, { ...plain, faces: [5] });
  gives("mirror", faces(5), "face", { axis: "Y", at: "-1,5", copy: false, weld: "0" }, { ...plain, faces: [5], axis: 1, at: -1.5, copy: false, weld: 0 });
  gives("mirror", faces(5), "face", { axis: "Z", at: "", weld: "" }, { ...plain, faces: [5], axis: 2 });
  refuses("mirror", points(12, 13, 23, 22), "point", {}, "Select the faces to mirror first.");
  refuses("mirror", faces(5), "face", { axis: "W" }, "Choose X, Y or Z to mirror across.");
  refuses("mirror", faces(5), "face", { at: "x" }, "Where the plane lies is no number.");
  for (const weld of ["-0.1", "x"]) refuses("mirror", faces(5), "face", { weld }, "How near the plane points are joined is a number of 0 or more.");
});

test("loop cut", () => {
  gives("loopCut", edges([12, 22]), "edge", {}, { op: "loopCut", edge: [12, 22], cuts: 1, at: 0.5 });
  gives("loopCut", edges([12, 22]), "edge", { cuts: "64", at: "0,25" }, { op: "loopCut", edge: [12, 22], cuts: 64, at: 0.25 });
  gives("loopCut", points(22, 12), "point", { cuts: "", at: "" }, { op: "loopCut", edge: [12, 22], cuts: 1, at: 0.5 });
  refuses("loopCut", edges([12, 22], [13, 23]), "edge", {}, "Select one edge across a strip of four-cornered faces first.");
  for (const cuts of ["0", "65", "-1", "1,5", "x"]) refuses("loopCut", edges([12, 22]), "edge", { cuts }, "The number of cuts is a whole number from 1 to 64.");
  // 0.99999999999 is 1 in 32 bits.
  for (const where of ["0", "1", "-0.5", "1,5", "x", "0.99999999999"]) refuses("loopCut", edges([12, 22]), "edge", { at: where }, "Where the cut lies is a number above 0 and below 1: 0.5 is the middle.");
});

test("hard and soft edges", () => {
  gives("hard", edges([12, 22]), "edge", {}, { op: "edges", edges: [[12, 22]], hard: true });
  gives("softEdge", edges([12, 22]), "edge", {}, { op: "edges", edges: [[12, 22]], hard: false });
});

test("slide", () => {
  gives("slide", edges([12, 22]), "edge", {}, { op: "slide", rails: [[12, 11], [22, 21]], at: 0.5 });
  gives("slide", edges([12, 22]), "edge", { at: "0,25", other: true }, { op: "slide", rails: [[12, 13], [22, 23]], at: 0.25 });
  gives("slide", points(22, 12), "point", { at: "" }, { op: "slide", rails: [[22, 12]], at: 0.5 });
  for (const far of ["0", "1", "-0.5", "1,5", "x"]) refuses("slide", edges([12, 22]), "edge", { at: far }, "How far to slide is a number above 0 and below 1: 0.5 is half way.");
  for (const mode of ["edge", "face"] as const) refuses("slide", NOTHING, mode, {}, "Select the edges to slide or two points that share an edge first.");
  refuses("slide", faces(5), "face", {}, "Select the edges to slide or two points that share an edge first.");
});

const rails = (s: Selection, mode: Mode = "edge", other = false, m = GRID) => railsOf(s, mode, m, other);

test("two points slide the first picked towards the second", () => {
  assert.deepEqual(rails(points(12, 13), "point"), { rails: [[12, 13]] });
  assert.deepEqual(rails(points(13, 12), "point", true), { rails: [[13, 12]] });
  for (const s of [NOTHING, points(12), points(12, 900), points(12, 13, 14)]) assert.deepEqual(rails(s, "point"), { why: "Select two points that share an edge first: the one picked first slides towards the other." });
  assert.deepEqual(rails(points(23, 12), "point"), { why: "Points 23 and 12 share no edge to slide along." });
});

test("a run of edges slides to one side as a whole, and to the other when asked", () => {
  assert.deepEqual(rails(edges([12, 22])), { rails: [[12, 11], [22, 21]] });
  // From border to border, picked in any order.
  const run = edges([22, 32], [2, 12], [12, 22]);
  assert.deepEqual(rails(run), { rails: [[2, 1], [12, 11], [22, 21], [32, 31]] });
  assert.deepEqual(rails(run, "edge", true), { rails: [[2, 3], [12, 13], [22, 23], [32, 33]] });
  assert.deepEqual(run.edges, [[22, 32], [2, 12], [12, 22]], "the selection is not put in another order");
  // Two runs, each with a side of its own; the second lies on the border and has one side only.
  assert.deepEqual(rails(edges([12, 22], [14, 24])), { rails: [[12, 11], [14, 13], [22, 21], [24, 23]] });
});

test("a run that closes slides as a ring, and one on a band with a half twist is refused", () => {
  const n = 6, ring: Points = [], quads: Faces = [];
  for (let y = 0; y <= 2; y++) for (let x = 0; x < n; x++) ring.push([at(x, y), [Math.cos((x / n) * Math.PI * 2), y, Math.sin((x / n) * Math.PI * 2)]]);
  for (let y = 0; y < 2; y++) for (let x = 0; x < n; x++) quads.push([1 + y * n + x, [at(x, y), at((x + 1) % n, y), at((x + 1) % n, y + 1), at(x, y + 1)]]);
  const middle = edges([11, 12], [12, 13], [13, 14], [14, 15], [15, 16], [11, 16]);
  const six = [0, 1, 2, 3, 4, 5];
  assert.deepEqual(rails(middle, "edge", false, made(ring, quads)), { rails: six.map((x) => [11 + x, 1 + x]) });
  assert.deepEqual(rails(middle, "edge", true, made(ring, quads)), { rails: six.map((x) => [11 + x, 21 + x]) });
  const twisted = made([1, 2, 3, 11, 12, 13, 21, 22, 23].map((id) => [id, [id % 10, Math.floor(id / 10), 0]]), [[1, [1, 2, 12, 11]], [2, [11, 12, 22, 21]], [3, [2, 3, 13, 12]], [4, [12, 13, 23, 22]], [5, [3, 21, 11, 13]], [6, [13, 11, 1, 23]]]);
  assert.deepEqual(rails(edges([11, 12], [12, 13], [11, 13]), "edge", false, twisted), { why: "Point 13 would slide along two edges at once: the selected edges do not keep to one side." });
});

test("a run at the border, or one that turns or forks, is refused by the point it stops at", () => {
  assert.deepEqual(rails(edges([2, 3])), { rails: [[2, 12], [3, 13]] }, "along the border, inwards");
  assert.deepEqual(rails(edges([2, 3]), "edge", true), { why: "Point 2 has no edge to slide along: the mesh ends on that side of the selected edge." });
  // Down to the border and on along it.
  assert.deepEqual(rails(edges([2, 12], [2, 3])), { why: "Point 2 has no edge to slide along: the edge beside it on that side is selected too." });
  // Round a corner: outside it no face has both, inside it the two edges are each other's rails.
  const corner = edges([12, 13], [12, 22]);
  assert.deepEqual(rails(corner), { why: "The selected edges do not go on along one side at point 12: slide them in parts." });
  assert.deepEqual(rails(corner, "edge", true), { why: "Point 12 has no edge to slide along: the edge beside it on that side is selected too." });
  assert.deepEqual(rails(edges([12, 23])), { why: "Points 12 and 23 share no edge to slide." });
});

test("edges beside triangles do not slide", () => {
  // Four triangles about the point 5, and a square beside the first of them, before it in the mesh's order.
  const fan = made([[1, [0, 0, 0]], [2, [2, 0, 0]], [3, [2, 2, 0]], [4, [0, 2, 0]], [5, [1, 1, 0]], [6, [0, -2, 0]], [7, [2, -2, 0]]], [[1, [6, 7, 2, 1]], [2, [1, 2, 5]], [3, [2, 3, 5]], [4, [3, 4, 5]], [5, [4, 1, 5]]]);
  const why = (p: number) => ({ why: `Point ${p} has no edge to slide along: the face on that side of the selected edge does not have four corners.` });
  assert.deepEqual(rails(edges([2, 5]), "edge", false, fan), why(2));
  assert.deepEqual(rails(edges([1, 2]), "edge", false, fan), { rails: [[1, 6], [2, 7]] });
  assert.deepEqual(rails(edges([1, 2]), "edge", true, fan), why(1));
});

test("a move is made soft by a radius of 0 or more, and left as it is without", () => {
  const op = { op: "transform", points: [12], m: [[1, 0, 0, 2], [0, 1, 0, 0], [0, 0, 1, 0]], how: "move" } satisfies MeshOp;
  assert.deepEqual(softened(op, null), { op });
  for (const [radius, n] of [["1,5", 1.5], ["0", 0], [" 3 ", 3]] as const) assert.deepEqual(softened(op, { radius, falloff: "round", joined: true }), { op: { ...op, op: "soft", radius: n, falloff: "round", joined: true } });
  for (const radius of ["", " ", "-1", "far", "1e60"]) assert.deepEqual(softened(op, { radius, falloff: "smooth", joined: false }), { why: "The radius is a number of 0 or more." });
  assert.equal(op.op, "transform", "the move given is not changed");
});

test("a knife cuts through two places or more, none of them twice in a row", () => {
  const p = (point: number): KnifeAt => ({ on: "point", point });
  const e = (a: number, b: number, t: number): KnifeAt => ({ on: "edge", edge: [a, b], t });
  assert.deepEqual(knifeAsked([p(1), e(12, 13, 0.25), p(1)]), { op: { op: "knife", path: [p(1), e(12, 13, 0.25), p(1)] } });
  for (const path of [[], [p(1)]]) assert.deepEqual(knifeAsked(path), { why: "Click two places or more: the knife cuts from each to the next." });
  // The ends of an edge are its points, also where 32 bits have the place there.
  assert.deepEqual(knifeAsked([e(12, 13, 0), e(23, 22, 1), e(1, 2, 1e-60)]), { op: { op: "knife", path: [p(12), p(22), p(1)] } });
  const same = { why: "Two places in a row are the same: click another one." };
  assert.deepEqual(knifeAsked([p(1), p(1)]), same);
  assert.deepEqual(knifeAsked([p(12), e(12, 13, 0)]), same);
  assert.deepEqual(knifeAsked([e(12, 13, 0.25), e(12, 13, 0.25)]), same);
  assert.deepEqual(knifeAsked([e(12, 13, 0.25), e(13, 12, 0.75)]), same);
  const twice = { why: "The knife crosses one edge twice: cut it once at a time." };
  assert.deepEqual(knifeAsked([e(12, 13, 0.25), e(12, 13, 0.5)]), twice);
  assert.deepEqual(knifeAsked([e(12, 13, 0.25), p(22), e(13, 12, 0.5)]), twice);
  for (const t of [-0.1, 1.1, Number.NaN]) assert.deepEqual(knifeAsked([p(1), e(12, 13, t)]), { why: "A place of the knife on an edge lies between the edge's two ends." });
});
