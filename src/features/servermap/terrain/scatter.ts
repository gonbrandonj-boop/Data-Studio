// Scatter by rule: a painted area of the field filled with places of one model, at a density, no two nearer than the
// spacing, each turned at random and standing on the ground. A place marked as made by hand is kept as it is, and the
// rule fills around it. The same seed gives the same places. Pure.

import type { GroundSpot } from "../../../lib/legacy/groundApi";
import { CELL } from "../place.ts";

/** The most places one rule makes (the Rust side holds it to the same). */
export const MOST_PLACES = 5000;
/** How many tries a rule makes for each place it wants. */
const TRIES = 30;

/** A rule: the area painted for it (one flag per sample), places per 100 by 100 units, the least distance between two,
 *  and its seed. */
export interface ScatterRule { area: Uint8Array; side: number; density: number; spacing: number; seed: number }

/** A repeatable random number from 0 to 1 (mulberry32). */
export function randomOf(seed: number): () => number {
  let s = seed >>> 0;
  return () => {
    s = (s + 0x6d2b79f5) >>> 0;
    let t = s;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

/** Whether the sample nearest (x, z) is in the area. */
export function inArea(r: Pick<ScatterRule, "area" | "side">, x: number, z: number): boolean {
  const c = Math.round(x / CELL), w = Math.round(z / CELL), edge = (r.side - 1) * CELL;
  return x >= 0 && z >= 0 && x <= edge && z <= edge && r.area[w * r.side + c] === 1;
}

/** The places of `rule`: `kept` (the hand-made ones, as they are) and new ones around them. */
export function scatter(rule: ScatterRule, kept: readonly GroundSpot[]): GroundSpot[] {
  let cells = 0, minX = Infinity, minZ = Infinity, maxX = -Infinity, maxZ = -Infinity;
  rule.area.forEach((on, k) => {
    if (on !== 1) return;
    cells++;
    const x = (k % rule.side) * CELL, z = Math.floor(k / rule.side) * CELL;
    [minX, minZ, maxX, maxZ] = [Math.min(minX, x), Math.min(minZ, z), Math.max(maxX, x), Math.max(maxZ, z)];
  });
  const out = kept.map((s) => ({ ...s, hand: true }));
  if (!cells || rule.density <= 0) return out;
  const want = Math.min(MOST_PLACES - out.length, Math.round(((cells * CELL * CELL) / 10000) * rule.density));
  const random = randomOf(rule.seed), gap = Math.max(0, rule.spacing);
  // A grid of cells `gap` wide finds the near places.
  const size = Math.max(gap, CELL), grid = new Map<string, GroundSpot[]>();
  const key = (x: number, z: number) => `${Math.floor(x / size)},${Math.floor(z / size)}`;
  const put = (s: GroundSpot) => grid.set(key(s.x, s.z), [...(grid.get(key(s.x, s.z)) ?? []), s]);
  const free = (x: number, z: number) => {
    for (let i = -1; i <= 1; i++)
      for (let j = -1; j <= 1; j++)
        for (const s of grid.get(key(x + i * size, z + j * size)) ?? []) if (Math.hypot(s.x - x, s.z - z) < gap) return false;
    return true;
  };
  out.forEach(put);
  for (let made = 0, tries = 0; made < want && tries < want * TRIES; tries++) {
    const x = minX - CELL / 2 + random() * (maxX - minX + CELL), z = minZ - CELL / 2 + random() * (maxZ - minZ + CELL), turn = random() * Math.PI * 2;
    if (!inArea(rule, x, z) || !free(x, z)) continue;
    const s = { x: Math.fround(x), z: Math.fround(z), lift: 0, turn: Math.fround(turn), hand: false };
    out.push(s);
    put(s);
    made++;
  }
  return out;
}
