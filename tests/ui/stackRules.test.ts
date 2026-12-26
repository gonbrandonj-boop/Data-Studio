// The rules of an object's modifiers and of a curve (src/features/legacy/scene/stackRules.ts): what the boxes show
// and ask, what is typed and kept, what is drawn of an object that is built, and how the studio's answer reads.

import test from "node:test";
import assert from "node:assert/strict";
import type { BuiltSaid, ModShape, Modifier, Pose, SceneObject } from "../../src/lib/legacy/sceneApi.ts";
import { typedNotMade } from "../../src/features/legacy/scene/sceneRules.ts";
import { CURVE_START, MOD_BOXES, MOD_KINDS, addAsked, builtObject, builtOf, builtWanted, curveAsked, curveSetAsked, curveStill, curveTexts, curveWithPoint, drawnMesh, moveAsked, othersFor, readBuilt, rowSaid, setAsked, shapeAsked, shapeStart, shapeTexts, shapeWords, stackStill, textsFor, textsForCurve, typeCurve, typeStack } from "../../src/features/legacy/scene/stackRules.ts";

const SAME: Pose = [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0]];
const object = (id: number, name: string, over: Partial<SceneObject> = {}): SceneObject => ({
  id, name, parent: null, depth: 0, mesh: id, kind: "item", stamp: 1, linked: [], place: { moved: [0, 0, 0], turned: [0, 0, 0, 1], scaled: [1, 1, 1], pivot: [0, 0, 0] }, degrees: [0, 0, 0], world: SAME,
  hidden: false, locked: false, exported: true, picture: null, vertices: 24, triangles: 12, frames: 0, bones: 0, from: "A box", modifiers: [], curve: null, built: null, ...over,
});
const mod = (id: number, shape: ModShape, over: Partial<Modifier> = {}): Modifier => ({ id, name: MOD_KINDS.find((k) => k.kind === shape.kind)!.label, shape, view: true, export: true, ...over });
const MIRROR: ModShape = { kind: "mirror", axis: 0, at: 1, weld: 0.001 };
const CUT: ModShape = { kind: "subdivide", levels: 2, smooth: false };
const BLADE = object(0, "Blade", { modifiers: [mod(0, MIRROR), mod(3, CUT)], built: 7 });
const GUARD = object(1, "Guard");
const GROUP = object(2, "Parts", { mesh: null });
const LINE = object(4, "Cord", { mesh: null, curve: CURVE_START, built: 9 });
const ALL = [BLADE, GUARD, GROUP, LINE];

test("every kind of modifier shows its numbers in its boxes and asks for the same modifier again", () => {
  const shapes: ModShape[] = [
    MIRROR, CUT,
    { kind: "array", count: 3, offset: [1, 0.5, 0], weld: 0 },
    { kind: "bevel", angle: 30, width: 0.05, segments: 2 },
    { kind: "solidify", thickness: 0.1, offset: -1 },
    { kind: "triangulate" },
    { kind: "decimate", keep: 0.5, tolerance: 0.01 },
    { kind: "boolean", with: 1, how: "difference" },
    { kind: "deform", how: "twist", axis: 1, amount: 45, from: 0, to: 1 },
    { kind: "shrinkwrap", onto: 1, offset: 0.02, reach: 0 },
  ];
  assert.deepEqual(shapes.map((s) => s.kind).sort(), MOD_KINDS.map((k) => k.kind).sort(), "every kind is tried");
  for (const s of shapes) {
    const texts = shapeTexts(s);
    assert.equal(texts.numbers.length, MOD_BOXES[s.kind].length, s.kind);
    assert.deepEqual(shapeAsked(texts), s, s.kind);
  }
});

test("a box that holds no number, or a part of one where a whole number belongs, says so and asks for nothing", () => {
  const texts = shapeTexts(MIRROR);
  assert.deepEqual(shapeAsked({ ...texts, numbers: ["x", "0"] }), { why: "Plane at is a number." });
  assert.deepEqual(shapeAsked({ ...texts, numbers: ["", "0"] }), { why: "Plane at is a number." });
  assert.deepEqual(shapeAsked({ ...texts, numbers: ["1,5", "0"] }), { kind: "mirror", axis: 0, at: 1.5, weld: 0 }, "a comma is a decimal point");
  assert.deepEqual(shapeAsked({ ...shapeTexts(CUT), numbers: ["1.5"] }), { why: "Levels is a whole number." });
  assert.deepEqual(shapeAsked({ ...shapeTexts({ kind: "boolean", with: 1, how: "union" }), other: null }), { why: "Choose the other object." });
  assert.deepEqual(shapeAsked({ ...shapeTexts({ kind: "shrinkwrap", onto: 1, offset: 0, reach: 0 }), other: null }), { why: "Choose the object to lay it onto." });
  // The limits of a number are the studio's to check and say: 99 levels are asked as typed.
  assert.deepEqual(shapeAsked({ ...shapeTexts(CUT), numbers: ["99"] }), { kind: "subdivide", levels: 99, smooth: false });
});

test("a new modifier starts with numbers of its own, and one that names another object names the first there is", () => {
  for (const k of MOD_KINDS) {
    const start = shapeStart(k.kind, ALL, 0);
    assert.ok(!("why" in start), k.kind);
    assert.deepEqual(shapeAsked(shapeTexts(start as ModShape)), start);
  }
  // Another object with a mesh or a curve, never itself and never a group.
  assert.deepEqual(othersFor(ALL, 0).map((o) => o.id), [1, 4]);
  assert.deepEqual(shapeStart("boolean", ALL, 0), { kind: "boolean", with: 1, how: "difference" });
  assert.deepEqual(shapeStart("shrinkwrap", ALL, 1), { kind: "shrinkwrap", onto: 0, offset: 0, reach: 0 });
  assert.deepEqual(shapeStart("boolean", [BLADE, GROUP], 0), { why: "A Boolean needs another object with a mesh: add one first." });
  assert.deepEqual(addAsked(ALL, GROUP, "mirror"), { why: "Parts has no mesh to build on: it only holds other objects." });
  assert.deepEqual(addAsked(ALL, GUARD, "triangulate"), { op: { op: "modAdd", object: 1, shape: { kind: "triangulate" }, at: null } });
  assert.deepEqual(addAsked(ALL, LINE, "solidify"), { op: { op: "modAdd", object: 4, shape: { kind: "solidify", thickness: 0.1, offset: -1 }, at: null } }, "a curve takes modifiers too");
});

test("what is typed over a modifier is kept until it is made or holds the scene's numbers again, and never goes to another", () => {
  const [mirror, cut] = BLADE.modifiers as [Modifier, Modifier];
  const typed = typeStack(BLADE, mirror, { ...shapeTexts(MIRROR), numbers: ["2", "0.001"] });
  assert.deepEqual(typed, { object: 0, modifier: 0, texts: { ...shapeTexts(MIRROR), numbers: ["2", "0.001"] } });
  assert.deepEqual(textsFor(BLADE, mirror, typed).numbers, ["2", "0.001"]);
  assert.deepEqual(textsFor(BLADE, cut, typed), shapeTexts(CUT), "the other row shows the scene");
  assert.deepEqual(textsFor(GUARD, mirror, typed), shapeTexts(MIRROR), "and so does the same number on another object");
  assert.equal(typeStack(BLADE, mirror, shapeTexts(MIRROR)), null, "typed back: nothing is typed");
  assert.deepEqual(setAsked(BLADE, mirror, typed!.texts), { op: { op: "modSet", object: 0, modifier: 0, shape: { ...MIRROR, at: 2 } } });
  assert.deepEqual(setAsked(BLADE, mirror, shapeTexts(MIRROR)), { why: "These are the numbers it has." });
  // An Undo took the modifier, or the object: what was typed for it goes with it.
  assert.equal(stackStill([{ ...BLADE, modifiers: [cut] }], typed), null);
  assert.equal(stackStill([GUARD], typed), null);
  assert.equal(stackStill(ALL, typed), typed);
  // A closing asks first while something is typed.
  assert.equal(typedNotMade(ALL, null, null, null, typed, null), 'numbers typed for a modifier of "Blade"');
  assert.equal(typedNotMade(ALL, null, null, null, null, { object: 4 }), 'numbers typed for the curve "Cord"');
  assert.equal(typedNotMade(ALL, null, null, null, null, null), null);
});

test("a modifier moves one place at a time and says where it cannot go", () => {
  assert.deepEqual(moveAsked(BLADE, 3, -1), { op: { op: "modMove", object: 0, modifier: 3, to: 0 } });
  assert.deepEqual(moveAsked(BLADE, 0, 1), { op: { op: "modMove", object: 0, modifier: 0, to: 1 } });
  assert.deepEqual(moveAsked(BLADE, 0, -1), { why: "It is the first already." });
  assert.deepEqual(moveAsked(BLADE, 3, 1), { why: "It is the last already." });
  assert.deepEqual(moveAsked(BLADE, 9, 1), { why: "That modifier is no longer on the object." });
});

test("a row says its modifier in a line, with the object it names by name", () => {
  assert.equal(shapeWords(MIRROR, ALL), "across X at 1");
  assert.equal(shapeWords(CUT, ALL), "2 levels, flat");
  assert.equal(shapeWords({ kind: "boolean", with: 1, how: "difference" }, ALL), 'cut out with "Guard"');
  assert.equal(shapeWords({ kind: "shrinkwrap", onto: 8, offset: 0, reach: 0 }, ALL), "onto an object that is gone");
  assert.equal(shapeWords({ kind: "decimate", keep: 0.125, tolerance: 0 }, ALL), "keeps 12.5% of the triangles");
});

test("an object that is built is drawn under a name of its own, at the stamp of what is built", () => {
  assert.deepEqual(drawnMesh(GUARD), { mesh: 1, stamp: 1 });
  assert.deepEqual(drawnMesh(BLADE), { mesh: -1, stamp: 7 });
  assert.deepEqual(drawnMesh(LINE), { mesh: -5, stamp: 9 }, "a curve has no mesh of its own and is drawn all the same");
  assert.deepEqual(drawnMesh(GROUP), { mesh: null, stamp: 1 });
  assert.equal(builtObject(-5), 4);
  assert.ok(builtWanted(ALL, 0, 7));
  assert.ok(!builtWanted(ALL, 0, 6), "built before the stack changed: not drawn");
  assert.ok(!builtWanted(ALL, 1, 1), "an object that is drawn as its own mesh");
  const said: BuiltSaid = { stamp: 7, applied: [0], notes: [{ modifier: 0, text: "8 points joined" }], failed: { modifier: 3, text: "Too many faces." }, points: 12, faces: 10, triangles: 20 };
  assert.equal(builtOf(BLADE, new Map([[0, said]])), said);
  assert.equal(builtOf(BLADE, new Map([[0, { ...said, stamp: 6 }]])), null, "what was said of an earlier building is not said of this one");
  assert.equal(builtOf(GUARD, new Map([[1, said]])), null);
  // What each row says of it.
  const [mirror, cut] = BLADE.modifiers as [Modifier, Modifier];
  assert.deepEqual(rowSaid(mirror, said), { state: "built", lines: ["8 points joined"] });
  assert.deepEqual(rowSaid(cut, said), { state: "failed", lines: ["Too many faces."] });
  assert.deepEqual(rowSaid(mod(5, CUT), said), { state: "notReached", lines: ["Not built: a modifier before it could not be."] });
  assert.deepEqual(rowSaid({ ...mirror, view: false }, said), { state: "off", lines: [] });
  assert.deepEqual(rowSaid(mirror, null), { state: "unknown", lines: [] });
});

/** A mesh of one triangle as the studio packs one (edit3d/wire.ts reads it), behind what is said of it. */
function answer(said: unknown, cut = 0): ArrayBuffer {
  const text = new TextEncoder().encode(JSON.stringify(said));
  const HEAD = 44;
  const mesh = new DataView(new ArrayBuffer(HEAD + 3 * 16 + 12 + 3 * 24));
  mesh.setUint32(0, 7, true);
  mesh.setUint32(16, 1, true);
  mesh.setUint32(24, 3, true);
  mesh.setUint32(28, 1, true);
  mesh.setUint32(32, 3, true);
  for (let i = 0; i < 3; i++) {
    mesh.setUint32(HEAD + i * 16, i, true);
    mesh.setFloat32(HEAD + i * 16 + 4 + i * 4, 1, true);
  }
  const face = HEAD + 48;
  // The face's number, its first corner and how many it has; then a corner for each of its points.
  mesh.setUint32(face, 5, true);
  mesh.setUint32(face + 4, 0, true);
  mesh.setUint32(face + 8, 3, true);
  for (let c = 0; c < 3; c++) mesh.setUint32(face + 12 + c * 24, c, true);
  const out = new Uint8Array(4 + text.length + mesh.byteLength - cut);
  new DataView(out.buffer).setUint32(0, text.length, true);
  out.set(text, 4);
  out.set(new Uint8Array(mesh.buffer, 0, mesh.byteLength - cut), 4 + text.length);
  return out.buffer;
}

test("the studio's answer about a built object reads into what was said and the mesh, and bytes that are not one say so", () => {
  const said = { stamp: 7, applied: [0, 3], notes: [{ modifier: 3, text: "Cut" }, { modifier: null, text: "Base" }, "junk"], failed: null, points: 3, faces: 1, triangles: 1 };
  const read = readBuilt(answer(said));
  assert.deepEqual(read.said, { stamp: 7, applied: [0, 3], notes: [{ modifier: 3, text: "Cut" }, { modifier: null, text: "Base" }], failed: null, points: 3, faces: 1, triangles: 1 });
  assert.equal(read.mesh.revision, 7);
  assert.deepEqual([...read.mesh.faceIds], [5]);
  assert.deepEqual([...read.mesh.positions], [1, 0, 0, 0, 1, 0, 0, 0, 1]);
  assert.deepEqual(readBuilt(answer({ ...said, failed: { modifier: 3, text: "No." } })).said.failed, { modifier: 3, text: "No." });
  assert.throws(() => readBuilt(new ArrayBuffer(2)), /cut off/);
  const short = new Uint8Array(8);
  new DataView(short.buffer).setUint32(0, 99, true);
  assert.throws(() => readBuilt(short.buffer), /cut off/);
  const notJson = new Uint8Array([3, 0, 0, 0, 0x7b, 0x7b, 0x7b]);
  assert.throws(() => readBuilt(notJson.buffer), /does not read/);
  assert.throws(() => readBuilt(answer(said, 5)), /mesh was not understood/);
});

test("a curve shows its numbers in its boxes, asks for the same curve again and says what a box cannot hold", () => {
  const texts = curveTexts(CURVE_START);
  assert.deepEqual(curveAsked(texts), CURVE_START);
  assert.deepEqual(textsForCurve(LINE, null), texts);
  assert.equal(textsForCurve(GUARD, null), null);
  assert.deepEqual(curveSetAsked(LINE, texts), { why: "The curve is like that already." });
  const wider = { ...texts, radius: "0.25" };
  assert.deepEqual(curveSetAsked(LINE, wider), { op: { op: "curveSet", object: 4, curve: { ...CURVE_START, radius: 0.25 } } });
  assert.deepEqual(curveAsked({ ...texts, radius: "wide" }), { why: "The radius is a number." });
  assert.deepEqual(curveAsked({ ...texts, sides: "6.5" }), { why: "The sides of the tube is a whole number." });
  assert.deepEqual(curveAsked({ ...texts, points: [{ at: ["0", "", "0"], width: "1", smooth: true }, ...texts.points] }), { why: "Point 1 is at three numbers: one of these is none." });
  assert.deepEqual(curveAsked({ ...texts, points: texts.points.map((p, i) => (i === 2 ? { ...p, width: "?" } : p)) }), { why: "The width at point 3 is a number." });
  // Typed, kept, and gone with its object.
  const typed = typeCurve(LINE, wider);
  assert.deepEqual(typed, { object: 4, texts: wider });
  assert.equal(typeCurve(LINE, texts), null);
  assert.deepEqual(textsForCurve(LINE, typed), wider);
  assert.equal(curveStill(ALL, typed), typed);
  assert.equal(curveStill([BLADE], typed), null);
  assert.equal(curveStill([{ ...LINE, curve: null, mesh: 6 }], typed), null, "turned into a mesh: there is no curve to type over");
});

test("a point is added halfway to the next one, or as far beyond the last as that lies from the one before", () => {
  const texts = curveTexts(CURVE_START);
  const between = curveWithPoint(texts, 0);
  assert.equal(between.points.length, 4);
  assert.deepEqual(between.points[1], { at: ["-0.5", "0.25", "0"], width: "1", smooth: true });
  assert.deepEqual(between.points[2], texts.points[1]);
  const beyond = curveWithPoint(texts, 2);
  assert.deepEqual(beyond.points[3]!.at, ["2", "-0.5", "0"]);
  const one = curveWithPoint({ ...texts, points: [texts.points[0]!] }, 0);
  assert.deepEqual(one.points[1]!.at, ["0", "0", "0"], "after a lone point: one step along X");
});
