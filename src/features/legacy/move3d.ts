// What the old-client map's 3D view moves and turns, as pure rules. A row is moved only in the cells the
// client reads as its position or its facing:
// - placements, moving buildings, effects and objects (a ladder's client half): x y z and forward/up;
// - an ambient sound's centre; an NPC's position (the 4 bytes after it are skipped: no facing).
// The facing is the basis the scene loader builds from forward and up; a turn rotates both about the
// vertical, so their lengths and their angle stay. Each finished move or turn is one edit of that row.
// Ctrl snaps a move to whole steps and a turn to 15 degrees; End puts a place on the ground or floor under it.

import type { MapDraft, MapOp } from "../../lib/legacy/mapEditApi";
import { objectBox, objectFileRow, objectPoint, objectShownRow, withoutObjectRow, yawDegrees, type LayerDef, type MapSel, type V3, type WorldDoc } from "../world/mapModel.ts";
import { withEffect, withNamedBox } from "../servermap/library/added.ts";
import { atmosphereOf } from "../servermap/atmosphere/atmosphere.ts";
import { arrowWay } from "../servermap/steps.ts";
import { matches, type CommandId } from "../../lib/keyBindings.ts";

/** A box's list and its cells (layout.rs `boxed!`), by the 3D view's layer. */
export const BOX_LISTS: Record<string, string> = { portals: "portals", soundZones: "soundZones", music: "music", labels: "areas", boxes: "areas" };

/** A row's place as the 3D view moves it: no facing for an ambient sound or an NPC. */
export interface Place {
  position: V3;
  forward?: V3;
  up?: V3;
}

/** The list (layout.rs) a 3D layer's rows are, and whether the client reads a facing in them. */
export function movedList(layer: string): { list: string; turns: boolean } | null {
  if (/^pl:[0-6]$/.test(layer)) return { list: `place${layer.slice(3)}`, turns: true };
  if (layer === "mani" || layer === "effects" || layer === "objects") return { list: layer, turns: true };
  if (layer === "sounds" || layer === "npcs") return { list: layer, turns: false };
  return null;
}

type Row = Record<string, unknown>;
/** Where a list's rows are in the page's document, and where their place is in a row. */
interface Lane {
  rows: (d: WorldDoc) => readonly Row[];
  put: (d: WorldDoc, rows: Row[]) => WorldDoc;
  of: (row: Row) => Place;
  with: (row: Row, p: Place) => Row;
}
const placed = { of: (r: Row) => r.placement as Place, with: (r: Row, p: Place) => ({ ...r, placement: p }) };
const point = (key: string) => ({ of: (r: Row) => ({ position: r[key] as V3 }), with: (r: Row, p: Place) => ({ ...r, [key]: p.position }) });

function lane(list: string): Lane | null {
  const k = /^place([0-6])$/.exec(list)?.[1];
  if (k !== undefined) {
    const at = Number(k);
    return {
      rows: (d) => (d.placements[at]?.rows ?? []) as unknown as Row[],
      put: (d, rows) => ({ ...d, placements: d.placements.map((p, i) => (i === at ? { ...p, rows: rows as unknown as typeof p.rows } : p)) }),
      ...placed,
    };
  }
  const simple = (key: "maniRows" | "effects" | "sounds" | "npcs" | "objects", where: Pick<Lane, "of" | "with">): Lane => ({
    rows: (d) => d[key] as unknown as Row[],
    put: (d, rows) => ({ ...d, [key]: rows }),
    ...where,
  });
  if (list === "mani") return simple("maniRows", placed);
  if (list === "effects") return simple("effects", { of: (r) => ({ position: r.position, forward: r.forward, up: r.up }) as Place, with: (r, p) => ({ ...r, ...p }) });
  if (list === "sounds") return simple("sounds", point("center"));
  if (list === "npcs") return simple("npcs", point("position"));
  // On a server map's 3D page a ladder's object is moved with its server half by the tool row (tools/ladders.ts).
  if (list === "objects") return simple("objects", placed);
  return null;
}

/** The place of the selected row, when its layer is one the 3D view moves. */
export function placeOf(doc: WorldDoc, sel: MapSel): Place | null {
  const m = movedList(sel.layer), l = m && lane(m.list), row = l?.rows(doc)[sel.row];
  return l && row ? l.of(row) : null;
}

/** The cells of a place, by their column keys (layout.rs `placed!`, SOUND, NPC). */
const CELLS = [
  ["x", "position", "x"], ["y", "position", "y"], ["z", "position", "z"],
  ["forwardX", "forward", "x"], ["forwardY", "forward", "y"], ["forwardZ", "forward", "z"],
  ["upX", "up", "x"], ["upY", "up", "y"], ["upZ", "up", "z"],
] as const;

/** The one edit that takes row `row` of `list` from `was` to `now`: only the cells whose f32 changes, written as
 *  that f32. null when nothing changes, or when a value is not a number. */
export function placeOp(list: string, row: number, was: Place, now: Place): MapOp | null {
  const cells: { column: string; value: string }[] = [];
  for (const [column, vec, axis] of CELLS) {
    const a = was[vec]?.[axis], b = now[vec]?.[axis];
    if (a === undefined || b === undefined) continue;
    if (!Number.isFinite(b)) return null;
    if (Math.fround(b) !== Math.fround(a)) cells.push({ column, value: String(Math.fround(b)) });
  }
  const [first, ...also] = cells;
  return first ? { op: "set", list, row, ...first, ...(also.length ? { also } : {}) } : null;
}

/** A move or a turn: the client's x, y, z, and a turn about the vertical (radians, clockwise seen from above). `snap`
 *  (Ctrl): the axes moved end on whole steps, and the turn is whole 15 degrees. */
export type Change = { dx: number; dy: number; dz: number; turn: number; snap?: boolean };
/** Ctrl turns by whole steps of this: 15 degrees. */
export const TURN_STEP = Math.PI / 12;
/** End looks for a floor from this far over the place: one standing on it finds it. */
const REACH = 1;

export function moveBy(p: Place, c: Change): Place {
  if (!c.snap) return turned(shifted(p, c.dx, c.dy, c.dz), c.turn);
  const to = (from: number, by: number) => (by === 0 ? from : Math.round(from + by));
  const { x, y, z } = p.position;
  return turned({ ...p, position: { x: to(x, c.dx), y: to(y, c.dy), z: to(z, c.dz) } }, Math.round(c.turn / TURN_STEP) * TURN_STEP);
}

/** A value of a place typed in its card: a position cell, or its yaw in degrees (mapModel `yawDegrees`). */
export type TypedField = "x" | "y" | "z" | "yaw";
/** One degree of yaw, as `yawDegrees` counts it. */
const YAW_DEGREE = 1 / 57.29578;

/** The change that takes `p` to `text` typed for `field`, as one move or turn; null when the text is no finite number
 *  of the file's size (a 32-bit float), the place has no facing to turn, or it is there already. */
export function typedChange(p: Place, field: TypedField, text: string): Change | null {
  const to = text.trim() === "" ? NaN : Number(text);
  if (!Number.isFinite(Math.fround(to))) return null;
  const by = field === "yaw" ? (p.forward ? (to - yawDegrees(p.forward)) * YAW_DEGREE : 0) : to - p.position[field];
  if (by === 0 || !Number.isFinite(by)) return null;
  return { dx: field === "x" ? by : 0, dy: field === "y" ? by : 0, dz: field === "z" ? by : 0, turn: field === "yaw" ? by : 0 };
}

/** The floor under a place, in client space: a field's height, or a dungeon's floor at or under `below`. */
export type Floor = (x: number, z: number, below: number) => number | null;

/** A field's height at x and z, on the triangles that are drawn, `cell` units between samples; null outside it. */
export function fieldHeight(ground: { side: number; heights: Float32Array; cell: number }, x: number, z: number): number | null {
  const { side, heights, cell } = ground, last = side - 1, across = x / cell, along = z / cell;
  if (!(across >= 0 && along >= 0 && across <= last && along <= last)) return null;
  const c = Math.min(Math.floor(across), last - 1), r = Math.min(Math.floor(along), last - 1), u = across - c, v = along - r, at = r * side + c;
  const a = heights[at]!, b = heights[at + 1]!, d = heights[at + side]!, e = heights[at + side + 1]!;
  return u + v <= 1 ? a + u * (b - a) + v * (d - a) : e + (1 - u) * (d - e) + (1 - v) * (b - e);
}
export const NO_GROUND = "There is no ground under it to put it on.";

/** End: the change that puts `p` on the floor under it; null when there is none. */
export function groundChange(p: Place, floor: Floor): Change | null {
  const { x, y, z } = p.position, at = floor(x, z, y + REACH);
  return at === null || !Number.isFinite(at) ? null : { dx: 0, dy: at - y, dz: 0, turn: 0 };
}

/** The tab's edit list after one more move of `sel` by `change`, made when its turn comes (`editInTurn`'s `next`) to the
 *  row as the list leaves it. Refused in words, the list kept, when the list then takes a file out or began on another
 *  reading than `read`: the row at that index may be another one. The same list when no cell changes. */
export function moveInTurn(file: WorldDoc, read: string, sel: MapSel, change: Change | ((was: Place) => Change | null)) {
  return (d: MapDraft): MapDraft => {
    checkDraft(d, read);
    // A box (portal, sound or music zone, named box) moves by its corners; it has no facing.
    const box = BOX_LISTS[sel.layer];
    if (box) {
      const was = boxPlace(withBoxes(file, d.ops), sel), c = was && (typeof change === "function" ? change(was) : change);
      const to = was && c && moveBy(was, { ...c, turn: 0 }).position;
      return was && to ? boxShift(file, read, sel.row, { x: to.x - was.position.x, y: to.y - was.position.y, z: to.z - was.position.z }, box)(d) : d;
    }
    const now = withMoves(file, d.ops), m = movedList(sel.layer), was = m && placeOf(now, sel);
    // A change worked out from the row as the edits before it leave it (End's floor) is made then.
    const c = was && (typeof change === "function" ? change(was) : change);
    const op = m && was && c && placeOp(m.list, fileRow(now, m.list, sel.row), was, moveBy(was, c));
    return op ? { ...d, base: d.base ?? read, ops: [...d.ops, op] } : d;
  };
}

/** The file row of row `row` of `list` as `doc` shows it: an object's, past the rows the client passes over. */
export const fileRow = (doc: WorldDoc, list: string, row: number): number => (list === "objects" ? objectFileRow(doc, row) : row);
/** The row `doc` shows for file row `row` of `list`; null for an object row the client passes over. */
const shownRow = (doc: WorldDoc, list: string, row: number): number | null => (list === "objects" ? objectShownRow(doc, row) : row);

export const shifted = (p: Place, dx: number, dy: number, dz: number): Place => ({ ...p, position: { x: p.position.x + dx, y: p.position.y + dy, z: p.position.z + dz } });

/** `p` turned by `angle` radians about the vertical, clockwise seen from above: yaw `atan2(forward.x, forward.z)` grows
 *  by `angle` (mapModel `yawDegrees`). */
export function turned(p: Place, angle: number): Place {
  const c = Math.cos(angle), s = Math.sin(angle), turn = (u: V3): V3 => ({ x: u.x * c + u.z * s, y: u.y, z: -u.x * s + u.z * c });
  return { ...p, ...(p.forward && { forward: turn(p.forward) }), ...(p.up && { up: turn(p.up) }) };
}

/** The page's document with the tab's position and facing cells of the moved lists drawn over it, and its rows added
 *  and taken out, up to the first edit that takes a file out (the rows after it are other rows). Other edits are not
 *  drawn. The same document without any. */
export function withMoves(doc: WorldDoc, ops: readonly MapOp[]): WorldDoc {
  let out = doc;
  for (const op of ops) {
    if (op.op === "delete") break;
    if (op.op === "add" || op.op === "appendRow" || op.op === "removeRow" || op.op === "addBox") {
      out = withRow(out, op);
      continue;
    }
    if (op.op !== "set") continue;
    if (op.list === "portals" || op.list === "areas") {
      out = withBox(out, op);
      continue;
    }
    const l = lane(op.list), rows = l?.rows(out), at = shownRow(out, op.list, op.row), row = at === null ? undefined : rows?.[at];
    if (!l || !rows || !row || at === null) continue;
    let p = l.of(row);
    for (const { column, value } of [op, ...(op.also ?? [])]) {
      const cell = CELLS.find(([key]) => key === column), vec = cell && p[cell[1]];
      if (cell && vec) p = { ...p, [cell[1]]: { ...vec, [cell[2]]: Math.fround(Number(value)) } };
    }
    if (p === l.of(row)) continue;
    const next = [...rows];
    next[at] = l.with(row, p);
    out = l.put(out, next);
  }
  return out;
}

const ORIGIN = { position: { x: 0, y: 0, z: 0 }, forward: { x: 0, y: 0, z: 1 }, up: { x: 0, y: 1, z: 0 } };
const placeIn = (p: number[]) => ({ position: { x: p[0]!, y: p[1]!, z: p[2]! }, forward: { x: p[3]!, y: p[4]!, z: p[5]! }, up: { x: p[6]!, y: p[7]!, z: p[8]! } });
const without = <T,>(rows: readonly T[], row: number) => rows.filter((_, i) => i !== row);

/** `doc` with a row added or taken out as the backend does it (map_edit_rows.rs): after the last, or a placement from
 *  anywhere. An edit it would refuse leaves `doc` as it is. */
function withRow(doc: WorldDoc, op: Extract<MapOp, { op: "add" | "appendRow" | "removeRow" | "addBox" }>): WorldDoc {
  // Sound zones are drawn with the sounds (atmosphereOf, withSound).
  if (op.op === "addBox" || op.list === "areas") return withNamedBox(doc, op);
  const k = /^place([0-6])$/.exec(op.list)?.[1], at = k === undefined ? -1 : Number(k);
  if (op.op === "removeRow") {
    if (at >= 0) return { ...doc, placements: doc.placements.map((p, i) => (i === at ? { ...p, rows: without(p.rows, op.row) } : p)) };
    if (op.list === "objects") return withoutObjectRow(doc, op.row);
    if (op.list === "portals") return { ...doc, portals: without(doc.portals, op.row) };
    return op.list === "npcs" ? { ...doc, npcs: without(doc.npcs, op.row) } : doc;
  }
  if (op.op === "appendRow") {
    if (op.list === "npcs") return { ...doc, npcs: [...doc.npcs, (op.like === null ? null : doc.npcs[op.like]) ?? { type: 0, id: 0, position: { x: 0, y: 0, z: 0 } }] };
    if (op.list !== "portals") return doc;
    const zero = { x: 0, y: 0, z: 0 }, like = op.like === null ? null : doc.portals[op.like];
    return { ...doc, portals: [...doc.portals, like ?? { minimum: zero, maximum: zero, radius: 0, destinationMap: 0, faction: 0, levels: [0, 999], destination: zero }] };
  }
  if (op.list === "effects") return withEffect(doc, op);
  const likeObject = op.like === null || at >= 0 ? null : objectShownRow(doc, op.like);
  const like = op.like === null ? null : at >= 0 ? doc.placements[at]?.rows[op.like]?.placement : likeObject === null ? null : doc.objects[likeObject]?.placement;
  const placement = op.place?.length === 9 ? placeIn(op.place) : (like ?? ORIGIN);
  if (op.list === "objects") return { ...doc, objects: [...doc.objects, { model: op.name, placement }] };
  const list = doc.placements[at];
  if (!list) return doc;
  const found = list.names.findIndex((n) => n.toLowerCase() === op.name.toLowerCase()), index = found < 0 ? list.names.length : found;
  const next = { names: found < 0 ? [...list.names, op.name] : list.names, rows: [...list.rows, { index, placement }] };
  return { ...doc, placements: doc.placements.map((p, i) => (i === at ? next : p)) };
}

/** A portal box's cells (layout.rs `boxed!`). */
const BOX = [["minX", "minimum", "x"], ["minY", "minimum", "y"], ["minZ", "minimum", "z"], ["maxX", "maximum", "x"], ["maxY", "maximum", "y"], ["maxZ", "maximum", "z"]] as const;

/** Where a box list's rows are in the page's document (the sound and music zones' edits are drawn by atmosphereOf). */
const BOX_ROWS = { portals: "portals", areas: "namedBoxes", soundZones: "soundZones", music: "musicZones" } as const;
type Boxed = { minimum: V3; maximum: V3 };

/** `doc` with a portal's or named box's cells of `op` drawn over it. */
function withBox(doc: WorldDoc, op: Extract<MapOp, { op: "set" }>): WorldDoc {
  const key = op.list === "areas" ? "namedBoxes" : "portals", rows = doc[key] as readonly Boxed[], row = rows[op.row];
  if (!row) return doc;
  let next = row;
  for (const { column, value } of [op, ...(op.also ?? [])]) {
    const cell = BOX.find(([key]) => key === column);
    if (cell) next = { ...next, [cell[1]]: { ...next[cell[1]], [cell[2]]: Math.fround(Number(value)) } };
  }
  return next === row ? doc : { ...doc, [key]: rows.map((r, i) => (i === op.row ? next : r)) };
}

/** The file with the tab's edits drawn as the pages draw them: sound and music zones, then the moved rows. */
export const withBoxes = (file: WorldDoc, ops: readonly MapOp[]): WorldDoc => withMoves(atmosphereOf(file, ops), ops);

/** A box's place as the handles hold it: the middle of its floor (turned about its minimum corner), no facing. */
export function boxPlace(doc: WorldDoc, sel: MapSel): Place | null {
  const b = BOX_LISTS[sel.layer] ? objectBox(doc, sel) : null;
  if (!b) return null;
  const a = b.angle || 0, lx = (b.maximum.x - b.minimum.x) / 2, lz = (b.maximum.z - b.minimum.z) / 2;
  return { position: { x: b.minimum.x + lx * Math.cos(a) + lz * Math.sin(a), y: b.minimum.y, z: b.minimum.z - lx * Math.sin(a) + lz * Math.cos(a) } };
}

/** The edit that moves box `row` of `list` (portals, soundZones, music, areas) by `by`, as the tab's edits leave it;
 *  the same list when nothing changes. */
export function boxShift(file: WorldDoc, read: string, row: number, by: V3, list = "portals") {
  return (d: MapDraft): MapDraft => {
    checkDraft(d, read);
    const key = BOX_ROWS[list as keyof typeof BOX_ROWS], was = key && (withBoxes(file, d.ops)[key] as readonly Boxed[])[row];
    if (!was) return d;
    const cells = BOX.flatMap(([column, vec, axis]) => {
      const a = was[vec][axis], b = Math.fround(a + by[axis]);
      return Number.isFinite(b) && b !== Math.fround(a) ? [{ column, value: String(b) }] : [];
    });
    const [first, ...also] = cells;
    return first ? { ...d, base: d.base ?? read, ops: [...d.ops, { op: "set", list, row, ...first, ...(also.length ? { also } : {}) }] } : d;
  };
}

const DEGREE = Math.PI / 180;

/** What a key does to the selected place, by the keys in force (lib/keyBindings.ts; said here by the studio's own): the
 *  arrows step one in the direction the camera looks, rounded to a quarter turn (`right`: the camera's right in client x and z); PageUp and PageDown its
 *  height; `]` and `[` (by their place on the keyboard) turn it one degree clockwise and anticlockwise. Shift: ten.
 *  Ctrl: the step ends on whole steps, and the turn is 15 degrees. */
export function nudgeOf(x: { code: string; key: string; shiftKey: boolean; ctrlKey?: boolean }, right: { x: number; z: number }): Change | null {
  const by = x.shiftKey ? 10 : 1, none: Change = { dx: 0, dy: 0, dz: 0, turn: 0, ...(x.ctrlKey && { snap: true }) };
  const is = (id: CommandId) => matches(x, id), turns = is("turnRight") ? 1 : is("turnLeft") ? -1 : 0;
  if (x.ctrlKey && turns) return { ...none, turn: turns * TURN_STEP };
  const way = arrowWay(x.code);
  if (way) {
    const [rx, rz] = Math.abs(right.x) >= Math.abs(right.z) ? [Math.sign(right.x), 0] : [0, Math.sign(right.z)];
    // Forward is right turned a quarter anticlockwise seen from above (client x right, z up).
    return { ...none, dx: by * (way[0] * rx - way[1] * rz) + 0, dz: by * (way[0] * rz + way[1] * rx) + 0 };
  }
  if (is("up") || is("down")) return { ...none, dy: is("up") ? by : -by };
  if (turns) return { ...none, turn: turns * by * DEGREE };
  return null;
}

/** A ray in client space. */
export interface Ray {
  from: V3;
  way: V3;
}

/** Where `ray` meets the level `y`, in client x and z; null when it never does in front of the camera. */
export function onLevel(ray: Ray, y: number): { x: number; z: number } | null {
  const t = (y - ray.from.y) / ray.way.y;
  return t > 0 && Number.isFinite(t) ? { x: ray.from.x + ray.way.x * t, z: ray.from.z + ray.way.z * t } : null;
}

/** The height on the vertical line through `at` nearest to `ray`; null when the ray runs along it. */
export function heightOn(ray: Ray, at: V3): number | null {
  const { from: o, way: d } = ray, wx = at.x - o.x, wy = -o.y, wz = at.z - o.z;
  const c = d.x * d.x + d.y * d.y + d.z * d.z, b = d.y, e = d.x * wx + d.y * wy + d.z * wz, under = c - b * b;
  if (under < 1e-9 * c) return null;
  return (b * e - c * wy) / under;
}

/** The angle around `at` (yaw, as `turned` counts it) where `ray` meets its level. */
export function angleOn(ray: Ray, at: V3): number | null {
  const hit = onLevel(ray, at.y);
  return hit ? Math.atan2(hit.x - at.x, hit.z - at.z) : null;
}

/** A client point on the screen, in pixels; null when it is not in front of the camera. */
export type Screen = (p: V3) => { x: number; y: number } | null;
/** How near the pointer must be to a marker or a handle, in pixels. */
export const PICK = 8;
/** The ring's radius, and the vertical handle's height, as parts of the handles' size. */
export const RING = 0.6;

/** The client places under a click at `at`, in the order clicks on the same spot take them: the marks within `PICK`
 *  pixels, nearest first; then, with `boxes`, the boxes `ray` passes through, smallest first. */
export function hitsAt(doc: WorldDoc, layers: readonly LayerDef[], at: { x: number; y: number }, screen: Screen, ray: Ray, boxes: boolean): MapSel[] {
  const marks: [MapSel, number][] = [], inside: [MapSel, number][] = [];
  for (const l of layers)
    for (const row of l.rows) {
      const sel = { layer: l.id, row }, p = objectPoint(doc, sel), s = p && screen(p);
      const d = s ? Math.hypot(s.x - at.x, s.y - at.y) : Infinity;
      if (d <= PICK) marks.push([sel, d]);
      const b = boxes ? objectBox(doc, sel) : null, size = b && throughBox(ray, b);
      if (size) inside.push([sel, size]);
    }
  const sorted = (l: [MapSel, number][]) => l.sort((a, b) => a[1] - b[1]).map(([s]) => s);
  return [...sorted(marks), ...sorted(inside)];
}

/** The size of a box `ray` passes through in front of the camera (angle turns it about its minimum corner, as
 *  WorldMap2D's `rotatedCorners`); null when it misses. */
export function throughBox(ray: Ray, b: { minimum: V3; maximum: V3; angle: number }): number | null {
  const a = Number.isFinite(b.angle) ? b.angle : 0, c = Math.cos(a), n = Math.sin(a);
  const local = (x: number, z: number) => ({ x: x * c - z * n, z: x * n + z * c });
  const o = local(ray.from.x - b.minimum.x, ray.from.z - b.minimum.z), w = local(ray.way.x, ray.way.z);
  const from = [o.x, ray.from.y, o.z], way = [w.x, ray.way.y, w.z];
  const ends = [b.maximum.x - b.minimum.x, b.maximum.z - b.minimum.z];
  const lows = [Math.min(0, ends[0]!), b.minimum.y, Math.min(0, ends[1]!)], highs = [Math.max(0, ends[0]!), b.maximum.y, Math.max(0, ends[1]!)];
  let near = 0, far = Infinity;
  for (let k = 0; k < 3; k++) {
    const f = from[k]!, d = way[k]!, lo = lows[k]!, hi = highs[k]!;
    if (![f, d, lo, hi].every(Number.isFinite)) return null;
    if (d === 0) {
      if (f < lo || f > hi) return null;
      continue;
    }
    const t1 = (lo - f) / d, t2 = (hi - f) / d;
    near = Math.max(near, Math.min(t1, t2));
    far = Math.min(far, Math.max(t1, t2));
    if (near > far) return null;
  }
  return Math.max(highs[0]! - lows[0]!, 1e-6) * Math.max(highs[1]! - lows[1]!, 1e-6) * Math.max(highs[2]! - lows[2]!, 1e-6);
}

/** What a click takes from `hits`: on the spot of the last click (`again`), the one after `current`, round again after
 *  the last; otherwise the first. */
export function nextHit(hits: readonly MapSel[], current: MapSel | null, again: boolean): MapSel | null {
  const was = again && current ? hits.findIndex((h) => h.layer === current.layer && h.row === current.row) : -1;
  return hits[(was + 1) % (hits.length || 1)] ?? null;
}

/** The handle under the pointer at `at` for a place at `place` with handles of `size`: the vertical handle's grip, the
 *  place itself, or (with a facing) the ring around it. */
export function gripAt(at: { x: number; y: number }, place: V3, size: number, turns: boolean, screen: Screen): "height" | "ground" | "turn" | null {
  const near = (p: V3) => {
    const s = screen(p);
    return s ? Math.hypot(s.x - at.x, s.y - at.y) : Infinity;
  };
  // Seen from straight above or below, the vertical handle lies on the place and a drag along the view says no height:
  // the press is the place's.
  const top = screen({ ...place, y: place.y + size }), foot = screen(place), endOn = !!top && !!foot && Math.hypot(top.x - foot.x, top.y - foot.y) <= PICK;
  if (!endOn && near({ ...place, y: place.y + size }) <= PICK) return "height";
  if (near(place) <= PICK) return "ground";
  if (!turns) return null;
  const ring = (i: number) => screen({ x: place.x + Math.sin(i) * RING * size, y: place.y, z: place.z + Math.cos(i) * RING * size });
  for (let k = 0; k < 48; k++) {
    const a = ring((k / 48) * 2 * Math.PI), b = ring(((k + 1) / 48) * 2 * Math.PI);
    if (a && b && toSegment(at, a, b) <= PICK) return "turn";
  }
  return null;
}

function toSegment(p: { x: number; y: number }, a: { x: number; y: number }, b: { x: number; y: number }): number {
  const dx = b.x - a.x, dy = b.y - a.y, t = Math.max(0, Math.min(1, ((p.x - a.x) * dx + (p.y - a.y) * dy) / (dx * dx + dy * dy || 1)));
  return Math.hypot(p.x - a.x - t * dx, p.y - a.y - t * dy);
}

/** Throws the words why the tab's edits `d` let no row of the file read as `read` change: they take a file out (the
 *  rows are no longer the file's), or began on another reading of it. Checked before either half of a gesture is written. */
export function checkDraft(d: MapDraft, read: string): void {
  if (d.ops.some((o) => o.op === "delete")) throw new Error(TAKEN_OUT);
  if (d.base && d.base !== read) throw new Error(OTHER_READING);
}

export const SIZED_MEANWHILE = "The box was changed while it was sized (a move made before the size was kept): size it again.";

/** What a Size drag of `sel` is worked out on, as `doc` shows it: a box's corners and turn, or a sound's place and
 *  radius. null: no such row. */
export function sizeBase(doc: WorldDoc, sel: MapSel): string | null {
  if (sel.layer === "sounds") {
    const s = doc.sounds[sel.row];
    return s ? JSON.stringify([s.center, s.radius]) : null;
  }
  const b = objectBox(doc, sel);
  return b && JSON.stringify(b);
}

/** The tab's edit list after `op`, a size (absolute cells) worked out on row `sel` as it was (`was`, `sizeBase`), made
 *  when its turn comes. Refused in words, the list kept, when the list then lets no row change (`checkDraft`, against
 *  `read()` as it is then) or the row is no longer as it was: an edit queued before it (an arrow step) moved it. */
export function sizedInTurn(file: WorldDoc, read: () => string, sel: MapSel, was: string | null, op: MapOp) {
  return (d: MapDraft): MapDraft => {
    const now = read();
    checkDraft(d, now);
    if (was === null || sizeBase(withBoxes(file, d.ops), sel) !== was) throw new Error(SIZED_MEANWHILE);
    return { ...d, base: d.base ?? now, ops: [...d.ops, op] };
  };
}

export const READ_ONLY = "This file is shown read only: places are moved in a world file opened from its client.";
export const OTHER_READING = "This tab's edits are on another reading of the file than the one shown. Save them in the Edit view: the page then reads the file again and places move here. Closing the tab drops them.";
export const TAKEN_OUT = "This tab's edits take a file out with its places, so the rows shown are no longer the file's: places are moved here again once those edits are saved or taken back.";
export const OBJECTS = "A ladder's object moves with its server ladder here: the tool row's Move and the arrows move both halves.";
export const NOT_MOVED = "The 3D view moves placements, moving buildings, effects, objects, ambient sounds and NPCs: this one's values are edited in the Edit view.";
export const NO_FACING = "The client reads only its position: it is moved, not turned.";

/** Why the selected row of `layer` has no handles; null when it has. `refused`: the backend's words for this file and the
 *  tab's edits; `base`: the file the tab's edits began on; `read`: the file the page shows; `boxes`: on the .wld page's
 *  own views. */
export function whyNot(layer: string, s: { editable: boolean; refused: string | null; base: string | null; read: string; ops: readonly MapOp[]; boxes?: boolean }): string | null {
  if (!s.editable) return READ_ONLY;
  if (s.refused) return `Places cannot be moved here: ${s.refused}`;
  if (s.base && s.base !== s.read) return OTHER_READING;
  if (s.ops.some((o) => o.op === "delete")) return TAKEN_OUT;
  if (layer === "objects") return s.boxes ? null : OBJECTS;
  return movedList(layer) || (s.boxes && BOX_LISTS[layer]) ? null : NOT_MOVED;
}
