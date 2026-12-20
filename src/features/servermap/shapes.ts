// What a server map's rows look like on its 3D page, where its monsters stand and what lies under the pointer. Pure: the
// numbers are the game's, and a row keeps its number in the file.

import type { FieldEdit, MapBox, MapMark, MapNpc, ServerMapView, Step } from "../../lib/api";

export type Kind = "monster_areas" | "npcs" | "portals" | "respawn_areas" | "ladders" | "named_areas";
export interface Box { x0: number; z0: number; x1: number; z1: number; y0: number; y1: number }
type Place = [number, number, number];
/** An area has boxes, anything else the place it stands at; `path`: the points a guard walks to and back. */
export interface Shape { list: Kind; row: number; text: string; boxes: Box[]; at: Place | null; guard: boolean; path: Place[] }
export interface Layer { list: Kind; /** Its rows in the file, also the ones without a shape. */ count: number; on: boolean; shapes: Shape[] }
export interface Hit { list: Kind; row: number; /** The ground it covers. */ size: number; /** Where the ray meets it, in steps along the ray. */ far: number }
/** What is asked of the client's map (`ClientMap`). */
export interface Floor {
  field: boolean;
  floor: (x: number, z: number, below: number) => number | null;
  /** The heights shown, when a dungeon's storey is shown alone: what lies outside them is not drawn, so not met. */
  band?: readonly [number, number] | null;
}

/** How high a fence stands over the ground, and the least height of a box in a dungeon. */
export const FENCE = 5;
/** How high the mark of an NPC, a portal or a ladder hangs over its place. */
export const MARK = 3;

/** The top of a box as a dungeon shows it. */
export const topOf = (b: Pick<Box, "y0" | "y1">) => Math.max(b.y1, b.y0 + FENCE);

/** From here on the game has no number for a coordinate, and the check calls it out of range (svmap_check.rs). */
const LIMIT = 2 ** 31;
/** Nothing is drawn, placed or looked for at any other numbers. */
const inRange = (...n: (number | null)[]) => n.every((v) => v !== null && Math.abs(v) < LIMIT);
const ordered = (b: MapBox): Box[] => {
  const { x0, z0, x1, z1, y0, y1 } = b as Box;
  if (!inRange(x0, z0, x1, z1, y0, y1)) return [];
  return [{ x0: Math.min(x0, x1), z0: Math.min(z0, z1), x1: Math.max(x0, x1), z1: Math.max(z0, z1), y0: Math.min(y0, y1), y1: Math.max(y0, y1) }];
};

/** shortcut: no more points of a guard's path than this are drawn; the game's have up to 6. */
const WAY = 500;

const placeOf = ({ x, y, z }: MapMark): Place | null => (inRange(x, y, z) ? [x!, y!, z!] : null);

/** The kinds in the order of the page. A number that is none (null in the view) or out of range leaves the row without a shape. */
export function layersOf(view: ServerMapView, visible: ReadonlySet<Kind>): Layer[] {
  const layer = <T extends { text: string }>(list: Kind, rows: T[], boxes: (r: T) => Box[], at: (r: T) => Shape["at"], guard: (r: T) => Pick<Shape, "guard" | "path"> = () => ({ guard: false, path: [] })): Layer => ({
    list, count: rows.length, on: visible.has(list),
    shapes: rows.map((r, row) => ({ list, row, text: r.text, boxes: boxes(r), at: at(r), ...guard(r) })).filter((s) => s.at || s.boxes.length > 0),
  });
  const areas = (list: Kind, rows: { text: string; box: MapBox }[]) => layer(list, rows, (r) => ordered(r.box), () => null);
  const marks = (list: Kind, rows: MapMark[]) => layer(list, rows, () => [], placeOf);
  const walk = ({ guard, path }: MapNpc) => ({ guard, path: path.every((p) => inRange(...p)) ? (path.slice(0, WAY) as Place[]) : [] });
  return [
    areas("monster_areas", view.areas), layer("npcs", view.npcs, () => [], placeOf, walk), marks("portals", view.portals),
    layer("respawn_areas", view.respawns, (r) => r.boxes.flatMap(ordered), () => null), marks("ladders", view.ladders), areas("named_areas", view.named),
  ];
}

export const shapeOf = (shapes: Shape[], row: number): Shape | null => shapes.find((s) => s.row === row) ?? null;

// ---- a monster area's mark ----------------------------------------------------------------------------------------

/** A monster area's mark in the picture: over the middle of its first box, with what the area gives in a few words. */
export interface SpawnMark { row: number; at: Place; text: string }

/** What a mark says: the area's first monster and how many of it, then how many other kinds. `text` is the area's line
 *  in the view ("Wolf x2, Boar x1"), `kinds` how many kinds of monster it lists. */
export function spawnText(text: string, kinds: number): string {
  if (kinds <= 0) return "No monsters";
  if (!text.trim()) return kinds === 1 ? "1 kind of monster" : `${kinds} kinds of monster`;
  const first = /^(.*? x\d+)(?:, |$)/.exec(text)?.[1] ?? text;
  return kinds > 1 ? `${first} +${kinds - 1} more` : first;
}

/** The marks of the monster areas that have a shape: one an area, where its middle stands on the ground. */
export function spawnMarks(layers: readonly Layer[], view: ServerMapView, map: Floor): SpawnMark[] {
  const areas = layers.find((l) => l.list === "monster_areas")?.shapes ?? [];
  return areas.flatMap((s) => {
    const b = s.boxes[0], area = view.areas[s.row];
    if (!b || !area) return [];
    return [{ row: s.row, at: markAt(map, [(b.x0 + b.x1) / 2, b.y0, (b.z0 + b.z1) / 2], false), text: spawnText(s.text, area.monsters.length) }];
  });
}

// ---- where monsters stand -----------------------------------------------------------------------------------------

/** Cell (x, z) is bit x + z * size, set where nobody walks. */
export interface Walls { size: number; bits: Uint8Array }
/** shortcut: no area shows more monsters than this; the game's have up to 50 of a kind. */
const MOST = 1000;
/** And no map more than this; the game's fullest has 2,013. */
const MOST_IN_ALL = 20_000;
/** Random cells tried for one monster before all of the area's are looked at. */
const TRIES = 24;

/** A number from 0 to 2^32 that looks random and is the same every time. */
const mixed = (a: number, b: number): number => {
  let h = Math.imul(a ^ 0x9e3779b9, 0x85ebca6b) ^ Math.imul(b + 0x7f4a7c15, 0xc2b2ae35);
  h = Math.imul(h ^ (h >>> 15), 0x2c1b3c6d);
  h = Math.imul(h ^ (h >>> 12), 0x297a2d39);
  return (h ^ (h >>> 15)) >>> 0;
};
/** Width of a monster area as the server cuts it. One too large for its number comes out as 1. */
const across = (from: number, to: number) => (to - from < LIMIT ? Math.max(1, Math.trunc(to - from)) : 1);

/** Places for `count` monsters in an area, on the cells the server takes (whole steps from the first
 *  corner). The same area gives the same places; none when no cell of it is open. */
export function spots(area: Pick<MapBox, "x0" | "z0" | "x1" | "z1">, walls: Walls, count: number): [number, number][] {
  if (!inRange(area.x0, area.z0, area.x1, area.z1)) return [];
  const [x0, z0, x1, z1] = [area.x0!, area.z0!, area.x1!, area.z1!].map(Math.fround) as [number, number, number, number]; // the server's are of 32 bits
  const wide = across(x0, x1), deep = across(z0, z1), places: [number, number][] = [];
  const open = (i: number, j: number): [number, number] | null => {
    const x = Math.fround(x0 + i), z = Math.fround(z0 + j), cx = Math.trunc(x), cz = Math.trunc(z);
    if (cx < 0 || cz < 0 || cx >= walls.size || cz >= walls.size) return null;
    const bit = cx + cz * walls.size;
    return (walls.bits[bit >>> 3] ?? 0) & (1 << (bit & 7)) ? null : [x, z];
  };
  let all: [number, number][] | null = null;
  const everyOpen = () => {
    const found: [number, number][] = [];
    // Outside the map nothing is open, however wide the area is.
    const last = (n: number, from: number) => Math.min(n, Math.ceil(walls.size - from));
    for (let j = Math.max(0, Math.floor(-z0) - 1); j < last(deep, z0); j++)
      for (let i = Math.max(0, Math.floor(-x0) - 1); i < last(wide, x0); i++) {
        const p = open(i, j);
        if (p) found.push(p);
      }
    return found;
  };
  const seed = [x0, z0, x1, z1].reduce((h, n) => mixed(h, Math.round(n * 16)), 1);
  for (let k = 0; k < Math.min(count, MOST); k++) {
    let place: [number, number] | null = null;
    for (let t = 0; !place && !all && t < TRIES; t++) {
      const r = mixed(seed, k * TRIES + t);
      place = open(r % wide, mixed(r, t) % deep);
    }
    if (!place) {
      all ??= everyOpen();
      if (all.length === 0) return [];
      place = all[mixed(seed, k) % all.length]!;
    }
    places.push(place);
  }
  return places;
}

/** One monster an area gives (the game view is sent the same ones): its area's row, its number `k` there, its entry in
 *  the area's `monsters`, where it stands, and the way it looks along (sin `angle`, cos `angle`). */
interface Standing { area: number; k: number; entry: number; x: number; z: number; angle: number }
/** An area as the view gives it: its corners, its count, and its monsters' entries with how many of each. */
export type AreaRow = { box: MapBox; count: number; monsters: readonly (readonly [count: number, id: number])[] };

/** Every monster in its area. The server turns them by chance; here each has its own direction, always the same. `wanted`: how
 *  many there would be without the two limits. */
export function standing(areas: readonly AreaRow[], walls: Walls): { all: Standing[]; wanted: number } {
  const all: Standing[] = [];
  let wanted = 0;
  areas.forEach(({ box, count, monsters }, area) => {
    if (!inRange(box.y0, box.y1)) return;
    const room = MOST_IN_ALL - all.length, places = spots(box, walls, Math.min(count, room));
    if (places.length > 0 || room === 0) wanted += count;
    let entry = 0, left = monsters[0]?.[0] ?? 0;
    places.forEach(([x, z], k) => {
      while (left === 0 && entry < monsters.length - 1) left = monsters[++entry]![0];
      left--;
      all.push({ area, k, entry, x, z, angle: (mixed(Math.round(x * 16), Math.round(z * 16)) / 2 ** 32) * 2 * Math.PI });
    });
  });
  return { all, wanted };
}

/** Where the monsters stand on the map's floor. */
export function monstersOf(view: ServerMapView, walls: Walls, map: Floor): { all: Place[]; wanted: number } {
  const { all, wanted } = standing(view.areas, walls);
  const at = ({ area, x, z }: Standing): Place => {
    const { box } = view.areas[area]!, top = map.field ? Infinity : Math.max(box.y0!, box.y1!) + FENCE;
    return [x, map.floor(x, z, top) ?? box.y0!, z];
  };
  return { all: all.map(at), wanted };
}

/** A dungeon's floor is looked for from this height down. */
const SKY = 200;
/** Where the game stands someone: a guard on the ground, which is 0 where there is none,
 *  anyone else at the file's height, also under the ground. */
export const standsAt = (map: Floor, [x, y, z]: Place, guard: boolean): Place => [x, guard ? (map.floor(x, z, SKY) ?? 0) : y, z];

/** How far under a field's ground the game puts it. */
export const sunk = (map: Floor, { at, guard }: Shape): number => (at && map.field && !guard ? Math.max(0, (map.floor(at[0], at[2], Infinity) ?? at[1]) - at[1]) : 0);

/** How far along x a copy of the area lies beside it, in whole steps and inside the map where there is room. */
export function beside(area: Pick<Box, "x0" | "x1">, size: number): number {
  const from = Math.min(area.x0, area.x1), to = Math.max(area.x0, area.x1), step = Math.ceil(to - from) + 1;
  if (to + step <= size) return step;
  return from - step >= 0 ? -step : Math.max(0, Math.floor(size - to));
}

// ---- what is under the pointer ------------------------------------------------------------------------------------

export interface Ray { from: readonly [number, number, number]; /** One long. */ way: readonly [number, number, number] }
/** Looked no further along a ray than this. */
const FAR = 12_000;
/** How close to a mark, and to the middle of an area, the pointer has to be, in pixels. */
const CLOSE = 11, CLOSE_AREA = 7;

/** The foot of something's mark: in a field never under the ground, so that it can be found and clicked. */
export const footOf = (map: Floor, at: Place, guard: boolean): Place => {
  const [x, y, z] = standsAt(map, at, guard);
  return [x, map.field ? Math.max(y, map.floor(x, z, Infinity) ?? y) : y, z];
};
export const markAt = (map: Floor, at: Place, guard: boolean, up = MARK): Place => {
  const [x, y, z] = footOf(map, at, guard);
  return [x, y + up, z];
};
/** Half as wide as someone under a mark, in steps. */
const BODY = 0.6;

/** Where along the ray it is closest to a place, and how far beside it the ray passes. */
function pass({ from, way }: Ray, p: Place): { t: number; beside: number } {
  const t = p.reduce((sum, v, i) => sum + (v - from[i]!) * way[i]!, 0);
  return { t, beside: Math.hypot(...p.map((v, i) => v - from[i]! - way[i]! * t)) };
}

/** Where the ray meets a field's ground, or FAR. */
function ground({ from, way }: Ray, map: Floor): number {
  const over = (t: number) => {
    const floor = map.floor(from[0] + way[0] * t, from[2] + way[2] * t, Infinity);
    return floor === null ? null : from[1] + way[1] * t - floor;
  };
  let before = 0;
  for (let t = 0; t < FAR; ) {
    const high = over(t);
    if (high !== null && high <= 0) {
      for (let i = 0; i < 14; i++) {
        const half = (before + t) / 2, h = over(half);
        if (h !== null && h <= 0) t = half;
        else before = half;
      }
      return t;
    }
    before = t;
    t += high === null ? 8 : Math.max(1, high * 0.4);
  }
  return FAR;
}

/** Everything switched on that the ray meets, the nearest mark first (of those the pointer is on, the nearest to the camera); when it meets nothing, the area whose middle is close
 *  (from far away an area is smaller than the pointer). `pixel`: the size of a pixel one step away.
 *  shortcut: in a dungeon the walls hide nothing, since the map keeps no shapes to ask; give it some when that disturbs. */
export function hitsOf(ray: Ray, layers: Layer[], map: Floor, pixel: number): Hit[] {
  const { from, way } = ray, end = map.field ? ground(ray, map) : FAR, at = (t: number, i: 0 | 1 | 2) => from[i] + way[i] * t;
  const covers = (b: Box, x: number, z: number) => x >= b.x0 && x <= b.x1 && z >= b.z0 && z <= b.z1;
  // Where the ray meets a box first, or Infinity.
  const fence = (b: Box) => {
    const walls = ([[0, b.x0], [0, b.x1], [2, b.z0], [2, b.z1]] as const).map(([i, side]) => {
      const t = (side - from[i]) / way[i];
      if (!(t > 0 && t <= end)) return Infinity;
      const x = i === 0 ? side : at(t, 0), z = i === 2 ? side : at(t, 2);
      if (!covers(b, x, z)) return Infinity;
      const floor = map.floor(x, z, Infinity);
      return floor !== null && at(t, 1) >= floor && at(t, 1) <= floor + FENCE ? t : Infinity;
    });
    return Math.min(...walls, end < FAR && covers(b, at(end, 0), at(end, 2)) ? end : Infinity);
  };
  const solid = (b: Box) => {
    let near = 0, far = end;
    for (const [i, low, high] of [[0, b.x0, b.x1], [1, b.y0, topOf(b)], [2, b.z0, b.z1]] as const) {
      if (way[i] === 0) {
        if (from[i] < low || from[i] > high) return Infinity;
        continue;
      }
      const a = (low - from[i]) / way[i], c = (high - from[i]) / way[i];
      near = Math.max(near, Math.min(a, c));
      far = Math.min(far, Math.max(a, c));
    }
    return near <= far ? near || far : Infinity; // from inside it, where the ray leaves it
  };
  /** Pixels between the ray and something `round` a place; Infinity for a place that the ground hides. */
  const off = (p: Place, round = 0) => {
    const { t, beside } = pass(ray, p);
    return t > 0 && t <= end + MARK * 2 ? Math.max(0, beside - round) / (t * pixel) : Infinity;
  };
  const middle = (b: Box): Place => {
    const x = (b.x0 + b.x1) / 2, z = (b.z0 + b.z1) / 2;
    return [x, (map.field ? map.floor(x, z, Infinity) : null) ?? b.y0, z];
  };
  const marks: (Hit & { off: number; away: number })[] = [], areas: Hit[] = [];
  let near: (Hit & { off: number }) | null = null;
  // A storey shown alone: only what reaches into its heights is drawn.
  const band = map.band, shown = (low: number, high: number) => !band || (high >= band[0] && low <= band[1]);
  for (const l of layers)
    for (const { list, row, boxes: all, at: place, guard } of l.on ? l.shapes : []) {
      const boxes = band ? all.filter((b) => shown(b.y0, topOf(b))) : all;
      if (place) {
        const [x, y, z] = footOf(map, place, guard);
        if (!shown(y, y + MARK)) continue;
        const pixels = Math.min(...[3, 2, 1, 0].map((n) => off([x, y + (MARK * n) / 3, z], BODY)));
        if (pixels <= CLOSE) marks.push({ list, row, size: 0, far: pass(ray, [x, y, z]).t, off: pixels, away: Math.hypot(x - from[0], y - from[1], z - from[2]) });
        continue;
      }
      const met = boxes.map((b) => ({ list, row, size: size(b), far: (map.field ? fence : solid)(b) })).find((h) => h.far < Infinity);
      if (met) areas.push(met);
      else if (areas.length === 0)
        for (const b of boxes) {
          const pixels = off(middle(b));
          if (pixels <= (near?.off ?? CLOSE_AREA)) near = { list, row, size: size(b), far: pass(ray, middle(b)).t, off: pixels };
        }
    }
  const met = [...marks.sort((a, b) => a.off - b.off || a.away - b.away), ...areas];
  return met.length === 0 && near ? [near] : met;
}

const size = (b: Box) => (b.x1 - b.x0) * (b.z1 - b.z0);

/** The smallest thing hit; with `after`, what a click on the same spot took before, the next larger one, and then the
 *  smallest again. */
export function under(hits: Hit[], after: Pick<Hit, "list" | "row"> | null = null): Hit | null {
  const sorted = hits.toSorted((a, b) => a.size - b.size), was = after ? sorted.findIndex((h) => h.list === after.list && h.row === after.row) : -1;
  return sorted[(was + 1) % sorted.length] ?? null;
}

// ---- moving and resizing ------------------------------------------------------------------------------------------

/** What the pointer holds of the selected shape: a corner (as `cornersOf` counts them) or its inside, and the point it holds.
 *  `point`: the point of a guard's way after its first. */
interface Grip { corner: number | null; at: Place; point?: number }
/** The size of a corner block in steps; from far away it has at least this many pixels, and there is none with fewer than the last. */
const BLOCK = 1.2, BLOCK_PIXELS = 12, BLOCK_LEAST = 5;

/** `away`: from the camera. A small area keeps a third of its side free between its blocks. */
export function blockSize(b: Box, away: number, pixel: number): number {
  const size = Math.min(Math.max(BLOCK, BLOCK_PIXELS * away * pixel), Math.max(1, Math.min(b.x1 - b.x0, b.z1 - b.z0)) / 3);
  return size < BLOCK_LEAST * away * pixel ? 0 : size;
}
/** Where an area's blocks are: at the top of its walls. */
export const cornersOf = (map: Floor, b: Box): Place[] =>
  ([[b.x0, b.z0], [b.x1, b.z0], [b.x1, b.z1], [b.x0, b.z1]] as const).map(([x, z]) => [x, map.field ? (map.floor(x, z, Infinity) ?? b.y0) + FENCE : topOf(b), z]);

/** `corners`: it has its blocks. Only the first box of a respawn area is held, as only that one moves. */
export function gripOf(ray: Ray, shape: Shape, map: Floor, pixel: number, corners: boolean): Grip | null {
  const { from, way } = ray, on = (t: number): Place => [from[0] + way[0] * t, from[1] + way[1] * t, from[2] + way[2] * t], [box] = shape.boxes;
  const blocks = box && corners ? cornersOf(map, box).map((p, corner) => ({ corner, ...pass(ray, p), size: blockSize(box, Math.hypot(...p.map((v, i) => v - from[i]!)), pixel) })) : [];
  const [held] = blocks.filter((b) => b.t > 0 && b.beside < b.size * 0.8).sort((a, b) => a.beside - b.beside);
  if (held) return { corner: held.corner, at: on(held.t) };
  const points = shape.path.map((p, point) => ({ point, ...pass(ray, footOf(map, p, true)) })).slice(1);
  const [stop] = points.filter((p) => p.t > 0 && p.beside / (p.t * pixel) <= CLOSE).sort((a, b) => a.beside / a.t - b.beside / b.t);
  if (stop) return { corner: null, at: on(stop.t), point: stop.point };
  const [hit] = hitsOf(ray, [{ list: shape.list, count: 1, on: true, shapes: [{ ...shape, boxes: shape.boxes.slice(0, 1) }] }], map, pixel);
  return hit ? { corner: null, at: on(hit.far) } : null;
}
/** Where the ray meets the level of a height, or null when that is over the horizon. */
export function onLevel({ from, way }: Ray, y: number): [x: number, z: number] | null {
  const t = (y - from[1]) / way[1];
  return t > 0 && t < FAR ? [from[0] + way[0] * t, from[2] + way[2] * t] : null;
}

/** A row and the values to write into it, in one undo step. */
export interface Change { row: Step[]; edits: FieldEdit[] }
type Spot = Pick<Hit, "list" | "row">;

/** The numbers that place a row, and where in the row they are. shortcut: the first box of a respawn area only; the game's have
 *  one each. An NPC has its first point, or `point` of a guard's way. null: the row is gone, or one of its numbers is none. */
export function stored(view: ServerMapView, { list, row }: Spot, point = 0): { inside: Step[]; now: Record<string, number> } | null {
  const mark = (m: MapMark | undefined) => m && { x: m.x, y: m.y, z: m.z };
  const way = view.npcs[row]?.path[point];
  const now = {
    monster_areas: view.areas[row]?.box, named_areas: view.named[row]?.box, respawn_areas: view.respawns[row]?.boxes[0],
    npcs: point > 0 ? way && { x: way[0], y: way[1], z: way[2] } : mark(view.npcs[row]), portals: mark(view.portals[row]), ladders: mark(view.ladders[row]),
  }[list];
  const inside = list === "respawn_areas" ? ["boxes", 0] : list === "npcs" ? ["points", point] : [];
  return now && inRange(...Object.values(now)) ? { inside, now: now as Record<string, number> } : null;
}
/** What is written when these numbers change by this much. Each is sent as the exact number of 32 bits that the file will have. */
function changed(view: ServerMapView, { list, row }: Spot, by: Record<string, number>, point: number): Change | null {
  const { inside, now } = stored(view, { list, row }, point)!;
  const edits = Object.entries(by).flatMap(([key, step]) => {
    const to = Math.fround(now[key]! + step);
    return to === Math.fround(now[key]!) ? [] : [{ path: [...inside, key], text: String(to) }];
  });
  return edits.length > 0 ? { row: [list, row], edits } : null;
}
/** Whole steps, as the server counts them, that keep `low` to `high` on the map; what is outside already only comes in. */
const back = (step: number, low: number) => Math.max(Math.round(step), Math.min(0, Math.ceil(-low)));
const onward = (step: number, high: number, size: number) => Math.min(Math.round(step), Math.max(0, Math.floor(size - high)));

/** The row moved by whole steps, with its height over the floor (the server starts monsters at y0). null: it stays. */
export function moved(view: ServerMapView, sel: Spot, dx: number, dz: number, map: Floor, point = 0): Change | null {
  const at = view.editable.includes(sel.list) ? stored(view, sel, point) : null;
  if (!at) return null;
  const keys = (axis: string) => Object.keys(at.now).filter((k) => k.startsWith(axis)), all = (axis: string) => keys(axis).map((k) => at.now[k]!);
  const step = (axis: string, by: number) => onward(back(by, Math.min(...all(axis))), Math.max(...all(axis)), view.size), x = step("x", dx), z = step("z", dz);
  if (!x && !z) return null;
  const middle = (axis: string) => (Math.min(...all(axis)) + Math.max(...all(axis))) / 2;
  const top = map.field ? Infinity : topOf({ y0: Math.min(...all("y")), y1: Math.max(...all("y")) });
  const was = map.floor(middle("x"), middle("z"), top), is = map.floor(middle("x") + x, middle("z") + z, top);
  const by = { x, z, y: was === null || is === null ? 0 : is - was };
  return changed(view, sel, Object.fromEntries((["x", "z", "y"] as const).flatMap((axis) => keys(axis).map((k) => [k, by[axis]]))), point);
}

/** An area with one corner dragged to (x, z). A side that changes is at least 1 long then; one that is not pulled stays. */
export function resized(view: ServerMapView, sel: Spot, corner: number, x: number, z: number): Change | null {
  const now = view.editable.includes(sel.list) ? stored(view, sel)?.now : null;
  if (!now || now.x0 === undefined) return null;
  const side = (axis: "x" | "z", high: boolean, to: number): [string, number] => {
    const [a, b] = [`${axis}0`, `${axis}1`], [low, top] = now[a]! <= now[b]! ? [a, b] : [b, a];
    const room = Math.max(0, Math.floor(Math.fround(now[top]! - now[low]!)) - 1); // of 32 bits: 8.2 - 3.2 is 5
    return high ? [top, Math.max(-room, onward(to - now[top]!, now[top]!, view.size))] : [low, Math.min(room, back(to - now[low]!, now[low]!))];
  };
  return changed(view, sel, Object.fromEntries([side("x", corner === 1 || corner === 2, x), side("z", corner > 1, z)]), 0);
}

/** The shape as it will be after `change`. */
export function after(view: ServerMapView, shape: Shape, { edits }: Change): Shape {
  const point = shape.list === "npcs" ? Number(edits[0]?.path[1] ?? 0) : 0;
  const now = { ...stored(view, shape, point)!.now, ...Object.fromEntries(edits.map((e) => [e.path.at(-1)!, Number(e.text)])) } as unknown;
  if (!shape.at) return { ...shape, boxes: [...ordered(now as MapBox), ...shape.boxes.slice(1)] };
  const at = placeOf(now as MapMark)!;
  if (point > 0) return { ...shape, path: shape.path.map((p, i) => (i === point ? at : p)) };
  return { ...shape, at, path: shape.path.length > 0 ? [at, ...shape.path.slice(1)] : [] };
}
