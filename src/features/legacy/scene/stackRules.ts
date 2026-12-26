// The rules of an object's modifiers and of a curve that need no drawing: what each kind of modifier is asked by,
// what its boxes show and ask, what is drawn of an object that is built, and how the studio's answer about a built
// object reads (scene_doc_built.rs). Words and numbers only: no React, no three.js, and nothing here changes a
// scene. Every change is a step the studio makes; the studio checks the limits of every number and says them.

import { typed } from "../edit3d/ops.ts";
import { readMesh, type SourceMesh } from "../edit3d/wire.ts";
import type { BuiltLine, BuiltSaid, Curve, CurvePoint, ModKind, ModShape, Modifier, SceneObject, V3 } from "../../../lib/legacy/sceneApi.ts";
import type { Asked } from "./sceneRules.ts";

export const AXIS_NAMES = ["X", "Y", "Z"] as const;

/** The kinds of modifier in the order they are offered, with what each does. */
export const MOD_KINDS: { kind: ModKind; label: string; title: string }[] = [
  { kind: "mirror", label: "Mirror", title: "The mesh and its mirror image across a plane" },
  { kind: "array", label: "Array", title: "Copies in a row, each offset from the one before" },
  { kind: "bevel", label: "Bevel", title: "A bevel along every edge whose faces meet at more than an angle" },
  { kind: "subdivide", label: "Subdivision", title: "Every face cut into four, flat or rounded" },
  { kind: "solidify", label: "Solidify", title: "Gives the surface a thickness" },
  { kind: "triangulate", label: "Triangulate", title: "Every face cut into triangles, as the game's file holds them" },
  { kind: "decimate", label: "Decimate", title: "Fewer triangles, the shape kept as near as asked" },
  { kind: "boolean", label: "Boolean", title: "Joins the mesh with another object's, cuts that one out of it, or keeps what both hold" },
  { kind: "deform", label: "Deform", title: "Twists, bends, tapers or stretches the mesh as a whole" },
  { kind: "shrinkwrap", label: "Shrinkwrap", title: "Lays every point onto another object's surface" },
];

/** What each number box of a kind is, in the order of [`ShapeTexts.numbers`]; `whole`: a whole number. */
export const MOD_BOXES: Record<ModKind, { label: string; title: string; whole?: boolean }[]> = {
  mirror: [
    { label: "Plane at", title: "Where the mirror plane lies on the axis, in the mesh's own numbers" },
    { label: "Join within", title: "Points nearer the plane than this are one with their image (0: none are)" },
  ],
  array: [
    { label: "Copies", title: "How many in all, the mesh itself counted (1 to 1000)", whole: true },
    { label: "Offset X", title: "How far each copy lies from the one before, along X" },
    { label: "Offset Y", title: "How far each copy lies from the one before, along Y" },
    { label: "Offset Z", title: "How far each copy lies from the one before, along Z" },
    { label: "Join within", title: "Points of neighbouring copies nearer than this become one (0: none do)" },
  ],
  bevel: [
    { label: "Angle °", title: "Edges whose faces meet at more than this many degrees are bevelled (0 to 180)" },
    { label: "Width", title: "How far the bevel reaches into each face" },
    { label: "Segments", title: "How many faces across the bevel (1 to 64)", whole: true },
  ],
  subdivide: [{ label: "Levels", title: "How many times every face is cut into four (1 to 6)", whole: true }],
  solidify: [
    { label: "Thickness", title: "How thick the shell is" },
    { label: "Offset", title: "Where the surface lies in the shell: -1 the shell grows inward, 1 outward, 0 both ways" },
  ],
  triangulate: [],
  decimate: [
    { label: "Keep", title: "The share of the triangles to keep, above 0 and at most 1" },
    { label: "Tolerance", title: "How far the surface may move at most (0: no limit)" },
  ],
  boolean: [],
  deform: [
    { label: "Amount", title: "Twist and bend: degrees. Taper and stretch: times as wide or as long (1: as it is)" },
    { label: "From", title: "Where along the mesh it begins, as a share of its length (0 to 1)" },
    { label: "To", title: "Where along the mesh it ends, as a share of its length (0 to 1)" },
  ],
  shrinkwrap: [
    { label: "Offset", title: "How far off the other surface the points are laid" },
    { label: "Reach", title: "Only points nearer the other surface than this are laid onto it (0: every point)" },
  ],
};

export const BOOLEAN_HOWS = [
  { how: "union", label: "Join", title: "Both, as one closed surface" },
  { how: "difference", label: "Cut out", title: "The mesh without what lies inside the other object" },
  { how: "intersect", label: "Keep shared", title: "Only what lies inside both" },
] as const;
export const DEFORM_HOWS = [
  { how: "twist", label: "Twist", title: "Turned about the axis, more the farther along it" },
  { how: "bend", label: "Bend", title: "Bent round, the axis becoming an arc" },
  { how: "taper", label: "Taper", title: "Narrower or wider along the axis" },
  { how: "stretch", label: "Stretch", title: "Longer along the axis, and thinner across it" },
] as const;

/** A modifier as its boxes hold it: its numbers as text, and what is chosen and not typed. */
export interface ShapeTexts {
  kind: ModKind;
  numbers: string[];
  /** Mirror and deform: the axis, 0 X, 1 Y, 2 Z. */
  axis: number;
  /** Boolean and deform: which. */
  how: string;
  /** Subdivision: rounded as it is cut. */
  smooth: boolean;
  /** Boolean and shrinkwrap: the other object. */
  other: number | null;
}

const BLANK = { axis: 0, how: "", smooth: false, other: null };

/** What the boxes show of a modifier as the scene has it. */
export function shapeTexts(s: ModShape): ShapeTexts {
  const of = (numbers: number[], over: Partial<ShapeTexts> = {}): ShapeTexts => ({ ...BLANK, kind: s.kind, numbers: numbers.map(String), ...over });
  switch (s.kind) {
    case "mirror": return of([s.at, s.weld], { axis: s.axis });
    case "array": return of([s.count, ...s.offset, s.weld]);
    case "bevel": return of([s.angle, s.width, s.segments]);
    case "subdivide": return of([s.levels], { smooth: s.smooth });
    case "solidify": return of([s.thickness, s.offset]);
    case "triangulate": return of([]);
    case "decimate": return of([s.keep, s.tolerance]);
    case "boolean": return of([], { how: s.how, other: s.with });
    case "deform": return of([s.amount, s.from, s.to], { how: s.how, axis: s.axis });
    case "shrinkwrap": return of([s.offset, s.reach], { other: s.onto });
  }
}

/** The objects a modifier of `object` may name: every other one with a mesh or a curve. */
export const othersFor = (objects: SceneObject[], object: number): SceneObject[] => objects.filter((o) => o.id !== object && (o.mesh !== null || o.curve !== null));

/** A new modifier of a kind, as it is added: numbers that show something at once and harm nothing. One that names
 *  another object names the first there is. */
export function shapeStart(kind: ModKind, objects: SceneObject[], object: number): ModShape | { why: string } {
  const other = othersFor(objects, object)[0]?.id;
  const needs = (what: string) => ({ why: `${what} needs another object with a mesh: add one first.` });
  switch (kind) {
    case "mirror": return { kind, axis: 0, at: 0, weld: 0.001 };
    case "array": return { kind, count: 2, offset: [1, 0, 0], weld: 0 };
    case "bevel": return { kind, angle: 30, width: 0.05, segments: 1 };
    case "subdivide": return { kind, levels: 1, smooth: false };
    case "solidify": return { kind, thickness: 0.1, offset: -1 };
    case "triangulate": return { kind };
    case "decimate": return { kind, keep: 0.5, tolerance: 0 };
    case "boolean": return other === undefined ? needs("A Boolean") : { kind, with: other, how: "difference" };
    case "deform": return { kind, how: "twist", axis: 1, amount: 45, from: 0, to: 1 };
    case "shrinkwrap": return other === undefined ? needs("A shrinkwrap") : { kind, onto: other, offset: 0, reach: 0 };
  }
}

/** The modifier the boxes ask for, or why they ask for none. Only what a box cannot hold is said here. */
export function shapeAsked(t: ShapeTexts): ModShape | { why: string } {
  const boxes = MOD_BOXES[t.kind];
  const n: number[] = [];
  for (const [k, box] of boxes.entries()) {
    const v = typed(t.numbers[k] ?? "", NaN);
    if (v === null || Number.isNaN(v)) return { why: `${box.label} is a number.` };
    if (box.whole && !Number.isInteger(v)) return { why: `${box.label} is a whole number.` };
    n.push(v);
  }
  const other = () => (t.other === null ? null : t.other);
  switch (t.kind) {
    case "mirror": return { kind: "mirror", axis: t.axis, at: n[0]!, weld: n[1]! };
    case "array": return { kind: "array", count: n[0]!, offset: [n[1]!, n[2]!, n[3]!], weld: n[4]! };
    case "bevel": return { kind: "bevel", angle: n[0]!, width: n[1]!, segments: n[2]! };
    case "subdivide": return { kind: "subdivide", levels: n[0]!, smooth: t.smooth };
    case "solidify": return { kind: "solidify", thickness: n[0]!, offset: n[1]! };
    case "triangulate": return { kind: "triangulate" };
    case "decimate": return { kind: "decimate", keep: n[0]!, tolerance: n[1]! };
    case "boolean": {
      const how = BOOLEAN_HOWS.find((h) => h.how === t.how)?.how;
      const w = other();
      return w === null || !how ? { why: "Choose the other object." } : { kind: "boolean", with: w, how };
    }
    case "deform": {
      const how = DEFORM_HOWS.find((h) => h.how === t.how)?.how;
      return how ? { kind: "deform", how, axis: t.axis, amount: n[0]!, from: n[1]!, to: n[2]! } : { why: "Choose how it is deformed." };
    }
    case "shrinkwrap": {
      const w = other();
      return w === null ? { why: "Choose the object to lay it onto." } : { kind: "shrinkwrap", onto: w, offset: n[0]!, reach: n[1]! };
    }
  }
}

export const sameShape = (a: ModShape, b: ModShape): boolean => JSON.stringify(a) === JSON.stringify(b);

/** What is typed over one modifier and not made a step yet. */
export interface TypedStack { object: number; modifier: number; texts: ShapeTexts }

/** What the boxes of a modifier show: what was typed over it, else the modifier as the scene has it. */
export const textsFor = (o: SceneObject, m: Modifier, t: TypedStack | null): ShapeTexts => (t && t.object === o.id && t.modifier === m.id && t.texts.kind === m.shape.kind ? t.texts : shapeTexts(m.shape));

/** `next` typed over the modifier: nothing once the boxes hold what the scene has again. */
export function typeStack(o: SceneObject, m: Modifier, next: ShapeTexts): TypedStack | null {
  return JSON.stringify(next) === JSON.stringify(shapeTexts(m.shape)) ? null : { object: o.id, modifier: m.id, texts: next };
}

/** What is typed is still of a modifier the scene has: an Undo may have taken it, and it is never put on another. */
export function stackStill(objects: SceneObject[], t: TypedStack | null): TypedStack | null {
  const m = t && objects.find((o) => o.id === t.object)?.modifiers.find((x) => x.id === t.modifier);
  return t && m && m.shape.kind === t.texts.kind ? t : null;
}

/** The step that gives the modifier what its boxes hold. */
export function setAsked(o: SceneObject, m: Modifier, t: ShapeTexts): Asked {
  const shape = shapeAsked(t);
  if ("why" in shape) return shape;
  return sameShape(shape, m.shape) ? { why: "These are the numbers it has." } : { op: { op: "modSet", object: o.id, modifier: m.id, shape } };
}

/** The step that adds a modifier of a kind, last in the stack. */
export function addAsked(objects: SceneObject[], o: SceneObject, kind: ModKind): Asked {
  if (o.mesh === null && o.curve === null) return { why: `${o.name} has no mesh to build on: it only holds other objects.` };
  const shape = shapeStart(kind, objects, o.id);
  return "why" in shape ? shape : { op: { op: "modAdd", object: o.id, shape, at: null } };
}

/** The step that moves a modifier one place up (`by` -1) or down (1) its stack. */
export function moveAsked(o: SceneObject, modifier: number, by: -1 | 1): Asked {
  const at = o.modifiers.findIndex((m) => m.id === modifier);
  const to = at + by;
  if (at < 0) return { why: "That modifier is no longer on the object." };
  if (to < 0) return { why: "It is the first already." };
  if (to >= o.modifiers.length) return { why: "It is the last already." };
  return { op: { op: "modMove", object: o.id, modifier, to } };
}

/** A modifier's numbers in a line, as its row says them while it is folded. */
export function shapeWords(s: ModShape, objects: SceneObject[]): string {
  const name = (id: number) => {
    const o = objects.find((x) => x.id === id);
    return o ? `"${o.name}"` : "an object that is gone";
  };
  switch (s.kind) {
    case "mirror": return `across ${AXIS_NAMES[s.axis] ?? "?"} at ${s.at}`;
    case "array": return `${s.count} copies, ${s.offset.join(", ")} apart`;
    case "bevel": return `edges sharper than ${s.angle}°, ${s.width} wide, ${s.segments} segment${s.segments === 1 ? "" : "s"}`;
    case "subdivide": return `${s.levels} level${s.levels === 1 ? "" : "s"}, ${s.smooth ? "rounded" : "flat"}`;
    case "solidify": return `${s.thickness} thick`;
    case "triangulate": return "every face into triangles";
    case "decimate": return `keeps ${Math.round(s.keep * 1000) / 10}% of the triangles`;
    case "boolean": return `${BOOLEAN_HOWS.find((h) => h.how === s.how)?.label.toLowerCase() ?? s.how} with ${name(s.with)}`;
    case "deform": return `${s.how} by ${s.amount} along ${AXIS_NAMES[s.axis] ?? "?"}`;
    case "shrinkwrap": return `onto ${name(s.onto)}`;
  }
}

// ---- What is drawn of an object that is built ---------------------------------------------------------------------

/** The name the stage draws an object's mesh under, and the stamp it is drawn at: its own mesh, or, for one that is
 *  built, a name of the object's own below zero with the stamp of what is built. */
export function drawnMesh(o: SceneObject): { mesh: number | null; stamp: number } {
  return o.built !== null ? { mesh: -(o.id + 1), stamp: o.built } : { mesh: o.mesh, stamp: o.stamp };
}
/** The object a drawn name below zero is of. */
export const builtObject = (mesh: number): number => -mesh - 1;
/** Whether what was built of `object` at `stamp` is still what the view draws of it. */
export const builtWanted = (objects: SceneObject[], object: number, stamp: number): boolean => objects.find((o) => o.id === object)?.built === stamp;

/** What the studio said of `o` as it is built now, from what it said of each object when the view last drew it. */
export const builtOf = (o: SceneObject, said: ReadonlyMap<number, BuiltSaid>): BuiltSaid | null => {
  const s = said.get(o.id);
  return s && o.built !== null && s.stamp === o.built ? s : null;
};

/** A built object as the studio answers it. */
export interface BuiltRead { said: BuiltSaid; mesh: SourceMesh }

const line = (v: unknown): BuiltLine | null => {
  if (typeof v !== "object" || v === null) return null;
  const { modifier, text } = v as Record<string, unknown>;
  return typeof text === "string" ? { modifier: Number.isInteger(modifier) ? (modifier as number) : null, text } : null;
};
const count = (v: unknown): number => (Number.isInteger(v) && (v as number) >= 0 ? (v as number) : 0);

/** Reads what `scene_built` and `scene_built_seen` answer: how many bytes of text (one word), the text (JSON), then
 *  the mesh as `scene_mesh` sends one. Throws, in words, on bytes that are not that. */
export function readBuilt(buf: ArrayBuffer): BuiltRead {
  const cut = () => new Error("The studio's answer about the built object is cut off.");
  if (buf.byteLength < 4) throw cut();
  const long = new DataView(buf).getUint32(0, true);
  if (4 + long > buf.byteLength) throw cut();
  let said: Record<string, unknown>;
  try {
    said = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(new Uint8Array(buf, 4, long))) as Record<string, unknown>;
  } catch {
    throw new Error("The studio's answer about the built object does not read.");
  }
  // Laid out anew, so that the mesh's numbers start where numbers of their width must.
  const mesh = readMesh(buf.slice(4 + long));
  return {
    said: {
      stamp: count(said.stamp),
      applied: Array.isArray(said.applied) ? said.applied.filter((x): x is number => Number.isInteger(x)) : [],
      notes: Array.isArray(said.notes) ? said.notes.flatMap((n) => line(n) ?? []) : [],
      failed: line(said.failed),
      points: count(said.points),
      faces: count(said.faces),
      triangles: count(said.triangles),
    },
    mesh,
  };
}

/** What a modifier's row says of how it was built: why it failed, that it was not reached, or what it said. */
export function rowSaid(m: Modifier, said: BuiltSaid | null): { state: "built" | "failed" | "notReached" | "off" | "unknown"; lines: string[] } {
  if (!m.view) return { state: "off", lines: [] };
  if (!said) return { state: "unknown", lines: [] };
  if (said.failed?.modifier === m.id) return { state: "failed", lines: [said.failed.text] };
  const lines = said.notes.filter((n) => n.modifier === m.id).map((n) => n.text);
  if (said.applied.includes(m.id)) return { state: "built", lines };
  return said.failed ? { state: "notReached", lines: ["Not built: a modifier before it could not be."] } : { state: "unknown", lines };
}

// ---- A curve ------------------------------------------------------------------------------------------------------

/** A curve as its boxes hold it. */
export interface CurveTexts { points: { at: string[]; width: string; smooth: boolean }[]; closed: boolean; caps: boolean; steps: string; radius: string; sides: string }
/** What is typed over one curve and not made a step yet. */
export interface TypedCurve { object: number; texts: CurveTexts }

export const curveTexts = (c: Curve): CurveTexts => ({
  points: c.points.map((p) => ({ at: p.at.map(String), width: String(p.width), smooth: p.smooth })),
  closed: c.closed, caps: c.caps, steps: String(c.steps), radius: String(c.radius), sides: String(c.sides),
});

/** A new curve as it is added: a gentle arc of three points. */
export const CURVE_START: Curve = {
  points: [{ at: [-1, 0, 0], smooth: true, width: 1 }, { at: [0, 0.5, 0], smooth: true, width: 1 }, { at: [1, 0, 0], smooth: true, width: 1 }],
  closed: false, steps: 8, radius: 0.1, sides: 8, caps: true,
};

/** The curve the boxes ask for, or why they ask for none. The studio checks the limits and says them. */
export function curveAsked(t: CurveTexts): Curve | { why: string } {
  const points: CurvePoint[] = [];
  for (const [i, p] of t.points.entries()) {
    const at = p.at.slice(0, 3).map((x) => typed(x, NaN));
    const width = typed(p.width, NaN);
    if (at.length < 3 || at.some((v) => v === null || Number.isNaN(v))) return { why: `Point ${i + 1} is at three numbers: one of these is none.` };
    if (width === null || Number.isNaN(width)) return { why: `The width at point ${i + 1} is a number.` };
    points.push({ at: at as V3, smooth: p.smooth, width });
  }
  const whole = (text: string, what: string): number | string => {
    const v = typed(text, NaN);
    return v === null || !Number.isInteger(v) ? `${what} is a whole number.` : v;
  };
  const steps = whole(t.steps, "The steps between two points");
  if (typeof steps === "string") return { why: steps };
  const sides = whole(t.sides, "The sides of the tube");
  if (typeof sides === "string") return { why: sides };
  const radius = typed(t.radius, NaN);
  if (radius === null || Number.isNaN(radius)) return { why: "The radius is a number." };
  return { points, closed: t.closed, steps, radius, sides, caps: t.caps };
}

export const textsForCurve = (o: SceneObject, t: TypedCurve | null): CurveTexts | null => (t && t.object === o.id ? t.texts : o.curve ? curveTexts(o.curve) : null);

export function typeCurve(o: SceneObject, next: CurveTexts): TypedCurve | null {
  return o.curve && JSON.stringify(next) === JSON.stringify(curveTexts(o.curve)) ? null : { object: o.id, texts: next };
}

export const curveStill = (objects: SceneObject[], t: TypedCurve | null): TypedCurve | null => (t && objects.find((o) => o.id === t.object)?.curve ? t : null);

/** The step that gives the curve what its boxes hold. */
export function curveSetAsked(o: SceneObject, t: CurveTexts): Asked {
  const curve = curveAsked(t);
  if ("why" in curve) return curve;
  return o.curve && JSON.stringify(curve) === JSON.stringify(o.curve) ? { why: "The curve is like that already." } : { op: { op: "curveSet", object: o.id, curve } };
}

/** The boxes with a point more: after point `after`, halfway to the next one (or as far beyond the last as that lies
 *  from the one before it). */
export function curveWithPoint(t: CurveTexts, after: number): CurveTexts {
  const at = (i: number) => t.points[i]?.at.map((x) => typed(x, 0) ?? 0) ?? [0, 0, 0];
  const [a, b] = [at(after), after + 1 < t.points.length ? at(after + 1) : null];
  const before = at(Math.max(after - 1, 0));
  const next = b ? a.map((v, k) => (v + b[k]!) / 2) : a.map((v, k) => v + (after > 0 ? v - before[k]! : k === 0 ? 1 : 0));
  const like = t.points[after] ?? { width: "1", smooth: true };
  const round = (v: number) => String(Math.round(v * 1e6) / 1e6);
  return { ...t, points: [...t.points.slice(0, after + 1), { at: next.map(round), width: like.width, smooth: like.smooth }, ...t.points.slice(after + 1)] };
}
