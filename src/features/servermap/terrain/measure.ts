// Measuring a field's ground: the height and the slope at a point, and between two points the distance over the map,
// the rise, the straight line, the way along the ground's own surface and its highest and lowest point. The heights
// are the ground's triangles' (the `floor` given), as the game stands things on them. Pure.

import { CELL } from "../place.ts";

export type Floor = (x: number, z: number) => number | null;

/** How far apart the ground is read along a measured line: half a sample. */
const GAP = CELL / 2;
/** The most readings of one line. */
const MOST_READINGS = 20000;

/** The ground's slope at (x, z) in degrees from level: 0 flat, 90 a wall; null off the ground. */
export function slopeAt(floor: Floor, x: number, z: number): number | null {
  const d = CELL / 2, here = floor(x, z);
  if (here === null) return null;
  // The slope each way from the nearest readings on either side; one side alone at the field's edge.
  const one = (a: number | null, b: number | null) => (a !== null && b !== null ? (b - a) / (2 * d) : a !== null ? (here - a) / d : b !== null ? (b - here) / d : 0);
  const sx = one(floor(x - d, z), floor(x + d, z)), sz = one(floor(x, z - d), floor(x, z + d));
  return (Math.atan(Math.hypot(sx, sz)) * 180) / Math.PI;
}

export interface Measured {
  /** The distance over the map (x and z only). */
  flat: number;
  /** The second point's height less the first's. */
  rise: number;
  /** The straight line between the two points on the ground. */
  straight: number;
  /** The way along the ground's surface under the line. */
  surface: number;
  /** The angle of the straight line from level, in degrees: up is more than 0. */
  slope: number;
  low: number;
  high: number;
  /** The two points with their heights. */
  from: [number, number, number];
  to: [number, number, number];
}

/** What lies between `a` and `b` (game x, z) on the ground; null when either is off it. */
export function measured(floor: Floor, a: readonly [number, number], b: readonly [number, number]): Measured | null {
  const ya = floor(a[0], a[1]), yb = floor(b[0], b[1]);
  if (ya === null || yb === null) return null;
  const flat = Math.hypot(b[0] - a[0], b[1] - a[1]), n = Math.min(MOST_READINGS, Math.max(1, Math.ceil(flat / GAP)));
  let surface = 0, low = Math.min(ya, yb), high = Math.max(ya, yb), was = ya;
  for (let i = 1; i <= n; i++) {
    // A reading off the ground (a hole in a line across the edge) keeps the last height.
    const y = floor(a[0] + ((b[0] - a[0]) * i) / n, a[1] + ((b[1] - a[1]) * i) / n) ?? was;
    surface += Math.hypot(flat / n, y - was);
    [low, high, was] = [Math.min(low, y), Math.max(high, y), y];
  }
  const rise = yb - ya;
  return { flat, rise, straight: Math.hypot(flat, rise), surface, slope: (Math.atan2(rise, flat) * 180) / Math.PI, low, high, from: [a[0], ya, a[1]], to: [b[0], yb, b[1]] };
}

const n1 = (v: number) => (Math.round(v * 10) / 10).toLocaleString("en-US", { minimumFractionDigits: 1, maximumFractionDigits: 1 });

/** A measurement in words. */
export function measuredWords(m: Measured): string {
  return `${n1(m.flat)} over the map, ${n1(m.surface)} along the ground, ${n1(m.straight)} straight; ${m.rise >= 0 ? "up" : "down"} ${n1(Math.abs(m.rise))} (${n1(Math.abs(m.slope))}°); the ground between is from ${n1(m.low)} to ${n1(m.high)} high`;
}
