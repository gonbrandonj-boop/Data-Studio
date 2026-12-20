// Scatter by rule (the foliage tool): a painted area of the field filled with places of one model, or of a group of
// models each taken as often as its weight says, at a density, no two nearer than the spacing, each turned at random
// and standing on the ground. A rule may leave out ground that is too steep, too high or too low (`fits`), and keep
// clear of what stands on the map (`clearOf`). A place marked as made by hand is kept as it is, and the rule fills
// around it. The same seed, area and settings give the same places. Pure.

import type { GroundSpot } from "../../../lib/legacy/groundApi";
import { CELL } from "../place.ts";

/** The most places one rule makes (the Rust side holds it to the same). */
export const MOST_PLACES = 5000;
/** How many tries a rule makes for each place it wants. */
const TRIES = 30;

/** A rule: the area painted for it (one flag per sample), places per 100 by 100 units, the least distance between two,
 *  and its seed. `weights`: one for each model of a group (a place's `of` is the model drawn for it); none or one: every
 *  place is of the rule's own model. `fits`: where a place may stand (slope, height, what is in the way). */
export interface ScatterRule {
  area: Uint8Array;
  side: number;
  density: number;
  spacing: number;
  seed: number;
  weights?: readonly number[];
  fits?: (x: number, z: number) => boolean;
}

/** Which of `weights` the draw `at` (0 to 1) falls in: each is taken as often as its share of their sum. A weight that
 *  is not above 0 is never taken; with none above 0, the first. */
export function weighted(weights: readonly number[], at: number): number {
  const sum = weights.reduce((n, w) => n + Math.max(0, w || 0), 0);
  if (!(sum > 0)) return 0;
  let left = at * sum, last = 0;
  for (let k = 0; k < weights.length; k++) {
    const w = Math.max(0, weights[k] || 0);
    if (w <= 0) continue;
    if (left < w) return k;
    left -= w;
    last = k;
  }
  return last;
}

/** Something that stands on the map, seen from above as a circle: its middle and its radius. */
export interface Obstacle { x: number; z: number; r: number }

/** Whether (x, z) is clear of every one of `obstacles` by `margin` more than its radius. */
export function clearOf(obstacles: readonly Obstacle[], margin: number): (x: number, z: number) => boolean {
  if (!obstacles.length) return () => true;
  const most = obstacles.reduce((n, o) => Math.max(n, o.r), 0) + Math.max(0, margin), size = Math.max(most, CELL), grid = new Map<string, Obstacle[]>();
  const key = (x: number, z: number) => `${Math.floor(x / size)},${Math.floor(z / size)}`;
  for (const o of obstacles) grid.set(key(o.x, o.z), [...(grid.get(key(o.x, o.z)) ?? []), o]);
  return (x, z) => {
    for (let i = -1; i <= 1; i++)
      for (let j = -1; j <= 1; j++)
        for (const o of grid.get(key(x + i * size, z + j * size)) ?? []) if (Math.hypot(o.x - x, o.z - z) < o.r + Math.max(0, margin)) return false;
    return true;
  };
}

/** `places` without those within `size` / 2 of (x, z): what an erase brush leaves. The same list when none is. */
export function erased<S extends Pick<GroundSpot, "x" | "z">>(places: readonly S[], x: number, z: number, size: number): readonly S[] {
  const left = places.filter((s) => Math.hypot(s.x - x, s.z - z) > size / 2);
  return left.length === places.length ? places : left;
}

/** The model the next place of a group takes: the one furthest behind its share of the places made and this one by
 *  the weights, so that a few places hold the weights as well as many (3 to 1 of 12 places is 9 and 3, whatever the
 *  seed); among those equally far behind, `at` (0 to 1) chooses by weight. */
export function owed(weights: readonly number[], made: readonly number[], at: number): number {
  const sum = weights.reduce((n, w) => n + Math.max(0, w || 0), 0), next = made.reduce((n, m) => n + m, 0) + 1;
  if (!(sum > 0)) return 0;
  let most = -Infinity;
  const behind = weights.map((w, k) => {
    const share = Math.max(0, w || 0) / sum, d = share > 0 ? share * next - (made[k] ?? 0) : -Infinity;
    most = Math.max(most, d);
    return d;
  });
  return weighted(weights.map((w, k) => (behind[k]! >= most - 1e-9 ? w : 0)), at);
}

/** The share of each of `count` models among `places` (by `of`), as weights a rule run again keeps: a model with no
 *  place left keeps a weight of 0. */
export function sharesOf(places: readonly Pick<GroundSpot, "of" | "hand">[], count: number): number[] {
  const shares = new Array<number>(Math.max(1, count)).fill(0);
  for (const s of places) if (!s.hand && (s.of ?? 0) < shares.length) shares[s.of ?? 0]!++;
  return shares.some((n) => n > 0) ? shares : shares.fill(1);
}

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
    const x = (k % rule.side) * CELL, z = Math.floor(k / rule.side) * CELL;
    // The density is of the ground the rule may stand on: a sample its limits leave out asks for no place.
    if (rule.fits && !rule.fits(x, z)) return;
    cells++;
    [minX, minZ, maxX, maxZ] = [Math.min(minX, x), Math.min(minZ, z), Math.max(maxX, x), Math.max(maxZ, z)];
  });
  const out = kept.map((s) => ({ ...s, hand: true }));
  if (!cells || rule.density <= 0) return out;
  const want = Math.min(MOST_PLACES - out.length, Math.round(((cells * CELL * CELL) / 10000) * rule.density));
  const random = randomOf(rule.seed), gap = Math.max(0, rule.spacing), group = (rule.weights?.length ?? 0) > 1 ? rule.weights! : null;
  const shares = new Array<number>(group?.length ?? 1).fill(0);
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
    // A number is drawn for the model with every try, taken or not, so that a group changes no place's spot.
    const at = random();
    if (!inArea(rule, x, z) || !free(x, z) || (rule.fits && !rule.fits(x, z))) continue;
    const of = group ? owed(group, shares, at) : 0;
    shares[of]!++;
    const s: GroundSpot = { x: Math.fround(x), z: Math.fround(z), lift: 0, turn: Math.fround(turn), hand: false, ...(of > 0 ? { of } : {}) };
    out.push(s);
    put(s);
    made++;
  }
  return out;
}
