// A dungeon's floors looked up: the triangles that can be stood on (lib/legacy/floorsApi.ts) in a grid of cells seen
// from above, so the floor under a place, every floor over and under it, and the floor a ray meets are found by
// looking at the few triangles of the cells in question. Positions are the game's (y up). Pure.

import { CEILING, FLAT, SLOPE, WALL, type FloorLevel } from "../../../lib/legacy/floorsApi.ts";

export { CEILING, FLAT, SLOPE, WALL };
type V3 = readonly [number, number, number];

/** A cell's side in steps, at least; a dungeon so wide that this gives more than MOST_CELLS gets larger cells. */
const CELL = 4, MOST_CELLS = 1 << 20;
/** A floor this little above `below` still counts as at it: heights come as 32-bit numbers. */
const NEAR = 1e-3;
/** Floors nearer than this in height at one place are one floor (two triangles meeting on an edge). */
const SAME = 0.05;
/** A ray is followed no further than this, in steps. */
const FAR = 12_000;

/** A band of heights, `from` up to `to`. */
export type Band = readonly [number, number];

export interface FloorHit { x: number; y: number; z: number; t: number }

export interface FloorIndex {
  /** Triangles that can be stood on. */
  count: number;
  /** The highest floor at (x, z) at or below `below`; null without one. */
  under: (x: number, z: number, below: number) => number | null;
  /** Every floor at (x, z), lowest first. */
  at: (x: number, z: number) => number[];
  /** Where a ray first meets a floor from above it, within `band` when one is given; null when it meets none. */
  ray: (from: V3, way: V3, band?: Band | null) => FloorHit | null;
}

/** The height of triangle `k` of `t` over (x, z); NaN outside it. */
function heightOver(t: Float32Array, k: number, x: number, z: number): number {
  const ax = t[k]!, ay = t[k + 1]!, az = t[k + 2]!, bx = t[k + 3]!, by = t[k + 4]!, bz = t[k + 5]!, cx = t[k + 6]!, cy = t[k + 7]!, cz = t[k + 8]!;
  const d = (bz - cz) * (ax - cx) + (cx - bx) * (az - cz);
  if (d === 0) return NaN;
  const u = ((bz - cz) * (x - cx) + (cx - bx) * (z - cz)) / d, v = ((cz - az) * (x - cx) + (ax - cx) * (z - cz)) / d, w = 1 - u - v;
  // A point on an edge is in both triangles that share it.
  return u >= -1e-6 && v >= -1e-6 && w >= -1e-6 ? u * ay + v * by + w * cy : NaN;
}

/** How far along the ray `from` + t `way` triangle `k` of `t` is met from its upper side; NaN when it is not. */
function rayOver(t: Float32Array, k: number, from: V3, way: V3): number {
  const ax = t[k]!, ay = t[k + 1]!, az = t[k + 2]!;
  const e1x = t[k + 3]! - ax, e1y = t[k + 4]! - ay, e1z = t[k + 5]! - az, e2x = t[k + 6]! - ax, e2y = t[k + 7]! - ay, e2z = t[k + 8]! - az;
  // The triangle faces e1 x e2: a ray going the same way comes from under it.
  const nx = e1y * e2z - e1z * e2y, ny = e1z * e2x - e1x * e2z, nz = e1x * e2y - e1y * e2x;
  if (nx * way[0] + ny * way[1] + nz * way[2] >= 0) return NaN;
  const px = way[1] * e2z - way[2] * e2y, py = way[2] * e2x - way[0] * e2z, pz = way[0] * e2y - way[1] * e2x, det = e1x * px + e1y * py + e1z * pz;
  if (det === 0) return NaN;
  const sx = from[0] - ax, sy = from[1] - ay, sz = from[2] - az, u = (sx * px + sy * py + sz * pz) / det;
  if (u < -1e-6 || u > 1 + 1e-6) return NaN;
  const qx = sy * e1z - sz * e1y, qy = sz * e1x - sx * e1z, qz = sx * e1y - sy * e1x, v = (way[0] * qx + way[1] * qy + way[2] * qz) / det;
  if (v < -1e-6 || u + v > 1 + 1e-6) return NaN;
  const at = (e2x * qx + e2y * qy + e2z * qz) / det;
  return at >= 0 ? at : NaN;
}

/** The floors of `triangles` (nine numbers each) that `kinds` says can be stood on, in a grid. */
export function floorIndex(triangles: Float32Array, kinds: Uint8Array): FloorIndex {
  const walk: number[] = [];
  let x0 = Infinity, z0 = Infinity, x1 = -Infinity, z1 = -Infinity;
  for (let i = 0; i < kinds.length; i++) {
    if (kinds[i] !== FLAT && kinds[i] !== SLOPE) continue;
    walk.push(i * 9);
    for (let c = 0; c < 9; c += 3) {
      const x = triangles[i * 9 + c]!, z = triangles[i * 9 + c + 2]!;
      if (x < x0) x0 = x;
      if (x > x1) x1 = x;
      if (z < z0) z0 = z;
      if (z > z1) z1 = z;
    }
  }
  const none: FloorIndex = { count: 0, under: () => null, at: () => [], ray: () => null };
  if (!walk.length || ![x0, z0, x1, z1].every(Number.isFinite)) return none;
  // Cells no smaller than CELL, and no more than MOST_CELLS of them however long and thin the dungeon is.
  let cell = Math.max(CELL, Math.sqrt(((x1 - x0 + 1) * (z1 - z0 + 1)) / MOST_CELLS));
  const across = (c: number) => (Math.floor((x1 - x0) / c) + 1) * (Math.floor((z1 - z0) / c) + 1);
  while (across(cell) > MOST_CELLS) cell *= 2;
  const nx = Math.floor((x1 - x0) / cell) + 1, nz = Math.floor((z1 - z0) / cell) + 1;
  const col = (x: number) => Math.min(nx - 1, Math.max(0, Math.floor((x - x0) / cell))), row = (z: number) => Math.min(nz - 1, Math.max(0, Math.floor((z - z0) / cell)));
  /** Calls `each` with every cell triangle `k` reaches. */
  const cellsOf = (k: number, each: (c: number) => void) => {
    const xs = [triangles[k]!, triangles[k + 3]!, triangles[k + 6]!], zs = [triangles[k + 2]!, triangles[k + 5]!, triangles[k + 8]!];
    for (let r = row(Math.min(...zs)), r1 = row(Math.max(...zs)); r <= r1; r++) for (let c = col(Math.min(...xs)), c1 = col(Math.max(...xs)); c <= c1; c++) each(r * nx + c);
  };
  // Counted, then filled: each cell's triangles lie together in `held`, from `start[c]` to `start[c + 1]`.
  const start = new Uint32Array(nx * nz + 1);
  for (const k of walk) cellsOf(k, (c) => start[c + 1]!++);
  for (let c = 0; c < nx * nz; c++) start[c + 1]! += start[c]!;
  const held = new Uint32Array(start[nx * nz]!), next = start.slice(0, nx * nz);
  for (const k of walk) cellsOf(k, (c) => (held[next[c]!++] = k));

  const inside = (x: number, z: number) => x >= x0 - NEAR && x <= x1 + NEAR && z >= z0 - NEAR && z <= z1 + NEAR;
  const heights = (x: number, z: number, each: (h: number) => void) => {
    if (!inside(x, z)) return;
    const c = row(z) * nx + col(x);
    for (let i = start[c]!; i < start[c + 1]!; i++) {
      const h = heightOver(triangles, held[i]!, x, z);
      if (h === h) each(h);
    }
  };
  return {
    count: walk.length,
    under: (x, z, below) => {
      let best: number | null = null;
      heights(x, z, (h) => {
        if (h <= below + NEAR && (best === null || h > best)) best = h;
      });
      return best;
    },
    at: (x, z) => {
      const all: number[] = [];
      heights(x, z, (h) => all.push(h));
      all.sort((a, b) => a - b);
      return all.filter((h, i) => i === 0 || h - all[i - 1]! > SAME);
    },
    ray: (from, way, band) => {
      const flat = Math.hypot(way[0], way[2]);
      let best = Infinity;
      const tryCell = (c: number) => {
        for (let i = start[c]!; i < start[c + 1]!; i++) {
          const t = rayOver(triangles, held[i]!, from, way);
          if (!(t < best)) continue;
          const y = from[1] + way[1] * t;
          if (!band || (y >= band[0] - NEAR && y < band[1] + NEAR)) best = t;
        }
      };
      const hit = (): FloorHit | null => (best < Infinity ? { x: from[0] + way[0] * best, y: from[1] + way[1] * best, z: from[2] + way[2] * best, t: best } : null);
      if (flat < 1e-9) {
        // Straight down or up: one cell.
        if (inside(from[0], from[2])) tryCell(row(from[2]) * nx + col(from[0]));
        return hit();
      }
      // The stretch of the ray over the grid, then cell by cell along it until what was met lies before the next cell.
      let t = 0, end = FAR;
      for (const [o, d, lo, hi] of [[from[0], way[0], x0, x1], [from[2], way[2], z0, z1]] as const) {
        if (Math.abs(d) < 1e-12) {
          if (o < lo - NEAR || o > hi + NEAR) return null;
          continue;
        }
        const a = (lo - NEAR - o) / d, b = (hi + NEAR - o) / d;
        t = Math.max(t, Math.min(a, b));
        end = Math.min(end, Math.max(a, b));
      }
      if (t > end) return null;
      let c = col(from[0] + way[0] * t), r = row(from[2] + way[2] * t);
      const stepC = way[0] > 0 ? 1 : -1, stepR = way[2] > 0 ? 1 : -1;
      const edge = (o: number, d: number, low: number, i: number, step: number) => (Math.abs(d) < 1e-12 ? Infinity : (low + (i + (step > 0 ? 1 : 0)) * cell - o) / d);
      while (t <= end && c >= 0 && c < nx && r >= 0 && r < nz) {
        tryCell(r * nx + c);
        const tc = edge(from[0], way[0], x0, c, stepC), tr = edge(from[2], way[2], z0, r, stepR), out = Math.min(tc, tr);
        if (best <= out) break;
        if (tc <= tr) c += stepC;
        else r += stepR;
        t = out;
      }
      return hit();
    },
  };
}

/** A floor at a place, seen from height `y`: over it, under it, or the one it is on. */
export interface FloorHere { height: number; where: "above" | "below" | "on"; level: number | null }

/** The storey a height is in (the bands follow one another, so the highest that starts at or below it); null below
 *  the lowest or with none. */
export function levelOf(levels: readonly FloorLevel[], y: number): number | null {
  let found: number | null = null;
  levels.forEach((l, i) => {
    if (y >= l.from - NEAR && y < l.to) found = i;
  });
  return found;
}

/** Every floor at a place told from where `y` stands, highest first: the floors above, the one it is on, those below. */
export function floorsHere(heights: readonly number[], y: number, levels: readonly FloorLevel[]): FloorHere[] {
  return [...heights].sort((a, b) => b - a).map((height) => ({ height, where: Math.abs(height - y) <= SAME ? "on" : height > y ? "above" : "below", level: levelOf(levels, height) }));
}

/** The storey over (`up`) or under the one height `y` is in; null when there is none that way. Below every storey the
 *  one over is the lowest; above the highest band, the one under is the highest. */
export function nextLevel(levels: readonly FloorLevel[], y: number, up: boolean): number | null {
  if (!levels.length) return null;
  const now = levelOf(levels, y);
  if (now === null) return y < levels[0]!.from ? (up ? 0 : null) : up ? null : levels.length - 1;
  const to = now + (up ? 1 : -1);
  return to >= 0 && to < levels.length ? to : null;
}

/** A storey's name: its number from the lowest and the height of its floor. */
export const levelName = (levels: readonly FloorLevel[], i: number) => (levels[i] ? `Floor ${i + 1} (height ${levels[i].floor.toFixed(1)})` : `Floor ${i + 1}`);

/** The band typed as two heights; null unless both are numbers, the first below the second. */
export function bandOf(from: string, to: string): Band | null {
  const a = from.trim() === "" ? NaN : Number(from), b = to.trim() === "" ? NaN : Number(to);
  return Number.isFinite(a) && Number.isFinite(b) && a < b ? [a, b] : null;
}

/** The colour each kind of triangle is drawn in by the collision's picture: level floor, slope, wall, ceiling. */
export const KIND_COLOURS: Record<number, [number, number, number]> = { [FLAT]: [0.25, 0.85, 0.4], [SLOPE]: [0.98, 0.75, 0.2], [WALL]: [0.9, 0.3, 0.3], [CEILING]: [0.35, 0.55, 0.95] };

/** The collision's picture: for each triangle of `kinds` shown (`only`: those that can be stood on), its corners in
 *  three.js's space (z negated, so wound the other way) and its kind's colour at each. `lift`: how far each triangle
 *  is moved the way it faces, so one lying in a drawn floor or wall is seen on it. */
export function kindPicture(triangles: Float32Array, kinds: Uint8Array, only: boolean, lift = 0): { positions: Float32Array; colours: Float32Array } {
  const shown: number[] = [];
  for (let i = 0; i < kinds.length; i++) if (!only || kinds[i] === FLAT || kinds[i] === SLOPE) shown.push(i);
  const positions = new Float32Array(shown.length * 9), colours = new Float32Array(shown.length * 9);
  shown.forEach((i, n) => {
    const colour = KIND_COLOURS[kinds[i]!] ?? [1, 1, 1], t = triangles, k = i * 9;
    // The way it faces: (b - a) x (c - a), a step long; none for a triangle of no area.
    const [ux, uy, uz, vx, vy, vz] = [t[k + 3]! - t[k]!, t[k + 4]! - t[k + 1]!, t[k + 5]! - t[k + 2]!, t[k + 6]! - t[k]!, t[k + 7]! - t[k + 1]!, t[k + 8]! - t[k + 2]!];
    const face = [uy * vz - uz * vy, uz * vx - ux * vz, ux * vy - uy * vx], long = Math.hypot(face[0]!, face[1]!, face[2]!), by = long > 0 && lift ? lift / long : 0;
    for (let c = 0; c < 3; c++) {
      // Corners a, c, b: the mirror in z turns a triangle over.
      const from = k + [0, 6, 3][c]!, to = n * 9 + c * 3;
      positions[to] = t[from]! + face[0]! * by;
      positions[to + 1] = t[from + 1]! + face[1]! * by;
      positions[to + 2] = -(t[from + 2]! + face[2]! * by);
      colours.set(colour, to);
    }
  });
  return { positions, colours };
}

/** What leans over by more than this many degrees is left out with the ceilings: a dome's sides and an arch are over
 *  a room as its ceiling is, and an upright wall is not. */
export const OVERHANG_DEGREES = 10;
const OVERHANG = Math.sin((OVERHANG_DEGREES * Math.PI) / 180) ** 2;
/** Over a room, by the way it faces (y up): it faces down, leaning over by more than `OVERHANG_DEGREES`. */
export function facesDown(nx: number, ny: number, nz: number): boolean {
  return ny < 0 && ny * ny > OVERHANG * (nx * nx + ny * ny + nz * nz);
}

/** The corner numbers of `index` without the triangles whose corners' normals (three numbers a corner) face down. */
export function withoutCeilings(index: ArrayLike<number>, normals: ArrayLike<number>): Uint32Array {
  const kept: number[] = [];
  for (let i = 0; i + 2 < index.length; i += 3) {
    const [a, b, c] = [index[i]!, index[i + 1]!, index[i + 2]!];
    const sum = (k: number) => normals[a * 3 + k]! + normals[b * 3 + k]! + normals[c * 3 + k]!;
    if (!facesDown(sum(0), sum(1), sum(2))) kept.push(a, b, c);
  }
  return Uint32Array.from(kept);
}
