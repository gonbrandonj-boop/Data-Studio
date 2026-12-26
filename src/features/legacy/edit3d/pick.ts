// Picking in the editing view: which point, edge or face lies under the pointer, and which lie in a dragged box.
// Everything is in the file's own axes; the view gives the matrix that takes them to the screen and its inverse
// (column-major, as three.js keeps them). No React, no three.js.

import type { Drawn, SourceMesh } from "./wire.ts";

export type V3 = [number, number, number];
export interface Ray { from: V3; dir: V3 }
export interface View {
  /** File space to clip space, and back. */
  mvp: ArrayLike<number>;
  inv: ArrayLike<number>;
  /** The drawing's size in CSS pixels. */
  width: number;
  height: number;
}

export const sub = (a: V3, b: V3): V3 => [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
export const add = (a: V3, b: V3): V3 => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
export const times = (a: V3, by: number): V3 => [a[0] * by, a[1] * by, a[2] * by];
export const dot = (a: V3, b: V3): number => a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
export const cross = (a: V3, b: V3): V3 => [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
export const length = (a: V3): number => Math.hypot(a[0], a[1], a[2]);
export const unit = (a: V3): V3 => {
  const l = length(a);
  return l > 0 ? times(a, 1 / l) : [0, 0, 0];
};

function through(m: ArrayLike<number>, x: number, y: number, z: number): [number, number, number, number] {
  return [
    m[0]! * x + m[4]! * y + m[8]! * z + m[12]!,
    m[1]! * x + m[5]! * y + m[9]! * z + m[13]!,
    m[2]! * x + m[6]! * y + m[10]! * z + m[14]!,
    m[3]! * x + m[7]! * y + m[11]! * z + m[15]!,
  ];
}

/** Where `p` is drawn: its pixel and its depth (-1 nearest, 1 farthest); null behind the eye. */
export function toScreen(view: View, p: V3): V3 | null {
  const [x, y, z, w] = through(view.mvp, p[0], p[1], p[2]);
  if (!(w > 1e-9)) return null;
  return [(x / w + 1) * 0.5 * view.width, (1 - y / w) * 0.5 * view.height, z / w];
}

/** The ray under the pixel (`x`, `y`), from the near plane on. */
export function rayAt(view: View, x: number, y: number): Ray {
  const at = (depth: number): V3 => {
    const [a, b, c, w] = through(view.inv, (x / view.width) * 2 - 1, 1 - (y / view.height) * 2, depth);
    return [a / w, b / w, c / w];
  };
  const from = at(-1);
  return { from, dir: unit(sub(at(1), from)) };
}

export const pointAt = (m: SourceMesh, i: number): V3 => [m.positions[i * 3]!, m.positions[i * 3 + 1]!, m.positions[i * 3 + 2]!];

/** How far along `ray` it crosses the triangle `a`, `b`, `c` (from either side); null where it does not. */
export function crossing(ray: Ray, a: V3, b: V3, c: V3): number | null {
  const [e1, e2] = [sub(b, a), sub(c, a)];
  const p = cross(ray.dir, e2), det = dot(e1, p);
  if (Math.abs(det) < 1e-12) return null;
  const s = sub(ray.from, a), u = dot(s, p) / det;
  if (u < 0 || u > 1) return null;
  const q = cross(s, e1), v = dot(ray.dir, q) / det;
  if (v < 0 || u + v > 1) return null;
  const t = dot(e2, q) / det;
  return t > 0 ? t : null;
}

/** The point (an index) at corner `k` (0 to 2) of the triangle `t`. */
const at3 = (m: SourceMesh, d: Drawn, t: number, k: number): number => m.cornerPoint[d.triangles[t * 3 + k]!]!;
/** Whether the triangle `t` has the point `i` for a corner. */
const touches = (m: SourceMesh, d: Drawn, t: number, i: number): boolean => at3(m, d, t, 0) === i || at3(m, d, t, 1) === i || at3(m, d, t, 2) === i;

/** The first triangle `ray` crosses and how far along. `without`: the triangles that do not count. `among`: the only
 *  ones asked, for a caller that knows which can lie under the ray ([`underPixels`]). */
export function firstHit(m: SourceMesh, d: Drawn, ray: Ray, without?: (triangle: number) => boolean, among?: ArrayLike<number>): { triangle: number; far: number } | null {
  let best: { triangle: number; far: number } | null = null;
  const count = among ? among.length : d.triangleFace.length;
  for (let n = 0; n < count; n++) {
    const t = among ? among[n]! : n;
    if (without?.(t)) continue;
    const far = crossing(ray, pointAt(m, at3(m, d, t, 0)), pointAt(m, at3(m, d, t, 1)), pointAt(m, at3(m, d, t, 2)));
    if (far !== null && (!best || far < best.far)) best = { triangle: t, far };
  }
  return best;
}

/** The face (an index) under the pixel; null over none. */
export function pickFace(view: View, m: SourceMesh, d: Drawn, x: number, y: number): number | null {
  const hit = firstHit(m, d, rayAt(view, x, y));
  return hit ? d.triangleFace[hit.triangle]! : null;
}

/** The UV of the place on the mesh under the pixel, and its face (an index); null over no face. */
export function uvAt(view: View, m: SourceMesh, d: Drawn, x: number, y: number): { uv: [number, number]; face: number } | null {
  const ray = rayAt(view, x, y);
  const hit = firstHit(m, d, ray);
  if (!hit) return null;
  const corners = [d.triangles[hit.triangle * 3]!, d.triangles[hit.triangle * 3 + 1]!, d.triangles[hit.triangle * 3 + 2]!] as const;
  const [a, b, c] = [pointAt(m, m.cornerPoint[corners[0]]!), pointAt(m, m.cornerPoint[corners[1]]!), pointAt(m, m.cornerPoint[corners[2]]!)];
  const [ab, ac, to] = [sub(b, a), sub(c, a), sub(add(ray.from, times(ray.dir, hit.far)), a)];
  const [bb, bc, cc, tb, tc] = [dot(ab, ab), dot(ab, ac), dot(ac, ac), dot(to, ab), dot(to, ac)];
  const den = bb * cc - bc * bc;
  if (Math.abs(den) < 1e-18) return null;
  const [wb, wc] = [(cc * tb - bc * tc) / den, (bb * tc - bc * tb) / den];
  const weights = [1 - wb - wc, wb, wc];
  const at = (k: number) => weights.reduce((sum, w, i) => sum + w * m.cornerUv[corners[i]! * 2 + k]!, 0);
  return { uv: [at(0), at(1)], face: d.triangleFace[hit.triangle]! };
}

/** The triangles that can lie under each pixel of the view: many rays through one view each ask only those. */
export type UnderPixels = (x: number, y: number) => ArrayLike<number>;
const CELL = 16;

/** Sorts the triangles into squares of `CELL` pixels by the box each is drawn in. One that reaches behind the eye has
 *  no such box and is in every square. What lies outside the view is in the squares along its border. */
export function underPixels(view: View, m: SourceMesh, d: Drawn): UnderPixels {
  const [cols, rows] = [Math.max(1, Math.ceil(view.width / CELL)), Math.max(1, Math.ceil(view.height / CELL))];
  const cells: number[][] = Array.from({ length: cols * rows }, () => []);
  const cell = (v: number, count: number) => Math.min(count - 1, Math.max(0, Math.floor(v / CELL)));
  const drawn = Array.from(m.pointIds, (_, i) => toScreen(view, pointAt(m, i)));
  for (let t = 0; t < d.triangleFace.length; t++) {
    const [a, b, c] = [drawn[at3(m, d, t, 0)], drawn[at3(m, d, t, 1)], drawn[at3(m, d, t, 2)]];
    const whole = !a || !b || !c;
    // A pixel more on every side: the rounding of the drawing never leaves out a triangle that is there.
    const [left, right] = whole ? [0, cols - 1] : [cell(Math.min(a[0], b[0], c[0]) - 1, cols), cell(Math.max(a[0], b[0], c[0]) + 1, cols)];
    const [top, bottom] = whole ? [0, rows - 1] : [cell(Math.min(a[1], b[1], c[1]) - 1, rows), cell(Math.max(a[1], b[1], c[1]) + 1, rows)];
    for (let r = top; r <= bottom; r++) for (let k = left; k <= right; k++) cells[r * cols + k]!.push(t);
  }
  return (x, y) => cells[cell(y, rows) * cols + cell(x, cols)]!;
}

/** Whether a face of the mesh lies between the eye and the place `on`. `without`: the triangles that do not count,
 *  such as those the place is on. Behind the eye everything is hidden. */
function covered(view: View, m: SourceMesh, d: Drawn, on: V3, without: (triangle: number) => boolean, under?: UnderPixels): boolean {
  const at = toScreen(view, on);
  if (!at) return true;
  const ray = rayAt(view, at[0], at[1]);
  const far = dot(sub(on, ray.from), ray.dir);
  const hit = firstHit(m, d, ray, without, under?.(at[0], at[1]));
  return !!hit && hit.far < far - Math.max(1e-6, Math.abs(far) * 1e-5);
}

/** Whether a face lies between the eye and the point `i`; its own do not. `without`: more triangles that do not count. */
export const pointHidden = (view: View, m: SourceMesh, d: Drawn, i: number, without?: (triangle: number) => boolean, under?: UnderPixels): boolean =>
  covered(view, m, d, pointAt(m, i), (t) => touches(m, d, t, i) || !!without?.(t), under);

/** Whether a face lies between the eye and the place `on` of the edge between the points `i` and `j`; the faces beside
 *  the edge do not. */
export const edgeHidden = (view: View, m: SourceMesh, d: Drawn, i: number, j: number, on: V3, without?: (triangle: number) => boolean, under?: UnderPixels): boolean =>
  covered(view, m, d, on, (t) => (touches(m, d, t, i) && touches(m, d, t, j)) || !!without?.(t), under);

/** Whether another face lies between the eye and the middle of the face `f` (an index). */
export function faceHidden(view: View, m: SourceMesh, d: Drawn, f: number, under?: UnderPixels): boolean {
  const n = m.faceCount[f]!;
  let mid: V3 = [0, 0, 0];
  for (let k = 0; k < n; k++) mid = add(mid, pointAt(m, m.cornerPoint[m.faceFirst[f]! + k]!));
  return covered(view, m, d, times(mid, 1 / n), (t) => d.triangleFace[t] === f, under);
}

/** The point (an index) drawn within `reach` pixels of (`x`, `y`): the closest on the screen, and of two as close
 *  the nearer. `seen`: only one no face hides. */
export function pickPoint(view: View, m: SourceMesh, d: Drawn, x: number, y: number, reach: number, seen: boolean): number | null {
  const near: { i: number; at: V3; off: number }[] = [];
  for (let i = 0; i < m.pointIds.length; i++) {
    const at = toScreen(view, pointAt(m, i));
    if (!at || at[2] < -1 || at[2] > 1) continue;
    const off = Math.hypot(at[0] - x, at[1] - y);
    if (off <= reach) near.push({ i, at, off });
  }
  near.sort((a, b) => a.off - b.off || a.at[2] - b.at[2]);
  for (const one of near) if (!seen || !pointHidden(view, m, d, one.i)) return one.i;
  return null;
}

/** How far the pixel (`x`, `y`) is from the drawn line `a`-`b`, and where along it (0 at `a`, 1 at `b`). */
export function offLine(a: V3, b: V3, x: number, y: number): { off: number; along: number } {
  const [dx, dy] = [b[0] - a[0], b[1] - a[1]];
  const len = dx * dx + dy * dy;
  const along = len > 0 ? Math.min(1, Math.max(0, ((x - a[0]) * dx + (y - a[1]) * dy) / len)) : 0;
  return { off: Math.hypot(a[0] + dx * along - x, a[1] + dy * along - y), along };
}

/** The edge (an index into `d.edges`) drawn within `reach` pixels of (`x`, `y`); `seen`: only where no face hides
 *  the place on it under the pointer. */
export function pickEdge(view: View, m: SourceMesh, d: Drawn, x: number, y: number, reach: number, seen: boolean): number | null {
  const near: { e: number; off: number; depth: number; along: number }[] = [];
  for (let e = 0; e < d.edges.length / 2; e++) {
    const [a, b] = [toScreen(view, pointAt(m, d.edges[e * 2]!)), toScreen(view, pointAt(m, d.edges[e * 2 + 1]!))];
    if (!a || !b) continue;
    const { off, along } = offLine(a, b, x, y);
    if (off <= reach) near.push({ e, off, along, depth: a[2] + (b[2] - a[2]) * along });
  }
  near.sort((p, q) => p.off - q.off || p.depth - q.depth);
  for (const one of near) {
    if (!seen) return one.e;
    const [i, j] = [d.edges[one.e * 2]!, d.edges[one.e * 2 + 1]!];
    const [a, b] = [pointAt(m, i), pointAt(m, j)];
    const on = add(a, times(sub(b, a), one.along));
    const ray = rayAt(view, x, y);
    const far = dot(sub(on, ray.from), ray.dir);
    // A face beside the edge is not in front of it.
    const hit = firstHit(m, d, ray);
    const beside = hit && (d.edgeFaces[one.e * 2] === d.triangleFace[hit.triangle] || d.edgeFaces[one.e * 2 + 1] === d.triangleFace[hit.triangle]);
    if (!hit || beside || hit.far >= far - Math.max(1e-6, Math.abs(far) * 1e-3)) return one.e;
  }
  return null;
}

export interface Box { left: number; top: number; right: number; bottom: number }

/** Whether the face `f` (an index) is turned to the eye: its corners' normals, summed, point against the ray to its
 *  middle. */
export function facing(view: View, m: SourceMesh, f: number): boolean {
  const n: V3 = [0, 0, 0], mid: V3 = [0, 0, 0], count = m.faceCount[f]!;
  for (let k = 0; k < count; k++) {
    const c = m.faceFirst[f]! + k, p = m.cornerPoint[c]!;
    for (let a = 0; a < 3; a++) {
      n[a]! += m.cornerNormal[c * 3 + a]!;
      mid[a]! += m.positions[p * 3 + a]! / count;
    }
  }
  const at = toScreen(view, mid);
  if (!at) return false;
  return dot(n, rayAt(view, at[0], at[1]).dir) < 0;
}

/** What lies in the dragged box, as indices: points, edges (both ends in it) or faces (every corner in it).
 *  `front`: only what belongs to a face turned to the eye. */
export const inBox = (view: View, m: SourceMesh, d: Drawn, box: Box, mode: "point" | "edge" | "face", front: boolean): number[] =>
  whollyIn(view, m, d, (x, y) => x >= box.left && x <= box.right && y >= box.top && y <= box.bottom, mode, front);

export type Outline = readonly (readonly [number, number])[];

/** Which side of the line from `a` to `b` the pixel lies on: above 0, below 0, or 0 on the line. */
const sideOf = (a: readonly [number, number], b: readonly [number, number], x: number, y: number): number => (b[0] - a[0]) * (y - a[1]) - (b[1] - a[1]) * (x - a[0]);

/** Whether the pixel (`x`, `y`) lies inside the outline, closed from its last point to its first: a line from it to
 *  the side crosses the outline an odd number of times. A place on the outline itself is outside. */
export function insideOutline(outline: Outline, x: number, y: number): boolean {
  if (outline.length < 3) return false;
  let inside = false;
  for (let k = 0, last = outline.length - 1; k < outline.length; last = k++) {
    const [a, b] = [outline[last]!, outline[k]!];
    const side = sideOf(a, b, x, y);
    if (side === 0 && x >= Math.min(a[0], b[0]) && x <= Math.max(a[0], b[0]) && y >= Math.min(a[1], b[1]) && y <= Math.max(a[1], b[1])) return false;
    if (a[1] > y !== b[1] > y && side > 0 === b[1] > a[1]) inside = !inside;
  }
  return inside;
}

/** Whether the outline goes round anything: it has three points that are not on one line. */
function hasArea(outline: Outline): boolean {
  const a = outline[0];
  const b = a && outline.find((p) => p[0] !== a[0] || p[1] !== a[1]);
  return !!a && !!b && outline.some((p) => sideOf(a, b, p[0], p[1]) !== 0);
}

/** What lies wholly inside the drawn outline, as indices, by the box's rule. `seen`: only what belongs to a face
 *  turned to the eye and lies behind no nearer face: the point itself, the middle of an edge or of a face. */
export function inLasso(view: View, m: SourceMesh, d: Drawn, outline: Outline, mode: "point" | "edge" | "face", seen: boolean): number[] {
  if (!hasArea(outline)) return [];
  const got = whollyIn(view, m, d, (x, y) => insideOutline(outline, x, y), mode, seen);
  if (!seen || !got.length) return got;
  const under = underPixels(view, m, d);
  if (mode === "point") return got.filter((i) => !pointHidden(view, m, d, i, undefined, under));
  if (mode === "face") return got.filter((f) => !faceHidden(view, m, d, f, under));
  return got.filter((e) => {
    const [i, j] = [d.edges[e * 2]!, d.edges[e * 2 + 1]!];
    return !edgeHidden(view, m, d, i, j, times(add(pointAt(m, i), pointAt(m, j)), 0.5), undefined, under);
  });
}

/** What is drawn wholly where `within` says, as indices: points, edges (both ends) or faces (every corner). `front`:
 *  only what belongs to a face turned to the eye. */
function whollyIn(view: View, m: SourceMesh, d: Drawn, within: (x: number, y: number) => boolean, mode: "point" | "edge" | "face", front: boolean): number[] {
  const inside = new Uint8Array(m.pointIds.length);
  for (let i = 0; i < inside.length; i++) {
    const at = toScreen(view, pointAt(m, i));
    if (at && at[2] >= -1 && at[2] <= 1 && within(at[0], at[1])) inside[i] = 1;
  }
  const turned = front ? Uint8Array.from({ length: m.faceIds.length }, (_, f) => (facing(view, m, f) ? 1 : 0)) : null;
  const out: number[] = [];
  if (mode === "face") {
    for (let f = 0; f < m.faceIds.length; f++) {
      if (turned && !turned[f]) continue;
      let all = true;
      for (let k = 0; k < m.faceCount[f]! && all; k++) all = inside[m.cornerPoint[m.faceFirst[f]! + k]!] === 1;
      if (all) out.push(f);
    }
    return out;
  }
  if (mode === "edge") {
    for (let e = 0; e < d.edges.length / 2; e++) {
      if (!inside[d.edges[e * 2]!] || !inside[d.edges[e * 2 + 1]!]) continue;
      const [f, g] = [d.edgeFaces[e * 2]!, d.edgeFaces[e * 2 + 1]!];
      if (!turned || turned[f] || (g >= 0 && turned[g])) out.push(e);
    }
    return out;
  }
  let shown: Uint8Array | null = null;
  if (turned) {
    shown = new Uint8Array(inside.length);
    for (let f = 0; f < m.faceIds.length; f++) if (turned[f]) for (let k = 0; k < m.faceCount[f]!; k++) shown[m.cornerPoint[m.faceFirst[f]! + k]!] = 1;
  }
  for (let i = 0; i < inside.length; i++) if (inside[i] && (!shown || shown[i])) out.push(i);
  return out;
}
