// The ground grid's lines as numbers: where they run over a map and the points each is made of, in three.js's space
// (z negated). No three.js here: useGrid.ts draws them.

/** A fine line every so many of the ground's cells, and every which line is a heavy one. A field's ground has a sample
 *  every 2 steps (place.ts `CELL`; lib/api.ts `MapTerrainInfo.cell`), so a fine line is 10 steps from the next and a
 *  heavy one 100: round numbers of the steps the status bar counts in. Whole cells, so every line runs along a row of
 *  samples, where the drawn triangles have an edge (legacy/move3d.ts `fieldHeight`): it lies on the ground and does
 *  not cut through it. 5 and 10 are a ruling: no grid of the game's own makers was looked for. */
export const FINE_CELLS = 5, HEAVY_EVERY = 10;
/** The most lines one way and the most pieces a line is made of, so a grid never has more than 2 × 256 × 512 pieces
 *  (two points each), and far fewer on ground that is not all bumps (`bends`).
 *  - A field up to 1,024 steps wide has a point at every sample. On a wider one a piece is longer than a cell (two
 *    cells at 2,048 steps): between two points the line is straight, so a bump or a dip narrower than a piece can cover
 *    it or leave it in the air.
 *  - From 2,560 steps on the lines are twice as far apart (20 and 200 steps), from 5,120 four times, and so on. */
export const MOST_LINES = 256, MOST_PIECES = 512;
/** A line lies this high over the ground, so that the ground does not swallow it (drawShapes.ts's `LIFT`). */
export const LIFT = 0.25;
/** A point is left out of a line that passes it this near: less than `LIFT`, so the line stays over the ground. */
export const BEND = 0.12;
/** Where the flat grid of a map without ground (a dungeon) lies: the game's own zero. The stage knows no heights
 *  there; it is where `legacyGround` lays the plane that stands for the map's size and where the walls' sheet lies in
 *  a dungeon (walls/overlay.ts `drawSheet`), so the three agree. */
export const FLAT_LEVEL = 0;
/** Fine lines nearer each other than this many pixels are not drawn, and from so many on in full: from far away they
 *  would only grey the ground, and the heavy ones are left to read. */
const GONE = 4, FULL = 12;

export interface GridGround {
  /** The map's side, in steps. */
  size: number;
  /** Steps between two samples of its ground. */
  cell: number;
  /** The ground's height at the game's x and z; null for a map without ground, whose grid is flat. */
  floor: ((x: number, z: number) => number | null) | null;
}

/** `fine` and `heavy`: x, y, z of two points a piece, in three.js's space. `spacing`: steps from a line to the next. */
export interface GridLines { spacing: number; fine: number[]; heavy: number[] }

/** Steps from a line to the next on a map this wide: `FINE_CELLS` cells, doubled until the lines are few enough. */
export function gridSpacing(size: number, cell: number): number {
  let spacing = FINE_CELLS * cell;
  while (Math.floor(size / spacing) + 1 > MOST_LINES) spacing *= 2;
  return spacing;
}

/** Which points of a line over these heights are kept: its ends and where it bends. The straight piece from a kept
 *  point to the next passes every point left out within `BEND`. Each point is looked at once: from the last kept
 *  point, `low` and `high` hold the slopes that still pass all the points since. */
export function bends(ys: ArrayLike<number>): number[] {
  const kept = [0];
  let from = 0, low = -Infinity, high = Infinity;
  for (let i = 1; i < ys.length; i++) {
    const slope = (ys[i]! - ys[from]!) / (i - from);
    if (slope < low || slope > high) {
      kept.push((from = i - 1));
      [low, high] = [-Infinity, Infinity];
    }
    const run = i - from, rise = ys[i]! - ys[from]!;
    low = Math.max(low, (rise - BEND) / run);
    high = Math.min(high, (rise + BEND) / run);
  }
  if (ys.length > 1) kept.push(ys.length - 1);
  return kept;
}

/** The grid of a map: lines west to east and south to north from its corner at 0, 0, each following the ground. A map
 *  with no size has none. */
export function gridLines({ size, cell, floor }: GridGround): GridLines {
  const out: GridLines = { spacing: 0, fine: [], heavy: [] };
  if (!(size > 0 && cell > 0 && Number.isFinite(size / cell))) return out;
  const spacing = (out.spacing = gridSpacing(size, cell));
  // A flat line is one piece.
  const pieces = floor ? Math.min(MOST_PIECES, Math.ceil(size / cell)) : 1, lift = floor ? LIFT : 0, ys = new Float32Array(pieces + 1);
  for (let k = 0; k * spacing <= size; k++) {
    const at = k * spacing, into = k % HEAVY_EVERY ? out.fine : out.heavy;
    for (const north of [false, true]) {
      // Point `i` of the line: northward along x = `at`, or eastward along z = `at`.
      const place = (i: number): [number, number] => (north ? [at, (i / pieces) * size] : [(i / pieces) * size, at]);
      let last = FLAT_LEVEL;
      for (let i = 0; i <= pieces; i++) ys[i] = last = floor?.(...place(i)) ?? last; // off the ground: as high as before
      const kept = bends(ys);
      for (let j = 1; j < kept.length; j++) {
        const a = kept[j - 1]!, b = kept[j]!, [ax, az] = place(a), [bx, bz] = place(b);
        into.push(ax, ys[a]! + lift, 0 - az, bx, ys[b]! + lift, 0 - bz);
      }
    }
  }
  return out;
}

/** How strongly the fine lines are drawn, 0 to 1, when two of them are `apart` pixels from each other where they are
 *  nearest the camera. */
export const fineStrength = (apart: number): number => (apart > GONE ? Math.min(1, (apart - GONE) / (FULL - GONE)) : 0);
