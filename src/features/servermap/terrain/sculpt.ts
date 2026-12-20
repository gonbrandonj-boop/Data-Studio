// The other brushes that shape a field's ground: an exact height, a plateau, terraces, noise, erosion, a slope of a
// typed angle, and any of them laid along a curve through clicked points. Each works on the field's own heights, as
// brush.ts's do, and a stroke of them ends as the same one edit. Pure.

import { CELL } from "../place.ts";
import { around, boxAround, boxOf, clampY, dab, joined, RATE, weightOf, type Box, type Brush, type Field, type Sculpt } from "./brush.ts";
import { edge } from "./shape.ts";

/** The brushes a dab is made with (a ramp and a slope are laid from a drag's two ends). */
export type Dabbed = Exclude<Sculpt, "ramp" | "slope">;

/** What the brushes of this file need beside the brush: a terrace's step and a noise's feature size in game units,
 *  the noise's seed, and the steepest slope erosion leaves standing, in degrees. */
export interface More { step: number; scale: number; seed: number; talus: number }
export const MORE: More = { step: 4, scale: 16, seed: 1, talus: 30 };

/** A number from 0 to 1 for a whole point, the same each time. */
function hash(ix: number, iz: number, seed: number): number {
  let h = Math.imul(ix, 374761393) ^ Math.imul(iz, 668265263) ^ Math.imul(seed, 1274126177);
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

const ease = (t: number) => t * t * (3 - 2 * t);

/** Value noise at (x, z): the four whole points around it, blended smoothly. 0 to 1. */
function value(x: number, z: number, seed: number): number {
  const ix = Math.floor(x), iz = Math.floor(z), fx = ease(x - ix), fz = ease(z - iz);
  const a = hash(ix, iz, seed), b = hash(ix + 1, iz, seed), c = hash(ix, iz + 1, seed), d = hash(ix + 1, iz + 1, seed);
  return (a * (1 - fx) + b * fx) * (1 - fz) + (c * (1 - fx) + d * fx) * fz;
}

/** How many layers of noise are laid over each other, each half the size and half the height of the one before. */
const OCTAVES = 3;

/** The noise at the game's (x, z), from -1 to 1: features about `scale` units across, the same for one `seed`. */
export function noiseAt(x: number, z: number, scale: number, seed: number): number {
  let sum = 0, height = 1, all = 0;
  for (let o = 0; o < OCTAVES; o++) {
    const k = 2 ** o / Math.max(CELL, scale);
    sum += height * (value(x * k, z * k, seed + o * 101) * 2 - 1);
    all += height;
    height /= 2;
  }
  return sum / all;
}

/** One dab of erosion: where the ground falls to its lowest neighbour more steeply than `talus` degrees, half of what
 *  is too steep slides down to that neighbour. What is taken from one sample is given to another. The box it touched. */
export function erode(f: Field, x: number, z: number, b: Brush, talus: number): Box | null {
  const box = boxOf(f.side, x, z, b);
  if (!box) return null;
  const holds = Math.tan((Math.min(89, Math.max(0, talus)) * Math.PI) / 180) * CELL, moved = new Map<number, number>();
  const NEAR: [number, number][] = [[1, 0], [-1, 0], [0, 1], [0, -1]];
  for (let r = box.z; r < box.z + box.h; r++)
    for (let c = box.x; c < box.x + box.w; c++) {
      const w = weightOf(b, c * CELL - x, r * CELL - z) * b.strength;
      if (w <= 0) continue;
      const k = r * f.side + c, y = f.heights[k]!;
      let low = -1, lowY = y;
      for (const [dc, dr] of NEAR) {
        const cc = c + dc, rr = r + dr;
        if (cc < 0 || rr < 0 || cc >= f.side || rr >= f.side) continue;
        const ny = f.heights[rr * f.side + cc]!;
        if (ny < lowY) (lowY = ny), (low = rr * f.side + cc);
      }
      if (low < 0 || y - lowY <= holds) continue;
      const slide = 0.5 * (y - lowY - holds) * w;
      moved.set(k, (moved.get(k) ?? 0) - slide);
      moved.set(low, (moved.get(low) ?? 0) + slide);
    }
  moved.forEach((d, k) => (f.heights[k] = clampY(f.heights[k]! + d)));
  // A neighbour just outside the brush's box may have taken what slid.
  const x0 = Math.max(0, box.x - 1), z0 = Math.max(0, box.z - 1);
  return { x: x0, z: z0, w: Math.min(f.side, box.x + box.w + 1) - x0, h: Math.min(f.side, box.z + box.h + 1) - z0 };
}

/** One dab of `tool` at (x, z). `level`: the height a flatten, an exact height or a plateau brings the ground to. */
export function sculptDab(f: Field, tool: Dabbed, x: number, z: number, b: Brush, level: number, more: More = MORE): Box | null {
  if (tool === "raise" || tool === "lower" || tool === "smooth" || tool === "flatten") return dab(f, tool, x, z, b, level);
  if (tool === "erode") return erode(f, x, z, b, more.talus);
  const box = boxOf(f.side, x, z, b);
  if (!box) return null;
  const step = Math.max(0.02, more.step);
  for (let r = box.z; r < box.z + box.h; r++)
    for (let c = box.x; c < box.x + box.w; c++) {
      const k = r * f.side + c, w = weightOf(b, c * CELL - x, r * CELL - z) * b.strength, y = f.heights[k]!;
      if (w <= 0) continue;
      // An exact height is reached at once where the brush is whole; a plateau only ever raises.
      const to =
        tool === "level" ? y + (level - y) * w
        : tool === "plateau" ? (y < level ? y + (level - y) * w : y)
        : tool === "terrace" ? y + (Math.round(y / step) * step - y) * w
        : y + RATE * w * noiseAt(c * CELL, r * CELL, more.scale, more.seed);
      f.heights[k] = clampY(to);
    }
  return box;
}

/** One dab of a slope: the ground under the brush is brought to the plane through `anchor` (game x, y, z) that rises
 *  `rise` units a unit along `dir` (a unit vector over x and z). The box it touched. */
export function tilt(f: Field, x: number, z: number, b: Brush, anchor: [number, number, number], dir: [number, number], rise: number): Box | null {
  const box = boxOf(f.side, x, z, b);
  if (!box) return null;
  for (let r = box.z; r < box.z + box.h; r++)
    for (let c = box.x; c < box.x + box.w; c++) {
      const k = r * f.side + c, w = weightOf(b, c * CELL - x, r * CELL - z) * b.strength, y = f.heights[k]!;
      if (w <= 0) continue;
      const plane = anchor[1] + rise * ((c * CELL - anchor[0]) * dir[0] + (r * CELL - anchor[2]) * dir[1]);
      f.heights[k] = clampY(y + (plane - y) * w);
    }
  return box;
}

/** The most points a curve is walked in, however long it is and however small the brush. */
const MOST_STEPS = 4000;

/** The curve through `points` (a Catmull-Rom spline: it passes through each), walked in steps of about `gap` units.
 *  Each step: x, z, and how far along it is in points (2.5: half way, by the length of the curve, from the third to
 *  the fourth). */
export function splinePath(points: readonly [number, number][], gap: number): [number, number, number][] {
  if (points.length < 2) return points.map(([x, z]): [number, number, number] => [x, z, 0]);
  const at = (i: number) => points[Math.min(points.length - 1, Math.max(0, i))]!, out: [number, number, number][] = [];
  const long = points.slice(1).reduce((sum, q, i) => sum + Math.hypot(q[0] - points[i]![0], q[1] - points[i]![1]), 0);
  const each = Math.max(gap, long / MOST_STEPS, 0.01);
  for (let i = 0; i < points.length - 1; i++) {
    const [p0, p1, p2, p3] = [at(i - 1), at(i), at(i + 1), at(i + 2)];
    const n = Math.max(1, Math.ceil(Math.hypot(p2[0] - p1[0], p2[1] - p1[1]) / each));
    const steps: [number, number][] = [];
    for (let s = 0; s <= n; s++) {
      const t = s / n, t2 = t * t, t3 = t2 * t;
      const one = (a: number, b: number, c: number, d: number) => 0.5 * (2 * b + (c - a) * t + (2 * a - 5 * b + 4 * c - d) * t2 + (3 * b - a - 3 * c + d) * t3);
      steps.push([one(p0[0], p1[0], p2[0], p3[0]), one(p0[1], p1[1], p2[1], p3[1])]);
    }
    // How far along the stretch each step is, by its length walked (the curve does not run evenly in its own measure).
    const walked = [0];
    for (let s = 1; s <= n; s++) walked.push(walked[s - 1]! + Math.hypot(steps[s]![0] - steps[s - 1]![0], steps[s]![1] - steps[s - 1]![1]));
    const all = walked[n]! || 1;
    for (let s = i === 0 ? 0 : 1; s <= n; s++) out.push([steps[s]![0], steps[s]![1], s === n ? i + 1 : i + walked[s]! / all]);
  }
  return out;
}

/** A bed along the curve: each sample within the brush's reach of it is brought to the height the curve has at its
 *  nearest point, which runs evenly from each clicked point's height to the next's. */
function bedAlong(f: Field, points: readonly [number, number][], heights: readonly number[], b: Brush): Box | null {
  const nearest = new Map<number, [number, number]>();
  let box: Box | null = null;
  for (const [x, z, t] of splinePath(points, Math.max(CELL / 2, b.size / 8))) {
    const i = Math.min(points.length - 2, Math.floor(t)), part = t - i, a = heights[i] ?? 0;
    const bed = a + ((heights[i + 1] ?? a) - a) * part, here = boxAround(f.side, x, z, b.size);
    if (!here) continue;
    box = joined(box, here);
    for (let r = here.z; r < here.z + here.h; r++)
      for (let c = here.x; c < here.x + here.w; c++) {
        const k = r * f.side + c, d = Math.hypot(c * CELL - x, r * CELL - z), was = nearest.get(k);
        if (d < b.size && (!was || d < was[0])) nearest.set(k, [d, bed]);
      }
  }
  nearest.forEach(([d, bed], k) => {
    const y = f.heights[k]!;
    f.heights[k] = clampY(y + (bed - y) * edge(d / b.size, b.falloff ?? 1) * b.strength);
  });
  return box;
}

/** `tool` laid along the curve through `points`. `heights`: the ground's height at each point when the curve was
 *  drawn; a flatten follows them from point to point (a bed between them, as wide as the brush), the others are dabbed
 *  along it and take `level`. The box touched. */
export function alongSpline(f: Field, tool: Dabbed, points: readonly [number, number][], heights: readonly number[], b: Brush, level: number, more: More = MORE): Box | null {
  if (points.length < 2) return null;
  if (tool === "flatten") return bedAlong(f, points, heights, b);
  let box: Box | null = null;
  for (const [x, z] of splinePath(points, Math.max(CELL, b.size / 4))) box = joined(box, sculptDab(f, tool, x, z, b, level, more));
  return box;
}

/** The middle height of the samples around a point, for a tool that needs the ground's own height there. */
export const groundNear = (f: Field, x: number, z: number): number =>
  around(f, Math.min(f.side - 1, Math.max(0, Math.round(x / CELL))), Math.min(f.side - 1, Math.max(0, Math.round(z / CELL))));
