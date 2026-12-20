// The slope view: a field's ground coloured by how steep it is, texel by texel, with the share of it steeper than an
// angle the user sets and its steepest places. The angle is the user's: the studio has no evidence of the steepest
// ground the game lets a character walk, so none is claimed. The slopes are the ground's own triangles' (measure.ts
// `slopeAt`), as the game stands things on them. Pure.
import { CELL } from "../place.ts";
import { slopeAt, type Floor } from "../terrain/measure.ts";

/** The most texels along a side. */
export const MOST_SLOPE_CELLS = 512;
/** The angle marked from, to start with. */
export const SLOPE_FROM = 45;

export interface Slopes {
  cells: number;
  /** A texel's side, in the game's units. */
  step: number;
  /** Degrees from level of each texel, row z = 0 first: the steepest of the ground's samples in it; -1 off the ground. */
  degrees: Float32Array;
}

/** The slopes of a field `size` wide: a texel a ground sample up to [`MOST_SLOPE_CELLS`] a side, else the steepest of
 *  the samples a texel covers. */
export function slopesOf(size: number, floor: Floor, most = MOST_SLOPE_CELLS): Slopes {
  const samples = Math.max(1, Math.round(size / CELL)), cells = Math.max(1, Math.min(most, samples)), step = size / cells;
  const each = Math.max(1, Math.ceil(samples / cells)), degrees = new Float32Array(cells * cells).fill(-1);
  for (let r = 0; r < cells; r++)
    for (let c = 0; c < cells; c++) {
      let steepest = -1;
      for (let j = 0; j < each; j++)
        for (let i = 0; i < each; i++) {
          const s = slopeAt(floor, (c + (i + 0.5) / each) * step, (r + (j + 0.5) / each) * step);
          if (s !== null && s > steepest) steepest = s;
        }
      degrees[r * cells + c] = steepest;
    }
  return { cells, step, degrees };
}

/** The slopes as RGBA texels: red at `from` degrees and steeper, yellow to orange from half of it, clear below (the
 *  ground is left to be seen where it is gentle) and off the ground. */
export function slopePixels(s: Slopes, from: number): Uint8Array {
  const out = new Uint8Array(s.cells * s.cells * 4);
  s.degrees.forEach((d, i) => {
    if (d < 0 || !(from > 0)) return;
    const t = d / from;
    if (t >= 1) out.set([235, 40, 40, 200], i * 4);
    else if (t >= 0.5) out.set([250, Math.round(220 - (t - 0.5) * 2 * 110), 60, 130], i * 4);
  });
  return out;
}

export interface SlopeFacts {
  /** The texels on the ground. */
  ground: number;
  /** Those at `from` degrees or steeper. */
  steep: number;
  /** The steepest texel's angle; -1 with no ground. */
  most: number;
  /** The steepest places, each `apart` texels or more from one steeper, steepest first. */
  steepest: { x: number; z: number; degrees: number }[];
}

/** What the slopes say against `from`: how much is steeper, and the `list` steepest places that stand apart. */
export function slopeFacts(s: Slopes, from: number, list = 10, apart = 8): SlopeFacts {
  let ground = 0, steep = 0, most = -1;
  const order: number[] = [];
  s.degrees.forEach((d, i) => {
    if (d < 0) return;
    ground++;
    if (d >= from) (steep++, order.push(i));
    if (d > most) most = d;
  });
  order.sort((a, b) => s.degrees[b]! - s.degrees[a]! || a - b);
  const kept: number[] = [];
  for (const i of order) {
    if (kept.length >= list) break;
    const c = i % s.cells, r = Math.floor(i / s.cells);
    if (kept.every((k) => Math.max(Math.abs((k % s.cells) - c), Math.abs(Math.floor(k / s.cells) - r)) >= apart)) kept.push(i);
  }
  return { ground, steep, most, steepest: kept.map((i) => ({ x: ((i % s.cells) + 0.5) * s.step, z: (Math.floor(i / s.cells) + 0.5) * s.step, degrees: s.degrees[i]! })) };
}
