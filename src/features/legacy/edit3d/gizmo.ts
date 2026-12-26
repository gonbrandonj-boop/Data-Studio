// The handles that move, turn and scale what is selected, and the numbers they give: which handle is under the
// pointer, how far a drag took it, and the matrix (three rows of four, the file's axes) that the step is made with.
// No React, no three.js.

import { add, cross, dot, edgeHidden, firstHit, length, offLine, pointAt, pointHidden, rayAt, sub, times, toScreen, unit, type Ray, type V3, type View } from "./pick.ts";
import type { Drawn, SourceMesh } from "./wire.ts";

export type Tool = "select" | "move" | "turn" | "scale";
/** A handle: one of the file's three axes, or (scale) all three at once. */
export type Handle = 0 | 1 | 2 | "all";
/** Three rows of four: a point `p` goes to `rows · (p, 1)`. */
export type M34 = [[number, number, number, number], [number, number, number, number], [number, number, number, number]];

export const AXIS: [V3, V3, V3] = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
export const AXIS_NAME = ["X", "Y", "Z"] as const;
export const IDENTITY: M34 = [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0]];
/** The points a ring is drawn and picked by. */
export const RING = 64;
/** The smallest factor a scale gives: a mesh is never turned inside out or made flat by a drag. */
export const LEAST_SCALE = 0.01;

/** The ring about axis `k` at `pivot`, `size` wide: `RING` points. */
export function ring(pivot: V3, size: number, k: 0 | 1 | 2): V3[] {
  const [u, v] = [AXIS[(k + 1) % 3]!, AXIS[(k + 2) % 3]!];
  return Array.from({ length: RING }, (_, i) => {
    const a = (i / RING) * Math.PI * 2;
    return add(pivot, add(times(u, Math.cos(a) * size), times(v, Math.sin(a) * size)));
  });
}

/** The handle of `tool` drawn within `reach` pixels of (`x`, `y`); null over none. */
export function hitHandle(view: View, tool: Tool, pivot: V3, size: number, x: number, y: number, reach: number): Handle | null {
  if (tool === "select") return null;
  const centre = toScreen(view, pivot);
  if (!centre) return null;
  if (tool === "scale" && Math.hypot(centre[0] - x, centre[1] - y) <= reach) return "all";
  let best: { handle: Handle; off: number } | null = null;
  for (const k of [0, 1, 2] as const) {
    let off = Infinity;
    if (tool === "turn") {
      const pts = ring(pivot, size, k).map((p) => toScreen(view, p));
      for (let i = 0; i < pts.length; i++) {
        const [a, b] = [pts[i], pts[(i + 1) % pts.length]];
        if (a && b) off = Math.min(off, offLine(a, b, x, y).off);
      }
    } else {
      const end = toScreen(view, add(pivot, times(AXIS[k], size)));
      if (end) off = offLine(centre, end, x, y).off;
    }
    if (off <= reach && (!best || off < best.off)) best = { handle: k, off };
  }
  return best?.handle ?? null;
}

/** How far along the line through `pivot` in direction `axis` the place lies that is closest to `ray`. */
export function alongAxis(pivot: V3, axis: V3, ray: Ray): number | null {
  const w = sub(pivot, ray.from);
  const [b, d, e] = [dot(axis, ray.dir), dot(axis, w), dot(ray.dir, w)];
  const denom = 1 - b * b;
  return Math.abs(denom) < 1e-6 ? null : (b * e - d) / denom;
}

/** The angle, in radians, from where `from` meets the plane across `axis` at `pivot` to where `to` meets it; null
 *  where the plane is seen edge on. */
export function aboutAxis(pivot: V3, axis: V3, from: Ray, to: Ray): number | null {
  const meet = (ray: Ray): V3 | null => {
    const steep = dot(ray.dir, axis);
    if (Math.abs(steep) < 0.08) return null;
    return sub(add(ray.from, times(ray.dir, dot(sub(pivot, ray.from), axis) / steep)), pivot);
  };
  const [a, b] = [meet(from), meet(to)];
  if (!a || !b || length(a) < 1e-9 || length(b) < 1e-9) return null;
  return Math.atan2(dot(cross(a, b), axis), dot(a, b));
}

/** `value` on the nearest multiple of `step`, to nine decimals (0.3, not 0.30000000000000004); as it is when `step`
 *  is none. */
export const snapped = (value: number, step: number | null): number => (step && step > 0 ? Number((Math.round(value / step) * step).toFixed(9)) : value);

export const moveBy = (by: V3): M34 => [[1, 0, 0, by[0]], [0, 1, 0, by[1]], [0, 0, 1, by[2]]];

/** A turn by `radians` about axis `k` through `pivot`. */
export function turnAbout(pivot: V3, k: 0 | 1 | 2, radians: number): M34 {
  const [c, s] = [Math.cos(radians), Math.sin(radians)];
  const [u, v] = [(k + 1) % 3, (k + 2) % 3];
  const rows = [[1, 0, 0], [0, 1, 0], [0, 0, 1]];
  rows[u]![u] = c;
  rows[u]![v] = -s;
  rows[v]![u] = s;
  rows[v]![v] = c;
  return about(pivot, rows);
}

/** A scale by `factors` along the file's axes, about `pivot`. */
export const scaleAbout = (pivot: V3, factors: V3): M34 => about(pivot, [[factors[0], 0, 0], [0, factors[1], 0], [0, 0, factors[2]]]);

function about(pivot: V3, rows: number[][]): M34 {
  const row = (k: number): [number, number, number, number] => {
    const r = rows[k]!;
    return [r[0]!, r[1]!, r[2]!, pivot[k]! - (r[0]! * pivot[0] + r[1]! * pivot[1] + r[2]! * pivot[2])];
  };
  return [row(0), row(1), row(2)];
}

export const through = (m: M34, p: V3): V3 => [0, 1, 2].map((k) => m[k]![0] * p[0] + m[k]![1] * p[1] + m[k]![2] * p[2] + m[k]![3]) as V3;

export const isIdentity = (m: M34): boolean => m.every((row, k) => row.every((v, j) => v === (j === k ? 1 : 0)));

/** A drag of a handle, from the pointer where it began. */
export interface Drag { tool: Tool; handle: Handle; pivot: V3; size: number; x: number; y: number }
export interface Steps { move: number | null; turnDegrees: number | null; scale: number | null }

/** The matrix a drag gives with the pointer at (`x`, `y`), and what it is in words ("X +0.25", "Z 30°"). Null while
 *  the drag gives nothing (a handle seen end on). */
export function dragged(view: View, d: Drag, x: number, y: number, steps: Steps): { m: M34; words: string } | null {
  const [from, to] = [rayAt(view, d.x, d.y), rayAt(view, x, y)];
  const short = (n: number) => String(Math.round(n * 10000) / 10000);
  if (d.tool === "move" && d.handle !== "all") {
    const [a, b] = [alongAxis(d.pivot, AXIS[d.handle], from), alongAxis(d.pivot, AXIS[d.handle], to)];
    if (a === null || b === null) return null;
    const by = snapped(b - a, steps.move);
    return { m: moveBy(times(AXIS[d.handle], by)), words: `${AXIS_NAME[d.handle]} ${by >= 0 ? "+" : ""}${short(by)}` };
  }
  if (d.tool === "turn" && d.handle !== "all") {
    // Seen edge on, the ring is turned by the pointer's way across the screen.
    const angle = aboutAxis(d.pivot, AXIS[d.handle], from, to) ?? (x - d.x + (d.y - y)) * 0.01;
    const degrees = snapped((angle * 180) / Math.PI, steps.turnDegrees);
    return { m: turnAbout(d.pivot, d.handle, (degrees * Math.PI) / 180), words: `${AXIS_NAME[d.handle]} ${short(degrees)}°` };
  }
  if (d.tool === "scale") {
    let factor: number;
    if (d.handle === "all") {
      const centre = toScreen(view, d.pivot);
      if (!centre) return null;
      const began = Math.hypot(d.x - centre[0], d.y - centre[1]);
      // From the middle itself: each 100 pixels to the right doubles.
      factor = began < 4 ? 2 ** ((x - d.x) / 100) : Math.hypot(x - centre[0], y - centre[1]) / began;
    } else {
      const [a, b] = [alongAxis(d.pivot, AXIS[d.handle], from), alongAxis(d.pivot, AXIS[d.handle], to)];
      if (a === null || b === null || Math.abs(a) < d.size * 0.05) return null;
      factor = b / a;
    }
    factor = Math.max(LEAST_SCALE, snapped(factor, steps.scale));
    const factors: V3 = d.handle === "all" ? [factor, factor, factor] : (AXIS[d.handle].map((on) => (on ? factor : 1)) as V3);
    return { m: scaleAbout(d.pivot, factors), words: `${d.handle === "all" ? "All" : AXIS_NAME[d.handle]} ×${short(factor)}` };
  }
  return null;
}

/** What a dragged move is brought to: nothing, the multiples of a typed size, or what the pointer is over. */
export type SnapTo = "off" | "grid" | "points" | "edges" | "faces";
/** What a drag moves, by index: 1 for each point that moves, and for each triangle of a face with such a point. */
export interface Moving { points: Uint8Array; triangles: Uint8Array }

export function movingOf(m: SourceMesh, d: Drawn, moved: ArrayLike<number>): Moving {
  const points = new Uint8Array(m.pointIds.length);
  for (let i = 0; i < moved.length; i++) points[moved[i]!] = 1;
  const face = (f: number) => {
    for (let k = 0; k < m.faceCount[f]!; k++) if (points[m.cornerPoint[m.faceFirst[f]! + k]!]) return 1;
    return 0;
  };
  return { points, triangles: Uint8Array.from(d.triangleFace, face) };
}

/** Screen distances this near are equal: the rounding of two places drawn alike never decides between them. */
const EVEN = 1e6;

/** The place under the pointer that a move is brought to: the nearest point, the nearest place on the nearest edge
 *  (both within `reach` pixels), or where the pointer meets a face. Nothing that moves counts, nor what a face that
 *  stays hides; of two as near on the screen, the lower id is taken. Null: none is there. */
export function snapTarget(view: View, m: SourceMesh, d: Drawn, to: "points" | "edges" | "faces", moving: Moving, x: number, y: number, reach: number): V3 | null {
  const without = (t: number) => moving.triangles[t] === 1;
  if (to === "faces") {
    const ray = rayAt(view, x, y);
    const hit = firstHit(m, d, ray, without);
    return hit && add(ray.from, times(ray.dir, hit.far));
  }
  if (to === "points") {
    const near: { i: number; id: number; off: number }[] = [];
    for (let i = 0; i < m.pointIds.length; i++) {
      if (moving.points[i]) continue;
      const at = toScreen(view, pointAt(m, i));
      if (!at || at[2] < -1 || at[2] > 1) continue;
      const off = Math.hypot(at[0] - x, at[1] - y);
      if (off <= reach) near.push({ i, id: m.pointIds[i]!, off: Math.round(off * EVEN) });
    }
    near.sort((a, b) => a.off - b.off || a.id - b.id);
    const one = near.find((n) => !pointHidden(view, m, d, n.i, without));
    return one ? pointAt(m, one.i) : null;
  }
  const near: { i: number; j: number; low: number; high: number; off: number; on: V3 }[] = [];
  for (let e = 0; e < d.edges.length / 2; e++) {
    const [i, j] = [d.edges[e * 2]!, d.edges[e * 2 + 1]!];
    if (moving.points[i] || moving.points[j]) continue;
    const [from, to3] = [pointAt(m, i), pointAt(m, j)];
    const [a, b] = [toScreen(view, from), toScreen(view, to3)];
    if (!a || !b) continue;
    const { off, along } = offLine(a, b, x, y);
    if (off > reach) continue;
    // The place on the edge itself that is drawn there: halfway on the screen is not halfway along the edge.
    const way = sub(to3, from), long = length(way);
    const far = alongAxis(from, unit(way), rayAt(view, a[0] + (b[0] - a[0]) * along, a[1] + (b[1] - a[1]) * along));
    const on = far === null || long === 0 ? (a[2] <= b[2] ? from : to3) : add(from, times(unit(way), Math.min(long, Math.max(0, far))));
    const [p, q] = [m.pointIds[i]!, m.pointIds[j]!];
    near.push({ i, j, low: Math.min(p, q), high: Math.max(p, q), off: Math.round(off * EVEN), on });
  }
  near.sort((a, b) => a.off - b.off || a.low - b.low || a.high - b.high);
  return near.find((n) => !edgeHidden(view, m, d, n.i, n.j, n.on, without))?.on ?? null;
}

/** The move that brings `ref` to `target`: straight there with a free drag, and along one axis as far as the target
 *  lies along it. */
export const towards = (ref: V3, target: V3, handle: Handle): V3 => sub(target, ref).map((v, k) => (handle === "all" || handle === k ? v : 0)) as V3;

/** The move nearest to `by` that puts `ref` on a multiple of `grid`, on the axes the drag moves along. */
export const onGrid = (ref: V3, by: V3, grid: number, handle: Handle): V3 => by.map((v, k) => (handle === "all" || handle === k ? snapped(ref[k]! + v, grid) - ref[k]! : 0)) as V3;

/** What a move is snapped to while it is dragged. `ref`: the place that is brought there. */
export interface MoveSnap { to: SnapTo; grid: number | null; ref: V3; moving: Moving }
const ON: Record<Exclude<SnapTo, "off">, string> = { grid: "on the grid", points: "on a point", edges: "on an edge", faces: "on a face" };

/** The move a drag gives with snapping on, as `dragged` gives it. Null when nothing is there to snap to (or the drag
 *  is no move): the drag is then what it is without snapping. */
export function snappedMove(view: View, m: SourceMesh, d: Drawn, drag: Drag, x: number, y: number, snap: MoveSnap, reach: number): { m: M34; words: string } | null {
  if (drag.tool !== "move" || snap.to === "off") return null;
  let by: V3;
  if (snap.to === "grid") {
    const free = snap.grid ? dragged(view, drag, x, y, { move: null, turnDegrees: null, scale: null }) : null;
    if (!free || !snap.grid) return null;
    by = onGrid(snap.ref, [free.m[0][3], free.m[1][3], free.m[2][3]], snap.grid, drag.handle);
  } else {
    const target = snapTarget(view, m, d, snap.to, snap.moving, x, y, reach);
    if (!target) return null;
    by = towards(snap.ref, target, drag.handle);
  }
  const axes = ([0, 1, 2] as const).filter((k) => drag.handle === "all" || drag.handle === k);
  return { m: moveBy(by), words: `${axes.map((k) => `${AXIS_NAME[k]} ${by[k] >= 0 ? "+" : ""}${Math.round(by[k] * 10000) / 10000}`).join(", ")}, ${ON[snap.to]}` };
}

/** How long a handle is in the file's units so that it is drawn `pixels` long at `pivot`. */
export function handleSize(view: View, pivot: V3, pixels: number): number {
  const at = toScreen(view, pivot);
  if (!at) return 1;
  // Two rays a pixel apart, at the pivot's distance.
  const [a, b] = [rayAt(view, at[0], at[1]), rayAt(view, at[0] + 1, at[1])];
  const far = dot(sub(pivot, a.from), a.dir);
  const one = length(sub(add(a.from, times(a.dir, far)), add(b.from, times(b.dir, dot(sub(pivot, b.from), b.dir)))));
  return Math.max(one * pixels, 1e-6);
}

export { unit };
