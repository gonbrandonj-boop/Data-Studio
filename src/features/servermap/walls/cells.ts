// The walls of a server map as cells: bit x + z * size of the bitmap, lowest bit first, set = a wall (the server's
// rule). The brush's cells, a stroke and its undo, the colours of the overlay, and the words of the values. Pure.

/** A cell of the map: x and z, whole steps. */
export type Cell = readonly [number, number];

/** The brush's widest radius, in cells. */
export const MOST_RADIUS = 32;

/** Whether cell (x, z) is a wall; outside the map or the bitmap is none. */
export function isWall(bits: Uint8Array, size: number, x: number, z: number): boolean {
  if (x < 0 || z < 0 || x >= size || z >= size) return false;
  const bit = x + z * size;
  return ((bits[bit >> 3] ?? 0) >> (bit & 7)) & 1 ? true : false;
}

/** The cell a point of the game's map is on, as the server truncates it; null off the map. */
export function cellAt(size: number, x: number, z: number): Cell | null {
  const cx = Math.trunc(x), cz = Math.trunc(z);
  return Number.isFinite(x) && Number.isFinite(z) && cx >= 0 && cz >= 0 && cx < size && cz < size ? [cx, cz] : null;
}

/** The cells of a round brush of `radius` cells (0: one cell) at `at`, on the map. */
export function brush(size: number, at: Cell, radius: number): number[] {
  const r = Math.max(0, Math.min(MOST_RADIUS, Math.floor(radius))), out: number[] = [];
  for (let dz = -r; dz <= r; dz++)
    for (let dx = -r; dx <= r; dx++) {
      const x = at[0] + dx, z = at[1] + dz;
      if (dx * dx + dz * dz <= r * r + r && x >= 0 && z >= 0 && x < size && z < size) out.push(x + z * size);
    }
  return out;
}

/** The brush at every cell from `from` to `to`, so a quick drag leaves no gap. */
export function brushLine(size: number, from: Cell, to: Cell, radius: number): number[] {
  const steps = Math.max(Math.abs(to[0] - from[0]), Math.abs(to[1] - from[1]), 1), seen = new Set<number>();
  for (let i = 0; i <= steps; i++) {
    const at: Cell = [Math.round(from[0] + ((to[0] - from[0]) * i) / steps), Math.round(from[1] + ((to[1] - from[1]) * i) / steps)];
    for (const c of brush(size, at, radius)) seen.add(c);
  }
  return [...seen];
}

/** One stroke: the cells it changes, each with what it was. Undo puts back `was`. */
export interface Stroke { cells: number[]; wall: boolean; was: boolean[] }

/** The cells of `cells` that `wall` changes, as a stroke; null when it changes none. */
export function strokeOf(bits: Uint8Array, cells: Iterable<number>, wall: boolean): Stroke | null {
  const out: number[] = [], was: boolean[] = [];
  for (const c of new Set(cells)) {
    const on = ((bits[c >> 3] ?? 0) >> (c & 7)) & 1 ? true : false;
    if (on !== wall) (out.push(c), was.push(on));
  }
  return out.length ? { cells: out, wall, was } : null;
}

/** A copy of `bits` with the cells set or cleared. */
export function applied(bits: Uint8Array, cells: readonly number[], wall: boolean): Uint8Array {
  const out = bits.slice();
  for (const c of cells) {
    if (c >> 3 >= out.length) continue;
    if (wall) out[c >> 3]! |= 1 << (c & 7);
    else out[c >> 3]! &= ~(1 << (c & 7));
  }
  return out;
}

/** What takes a stroke back: the cells that were walls and those that were open. */
export function undoOf(stroke: Stroke): { wall: number[]; open: number[] } {
  const wall: number[] = [], open: number[] = [];
  stroke.cells.forEach((c, i) => (stroke.was[i] ? wall : open).push(c));
  return { wall, open };
}

/** The overlay's colour of a cell (RGBA): the monsters' and the players' walls both, the monsters' only, the
 *  players' only, or nothing. `players` null: no players' walls are known. */
export function wallColour(monsters: boolean, players: boolean | null): readonly [number, number, number, number] {
  if (monsters && (players ?? true)) return [235, 64, 52, 170];
  if (monsters) return [255, 170, 40, 170];
  if (players) return [70, 150, 255, 170];
  return [0, 0, 0, 0];
}

/** The overlay as RGBA bytes, row z = 0 first; `players` an empty array when there are none. */
export function overlayPixels(size: number, monsters: Uint8Array, players: Uint8Array | null): Uint8Array {
  const out = new Uint8Array(size * size * 4), known = players && players.length ? players : null;
  for (let z = 0; z < size; z++)
    for (let x = 0; x < size; x++) {
      const c = wallColour(isWall(monsters, size, x, z), known ? isWall(known, size, x, z) : null), at = (x + z * size) * 4;
      out[at] = c[0];
      out[at + 1] = c[1];
      out[at + 2] = c[2];
      out[at + 3] = c[3];
    }
  return out;
}

/** A respawn time in words: "5 s", "3 min", "4 h", "7 days". */
export function respawnWords(ms: number): string {
  if (ms === 0) return "never by itself";
  const s = ms / 1000;
  if (s < 60) return `${s} s`;
  if (s < 3600) return `${s / 60} min`;
  if (s < 86400) return `${s / 3600} h`;
  const days = s / 86400;
  return `${days} day${days === 1 ? "" : "s"}`;
}
