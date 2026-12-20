// The handles of a place in 3D, as pure rules: three arrows along the axes, three squares for the planes between them,
// the middle for a free move, and three rings to turn it. Which handle is under the pointer, and what a drag of it from
// one pointer ray to another does (a move3d `Change`). The axes are the world's or the place's own (turn3d `axesOf`).
// Sizes are parts of the handles' size, which the view keeps constant on the screen. Drawn by gizmoDraw.ts.

import type { V3 } from "../world/mapModel.ts";
import type { Change, Ray, Screen } from "./move3d.ts";
import { add, cross, dot, lengthOf, sub, times, unit, Y, type Axes } from "./turn3d.ts";

export type AxisName = "x" | "y" | "z";
export type PlaneName = "xy" | "xz" | "yz";
export type RingName = "rx" | "ry" | "rz";
/** A handle: an arrow, a plane's square, the middle (a free move), or a ring. */
export type Grip = AxisName | PlaneName | "free" | RingName;
export const AXES: readonly AxisName[] = ["x", "y", "z"];
export const PLANES: readonly PlaneName[] = ["xy", "xz", "yz"];

/** Where the arrows begin and end, the planes' squares lie, and the rings run, as parts of the handles' size. */
export const ARROW = { from: 0.2, to: 1 }, SQUARE = { from: 0.25, to: 0.5 }, RING_AT = 0.8;
/** How near the pointer must be to a handle, in pixels. */
export const NEAR = 8;
/** A ring seen flatter than this (the cosine between its axis and the pointer's ray) is dragged along its line. */
const EDGE_ON = 0.15;
const RING_PARTS = 48;

/** Which handles are shown: the move ones, the rings. */
export interface Shown { move: boolean; turn: boolean }
type P2 = { x: number; y: number };

const ringOf = (g: RingName): AxisName => g[1] as AxisName;
/** The two directions across axis `k`, with e1 x e2 = k: an angle from e1 towards e2 grows as a turn about k does. */
export function across(k: V3): [V3, V3] {
  const e1 = unit(cross(Math.abs(k.y) < 0.9 ? Y : { x: 1, y: 0, z: 0 }, k))!;
  return [e1, cross(k, e1)];
}

function toSegment(p: P2, a: P2, b: P2): number {
  const dx = b.x - a.x, dy = b.y - a.y, t = Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / (dx * dx + dy * dy || 1)));
  return Math.hypot(p.x - a.x - t * dx, p.y - a.y - t * dy);
}
/** Whether `p` is inside the four-cornered shape `q` (corners in order, either way round), and the shape has an inside. */
function inQuad(p: P2, q: P2[]): boolean {
  let sign = 0, area = 0;
  for (let i = 0; i < q.length; i++) {
    const a = q[i]!, b = q[(i + 1) % q.length]!, side = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
    area += a.x * b.y - b.x * a.y;
    if (side !== 0 && sign !== 0 && Math.sign(side) !== sign) return false;
    if (side !== 0) sign = Math.sign(side);
  }
  return Math.abs(area) / 2 >= NEAR * NEAR; // seen on edge it is a line: no handle
}

/** The points of ring `g` around `at`, of `size`. */
export function ringPoints(at: V3, size: number, axes: Axes, g: RingName): V3[] {
  const [e1, e2] = across(axes[ringOf(g)]), r = RING_AT * size;
  return Array.from({ length: RING_PARTS }, (_, i) => {
    const t = (i / RING_PARTS) * 2 * Math.PI;
    return add(at, add(times(e1, Math.cos(t) * r), times(e2, Math.sin(t) * r)));
  });
}
/** The corners of plane `g`'s square. */
export function squareCorners(at: V3, size: number, axes: Axes, g: PlaneName): V3[] {
  const a = axes[g[0] as AxisName], b = axes[g[1] as AxisName], f = SQUARE.from * size, t = SQUARE.to * size;
  return [[f, f], [t, f], [t, t], [f, t]].map(([u, v]) => add(at, add(times(a, u!), times(b, v!))));
}

/** Inside a square, an arrow is taken only this near to its line, in pixels. */
export const ON_ARROW = 3;
/** The handle under the pointer at `p` for handles of `size` at `at`: the middle first, then the nearest arrow, a
 *  plane's square, the nearest ring. An arrow seen end on lies on the middle and is no handle; nor is a square seen on
 *  edge. null: none. */
export function gripAt(p: P2, at: V3, size: number, axes: Axes, shown: Shown, screen: Screen): Grip | null {
  const far = (a: P2 | null) => (a ? Math.hypot(a.x - p.x, a.y - p.y) : Infinity);
  if (shown.move) {
    if (far(screen(at)) <= NEAR) return "free";
    let best: [AxisName, number] | null = null;
    for (const k of AXES) {
      const a = screen(add(at, times(axes[k], ARROW.from * size))), b = screen(add(at, times(axes[k], ARROW.to * size)));
      if (!a || !b || Math.hypot(a.x - b.x, a.y - b.y) <= NEAR) continue;
      const d = toSegment(p, a, b);
      if (d <= NEAR && (!best || d < best[1])) best = [k, d];
    }
    // A square lies beside its two arrows: inside it the square is meant, unless the pointer is right on an arrow.
    if (best && best[1] <= ON_ARROW) return best[0];
    for (const g of PLANES) {
      const q = squareCorners(at, size, axes, g).map(screen);
      if (q.every((c): c is P2 => !!c) && inQuad(p, q)) return g;
    }
    if (best) return best[0];
  }
  if (!shown.turn) return null;
  let ring: [RingName, number] | null = null;
  for (const k of AXES) {
    const g = `r${k}` as RingName, pts = ringPoints(at, size, axes, g).map(screen);
    for (let i = 0; i < pts.length; i++) {
      const a = pts[i], b = pts[(i + 1) % pts.length];
      const d = a && b ? toSegment(p, a, b) : Infinity;
      if (d <= NEAR && (!ring || d < ring[1])) ring = [g, d];
    }
  }
  return ring?.[0] ?? null;
}

/** How far along the line through `at` in direction `k` (one long) the point nearest to `ray` is; null when the ray
 *  runs along it. */
export function alongAxis(ray: Ray, at: V3, k: V3): number | null {
  const w = sub(at, ray.from), b = dot(k, ray.way), c = dot(ray.way, ray.way), d = dot(k, w), e = dot(ray.way, w), under = c - b * b;
  return under < 1e-9 * c ? null : (b * e - c * d) / under;
}
/** Where `ray` meets the plane through `at` with normal `n`, in front of the camera; null when it never does. */
export function onPlane(ray: Ray, at: V3, n: V3): V3 | null {
  const along = dot(ray.way, n), t = dot(sub(at, ray.from), n) / along;
  return Math.abs(along) > 1e-9 * lengthOf(ray.way) && t > 0 && Number.isFinite(t) ? add(ray.from, times(ray.way, t)) : null;
}

/** A drag: the pointer's rays where it began and where it is, and the pointer itself on the screen. */
export interface Drag { from: Ray; to: Ray; down: P2; now: P2 }
const NONE = { dx: 0, dy: 0, dz: 0, turn: 0 };
const moved = (by: V3): Change => ({ ...NONE, dx: by.x + 0, dy: by.y + 0, dz: by.z + 0 }); // + 0: no minus zero

/** What a drag of `grip` does to a place at `at`: an arrow moves it along its axis, a square in its plane, the middle
 *  in the plane that faces the camera (`view`: the way the camera looks), a ring turns it about its axis by the angle
 *  the pointer goes round it. A ring seen on edge is turned by the pointer's way along its line (`screen`, `size`). A
 *  turn about the world's vertical is the plain `turn`. null where the pointer says nothing. */
export function dragOf(grip: Grip, drag: Drag, at: V3, axes: Axes, view: V3, screen: Screen, size: number): Change | null {
  if (grip === "x" || grip === "y" || grip === "z") {
    const k = axes[grip], a = alongAxis(drag.from, at, k), b = alongAxis(drag.to, at, k);
    return a !== null && b !== null ? moved(times(k, b - a)) : null;
  }
  if (grip === "free" || grip === "xy" || grip === "xz" || grip === "yz") {
    const n = grip === "free" ? view : cross(axes[grip[0] as AxisName], axes[grip[1] as AxisName]);
    const a = onPlane(drag.from, at, n), b = onPlane(drag.to, at, n);
    return a && b ? moved(sub(b, a)) : null;
  }
  const k = axes[ringOf(grip)], angle = ringAngle(drag, at, k, view, screen, size);
  if (angle === null) return null;
  return k.x === 0 && k.z === 0 && k.y === 1 ? { ...NONE, turn: angle } : { ...NONE, spin: { axis: k, angle } };
}

/** The angle a drag goes round axis `k` at `at`. */
function ringAngle(drag: Drag, at: V3, k: V3, view: V3, screen: Screen, size: number): number | null {
  const way = unit(drag.to.way);
  if (way && Math.abs(dot(way, k)) >= EDGE_ON) {
    const [e1, e2] = across(k), a = onPlane(drag.from, at, k), b = onPlane(drag.to, at, k);
    if (!a || !b) return null;
    const of = (h: V3) => Math.atan2(dot(sub(h, at), e2), dot(sub(h, at), e1));
    return of(b) - of(a);
  }
  // On edge: the ring's near side runs along view x k; the pointer's way along that line, over the ring's radius.
  const line = unit(cross(view, k)), c = screen(at), r = line && screen(add(at, times(line, RING_AT * size)));
  if (!line || !c || !r) return null;
  const sx = r.x - c.x, sy = r.y - c.y, radius = Math.hypot(sx, sy);
  return radius < 1 ? null : ((drag.now.x - drag.down.x) * sx + (drag.now.y - drag.down.y) * sy) / (radius * radius);
}

/** A place dragged over the ground: where the pointer's ray meets it (`hit`), keeping the place's height over the floor
 *  (`floor`: the floor's height at x and z, or none). null where the pointer is over no ground. */
export function onSurface(at: V3, grabbed: V3, hit: V3 | null, floor: (x: number, z: number) => number | null): Change | null {
  if (!hit) return null;
  const dx = hit.x - grabbed.x, dz = hit.z - grabbed.z, was = floor(at.x, at.z), now = floor(at.x + dx, at.z + dz);
  return { ...NONE, dx, dz, dy: was !== null && now !== null ? now - was : 0 };
}
