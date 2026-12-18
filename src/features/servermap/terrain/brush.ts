// The terrain brushes on a field's samples: raise, lower, smooth, flatten, ramp and paint. A stroke works on the
// field's own arrays, so the ground drawn and its floor follow it, and ends as one edit of a box of samples. Pure.

import type { GroundOp } from "../../../lib/legacy/groundApi";
import { CELL } from "../place.ts";

/** A stored height step: the game's y is `h * STEP - 200`. */
export const STEP = 0.02;
const LOW = -200, HIGH = 65535 * STEP - 200;
/** The most one stroke moves a height: an i16 of steps. */
const MOST_RISE = 32767;
/** Game units a raise or lower dab moves the ground at full strength and the brush's middle. */
const RATE = 1.5;
/** A slot value that leaves a sample as it is. */
export const KEEP = 255;

export type Sculpt = "raise" | "lower" | "smooth" | "flatten" | "ramp";
export type Tool = Sculpt | "paint" | "road" | "scatter";

/** The field a brush works on: its side of samples, each sample's game y, and each sample's slot. */
export interface Field { side: number; heights: Float32Array; materials: Uint8Array }
/** A box of samples, from (x, z), w across and h along. */
export interface Box { x: number; z: number; w: number; h: number }

/** The brush: its radius in game units and its strength, 0 to 1. */
export interface Brush { size: number; strength: number }

/** How much of a dab reaches `d` from its middle: 1 there, 0 at the edge, smooth between. */
export const falloff = (d: number, radius: number) => (d >= radius ? 0 : 0.5 * (1 + Math.cos((Math.PI * d) / radius)));

/** The samples within `radius` of (x, z), clamped to the field; null when none. */
export function boxAround(side: number, x: number, z: number, radius: number): Box | null {
  const c0 = Math.max(0, Math.ceil((x - radius) / CELL)), c1 = Math.min(side - 1, Math.floor((x + radius) / CELL));
  const r0 = Math.max(0, Math.ceil((z - radius) / CELL)), r1 = Math.min(side - 1, Math.floor((z + radius) / CELL));
  return c1 < c0 || r1 < r0 ? null : { x: c0, z: r0, w: c1 - c0 + 1, h: r1 - r0 + 1 };
}

/** The box holding both. */
export const joined = (a: Box | null, b: Box | null): Box | null =>
  !a ? b : !b ? a : { x: Math.min(a.x, b.x), z: Math.min(a.z, b.z), w: Math.max(a.x + a.w, b.x + b.w) - Math.min(a.x, b.x), h: Math.max(a.z + a.h, b.z + b.h) - Math.min(a.z, b.z) };

const clampY = (y: number) => Math.min(HIGH, Math.max(LOW, y));

/** The middle height of the 3 by 3 samples around (c, r). */
function around(f: Field, c: number, r: number): number {
  let sum = 0, n = 0;
  for (let dr = -1; dr <= 1; dr++)
    for (let dc = -1; dc <= 1; dc++) {
      const cc = c + dc, rr = r + dr;
      if (cc < 0 || rr < 0 || cc >= f.side || rr >= f.side) continue;
      sum += f.heights[rr * f.side + cc]!;
      n++;
    }
  return sum / n;
}

/** One dab of `tool` at (x, z) on `f`'s heights; `level`: flatten's height. The box it touched. */
export function dab(f: Field, tool: Exclude<Sculpt, "ramp">, x: number, z: number, b: Brush, level = 0): Box | null {
  const box = boxAround(f.side, x, z, b.size);
  if (!box) return null;
  const smoothed = tool === "smooth" ? new Map<number, number>() : null;
  for (let r = box.z; r < box.z + box.h; r++)
    for (let c = box.x; c < box.x + box.w; c++) {
      const k = r * f.side + c, w = falloff(Math.hypot(c * CELL - x, r * CELL - z), b.size) * b.strength, y = f.heights[k]!;
      if (w <= 0) continue;
      if (smoothed) smoothed.set(k, y + (around(f, c, r) - y) * w);
      else f.heights[k] = clampY(tool === "raise" ? y + RATE * w : tool === "lower" ? y - RATE * w : y + (level - y) * w);
    }
  smoothed?.forEach((y, k) => (f.heights[k] = y));
  return box;
}

/** The distance from (x, z) to the segment a-b, and how far along it the nearest point lies, 0 to 1. */
export function toSegment(x: number, z: number, a: [number, number], b: [number, number]): [number, number] {
  const dx = b[0] - a[0], dz = b[1] - a[1], long = dx * dx + dz * dz;
  const t = long > 0 ? Math.min(1, Math.max(0, ((x - a[0]) * dx + (z - a[1]) * dz) / long)) : 0;
  return [Math.hypot(x - a[0] - t * dx, z - a[1] - t * dz), t];
}

/** A ramp from `a` (game x, y, z) to `b`: the ground within the brush's radius of the line brought to the slope between
 *  them, blended over the outer half. The box it touched. */
export function ramp(f: Field, a: [number, number, number], b: [number, number, number], brush: Brush): Box | null {
  const r2 = brush.size;
  const box = joined(boxAround(f.side, a[0], a[2], r2), boxAround(f.side, b[0], b[2], r2));
  if (!box) return null;
  for (let r = box.z; r < box.z + box.h; r++)
    for (let c = box.x; c < box.x + box.w; c++) {
      const [d, t] = toSegment(c * CELL, r * CELL, [a[0], a[2]], [b[0], b[2]]);
      const w = (d <= r2 / 2 ? 1 : falloff(d - r2 / 2, r2 / 2)) * brush.strength;
      if (w <= 0) continue;
      const k = r * f.side + c, y = f.heights[k]!;
      f.heights[k] = clampY(y + (a[1] + (b[1] - a[1]) * t - y) * w);
    }
  return box;
}

/** One dab of paint: the samples within the brush's radius take `slot`. The box it touched. */
export function paintDab(f: Field, x: number, z: number, size: number, slot: number): Box | null {
  const box = boxAround(f.side, x, z, size);
  if (!box) return null;
  for (let r = box.z; r < box.z + box.h; r++)
    for (let c = box.x; c < box.x + box.w; c++) if (Math.hypot(c * CELL - x, r * CELL - z) <= size) f.materials[r * f.side + c] = slot;
  return box;
}

/** The edit a sculpt stroke made over `box`: what it added to each height, from `before` (the heights when it began). */
export function strokeOp(f: Field, before: Float32Array, box: Box, follow: boolean): GroundOp | null {
  const rise: number[] = [];
  let moved = false;
  for (let r = box.z; r < box.z + box.h; r++)
    for (let c = box.x; c < box.x + box.w; c++) {
      const k = r * f.side + c, step = Math.max(-MOST_RISE, Math.min(MOST_RISE, Math.round((f.heights[k]! - before[k]!) / STEP)));
      rise.push(step);
      moved ||= step !== 0;
    }
  return moved ? { op: "ground", x: box.x, z: box.z, w: box.w, rise, follow } : null;
}

/** The edit a paint stroke made over `box`, from `before` (the slots when it began); 255 where a slot stayed. */
export function paintOp(f: Field, before: Uint8Array, box: Box): GroundOp | null {
  const slots: number[] = [];
  let painted = false;
  for (let r = box.z; r < box.z + box.h; r++)
    for (let c = box.x; c < box.x + box.w; c++) {
      const k = r * f.side + c, same = f.materials[k] === before[k];
      slots.push(same ? KEEP : f.materials[k]!);
      painted ||= !same;
    }
  return painted ? { op: "paint", x: box.x, z: box.z, w: box.w, slots } : null;
}
