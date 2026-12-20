// The generator: a forest, a mountain, a valley, an island, a village, a city, a road, a river, a PvP arena, a monster
// camp or a dungeon's decoration made from an ask (where, how large, which of the client's models, a seed and what the
// ground must be like) as a plan of the edits the hand tools make: a ground stroke, lines, and rules of places. Nothing
// is changed here: the plan is looked at first (its words, and the map drawn with it), then kept as one undo step or
// thrown away. The same ask on the same map gives the same plan. Pure.

import type { GroundOp, GroundSpot, LineOp, RuleOp } from "../../../lib/legacy/groundApi";
import type { MapOp } from "../../../lib/legacy/mapEditApi";
import { CELL } from "../place.ts";
import { alongLine, curvedPoints, lengthOf, pathOf } from "../terrain/along.ts";
import { HIGH, LOW, strokeOp, type Box, type Field } from "../terrain/brush.ts";
import { slopeAt, type Floor } from "../terrain/measure.ts";
import { clearOf, MOST_PLACES, owed, randomOf, scatter, type Obstacle } from "../terrain/scatter.ts";
import { noiseAt } from "../terrain/sculpt.ts";

export type GenKind = "forest" | "mountain" | "valley" | "island" | "village" | "city" | "road" | "river" | "arena" | "camp" | "dungeon";
/** What a model is used as: a tree, a house, a thing standing about (a well, a crate, a tent), a piece of wall or fence. */
export type Role = "trees" | "houses" | "things" | "walls";
/** A model of the client: its placement list ("place0": buildings) and its file. */
export interface Model { list: string; name: string }

/** Each kind: its name, whether it shapes or needs a field's ground, whether a second place says where it runs to
 *  (a road's end; "may": a valley's or a village street's way), the models it places (the first ones it cannot do
 *  without), and what its amount is. */
export const GEN_KINDS: Record<GenKind, { label: string; field: boolean; second: boolean | "may"; needs: Role[]; takes: Role[]; amount: { label: string; first: number; least: number } | null }> = {
  forest: { label: "Forest", field: true, second: false, needs: ["trees"], takes: ["trees"], amount: null },
  mountain: { label: "Mountain", field: true, second: false, needs: [], takes: [], amount: { label: "Height", first: 60, least: 0.1 } },
  valley: { label: "Valley", field: true, second: "may", needs: [], takes: [], amount: { label: "Depth", first: 30, least: 0.1 } },
  island: { label: "Island", field: true, second: false, needs: [], takes: ["trees"], amount: { label: "Height", first: 30, least: 0.1 } },
  village: { label: "Village", field: true, second: "may", needs: ["houses"], takes: ["houses", "things", "trees"], amount: null },
  city: { label: "City", field: true, second: false, needs: ["houses"], takes: ["houses", "things"], amount: null },
  road: { label: "Road", field: true, second: true, needs: [], takes: [], amount: { label: "Depth", first: 0.5, least: 0 } },
  river: { label: "River", field: true, second: "may", needs: [], takes: [], amount: { label: "Depth", first: 4, least: 0.1 } },
  arena: { label: "PvP arena", field: true, second: false, needs: [], takes: ["walls"], amount: { label: "Rim height", first: 6, least: 0 } },
  camp: { label: "Monster camp", field: false, second: false, needs: ["things"], takes: ["things", "walls"], amount: null },
  dungeon: { label: "Dungeon decoration", field: false, second: false, needs: ["things"], takes: ["things"], amount: null },
};

export const ROLES: Record<Role, string> = { trees: "Trees", houses: "Houses", things: "Things standing about", walls: "Wall or fence pieces" };
/** The placement list a role's models are looked for in. */
export const ROLE_LIST: Record<Role, string> = { trees: "place2", houses: "place0", things: "place1", walls: "place1" };

/** The models a map uses most for `role`, the most used first: the client's own choice for this map. A wall or fence
 *  piece is a shape whose file says so; none is guessed. */
export function mostUsed(placements: readonly { names: readonly string[]; rows: readonly { index: number }[] }[], role: Role, most: number): Model[] {
  const list = ROLE_LIST[role], of = placements[Number(list.slice(5))];
  if (!of) return [];
  const rows = of.names.map(() => 0);
  for (const r of of.rows) if (rows[r.index] !== undefined) rows[r.index]!++;
  return of.names
    .map((name, k) => ({ name, rows: rows[k]! }))
    .filter((m) => m.rows > 0 && m.name.trim() !== "" && (role !== "walls" || /fence|wall/i.test(m.name)) && (role !== "things" || !/fence|wall/i.test(m.name)))
    .sort((a, b) => b.rows - a.rows || a.name.localeCompare(b.name))
    .slice(0, most)
    .map((m) => ({ list, name: m.name }));
}

export interface Ask {
  kind: GenKind;
  /** Its middle (a road's or a river's start), and how far it reaches from there. */
  x: number;
  z: number;
  radius: number;
  /** Where a road, a river, a valley or a village's street runs to; none: the kind finds its own way. */
  to: readonly [number, number] | null;
  seed: number;
  /** A mountain's or an island's height, a valley's, a road's or a river's depth, an arena's rim. */
  amount: number;
  /** Places per 100 by 100 units, of trees and of things. */
  density: number;
  /** Units between two houses along a street, between two things of a camp's ring; trees and things stand half as far apart at least. */
  spacing: number;
  /** A road's or a street's width. */
  width: number;
  models: Partial<Record<Role, readonly Model[]>>;
  /** The steepest ground, in degrees, a place stands on and a road likes to climb; null: any. */
  steepest: number | null;
  /** The lowest and highest ground a place stands on; null: any. */
  heights: readonly [number, number] | null;
  /** Units every place keeps clear of what stands on the map; null: what stands there is not looked at. */
  clearBy: number | null;
  /** Units every place keeps clear of a road's or a river's edge. */
  pathClear: number;
  /** The ground slot a road, a street or an arena's floor is painted with; null: as it is. */
  slot: number | null;
  /** A dungeon's decoration stands by the walls only, turned into the room. */
  byWalls: boolean;
}

export const FIRST_ASK: Ask = {
  kind: "forest", x: 0, z: 0, radius: 60, to: null, seed: 1, amount: 40, density: 40, spacing: 24, width: 8, models: {}, steepest: 30, heights: null, clearBy: 2, pathClear: 3, slot: null, byWalls: true,
};
export const LEAST_RADIUS = 8, MOST_RADIUS = 600, MOST_AMOUNT = 400;

/** The map a plan is made on: its field (none: a dungeon), the height of its floor, what stands on it, its lines, and
 *  the names its rules and lines have. */
export interface World { field: Field | null; floor: Floor; obstacles: readonly Obstacle[]; lines: readonly LineOp[]; taken: readonly string[] }

/** The places a plan makes of a group of models, each as often as its weight. */
export interface Made { rule: string; models: Model[]; weights: number[]; places: GroundSpot[] }
/** Places a plan did not make, and why. */
export interface Left { steep: number; taken: number; path: number; off: number }
export interface Plan {
  kind: GenKind;
  name: string;
  /** The ground stroke, the box of samples it changes and the heights of the whole field with it. */
  ground: Extract<GroundOp, { op: "ground" }> | null;
  box: Box | null;
  heights: Float32Array | null;
  paint: Extract<GroundOp, { op: "paint" }> | null;
  lines: LineOp[];
  rules: Made[];
  left: Left;
  /** The samples of the ground it scatters places over (`all`), and those of them that take none, by why. */
  unfit: Left & { all: number };
  /** The box on the ground it reaches over, in units: a monster area of a camp is drawn over it. */
  area: { x0: number; z0: number; x1: number; z1: number };
  words: string[];
}

const bell = (t: number) => (t >= 1 ? 0 : (1 - t * t) ** 2);
const smooth = (t: number) => (t <= 0 ? 0 : t >= 1 ? 1 : t * t * (3 - 2 * t));
const lerp = (a: number, b: number, t: number) => a + (b - a) * t;
const n1 = (v: number) => (Math.round(v * 10) / 10).toFixed(1);
const count = (k: number, one: string, many = `${one}s`) => `${k.toLocaleString("en-US")} ${k === 1 ? one : many}`;

/** The height of `heights` at the game's (x, z), between its samples; null off the field. */
export function heightAt(side: number, heights: Float32Array, x: number, z: number): number | null {
  const edge = (side - 1) * CELL;
  if (!(x >= 0 && z >= 0 && x <= edge && z <= edge)) return null;
  const c = Math.min(side - 2, Math.floor(x / CELL)), r = Math.min(side - 2, Math.floor(z / CELL)), fx = x / CELL - c, fz = z / CELL - r, k = r * side + c;
  return lerp(lerp(heights[k]!, heights[k + 1]!, fx), lerp(heights[k + side]!, heights[k + side + 1]!, fx), fz);
}

/** The box of the field's samples within `reach` of (cx, cz) each way; null: none of them is. */
function boxAt(side: number, cx: number, cz: number, reach: number): Box | null {
  const c0 = Math.max(0, Math.floor((cx - reach) / CELL)), c1 = Math.min(side - 1, Math.ceil((cx + reach) / CELL));
  const r0 = Math.max(0, Math.floor((cz - reach) / CELL)), r1 = Math.min(side - 1, Math.ceil((cz + reach) / CELL));
  return c0 > c1 || r0 > r1 ? null : { x: c0, z: r0, w: c1 - c0 + 1, h: r1 - r0 + 1 };
}

/** Every sample within `reach` of (cx, cz) set to what `to` makes of it. The box of samples looked at; null: none. */
function reshape(side: number, heights: Float32Array, cx: number, cz: number, reach: number, to: (x: number, z: number, h: number, d: number) => number): Box | null {
  const box = boxAt(side, cx, cz, reach);
  if (!box) return null;
  for (let r = box.z; r < box.z + box.h; r++)
    for (let c = box.x; c < box.x + box.w; c++) {
      const x = c * CELL, z = r * CELL, k = r * side + c;
      heights[k] = Math.min(HIGH, Math.max(LOW, to(x, z, heights[k]!, Math.hypot(x - cx, z - cz))));
    }
  return box;
}

const toSegment = (x: number, z: number, a: readonly [number, number], b: readonly [number, number]) => {
  const dx = b[0] - a[0], dz = b[1] - a[1], long = dx * dx + dz * dz, t = long > 0 ? Math.min(1, Math.max(0, ((x - a[0]) * dx + (z - a[1]) * dz) / long)) : 0;
  return Math.hypot(x - (a[0] + dx * t), z - (a[1] + dz * t));
};

/** The lines as circles along them, each as wide as its line: `clearOf` of these keeps a place off a road. */
export function alongLines(lines: readonly Pick<LineOp, "points" | "width">[]): Obstacle[] {
  const out: Obstacle[] = [];
  for (const l of lines) {
    const path = pathOf(l.points, false), gap = Math.max(1, l.width / 4);
    path.forEach((p, i) => {
      const q = path[i + 1];
      if (!q) return void out.push({ x: p[0], z: p[1], r: l.width / 2 });
      const n = Math.max(1, Math.ceil(Math.hypot(q[0] - p[0], q[1] - p[1]) / gap));
      for (let k = 0; k < n; k++) out.push({ x: lerp(p[0], q[0], k / n), z: lerp(p[1], q[1], k / n), r: l.width / 2 });
    });
  }
  return out;
}

/** A way from `a` to `b` over the field, a step of `step` units at a time (also slantwise), with the least `cost`
 *  (a step's cost from its length, the ground at its two ends and where it ends). Null: there is none on the field. */
export function route(side: number, heights: Float32Array, a: readonly [number, number], b: readonly [number, number], cost: (long: number, from: number, to: number, x: number, z: number) => number, step = 8): [number, number][] | null {
  const edge = (side - 1) * CELL, pad = Math.max(64, Math.hypot(b[0] - a[0], b[1] - a[1]) / 2);
  // The steps start at `a`, so that the way leaves it straight; it ends with one short stretch to `b`.
  const low = (at: number, least: number) => at - Math.floor((at - Math.max(0, least)) / step) * step;
  const x0 = low(a[0], Math.min(a[0], b[0]) - pad), z0 = low(a[1], Math.min(a[1], b[1]) - pad), x1 = Math.min(edge, Math.max(a[0], b[0]) + pad), z1 = Math.min(edge, Math.max(a[1], b[1]) + pad);
  const w = Math.floor((x1 - x0) / step) + 1, h = Math.floor((z1 - z0) / step) + 1, node = (p: readonly [number, number]) => Math.min(h - 1, Math.max(0, Math.round((p[1] - z0) / step))) * w + Math.min(w - 1, Math.max(0, Math.round((p[0] - x0) / step)));
  if (!(w > 0 && h > 0) || [a, b].some((p) => heightAt(side, heights, p[0], p[1]) === null)) return null;
  const at = (k: number): [number, number] => [x0 + (k % w) * step, z0 + Math.floor(k / w) * step], start = node(a), goal = node(b);
  const best = new Float64Array(w * h).fill(Infinity), from = new Int32Array(w * h).fill(-1), done = new Uint8Array(w * h);
  // A heap of nodes by what they cost so far and the straight way that is left.
  const heap: [number, number][] = [];
  const push = (f: number, k: number) => {
    heap.push([f, k]);
    for (let i = heap.length - 1; i > 0; ) {
      const up = (i - 1) >> 1;
      if (heap[up]![0] <= heap[i]![0]) break;
      [heap[up], heap[i]] = [heap[i]!, heap[up]!];
      i = up;
    }
  };
  const pop = () => {
    const top = heap[0]!, last = heap.pop()!;
    if (heap.length) {
      heap[0] = last;
      for (let i = 0; ; ) {
        const l = i * 2 + 1, r = l + 1, least = r < heap.length && heap[r]![0] < heap[l]![0] ? r : l;
        if (l >= heap.length || heap[i]![0] <= heap[least]![0]) break;
        [heap[i], heap[least]] = [heap[least]!, heap[i]!];
        i = least;
      }
    }
    return top;
  };
  const [gx, gz] = at(goal);
  best[start] = 0;
  push(0, start);
  while (heap.length) {
    const [, k] = pop();
    if (done[k]) continue;
    done[k] = 1;
    if (k === goal) break;
    const [x, z] = at(k), here = heightAt(side, heights, x, z)!;
    for (let dz = -1; dz <= 1; dz++)
      for (let dx = -1; dx <= 1; dx++) {
        const c = (k % w) + dx, r = Math.floor(k / w) + dz, n = r * w + c;
        if ((!dx && !dz) || c < 0 || r < 0 || c >= w || r >= h || done[n]) continue;
        const nx = x + dx * step, nz = z + dz * step, there = heightAt(side, heights, nx, nz);
        if (there === null) continue;
        const long = Math.hypot(dx, dz) * step, total = best[k]! + Math.max(long, cost(long, here, there, nx, nz));
        if (total < best[n]!) {
          best[n] = total;
          from[n] = k;
          push(total + Math.hypot(gx - nx, gz - nz), n);
        }
      }
  }
  if (!done[goal]) return null;
  const out: [number, number][] = [];
  for (let k = goal; k !== -1; k = from[k]!) out.push(at(k));
  out.reverse();
  out[0] = [a[0], a[1]];
  out[out.length - 1] = [b[0], b[1]];
  return out;
}

/** `path` with the points left out that lie within `by` of the straight way between the ones kept. */
export function thinned(path: readonly [number, number][], by: number): [number, number][] {
  if (path.length < 3) return path.map(([x, z]) => [x, z]);
  let far = 0, at = 0;
  for (let i = 1; i < path.length - 1; i++) {
    const d = toSegment(path[i]![0], path[i]![1], path[0]!, path[path.length - 1]!);
    if (d > far) [far, at] = [d, i];
  }
  if (far <= by) return [[...path[0]!], [...path[path.length - 1]!]];
  return [...thinned(path.slice(0, at + 1), by).slice(0, -1), ...thinned(path.slice(at), by)];
}

/** `path` with each corner cut `by` units before and after it, and at most `most` points: a way found a step at a
 *  time, made round without leaving the ground it was found on (a curve through fewer points cuts across what the way
 *  went round). */
export function eased(path: readonly [number, number][], most: number, by = 4): [number, number][] {
  let kept = thinned(path, 0.01);
  for (let slack = 1; kept.length * 2 > most && slack <= 64; slack *= 2) kept = thinned(path, slack);
  const out: [number, number][] = [[...kept[0]!]];
  for (let i = 1; i < kept.length - 1; i++) {
    const [a, c, b] = [kept[i - 1]!, kept[i]!, kept[i + 1]!], into = Math.hypot(c[0] - a[0], c[1] - a[1]), on = Math.hypot(b[0] - c[0], b[1] - c[1]), cut = Math.min(by, into / 2, on / 2);
    if (!(cut > 0)) continue;
    out.push([c[0] - ((c[0] - a[0]) / into) * cut, c[1] - ((c[1] - a[1]) / into) * cut], [c[0] + ((b[0] - c[0]) / on) * cut, c[1] + ((b[1] - c[1]) / on) * cut]);
  }
  if (kept.length > 1) out.push([...kept[kept.length - 1]!]);
  // Two corners a short stretch apart are cut to the same point between them: once is enough.
  const all = out.filter((q, i) => i === 0 || Math.hypot(q[0] - out[i - 1]![0], q[1] - out[i - 1]![1]) > 1e-6);
  // Still more than `most` (a way with a turn every few units over thousands): evenly fewer of them, its two ends kept.
  return all.length <= most ? all : Array.from({ length: most }, (_, i) => all[Math.round((i * (all.length - 1)) / (most - 1))]!);
}

/** The name a kind's next plan takes: "forest 2" when a rule or a line of "forest 1" is on the map. */
export function nameOf(kind: GenKind, taken: readonly string[]): string {
  for (let n = 1; ; n++) if (!taken.some((t) => t === `${kind} ${n}` || t.startsWith(`${kind} ${n} `))) return `${kind} ${n}`;
}

/** A disc of the field's samples as a rule's area: those from `from` to `to` units of (cx, cz). */
function disc(side: number, cx: number, cz: number, from: number, to: number): Uint8Array {
  const area = new Uint8Array(side * side), box = boxAt(side, cx, cz, to);
  if (!box) return area;
  for (let r = box.z; r < box.z + box.h; r++)
    for (let c = box.x; c < box.x + box.w; c++) {
      const d = Math.hypot(c * CELL - cx, r * CELL - cz);
      if (d >= from && d <= to) area[r * side + c] = 1;
    }
  return area;
}

/** A plan for `ask` on `world`; or, in words, why none can be made. */
export function generate(ask: Ask, world: World): Plan | string {
  const kind = GEN_KINDS[ask.kind], f = world.field, name = nameOf(ask.kind, world.taken);
  if (!kind) return "That is no kind the generator makes";
  if (![ask.x, ask.z, ask.radius, ask.amount, ask.density, ask.spacing, ask.width, ask.seed].every(Number.isFinite)) return "A number of the ask is missing";
  if (ask.radius < LEAST_RADIUS || ask.radius > MOST_RADIUS) return `It reaches ${LEAST_RADIUS} to ${MOST_RADIUS} units from its middle`;
  if (kind.amount && !(ask.amount >= kind.amount.least && ask.amount <= MOST_AMOUNT)) return `Its ${kind.amount.label.toLowerCase()} is ${kind.amount.least} to ${MOST_AMOUNT} units`;
  if (!(ask.width >= 1 && ask.width <= 512) || !(ask.spacing >= 1 && ask.spacing <= 512) || !(ask.density >= 0 && ask.density <= 400)) return "A road is 1 to 512 units wide, places stand 1 to 512 units apart, and there are at most 400 of them on 100 by 100 units";
  if (![ask.steepest ?? 0, ask.clearBy ?? 0, ask.pathClear, ...(ask.heights ?? [])].every(Number.isFinite)) return "A limit of the ask is no number";
  if (ask.slot !== null && !(Number.isInteger(ask.slot) && ask.slot >= 0 && ask.slot <= 254)) return "The ground slot it is painted with is not one of the map's";
  if (kind.field && !f) return `A ${kind.label.toLowerCase()} needs a field's ground: this map has none`;
  if (world.floor(ask.x, ask.z) === null) return "Its middle is not on the map's floor: choose a place on it";
  if (kind.second === true && !ask.to) return `A ${kind.label.toLowerCase()} needs the place it runs to: choose it on the map`;
  if (ask.to && kind.second && world.floor(ask.to[0], ask.to[1]) === null) return "The place it runs to is not on the map's floor";
  const models = (role: Role) => (ask.models[role] ?? []).filter((m) => m.name.trim() !== "").slice(0, 16);
  for (const role of kind.needs) if (!models(role).length) return `A ${kind.label.toLowerCase()} needs a model of the client for its ${role}: choose one`;

  const random = randomOf(ask.seed), r = ask.radius, side = f?.side ?? 0;
  const heights = f ? f.heights.slice() : null;
  // The ground as the plan leaves it: what a place stands on, and what is too steep for it.
  const floor: Floor = heights ? (x, z) => heightAt(side, heights, x, z) : world.floor;
  const base = floor(ask.x, ask.z)!;
  const plan: Plan = { kind: ask.kind, name, ground: null, box: null, heights: null, paint: null, lines: [], rules: [], left: { steep: 0, taken: 0, path: 0, off: 0 }, unfit: { all: 0, steep: 0, taken: 0, path: 0, off: 0 }, area: { x0: ask.x - r, z0: ask.z - r, x1: ask.x + r, z1: ask.z + r }, words: [] };
  let box: Box | null = null;
  const join = (b: Box | null) => {
    if (!b) return;
    if (!box) return void (box = b);
    const x = Math.min(box.x, b.x), z = Math.min(box.z, b.z);
    box = { x, z, w: Math.max(box.x + box.w, b.x + b.w) - x, h: Math.max(box.z + box.h, b.z + b.h) - z };
  };
  const line = (part: string, points: [number, number][], width: number, depth: number): LineOp => {
    const l: LineOp = { op: "line", line: part ? `${name} ${part}` : name, points: points.map(([x, z]) => [Math.fround(x), Math.fround(z)]), width, depth, slot: ask.slot, follow: true };
    plan.lines.push(l);
    return l;
  };
  // Where a place may stand: ground not too steep and within the heights, clear of what stands there and off the paths.
  const stands = clearOf(ask.clearBy === null ? [] : world.obstacles, ask.clearBy ?? 0);
  const fitOf = (paths: readonly LineOp[], own: readonly Obstacle[] = [], ownBy = 0) => {
    const off = clearOf(alongLines(paths), ask.pathClear), apart = clearOf(own, ownBy);
    /** Why no place may stand at (x, z); null: one may. */
    const why = (x: number, z: number): keyof Left | null => {
      const y = floor(x, z);
      return y === null ? "off"
        : (ask.heights && (y < ask.heights[0] || y > ask.heights[1])) || (ask.steepest !== null && (slopeAt(floor, x, z) ?? 0) > ask.steepest) ? "steep"
        : !stands(x, z) || !apart(x, z) ? "taken"
        : !off(x, z) ? "path"
        : null;
    };
    /** Whether a place may stand there; `tell`: one that may not is counted as left out. */
    const fits = (x: number, z: number, tell = false): boolean => {
      const w = why(x, z);
      if (w && tell) plan.left[w]++;
      return w === null;
    };
    return Object.assign(fits, { why });
  };
  const made = (part: string, role: Role, places: GroundSpot[]) => {
    if (!places.length) return;
    const m = models(role);
    plan.rules.push({ rule: part ? `${name} ${part}` : name, models: m.map((x) => ({ list: x.list, name: x.name.trim() })), weights: m.map(() => 1), places });
  };
  /** Places along `points` on both sides, each turned to the line. */
  const beside = (points: readonly (readonly [number, number])[], role: Role, by: number, step: number, seed: number) =>
    alongLine({ points, curved: false, step, side: "both", offset: by, facing: "across", turnBy: 180, level: false, lift: 0, jitter: 0, ends: false, seed, weights: models(role).map(() => 1) }, floor);
  /** Places of `role` scattered over the ring from `from` to `to` of the middle, where `fits`. */
  const strewn = (role: Role, from: number, to: number, density: number, gap: number, seed: number, fits: ReturnType<typeof fitOf>) => {
    if (!f) return [];
    const area = disc(side, ask.x, ask.z, from, to);
    area.forEach((on, k) => {
      if (on !== 1) return;
      const why = fits.why((k % side) * CELL, Math.floor(k / side) * CELL);
      plan.unfit.all++;
      if (why) plan.unfit[why]++;
    });
    return scatter({ area, side, density, spacing: gap, seed, weights: models(role).map(() => 1), fits: (x, z) => fits(x, z) }, []);
  };
  const all = [...world.lines];

  switch (ask.kind) {
    case "forest":
      made("", "trees", strewn("trees", 0, r, ask.density, ask.spacing / 2, ask.seed, fitOf(all)));
      break;
    case "mountain":
      // A dome with ridges: the noise folded at its middle makes crests that run down from the top.
      join(reshape(side, heights!, ask.x, ask.z, r, (x, z, h, d) => Math.max(h, h + ask.amount * bell(d / r) * (0.55 + 0.45 * (1 - Math.abs(noiseAt(x, z, r / 2, ask.seed)))) + ask.amount * 0.05 * bell(d / r) * noiseAt(x, z, r / 8, ask.seed + 7))));
      break;
    case "valley": {
      // Along the way to the second place, or a round one: deepest in its middle, its sides uneven.
      const a: [number, number] = [ask.x, ask.z], b = ask.to ?? a, long = Math.hypot(b[0] - a[0], b[1] - a[1]);
      join(reshape(side, heights!, (a[0] + b[0]) / 2, (a[1] + b[1]) / 2, long / 2 + r, (x, z, h) => Math.min(h, h - ask.amount * bell(toSegment(x, z, a, b) / r) * (0.8 + 0.2 * noiseAt(x, z, r / 3, ask.seed)))));
      plan.area = { x0: Math.min(a[0], b[0]) - r, z0: Math.min(a[1], b[1]) - r, x1: Math.max(a[0], b[0]) + r, z1: Math.max(a[1], b[1]) + r };
      break;
    }
    case "island": {
      // Its shore is uneven; the ground round it is lowered half as much as the island is high, for the water's bed.
      // (The unevenness is read on a circle round the middle, by the direction: it has no seam on any side.)
      const shore = (x: number, z: number) => {
        const d = Math.hypot(x - ask.x, z - ask.z) || 1;
        return r * (0.84 + 0.16 * noiseAt(ask.x + ((x - ask.x) / d) * r, ask.z + ((z - ask.z) / d) * r, r / 2, ask.seed));
      };
      const outer = r * 1.6;
      join(reshape(side, heights!, ask.x, ask.z, outer, (x, z, h, d) => {
        const s = shore(x, z), t = d / s;
        if (t < 1) return lerp(h, base, smooth((1 - t) * 4)) + ask.amount * (1 - t * t) * (0.85 + 0.15 * noiseAt(x, z, r / 4, ask.seed + 3));
        return d >= outer ? h : h - (ask.amount / 2) * Math.sin((Math.PI * (d - s)) / (outer - s));
      }));
      plan.area = { x0: ask.x - outer, z0: ask.z - outer, x1: ask.x + outer, z1: ask.z + outer };
      if (models("trees").length) made("trees", "trees", strewn("trees", 0, r * 0.7, ask.density, ask.spacing / 2, ask.seed, fitOf(all)));
      break;
    }
    case "road": {
      // The way that climbs least and stays clear of what stands there; ground steeper than asked for costs far more.
      const most = ask.steepest === null ? Infinity : Math.tan((ask.steepest * Math.PI) / 180);
      if (Math.hypot(ask.to![0] - ask.x, ask.to![1] - ask.z) < 8) return "The road ends where it starts: choose the place it runs to further off";
      // (Clear of what stands there by half its width too: the road is as wide as asked, not a line.)
      const roomFor = clearOf(ask.clearBy === null ? [] : world.obstacles, (ask.clearBy ?? 0) + ask.width / 2);
      const way = route(side, heights!, [ask.x, ask.z], ask.to!, (long, from, to, x, z) => {
        const grade = Math.abs(to - from) / long;
        return long * (1 + (grade / 0.3) ** 2 * 6 + (grade > most ? 20 : 0) + (roomFor(x, z) ? 0 : 40));
      });
      const points = way && eased(way, 256);
      if (!points || points.length < 2) return "No way was found between the two places on this field";
      const l = line("", points, ask.width, Math.min(ask.amount, 200));
      const under = ask.clearBy === null ? 0 : world.obstacles.filter((o) => l.points.some((q, i) => i > 0 && toSegment(o.x, o.z, l.points[i - 1]!, q) < o.r + ask.width / 2)).length;
      if (under) plan.words.push(`${under === 1 ? "One thing of the map stands" : `${under} things of the map stand`} on it: no way round was found`);
      const path = pathOf(l.points, false), climbs = path.slice(1).map((q, i) => Math.abs((floor(q[0], q[1]) ?? 0) - (floor(path[i]![0], path[i]![1]) ?? 0)) / Math.max(0.01, Math.hypot(q[0] - path[i]![0], q[1] - path[i]![1])));
      plan.words.push(`It is ${Math.round(lengthOf(path)).toLocaleString("en-US")} units long and climbs ${n1((Math.atan(Math.max(0, ...climbs)) * 180) / Math.PI)} degrees at its steepest`);
      plan.area = boxOf(path, ask.width);
      break;
    }
    case "river": {
      // To the second place, or to the lowest ground on the circle round its start; it winds, and does not like to climb.
      let end = ask.to;
      if (!end) {
        let low = Infinity;
        for (let k = 0; k < 64; k++) {
          const p: [number, number] = [ask.x + Math.sin((k / 64) * Math.PI * 2) * r, ask.z + Math.cos((k / 64) * Math.PI * 2) * r], y = floor(p[0], p[1]);
          if (y !== null && y < low) [low, end] = [y, p];
        }
      }
      if (!end) return "No ground was found for the river to run to: choose the place on the map";
      const way = route(side, heights!, [ask.x, ask.z], end, (long, from, to, x, z) => long * (1 + (25 * Math.max(0, to - from)) / long + 1.5 * (noiseAt(x, z, 48, ask.seed) + 1)));
      if (!way) return "No way was found for the river on this field";
      // A curve through the way's turns, of as many points as a line holds: fewer of the turns until it is.
      let bends = curvedPoints(thinned(way, 4), 256);
      for (let by = 8; bends.length > 256 && by <= 512; by *= 2) bends = curvedPoints(thinned(way, by), 256);
      if (bends.length < 2 || bends.length > 256 || lengthOf(pathOf(bends, false)) < 8) return "No way was found for the river on this field: choose the place it runs to further off";
      const l = line("", bends, Math.max(ask.width, 2), Math.min(ask.amount, 200));
      plan.words.push(`It is ${Math.round(lengthOf(pathOf(l.points, false))).toLocaleString("en-US")} units long, from ground at ${n1(base)} to ground at ${n1(floor(end[0], end[1]) ?? 0)}`);
      plan.area = boxOf(pathOf(l.points, false), ask.width);
      break;
    }
    case "village": {
      // A street through its middle with a bend, houses on both sides turned to it, things between and trees round it.
      const way = ask.to ? Math.atan2(ask.to[0] - ask.x, ask.to[1] - ask.z) : random() * Math.PI, bend = (random() - 0.5) * 0.3 * r;
      const end = (k: number): [number, number] => [ask.x + Math.sin(way) * r * 0.9 * k, ask.z + Math.cos(way) * r * 0.9 * k];
      const street = line("street", curvedPoints([end(-1), [ask.x + Math.cos(way) * bend, ask.z - Math.sin(way) * bend], end(1)], 64), ask.width, 0.2);
      const fits = fitOf(all), houses = beside(street.points, "houses", ask.width / 2 + ask.spacing / 2, ask.spacing, ask.seed).filter((s) => fits(s.x, s.z, true));
      made("houses", "houses", houses);
      const about = fitOf([...all, street], houses.map((s) => ({ x: s.x, z: s.z, r: ask.spacing / 2 })), 1);
      if (models("things").length) made("things", "things", strewn("things", 0, r * 0.8, ask.density / 2, ask.spacing / 3, ask.seed + 1, about));
      if (models("trees").length) made("trees", "trees", strewn("trees", r * 0.75, r, ask.density, ask.spacing / 3, ask.seed + 2, about));
      break;
    }
    case "city": {
      // Its ground levelled, streets in a grid, houses along each of them and things between.
      join(reshape(side, heights!, ask.x, ask.z, r, (_x, _z, h, d) => lerp(h, base, 1 - smooth((d / r - 0.8) / 0.2))));
      const n = Math.min(5, Math.max(2, Math.round(r / 50))), streets: LineOp[] = [];
      for (let k = 0; k < n; k++) {
        // On the levelled ground only (a line runs straight from the ground under one of its points to the next: a
        // street with an end on the slope round the city would be a ramp across it), a point every 16 units.
        const at = lerp(-0.55, 0.55, k / (n - 1)) * r, half = Math.sqrt(Math.max(0, (r * 0.8) ** 2 - at * at)), parts = Math.max(1, Math.round((half * 2) / 16));
        const along = (to: (t: number) => [number, number]) => Array.from({ length: parts + 1 }, (_, i) => to(lerp(-half, half, i / parts)));
        // Level ground needs no cutting: a street is its ground slot, and the room the houses leave it.
        streets.push(line(`street ${k + 1}`, along((t) => [ask.x + t, ask.z + at]), ask.width, 0));
        streets.push(line(`street ${n + k + 1}`, along((t) => [ask.x + at, ask.z + t]), ask.width, 0));
      }
      const houses: GroundSpot[] = [];
      streets.forEach((street, k) => {
        // A house stands off every other street, and apart from the houses of the streets before it.
        const fits = fitOf([...all, ...streets.filter((x) => x !== street)], houses.map((s) => ({ x: s.x, z: s.z, r: ask.spacing / 2 })), ask.spacing / 4);
        for (const s of beside(street.points, "houses", ask.width / 2 + ask.spacing / 2, ask.spacing, ask.seed + k)) if (Math.hypot(s.x - ask.x, s.z - ask.z) <= r && fits(s.x, s.z, true)) houses.push(s);
      });
      made("houses", "houses", houses);
      if (models("things").length) made("things", "things", strewn("things", 0, r * 0.9, ask.density / 2, ask.spacing / 3, ask.seed + 1, fitOf([...all, ...streets], houses.map((s) => ({ x: s.x, z: s.z, r: ask.spacing / 2 })), 1)));
      break;
    }
    case "arena": {
      // A level floor, a rim round it and four gates a quarter turn apart: every side has the same ground.
      if (r < 16) return "An arena reaches 16 units from its middle at least: its four gates need the room";
      const rim = Math.min(24, Math.max(6, r * 0.25)), turn = random() * Math.PI * 2, gate = Math.min(0.6, 7 / r);
      // How much of the rim stands at (x, z): none in a gate, all of it a little way from one.
      const rimAt = (x: number, z: number) => {
        const a = Math.atan2(x - ask.x, z - ask.z) - turn, q = ((a % (Math.PI / 2)) + Math.PI / 2) % (Math.PI / 2);
        return smooth((Math.min(q, Math.PI / 2 - q) - gate * 0.7) / (gate * 0.6));
      };
      join(reshape(side, heights!, ask.x, ask.z, r + rim, (x, z, h, d) => {
        if (d <= r) return base;
        const u = (d - r) / rim;
        return lerp(base, h, smooth(u)) + rimAt(x, z) * ask.amount * Math.sin(Math.PI * Math.min(1, u));
      }));
      plan.area = { x0: ask.x - r - rim, z0: ask.z - r - rim, x1: ask.x + r + rim, z1: ask.z + r + rim };
      if (ask.slot !== null && f) {
        const b = boxAt(side, ask.x, ask.z, r)!, slots: number[] = [];
        for (let row = b.z; row < b.z + b.h; row++) for (let c = b.x; c < b.x + b.w; c++) slots.push(Math.hypot(c * CELL - ask.x, row * CELL - ask.z) <= r ? ask.slot : 255);
        plan.paint = { op: "paint", x: b.x, z: b.z, w: b.w, slots };
      }
      if (models("walls").length) {
        // Wall pieces on the rim's top, from each gate to the next.
        const top = r + rim / 2, places: GroundSpot[] = [];
        for (let g = 0; g < 4; g++) {
          const from = turn + (g * Math.PI) / 2 + gate * 1.5, to = turn + ((g + 1) * Math.PI) / 2 - gate * 1.5;
          const arc = Array.from({ length: 17 }, (_, i): [number, number] => [ask.x + Math.sin(lerp(from, to, i / 16)) * top, ask.z + Math.cos(lerp(from, to, i / 16)) * top]);
          // (Clear of what stands on the map, as every place is: a piece that would stand in something is left out and counted.)
          for (const s of alongLine({ points: arc, curved: false, step: ask.spacing / 2, side: "middle", offset: 0, facing: "along", turnBy: 0, level: false, lift: 0, jitter: 0, ends: true, seed: ask.seed + g, weights: models("walls").map(() => 1), inTurn: true }, floor)) {
            if (stands(s.x, s.z)) places.push(s);
            else plan.left.taken++;
          }
        }
        made("walls", "walls", places);
      }
      break;
    }
    case "camp": {
      // Things in a ring turned to its middle, one in the middle, a way in left open; a fence round it with the same gap.
      const way = random() * Math.PI * 2, ring = r * 0.6, fits = fitOf(all), weights = models("things").map(() => 1), shares = weights.map(() => 0), places: GroundSpot[] = [];
      const put = (x: number, z: number, turn: number) => {
        const at = random();
        if (!fits(x, z, true)) return;
        const of = owed(weights, shares, at);
        shares[of]!++;
        places.push({ x: Math.fround(x), z: Math.fround(z), lift: 0, turn: Math.fround(turn), hand: false, ...(of > 0 ? { of } : {}) });
      };
      put(ask.x, ask.z, way);
      const n = Math.max(3, Math.floor((2 * Math.PI * ring) / Math.max(1, ask.spacing)));
      for (let k = 0; k < n; k++) {
        const a = way + ((k + 0.5) / n) * Math.PI * 2, open = Math.abs(Math.atan2(Math.sin(a - way), Math.cos(a - way))) < 0.4;
        if (!open) put(ask.x + Math.sin(a) * ring, ask.z + Math.cos(a) * ring, a + Math.PI);
      }
      made("", "things", places);
      if (models("walls").length) {
        const arc = Array.from({ length: 33 }, (_, i): [number, number] => [ask.x + Math.sin(way + lerp(0.4, Math.PI * 2 - 0.4, i / 32)) * r, ask.z + Math.cos(way + lerp(0.4, Math.PI * 2 - 0.4, i / 32)) * r]);
        made("fence", "walls", alongLine({ points: arc, curved: false, step: Math.max(1, ask.spacing / 2), side: "middle", offset: 0, facing: "along", turnBy: 0, level: false, lift: 0, jitter: 0, ends: true, seed: ask.seed, weights: models("walls").map(() => 1), inTurn: true }, floor).filter((s) => fits(s.x, s.z, true)));
      }
      break;
    }
    case "dungeon": {
      // On the floor within reach, no two nearer than half the spacing; by the walls, each stands a little off the
      // wall nearest it (where the floor ends) and is turned into the room.
      const fits = fitOf(all), gap = Math.max(1, ask.spacing / 2), want = Math.min(MOST_PLACES, Math.round(((Math.PI * r * r) / 10000) * ask.density));
      const weights = models("things").map(() => 1), shares = weights.map(() => 0), places: GroundSpot[] = [], reach = Math.max(2, gap);
      for (let tries = 0; places.length < want && tries < want * 40; tries++) {
        const a = random() * Math.PI * 2, d = Math.sqrt(random()) * r, at = random(), spin = random();
        const x = ask.x + Math.sin(a) * d, z = ask.z + Math.cos(a) * d;
        let turn = spin * Math.PI * 2;
        if (floor(x, z) === null) continue;
        if (ask.byWalls) {
          let wall: number | null = null, near = Infinity;
          for (let k = 0; k < 16 && near > 1; k++)
            for (let s = 1; s <= reach && s < near; s++) if (floor(x + Math.sin((k / 16) * Math.PI * 2) * s, z + Math.cos((k / 16) * Math.PI * 2) * s) === null) [wall, near] = [(k / 16) * Math.PI * 2, s];
          if (wall === null) continue;
          turn = wall + Math.PI;
        }
        if (places.some((p) => Math.hypot(p.x - x, p.z - z) < gap) || !fits(x, z, true)) continue;
        const of = owed(weights, shares, at);
        shares[of]!++;
        places.push({ x: Math.fround(x), z: Math.fround(z), lift: 0, turn: Math.fround(Math.atan2(Math.sin(turn), Math.cos(turn))), hand: false, ...(of > 0 ? { of } : {}) });
      }
      made("", "things", places);
      break;
    }
  }

  if (box && f && heights) {
    plan.ground = strokeOp({ side, heights, materials: f.materials }, f.heights, box, true) as Plan["ground"];
    if (plan.ground) [plan.box, plan.heights] = [box, heights];
  }
  // A line is laid on the field's ground, from the ground under one point to the ground under the next: all of it is there.
  if (plan.lines.some((l) => l.points.some(([x, z]) => floor(x, z) === null))) return "It would run over the field's edge: choose a place further in, or a smaller reach";
  const places = plan.rules.reduce((n, x) => n + x.places.length, 0);
  if (plan.rules.some((x) => x.places.length > MOST_PLACES)) return `That is more than ${MOST_PLACES.toLocaleString("en-US")} places of one kind: take a smaller reach or a lower density`;
  const why = leftWords(plan.left) || unfitWords(plan.unfit) || "nothing of the place fits what was asked for";
  if (kind.needs.length && !places) return `No ${kind.needs[0]} could be placed: ${why}`;
  if (!plan.ground && !plan.lines.length && !places) return `Nothing was made: ${why}`;
  plan.words = [...wordsOf(plan, f), ...plan.words];
  return plan;
}

const boxOf = (path: readonly (readonly [number, number])[], width: number) => ({
  x0: Math.min(...path.map((p) => p[0])) - width, z0: Math.min(...path.map((p) => p[1])) - width, x1: Math.max(...path.map((p) => p[0])) + width, z1: Math.max(...path.map((p) => p[1])) + width,
});

/** Why places were left out, in words; "" when none were. */
export function leftWords(l: Left): string {
  const parts = [l.steep ? `${l.steep} on ground too steep, too high or too low` : "", l.taken ? `${l.taken} where something stands` : "", l.path ? `${l.path} by a road or a river` : "", l.off ? `${l.off} off the map's floor` : ""].filter(Boolean);
  return parts.length ? `${count(l.steep + l.taken + l.path + l.off, "place")} left out (${parts.join(", ")})` : "";
}

/** How much of the ground a plan scatters over takes no place, and why; "" when all of it takes one. */
export function unfitWords(u: Left & { all: number }): string {
  const share = (n: number) => `${Math.max(1, Math.round((n / u.all) * 100))}%`, none = u.steep + u.taken + u.path + u.off;
  if (!u.all || !none) return "";
  const parts = [u.steep ? `${share(u.steep)} is too steep, too high or too low` : "", u.taken ? `${share(u.taken)} is where something stands` : "", u.path ? `${share(u.path)} is by a road or a river` : "", u.off ? `${share(u.off)} is off the map's floor` : ""].filter(Boolean);
  return `${share(none)} of the ground it scatters over takes no place (${parts.join(", ")})`;
}

/** What a plan would do, a line for each part. */
function wordsOf(plan: Plan, f: Field | null): string[] {
  const out: string[] = [];
  if (plan.ground && plan.box && plan.heights && f) {
    let low = 0, high = 0;
    for (let r = plan.box.z; r < plan.box.z + plan.box.h; r++)
      for (let c = plan.box.x; c < plan.box.x + plan.box.w; c++) {
        const by = plan.heights[r * f.side + c]! - f.heights[r * f.side + c]!;
        [low, high] = [Math.min(low, by), Math.max(high, by)];
      }
    out.push(`The ground is shaped over ${plan.box.w * CELL} by ${plan.box.h * CELL} units: ${high > 0 ? `raised by up to ${n1(high)}` : ""}${high > 0 && low < 0 ? ", " : ""}${low < 0 ? `lowered by up to ${n1(-low)}` : ""}`);
  }
  if (plan.paint) out.push(`Its floor is painted with ground slot ${plan.paint.slots.find((s) => s !== 255)! + 1}`);
  for (const l of plan.lines) out.push(`${l.line}: ${count(l.points.length, "point")}, ${l.width} wide${l.depth ? `, ${n1(l.depth)} deep` : ""}`);
  for (const r of plan.rules) out.push(`${r.rule}: ${count(r.places.length, "place")} of ${count(r.models.length, "model")}`);
  return [...out, leftWords(plan.left), unfitWords(plan.unfit)].filter(Boolean);
}

/** The plan as the edits that make it, in the order they are laid: the ground, its paint, the lines, then the rules.
 *  On a map with no field a rule's places are rows added to their lists, each standing on `floor`. */
export function opsOf(plan: Plan, field: boolean, floor: Floor): MapOp[] {
  const rules = plan.rules.map((r): RuleOp => ({ op: "scatter", rule: r.rule, list: r.models[0]!.list, name: r.models[0]!.name, places: r.places, ...(r.models.length > 1 ? { more: r.models.slice(1), weights: r.weights } : {}) }));
  if (field) return [...(plan.ground ? [plan.ground] : []), ...(plan.paint ? [plan.paint] : []), ...plan.lines, ...rules];
  return plan.rules.flatMap((r) =>
    r.places.flatMap((s): MapOp[] => {
      const y = floor(s.x, s.z), m = r.models[s.of ?? 0];
      return y === null || !m ? [] : [{ op: "add", list: m.list, name: m.name, like: null, place: [s.x, y + s.lift, s.z, Math.sin(s.turn), 0, Math.cos(s.turn), 0, 1, 0].map(Math.fround) }];
    }),
  );
}
