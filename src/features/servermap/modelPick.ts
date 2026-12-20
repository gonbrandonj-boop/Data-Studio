// Finding placed models without a picture: a ray against a model's triangles in its instance's frame (Möller–Trumbore,
// both faces), the box around a placed model, and a grid over the game's x and z that gives the instances a ray can
// meet. Pure: the tests run it. Everything here is in client space (the game's x, y, z), not the scene's negated z.

import { buildBvh, nearestHit, type Bvh } from "./pickBvh.ts";

/** A point or a direction in client space. */
export interface V3 { x: number; y: number; z: number }
/** A ray: from `from` along `way` (any length but zero). */
export interface Ray { from: V3; way: V3 }
/** An axis-aligned box: the least x, y, z, then the most. */
export type Box = [number, number, number, number, number, number];
/** A model's triangles in its own frame, part after part (three numbers a vertex, three indices a triangle), and the box
 *  around them. */
export interface Shape { box: Box; parts: { positions: ArrayLike<number>; indices: ArrayLike<number> }[] }

/** Below this a determinant is taken as zero: the ray runs along the triangle's plane. */
const FLAT = 1e-12;
/** Boxes are grown by this much, so a hit on a box's face is never lost to rounding. */
const PAD = 1e-3;
/** The side of a grid cell, in the game's units. */
export const GRID_CELL = 16;
/** A box past this distance from the origin, or over more cells than GRID_MOST_CELLS, is kept out of the cells and given to
 *  every ray instead. */
const GRID_REACH = 1e6;
const GRID_MOST_CELLS = 4096;
/** Cell keys: a cell's x and z, shifted to be positive, side by side in one number. */
const KEY_SHIFT = 2 ** 21;

/** The box around a model's triangles; null when it has none. */
export function shapeOf(parts: Shape["parts"]): Shape | null {
  const box: Box = [Infinity, Infinity, Infinity, -Infinity, -Infinity, -Infinity];
  let any = false;
  for (const { positions, indices } of parts) {
    if (indices.length < 3) continue;
    for (let i = 0; i < indices.length; i++) {
      const at = indices[i]! * 3;
      for (let a = 0; a < 3; a++) {
        const v = positions[at + a]!;
        if (v < box[a]!) box[a] = v;
        if (v > box[a + 3]!) box[a + 3] = v;
      }
      any = true;
    }
  }
  return any && box.every(Number.isFinite) ? { box, parts: parts.filter((p) => p.indices.length >= 3) } : null;
}

/** A scene matrix (three.js's, column after column, z negated: `placed`) in client space: its z row negated. */
export const clientOf = (m: ArrayLike<number>): number[] => Array.from(m, (v, i) => (i % 4 === 2 ? -v : v));

/** The point `m` (column after column) puts `x, y, z` at. */
const apply = (m: ArrayLike<number>, x: number, y: number, z: number): [number, number, number] => [
  m[0]! * x + m[4]! * y + m[8]! * z + m[12]!,
  m[1]! * x + m[5]! * y + m[9]! * z + m[13]!,
  m[2]! * x + m[6]! * y + m[10]! * z + m[14]!,
];

/** The inverse of the affine matrix `m` (column after column); null when it flattens space. */
export function inverted(m: ArrayLike<number>): number[] | null {
  const [a, b, c, , d, e, f, , g, h, k] = Array.from(m);
  const A = e! * k! - f! * h!, B = f! * g! - d! * k!, C = d! * h! - e! * g!;
  const det = a! * A + b! * B + c! * C;
  if (!(Math.abs(det) > FLAT)) return null;
  const s = 1 / det;
  const r = [A * s, (c! * h! - b! * k!) * s, (b! * f! - c! * e!) * s, 0, B * s, (a! * k! - c! * g!) * s, (c! * d! - a! * f!) * s, 0, C * s, (b! * g! - a! * h!) * s, (a! * e! - b! * d!) * s, 0, 0, 0, 0, 1];
  const [tx, ty, tz] = apply(r, m[12]!, m[13]!, m[14]!);
  r[12] = -tx;
  r[13] = -ty;
  r[14] = -tz;
  return r;
}

/** The eight corners of `box` as `m` places it. */
export function boxCorners(box: Box, m: ArrayLike<number>): V3[] {
  const out: V3[] = [];
  for (let c = 0; c < 8; c++) {
    const [x, y, z] = apply(m, box[c & 1 ? 3 : 0], box[c & 2 ? 4 : 1], box[c & 4 ? 5 : 2]);
    out.push({ x, y, z });
  }
  return out;
}

/** The axis-aligned box around `box` as `m` places it. */
export function placedBox(box: Box, m: ArrayLike<number>): Box {
  const out: Box = [Infinity, Infinity, Infinity, -Infinity, -Infinity, -Infinity];
  for (const { x, y, z } of boxCorners(box, m))
    [x, y, z].forEach((v, a) => ((out[a] = Math.min(out[a]!, v)), (out[a + 3] = Math.max(out[a + 3]!, v))));
  return out;
}

/** Where along the ray (`o` + t `d`) it is inside `box` grown by PAD: [enter, leave] with enter at least 0; null if never. */
export function throughBox(box: Box, o: ArrayLike<number>, d: ArrayLike<number>): [number, number] | null {
  let enter = 0, leave = Infinity;
  for (let a = 0; a < 3; a++) {
    const lo = box[a]! - PAD, hi = box[a + 3]! + PAD;
    if (d[a] === 0) {
      if (o[a]! < lo || o[a]! > hi) return null;
      continue;
    }
    const t1 = (lo - o[a]!) / d[a]!, t2 = (hi - o[a]!) / d[a]!;
    enter = Math.max(enter, Math.min(t1, t2));
    leave = Math.min(leave, Math.max(t1, t2));
    if (enter > leave) return null;
  }
  return [enter, leave];
}

/** Möller–Trumbore, both faces: where along `o` + t `d` the triangle a, b, c (vertex offsets into `p`) is met, t >= 0;
 *  null when it is missed or the ray runs along its plane. */
export function hitTriangle(p: ArrayLike<number>, a: number, b: number, c: number, o: ArrayLike<number>, d: ArrayLike<number>): number | null {
  const ax = p[a]!, ay = p[a + 1]!, az = p[a + 2]!;
  const e1x = p[b]! - ax, e1y = p[b + 1]! - ay, e1z = p[b + 2]! - az;
  const e2x = p[c]! - ax, e2y = p[c + 1]! - ay, e2z = p[c + 2]! - az;
  const px = d[1]! * e2z - d[2]! * e2y, py = d[2]! * e2x - d[0]! * e2z, pz = d[0]! * e2y - d[1]! * e2x;
  const det = e1x * px + e1y * py + e1z * pz;
  if (!(Math.abs(det) > FLAT)) return null;
  const inv = 1 / det, sx = o[0]! - ax, sy = o[1]! - ay, sz = o[2]! - az;
  const u = (sx * px + sy * py + sz * pz) * inv;
  if (u < 0 || u > 1) return null;
  const qx = sy * e1z - sz * e1y, qy = sz * e1x - sx * e1z, qz = sx * e1y - sy * e1x;
  const v = (d[0]! * qx + d[1]! * qy + d[2]! * qz) * inv;
  if (v < 0 || u + v > 1) return null;
  const t = (e2x * qx + e2y * qy + e2z * qz) * inv;
  return t >= 0 ? t : null;
}

/** Where along `ray` (in units of its `way`) the first triangle of `shape` placed by the client matrix `m` is met; null
 *  when none is. The ray is taken into the instance's frame, so a turned or mirrored instance is met as drawn. */
export function hitShape(shape: Shape, m: ArrayLike<number>, ray: Ray): number | null {
  const inv = inverted(m);
  if (!inv) return null;
  const o = apply(inv, ray.from.x, ray.from.y, ray.from.z);
  const d = [inv[0]! * ray.way.x + inv[4]! * ray.way.y + inv[8]! * ray.way.z, inv[1]! * ray.way.x + inv[5]! * ray.way.y + inv[9]! * ray.way.z, inv[2]! * ray.way.x + inv[6]! * ray.way.y + inv[10]! * ray.way.z];
  if (!throughBox(shape.box, o, d)) return null;
  const bvh = bvhOf(shape);
  return bvh ? nearestHit(bvh, o, d, hitTriangle) : null;
}

/** The hierarchies built so far, by shape, with the triangle count they were built from (a shape whose parts changed is rebuilt). */
const hierarchies = new WeakMap<Shape, { bvh: Bvh | null; triangles: number }>();

/** `shape`'s hierarchy, built on its first pick and kept. */
function bvhOf(shape: Shape): Bvh | null {
  const triangles = shape.parts.reduce((n, p) => n + Math.floor(p.indices.length / 3), 0), kept = hierarchies.get(shape);
  if (kept && kept.triangles === triangles) return kept.bvh;
  const bvh = buildBvh(shape.parts);
  hierarchies.set(shape, { bvh, triangles });
  return bvh;
}

/** `hitShape` the plain way, every triangle in turn: what the hierarchy must equal (the tests compare them). */
export function hitShapeLinear(shape: Shape, m: ArrayLike<number>, ray: Ray): number | null {
  const inv = inverted(m);
  if (!inv) return null;
  const o = apply(inv, ray.from.x, ray.from.y, ray.from.z);
  const d = [inv[0]! * ray.way.x + inv[4]! * ray.way.y + inv[8]! * ray.way.z, inv[1]! * ray.way.x + inv[5]! * ray.way.y + inv[9]! * ray.way.z, inv[2]! * ray.way.x + inv[6]! * ray.way.y + inv[10]! * ray.way.z];
  if (!throughBox(shape.box, o, d)) return null;
  let best: number | null = null;
  for (const { positions, indices } of shape.parts)
    for (let i = 0; i + 2 < indices.length; i += 3) {
      const t = hitTriangle(positions, indices[i]! * 3, indices[i + 1]! * 3, indices[i + 2]! * 3, o, d);
      if (t !== null && (best === null || t < best)) best = t;
    }
  return best;
}

/** A uniform grid over x and z of items by their boxes: `along` gives every item whose box a ray can pass through (and
 *  some more), walking only the cells under the ray. */
export class Grid<T> {
  private cells = new Map<number, Set<T>>();
  /** Each item's cells: least x, least z, most x, most z; null when it is in `everywhere`. */
  private spans = new Map<T, [number, number, number, number] | null>();
  private everywhere = new Set<T>();
  /** The box around every item in the cells (it never shrinks). */
  private bounds: Box | null = null;

  private readonly side: number;

  constructor(side = GRID_CELL) {
    this.side = side;
  }

  get size(): number {
    return this.spans.size;
  }

  /** `item` at `box`, wherever it was before. */
  put(item: T, box: Box): void {
    this.drop(item);
    const span = this.spanOf(box);
    this.spans.set(item, span);
    if (!span) return void this.everywhere.add(item);
    for (let x = span[0]; x <= span[2]; x++)
      for (let z = span[1]; z <= span[3]; z++) {
        const key = (x + KEY_SHIFT) * KEY_SHIFT * 2 + (z + KEY_SHIFT), cell = this.cells.get(key);
        if (cell) cell.add(item);
        else this.cells.set(key, new Set([item]));
      }
    const b = (this.bounds ??= [...box]);
    for (let a = 0; a < 3; a++) ((b[a] = Math.min(b[a]!, box[a]!)), (b[a + 3] = Math.max(b[a + 3]!, box[a + 3]!)));
  }

  drop(item: T): void {
    const span = this.spans.get(item);
    if (span === undefined) return;
    this.spans.delete(item);
    if (!span) return void this.everywhere.delete(item);
    for (let x = span[0]; x <= span[2]; x++)
      for (let z = span[1]; z <= span[3]; z++) {
        const key = (x + KEY_SHIFT) * KEY_SHIFT * 2 + (z + KEY_SHIFT), cell = this.cells.get(key);
        if (cell && cell.delete(item) && cell.size === 0) this.cells.delete(key);
      }
  }

  /** The items whose cells `ray` crosses inside the box around all, and those kept out of the cells. */
  along(ray: Ray): Set<T> {
    const out = new Set(this.everywhere), o = [ray.from.x, ray.from.y, ray.from.z], d = [ray.way.x, ray.way.y, ray.way.z];
    const span = this.bounds && throughBox(this.bounds, o, d);
    if (!span) return out;
    const [t0, t1] = span, s = this.side, at = (t: number, a: number) => Math.floor((o[a]! + d[a]! * t) / s);
    let x = at(t0, 0), z = at(t0, 2);
    const ex = at(t1, 0), ez = at(t1, 2), sx = Math.sign(d[0]!), sz = Math.sign(d[2]!);
    const next = (c: number, step: number, a: number) => (step === 0 ? Infinity : ((c + (step > 0 ? 1 : 0)) * s - o[a]!) / d[a]!);
    let tx = next(x, sx, 0), tz = next(z, sz, 2);
    const dx = sx === 0 ? Infinity : s / Math.abs(d[0]!), dz = sz === 0 ? Infinity : s / Math.abs(d[2]!);
    // Exactly |ex - x| + |ez - z| steps in exact numbers; a few more allowed for rounding.
    for (let steps = Math.abs(ex - x) + Math.abs(ez - z) + 2; steps >= 0; steps--) {
      this.cells.get((x + KEY_SHIFT) * KEY_SHIFT * 2 + (z + KEY_SHIFT))?.forEach((item) => out.add(item));
      if (Math.min(tx, tz) > t1) break;
      if (tx <= tz) ((x += sx), (tx += dx));
      else ((z += sz), (tz += dz));
    }
    return out;
  }

  /** The cells `box` covers; null when it is too far or too big for them. */
  private spanOf(box: Box): [number, number, number, number] | null {
    if (!box.every((v) => Number.isFinite(v) && Math.abs(v) < GRID_REACH)) return null;
    const s = this.side, span: [number, number, number, number] = [Math.floor((box[0] - PAD) / s), Math.floor((box[2] - PAD) / s), Math.floor((box[3] + PAD) / s), Math.floor((box[5] + PAD) / s)];
    return (span[2] - span[0] + 1) * (span[3] - span[1] + 1) > GRID_MOST_CELLS ? null : span;
  }
}
