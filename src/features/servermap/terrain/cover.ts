// A field's coverage painted: which slots the game draws in each patch of the ground, what a dab of the coverage brush
// does to the alpha of a slot's coverage texture, and the edit a stroke ends as. The rules are the game's own, read in
// an Episode 6 Game.exe (FORMAT_SPEC.md, "A field's coverage and light textures"): a patch of 16 cells draws the slots
// its even samples of the map's slot grid name (sub_5DB590 0x5db5d0), and those the two even samples nearest it in
// the patches around it name; slots are drawn in rising order, the tile's first one whole and each later one by its
// coverage's alpha, left out under 8 of 255 (sub_5D8180). Pure.

import { KEEP_ALPHA, SLOTS, TILE, type Cover, type Coverage } from "../../../lib/legacy/coverApi.ts";
import { CELL } from "../place.ts";
import { KEEP, weightOf, type Box, type Brush, type Field } from "./brush.ts";
import { slopeAt, type Floor } from "./measure.ts";
import { CIRCLE, reachOf } from "./shape.ts";

/** Cells a side of the patches the game draws the ground in (32 game units), and the even samples it reads of each. */
export const PATCH_CELLS = 16;
const EVEN = PATCH_CELLS / 2;
/** An alpha under this is not drawn on a slot that is not its tile's first. */
export const DRAWN_FROM = 8;
/** The most alphas one stroke may hold: past it the edit is too large to keep with the map's others. */
export const MOST_ALPHAS = 1_200_000;

/** A field's coverage as painted: each picture by tile * 8 + slot as RGBA (its alpha is every fourth byte), row by row
 *  from the tile's low z; null where the client has no file. */
export interface CoverField { n: number; side: number; planes: (Uint8Array | null)[] }

export const fieldOf = (c: Coverage): CoverField => ({ n: c.n, side: c.side, planes: c.planes });

/** Game units a texel of the coverage covers. */
export const texelOf = (f: CoverField) => TILE / f.side;
/** On how many tiles the client has a coverage file for `slot`. */
export const tilesWith = (f: CoverField, slot: number) => f.planes.filter((plane, i) => plane && i % SLOTS === slot).length;
/** The alpha of texel `k` of `plane`. */
const alphaAt = (plane: Uint8Array, k: number) => plane[k * 4 + 3]!;

// ---- which slots a patch draws ----

/** Per patch (row by row over the whole map, `across` a side): the slots its own even samples name, and those drawn
 *  there with the fringe of the patches around it, as bits. Per tile: the first slot the game draws, whole; -1: none. */
export interface Drawn { across: number; own: Uint8Array; all: Uint8Array; first: Int8Array }

/** The slots the game draws in each patch, from the map's slot grid. `textured`: whether each slot has a detail
 *  texture; a sample naming one that has none stands for the first that has (sub_5C9300 0x5c9481). */
export function drawnOf(materials: Uint8Array, side: number, textured: readonly boolean[]): Drawn {
  const across = Math.floor((side - 1) / PATCH_CELLS), stand = textured.findIndex(Boolean);
  const own = new Uint8Array(across * across), all = new Uint8Array(across * across);
  const bit = (c: number, r: number) => {
    const v = materials[r * side + c]!, slot = v < SLOTS && !textured[v] ? stand : v;
    return slot >= 0 && slot < SLOTS ? 1 << slot : 0;
  };
  /** The slots patch (pc, pr) names in its even samples `i` across and `j` along. */
  const named = (pc: number, pr: number, is: readonly number[], js: readonly number[]) => {
    let bits = 0;
    for (const j of js) for (const i of is) bits |= bit(pc * PATCH_CELLS + 2 * i, pr * PATCH_CELLS + 2 * j);
    return bits;
  };
  const every = Array.from({ length: EVEN }, (_, i) => i), low = [0, 1], high = [EVEN - 2, EVEN - 1];
  for (let pr = 0; pr < across; pr++) for (let pc = 0; pc < across; pc++) own[pr * across + pc] = named(pc, pr, every, every);
  /** The even samples of a patch `d` beside this one that are nearest it: all of them when it is this one's row. */
  const nearest = (d: number) => (d < 0 ? high : d > 0 ? low : every);
  for (let pr = 0; pr < across; pr++)
    for (let pc = 0; pc < across; pc++) {
      let bits = own[pr * across + pc]!;
      for (let dr = -1; dr <= 1; dr++)
        for (let dc = -1; dc <= 1; dc++) {
          const qc = pc + dc, qr = pr + dr;
          if ((dc || dr) && qc >= 0 && qr >= 0 && qc < across && qr < across) bits |= named(qc, qr, nearest(dc), nearest(dr));
        }
      all[pr * across + pc] = bits;
    }
  const perTile = TILE / (PATCH_CELLS * CELL), n = Math.max(1, Math.floor(across / perTile)), first = new Int8Array(n * n).fill(-1);
  for (let t = 0; t < n * n; t++) {
    let bits = 0;
    const pr0 = Math.floor(t / n) * perTile, pc0 = (t % n) * perTile;
    for (let pr = pr0; pr < pr0 + perTile; pr++) for (let pc = pc0; pc < pc0 + perTile; pc++) bits |= all[pr * across + pc]!;
    for (let s = SLOTS - 1; s >= 0; s--) if (bits & (1 << s) && textured[s]) first[t] = s;
  }
  return { across, own, all, first };
}

/** Where game (x, z) lies in the coverage: its tile, its texel in the tile, and its patch over the map; null outside. */
function placeOf(f: CoverField, d: Drawn, x: number, z: number) {
  const u = texelOf(f), tx = Math.floor(x / u), tz = Math.floor(z / u), most = f.n * f.side;
  if (tx < 0 || tz < 0 || tx >= most || tz >= most) return null;
  const tile = Math.floor(tz / f.side) * f.n + Math.floor(tx / f.side), k = (tz % f.side) * f.side + (tx % f.side);
  const pc = Math.min(d.across - 1, Math.floor(x / (PATCH_CELLS * CELL))), pr = Math.min(d.across - 1, Math.floor(z / (PATCH_CELLS * CELL)));
  return { tile, k, patch: pr * d.across + pc };
}

/** The slot seen at game (x, z): the highest the patch draws whose coverage is at least half there, else the lowest
 *  it draws; null where the patch draws none. */
export function topSlot(f: CoverField, d: Drawn, textured: readonly boolean[], x: number, z: number): number | null {
  const at = placeOf(f, d, x, z);
  if (!at) return null;
  const bits = d.all[at.patch]!;
  let lowest: number | null = null;
  for (let s = SLOTS - 1; s >= 0; s--) {
    if (!(bits & (1 << s)) || !textured[s]) continue;
    const plane = f.planes[at.tile * SLOTS + s];
    if (s === d.first[at.tile] || !plane || alphaAt(plane, at.k) >= 128) return s;
    lowest = s;
  }
  return lowest;
}

// ---- the brush ----

export type CoverMode = "paint" | "erase" | "smooth";

/** What the coverage brush does: the slot it works on; how (`paint` brings the slot's alpha to `opacity`, `erase` takes
 *  that share of it away, `smooth` evens it out); whether a paint clears the slots drawn above, so it shows; the slots
 *  that are locked, which no stroke changes; and where it works at all (`gate`: a slope or a height asked for). */
export interface CoverBrush {
  slot: number;
  mode: CoverMode;
  opacity: number;
  above: boolean;
  locked: readonly boolean[];
  gate?: (x: number, z: number) => boolean;
}

/** A stroke under way: the alpha each picture it touched had before, by tile * 8 + slot, and per tile the most of the
 *  brush each texel has had (so a drag over the same ground does not add up). */
export interface CoverStroke { before: Map<number, Uint8Array>; most: Map<number, Float32Array> }
export const beginCover = (): CoverStroke => ({ before: new Map(), most: new Map() });

/** The alpha plane `index` had before the stroke, kept the first time it is asked for. */
function beforeOf(f: CoverField, st: CoverStroke, index: number): Uint8Array | null {
  const plane = f.planes[index];
  if (!plane) return null;
  let was = st.before.get(index);
  if (!was) {
    was = new Uint8Array(f.side * f.side);
    for (let k = 0; k < was.length; k++) was[k] = alphaAt(plane, k);
    st.before.set(index, was);
  }
  return was;
}

/** The mean alpha of the 3 by 3 texels around texel `k` of tile `tile` in slot `slot`: across the tiles' edges too,
 *  where the next tile has the slot's picture, so a smoothed edge leaves no seam. */
function meanAround(f: CoverField, tile: number, slot: number, k: number): number {
  const x = (tile % f.n) * f.side + (k % f.side), z = Math.floor(tile / f.n) * f.side + Math.floor(k / f.side), most = f.n * f.side;
  let sum = 0, count = 0;
  for (let dz = -1; dz <= 1; dz++)
    for (let dx = -1; dx <= 1; dx++) {
      const xx = x + dx, zz = z + dz;
      if (xx < 0 || zz < 0 || xx >= most || zz >= most) continue;
      const plane = f.planes[(Math.floor(zz / f.side) * f.n + Math.floor(xx / f.side)) * SLOTS + slot];
      if (!plane) continue;
      sum += alphaAt(plane, (zz % f.side) * f.side + (xx % f.side));
      count++;
    }
  return count ? sum / count : 0;
}

/** Sets texel `k` of tile `tile` as brush `p` leaves it where `m` of the brush reached it (`w`: of this dab alone). */
function setTexel(f: CoverField, st: CoverStroke, p: CoverBrush, tile: number, k: number, m: number, w: number, touched: Set<number>) {
  const index = tile * SLOTS + p.slot, plane = f.planes[index], was = beforeOf(f, st, index);
  if (!plane || !was) return;
  const put = (i: number, picture: Uint8Array, a: number) => {
    const next = Math.max(0, Math.min(255, Math.round(a)));
    if (picture[k * 4 + 3] === next) return;
    picture[k * 4 + 3] = next;
    touched.add(i);
  };
  if (p.mode === "smooth") return put(index, plane, alphaAt(plane, k) + (meanAround(f, tile, p.slot, k) - alphaAt(plane, k)) * w * p.opacity);
  if (p.mode === "erase") return put(index, plane, was[k]! * (1 - m * p.opacity));
  put(index, plane, was[k]! + (p.opacity * 255 - was[k]!) * m);
  if (!p.above) return;
  // The slots drawn over this one are taken away by as much, so the paint shows.
  for (let s = p.slot + 1; s < SLOTS; s++) {
    const over = tile * SLOTS + s, above = f.planes[over], held = p.locked[s] ? null : beforeOf(f, st, over);
    if (above && held) put(over, above, held[k]! * (1 - m * p.opacity));
  }
}

/** Works brush `p` over the texels `weigh` gives a weight above 0 (by the texel's middle in game units), between the
 *  map's texels (x0, z0) and (x1, z1). The pictures changed, by tile * 8 + slot. */
function work(f: CoverField, st: CoverStroke, p: CoverBrush, [x0, z0, x1, z1]: [number, number, number, number], weigh: (x: number, z: number) => number): number[] {
  const u = texelOf(f), last = f.n * f.side - 1, touched = new Set<number>();
  if (p.locked[p.slot]) return [];
  for (let tz = Math.max(0, z0); tz <= Math.min(last, z1); tz++)
    for (let tx = Math.max(0, x0); tx <= Math.min(last, x1); tx++) {
      const cx = (tx + 0.5) * u, cz = (tz + 0.5) * u, w = weigh(cx, cz);
      if (w <= 0 || (p.gate && !p.gate(cx, cz))) continue;
      const tile = Math.floor(tz / f.side) * f.n + Math.floor(tx / f.side), k = (tz % f.side) * f.side + (tx % f.side);
      let most = st.most.get(tile);
      if (!most) st.most.set(tile, (most = new Float32Array(f.side * f.side)));
      most[k] = Math.max(most[k]!, w);
      setTexel(f, st, p, tile, k, most[k]!, w, touched);
    }
  return [...touched];
}

/** One dab of brush `b` at game (x, z), doing `p`. The pictures it changed, by tile * 8 + slot. */
export function coverDab(f: CoverField, st: CoverStroke, x: number, z: number, b: Brush, p: CoverBrush): number[] {
  const u = texelOf(f), reach = reachOf(b.size, b.shape ?? CIRCLE);
  const box: [number, number, number, number] = [Math.floor((x - reach) / u), Math.floor((z - reach) / u), Math.floor((x + reach) / u), Math.floor((z + reach) / u)];
  return work(f, st, p, box, (cx, cz) => weightOf(b, cx - x, cz - z));
}

/** Brush `p` over the whole map, wherever its gate lets it. The pictures it changed. */
export const coverFill = (f: CoverField, st: CoverStroke, p: CoverBrush): number[] => work(f, st, p, [0, 0, f.n * f.side - 1, f.n * f.side - 1], () => 1);

/** Where a slope (degrees) and a height (the game's y) are both within what is asked; null asks for nothing. */
export function gateOf(floor: Floor, slope: readonly [number, number] | null, height: readonly [number, number] | null): CoverBrush["gate"] {
  if (!slope && !height) return undefined;
  return (x, z) => {
    const y = floor(x, z);
    if (y === null || (height && (y < height[0] || y > height[1]))) return false;
    const steep = slope ? slopeAt(floor, x, z) : 0;
    return !slope || (steep !== null && steep >= slope[0] && steep <= slope[1]);
  };
}

/** Puts back every picture the stroke touched, as it was. The pictures put back. */
export function dropCover(f: CoverField, st: CoverStroke): number[] {
  for (const [index, was] of st.before) {
    const plane = f.planes[index];
    if (plane) for (let k = 0; k < was.length; k++) plane[k * 4 + 3] = was[k]!;
  }
  return [...st.before.keys()];
}

/** The box of texels of picture `index` the stroke changed: [x0, z0, x1, z1] in the tile; null when none. */
function changedBox(f: CoverField, st: CoverStroke, index: number): [number, number, number, number] | null {
  const plane = f.planes[index], was = st.before.get(index);
  if (!plane || !was) return null;
  let x0 = f.side, z0 = f.side, x1 = -1, z1 = -1;
  for (let k = 0; k < was.length; k++) {
    if (alphaAt(plane, k) === was[k]) continue;
    const x = k % f.side, z = Math.floor(k / f.side);
    [x0, z0, x1, z1] = [Math.min(x0, x), Math.min(z0, z), Math.max(x1, x), Math.max(z1, z)];
  }
  return x1 < 0 ? null : [x0, z0, x1, z1];
}

/** What the stroke ends as: for each picture it changed, the alpha of the box of texels changed, -1 where a texel is
 *  as it was. */
export function coverOps(f: CoverField, st: CoverStroke): Cover[] {
  const out: Cover[] = [];
  for (const [index, was] of [...st.before].sort((a, b) => a[0] - b[0])) {
    const box = changedBox(f, st, index), plane = f.planes[index];
    if (!box || !plane) continue;
    const [x0, z0, x1, z1] = box, tile = Math.floor(index / SLOTS), alpha: number[] = [];
    for (let z = z0; z <= z1; z++)
      for (let x = x0; x <= x1; x++) {
        const k = z * f.side + x;
        alpha.push(alphaAt(plane, k) === was[k] ? KEEP_ALPHA : alphaAt(plane, k));
      }
    out.push({ slot: index % SLOTS, side: f.side, x: (tile % f.n) * f.side + x0, z: Math.floor(tile / f.n) * f.side + z0, w: x1 - x0 + 1, alpha });
  }
  return out;
}

/** How many alphas the strokes hold. */
export const alphasIn = (covers: readonly Cover[]) => covers.reduce((n, c) => n + c.alpha.length, 0);

/** Names `slot` in the map's slot grid wherever the stroke left it drawn in a patch whose own even samples do not name
 *  it: one even sample of the patch, the nearest to its middle of the slot it names most, is given to `slot` (never a
 *  locked slot's, never a slot's last sample in the patch). The grid is changed in place; the box of samples changed. */
export function nameSlot(field: Pick<Field, "side" | "materials">, f: CoverField, st: CoverStroke, slot: number, locked: readonly boolean[]): Box | null {
  const u = texelOf(f), perPatch = (PATCH_CELLS * CELL) / u, across = Math.floor((field.side - 1) / PATCH_CELLS);
  let box: Box | null = null;
  for (const index of st.before.keys()) {
    const changed = index % SLOTS === slot ? changedBox(f, st, index) : null, plane = f.planes[index];
    if (!changed || !plane) continue;
    const tile = Math.floor(index / SLOTS), col = tile % f.n, row = Math.floor(tile / f.n), patches = f.side / perPatch;
    for (let pz = Math.floor(changed[1] / perPatch); pz <= Math.floor(changed[3] / perPatch); pz++)
      for (let px = Math.floor(changed[0] / perPatch); px <= Math.floor(changed[2] / perPatch); px++) {
        const pc = col * patches + px, pr = row * patches + pz;
        if (pc >= across || pr >= across || !drawnIn(plane, f.side, px * perPatch, pz * perPatch, perPatch)) continue;
        const at = sampleFor(field, pc, pr, slot, locked);
        if (at === null) continue;
        field.materials[at] = slot;
        const c = at % field.side, r = Math.floor(at / field.side);
        box = box ? { x: Math.min(box.x, c), z: Math.min(box.z, r), w: Math.max(box.x + box.w, c + 1) - Math.min(box.x, c), h: Math.max(box.z + box.h, r + 1) - Math.min(box.z, r) } : { x: c, z: r, w: 1, h: 1 };
      }
  }
  return box;
}

/** Whether any texel of the `size` by `size` box from (x0, z0) of `plane` is drawn. */
function drawnIn(plane: Uint8Array, side: number, x0: number, z0: number, size: number): boolean {
  for (let z = z0; z < Math.min(side, z0 + size); z++) for (let x = x0; x < Math.min(side, x0 + size); x++) if (alphaAt(plane, z * side + x) >= DRAWN_FROM) return true;
  return false;
}

/** The even sample of patch (pc, pr) to give to `slot`; null when the patch names it already, or has none to give. */
function sampleFor(field: Pick<Field, "side" | "materials">, pc: number, pr: number, slot: number, locked: readonly boolean[]): number | null {
  const counts = new Map<number, number>(), samples: number[] = [];
  for (let j = 0; j < EVEN; j++)
    for (let i = 0; i < EVEN; i++) {
      const at = (pr * PATCH_CELLS + 2 * j) * field.side + pc * PATCH_CELLS + 2 * i, v = field.materials[at]!;
      if (v === slot) return null;
      counts.set(v, (counts.get(v) ?? 0) + 1);
      samples.push(at);
    }
  const giving = [...counts].filter(([v, count]) => count >= 2 && v !== KEEP && !locked[v]).sort((a, b) => b[1] - a[1])[0];
  if (!giving) return null;
  const middle = (EVEN - 1) / 2, far = (k: number) => Math.hypot((k % EVEN) - middle, Math.floor(k / EVEN) - middle);
  let best: number | null = null;
  samples.forEach((at, k) => {
    if (field.materials[at] === giving[0] && (best === null || far(k) < far(samples.indexOf(best)))) best = at;
  });
  return best;
}

// ---- the ground baked to one picture ----

/** What a bake reads: the coverage, the slots each patch draws, the slots' detail textures (one after another, each
 *  `detailSide` a side) with their tile sizes, the light textures (one a tile, each `side` a side; null: unlit) and
 *  the slots left out. */
export interface BakeParts {
  field: CoverField;
  drawn: Drawn;
  details: Uint8Array;
  detailSide: number;
  tiles: readonly number[];
  light: { side: number; data: Uint8Array } | null;
  hidden?: readonly boolean[];
}

/** Where the game draws nothing. */
const NOTHING: readonly [number, number, number] = [8, 8, 10];

/** The texel of a `side` by `side` picture (RGBA from `from` in `data`) at (u, v), 0 to 1, between its four nearest;
 *  its edge texels go on past the edge, as the game clamps a coverage and a light texture. */
function between(data: Uint8Array, from: number, side: number, u: number, v: number, out: number[]) {
  const x = Math.min(side - 1, Math.max(0, u * side - 0.5)), y = Math.min(side - 1, Math.max(0, v * side - 0.5));
  const x0 = Math.floor(x), y0 = Math.floor(y), x1 = Math.min(side - 1, x0 + 1), y1 = Math.min(side - 1, y0 + 1), fx = x - x0, fy = y - y0;
  for (let c = 0; c < 4; c++) {
    const a = data[from + (y0 * side + x0) * 4 + c]!, b = data[from + (y0 * side + x1) * 4 + c]!;
    const d = data[from + (y1 * side + x0) * 4 + c]!, e = data[from + (y1 * side + x1) * 4 + c]!;
    out[c] = (a + (b - a) * fx) * (1 - fy) + (d + (e - d) * fx) * fy;
  }
}

/** The whole field as the game blends it, `side` by `side` pixels as RGBA, row by row from the map's low z (the way
 *  the client's own coverage textures lie). */
export function baked(p: BakeParts, side: number): Uint8Array {
  const f = p.field, extent = f.n * TILE, out = new Uint8Array(side * side * 4);
  const cov = [0, 0, 0, 0], lit = [0, 0, 0, 0], patch = PATCH_CELLS * CELL, ds = p.detailSide;
  for (let pz = 0; pz < side; pz++)
    for (let px = 0; px < side; px++) {
      const x = ((px + 0.5) / side) * extent, z = ((pz + 0.5) / side) * extent;
      const col = Math.min(f.n - 1, Math.floor(x / TILE)), row = Math.min(f.n - 1, Math.floor(z / TILE)), tile = row * f.n + col;
      const lx = x - col * TILE, lz = z - row * TILE, u = lx / TILE, v = lz / TILE;
      const bits = p.drawn.all[Math.min(p.drawn.across - 1, Math.floor(z / patch)) * p.drawn.across + Math.min(p.drawn.across - 1, Math.floor(x / patch))]!;
      let [r, g, b] = NOTHING;
      for (let s = 0; s < SLOTS; s++) {
        const rep = p.tiles[s] ?? 0;
        if (!(bits & (1 << s)) || p.hidden?.[s] || rep <= 0) continue;
        const plane = f.planes[tile * SLOTS + s];
        if (plane) between(plane, 0, f.side, u, v, cov);
        else (cov[0] = cov[1] = cov[2] = 0), (cov[3] = 255);
        const wrap = (a: number) => Math.floor((((a / rep) % 1) + 1) % 1 * ds) % ds, at = s * ds * ds * 4 + (wrap(lz) * ds + wrap(lx)) * 4;
        const own = (c: number) => Math.min(255, Math.max(0, p.details[at + c]! + cov[c]! - 127.5));
        if (s === p.drawn.first[tile]) [r, g, b] = [own(0), own(1), own(2)];
        else if (cov[3]! >= DRAWN_FROM) {
          const a = cov[3]! / 255;
          [r, g, b] = [r + (own(0) - r) * a, g + (own(1) - g) * a, b + (own(2) - b) * a];
        }
      }
      if (p.light) {
        between(p.light.data, tile * p.light.side * p.light.side * 4, p.light.side, u, v, lit);
        [r, g, b] = [(r * lit[0]!) / 255, (g * lit[1]!) / 255, (b * lit[2]!) / 255];
      }
      out.set([Math.round(r), Math.round(g), Math.round(b), 255], (pz * side + px) * 4);
    }
  return out;
}

/** One dab of the slot grid's own paint (brush.ts `paintDab`) that leaves the samples of locked slots, and those the
 *  gate keeps out, as they were when the stroke began (`before`). */
export function gridKept(f: Pick<Field, "side" | "materials">, before: Uint8Array, box: Box | null, locked: readonly boolean[], gate: CoverBrush["gate"]): Box | null {
  if (!box) return null;
  const { x, z, w, h } = box;
  for (let r = z; r < z + h; r++)
    for (let c: number = x; c < x + w; c++) {
      const k = r * f.side + c, was = before[k]!;
      if (f.materials[k] !== was && (locked[was] || (gate && !gate(c * CELL, r * CELL)))) f.materials[k] = was;
    }
  return box;
}
