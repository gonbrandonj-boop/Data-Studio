// What the old-client map's 3D view moves and turns, as pure rules. A row is moved only in the cells the
// client reads as its position or its facing:
// - placements, moving buildings and effects: x y z and forward/up;
// - an ambient sound's centre; an NPC's position (the 4 bytes after it are skipped: no facing).
// The facing is the basis the scene loader builds from forward and up; a turn rotates both about the
// vertical, so their lengths and their angle stay. Each finished move or turn is one edit of that row.

import type { MapDraft, MapOp } from "../../lib/legacy/mapEditApi";
import { objectPoint, type LayerDef, type MapSel, type V3, type WorldDoc } from "../world/mapModel.ts";

/** A row's place as the 3D view moves it: no facing for an ambient sound or an NPC. */
export interface Place {
  position: V3;
  forward?: V3;
  up?: V3;
}

/** The list (layout.rs) a 3D layer's rows are, and whether the client reads a facing in them. */
export function movedList(layer: string): { list: string; turns: boolean } | null {
  if (/^pl:[0-6]$/.test(layer)) return { list: `place${layer.slice(3)}`, turns: true };
  if (layer === "mani" || layer === "effects") return { list: layer, turns: true };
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
  const simple = (key: "maniRows" | "effects" | "sounds" | "npcs", where: Pick<Lane, "of" | "with">): Lane => ({
    rows: (d) => d[key] as unknown as Row[],
    put: (d, rows) => ({ ...d, [key]: rows }),
    ...where,
  });
  if (list === "mani") return simple("maniRows", placed);
  if (list === "effects") return simple("effects", { of: (r) => ({ position: r.position, forward: r.forward, up: r.up }) as Place, with: (r, p) => ({ ...r, ...p }) });
  if (list === "sounds") return simple("sounds", point("center"));
  if (list === "npcs") return simple("npcs", point("position"));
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

/** A move or a turn: the client's x, y, z, and a turn about the vertical (radians, clockwise seen from above). */
export type Change = { dx: number; dy: number; dz: number; turn: number };
export const moveBy = (p: Place, c: Change): Place => turned(shifted(p, c.dx, c.dy, c.dz), c.turn);

/** The tab's edit list after one more move of `sel` by `change`, made when its turn comes (`editInTurn`'s `next`) to the
 *  row as the list leaves it. Refused in words, the list kept, when the list then takes a file out or began on another
 *  reading than `read`: the row at that index may be another one. The same list when no cell changes. */
export function moveInTurn(file: WorldDoc, read: string, sel: MapSel, change: Change) {
  return (d: MapDraft): MapDraft => {
    if (d.ops.some((o) => o.op === "delete")) throw new Error(TAKEN_OUT);
    if (d.base && d.base !== read) throw new Error(OTHER_READING);
    const m = movedList(sel.layer), was = m && placeOf(withMoves(file, d.ops), sel);
    const op = m && was && placeOp(m.list, sel.row, was, moveBy(was, change));
    return op ? { ...d, base: d.base ?? read, ops: [...d.ops, op] } : d;
  };
}

export const shifted = (p: Place, dx: number, dy: number, dz: number): Place => ({ ...p, position: { x: p.position.x + dx, y: p.position.y + dy, z: p.position.z + dz } });

/** `p` turned by `angle` radians about the vertical, clockwise seen from above: yaw `atan2(forward.x, forward.z)` grows
 *  by `angle` (mapModel `yawDegrees`). */
export function turned(p: Place, angle: number): Place {
  const c = Math.cos(angle), s = Math.sin(angle), turn = (u: V3): V3 => ({ x: u.x * c + u.z * s, y: u.y, z: -u.x * s + u.z * c });
  return { ...p, ...(p.forward && { forward: turn(p.forward) }), ...(p.up && { up: turn(p.up) }) };
}

/** The page's document with the tab's position and facing cells of the moved lists drawn over it, up to the first edit
 *  that takes a file out (the rows after it are other rows). Other edits are not drawn. The same document without any. */
export function withMoves(doc: WorldDoc, ops: readonly MapOp[]): WorldDoc {
  let out = doc;
  for (const op of ops) {
    if (op.op === "delete") break;
    if (op.op !== "set") continue;
    const l = lane(op.list), rows = l?.rows(out), row = rows?.[op.row];
    if (!l || !rows || !row) continue;
    let p = l.of(row);
    for (const { column, value } of [op, ...(op.also ?? [])]) {
      const cell = CELLS.find(([key]) => key === column), vec = cell && p[cell[1]];
      if (cell && vec) p = { ...p, [cell[1]]: { ...vec, [cell[2]]: Math.fround(Number(value)) } };
    }
    if (p === l.of(row)) continue;
    const next = [...rows];
    next[op.row] = l.with(row, p);
    out = l.put(out, next);
  }
  return out;
}

const ARROWS: Record<string, [right: number, forward: number]> = { ArrowUp: [0, 1], ArrowDown: [0, -1], ArrowRight: [1, 0], ArrowLeft: [-1, 0] };
const DEGREE = Math.PI / 180;

/** What a key does to the selected place: the arrows step one in the direction
 *  the camera looks, rounded to a quarter turn (`right`: the camera's right in client x and z); PageUp and PageDown its
 *  height; `]` and `[` (by their place on the keyboard) turn it one degree clockwise and anticlockwise. Shift: ten. */
export function nudgeOf(x: { code: string; key: string; shiftKey: boolean }, right: { x: number; z: number }) {
  const by = x.shiftKey ? 10 : 1, none = { dx: 0, dy: 0, dz: 0, turn: 0 };
  const way = ARROWS[x.key];
  if (way) {
    const [rx, rz] = Math.abs(right.x) >= Math.abs(right.z) ? [Math.sign(right.x), 0] : [0, Math.sign(right.z)];
    // Forward is right turned a quarter anticlockwise seen from above (client x right, z up).
    return { ...none, dx: by * (way[0] * rx - way[1] * rz) + 0, dz: by * (way[0] * rz + way[1] * rx) + 0 };
  }
  if (x.code === "PageUp" || x.code === "PageDown") return { ...none, dy: x.code === "PageUp" ? by : -by };
  if (x.code === "BracketRight" || x.code === "BracketLeft") return { ...none, turn: (x.code === "BracketRight" ? by : -by) * DEGREE };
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
const PICK = 8;
/** The ring's radius, and the vertical handle's height, as parts of the handles' size. */
export const RING = 0.6;

/** The marker of a shown layer nearest to the click at `at`, within `PICK` pixels (a later layer on a tie). */
export function pickAt(doc: WorldDoc, layers: readonly LayerDef[], at: { x: number; y: number }, screen: Screen): MapSel | null {
  let best: MapSel | null = null, near = PICK;
  for (const l of layers)
    for (const row of l.rows) {
      const p = objectPoint(doc, { layer: l.id, row }), s = p && screen(p);
      const d = s ? Math.hypot(s.x - at.x, s.y - at.y) : Infinity;
      if (d <= near) [best, near] = [{ layer: l.id, row }, d];
    }
  return best;
}

/** The handle under the pointer at `at` for a place at `place` with handles of `size`: the vertical handle's grip, the
 *  place itself, or (with a facing) the ring around it. */
export function gripAt(at: { x: number; y: number }, place: V3, size: number, turns: boolean, screen: Screen): "height" | "ground" | "turn" | null {
  const near = (p: V3) => {
    const s = screen(p);
    return s ? Math.hypot(s.x - at.x, s.y - at.y) : Infinity;
  };
  if (near({ ...place, y: place.y + size }) <= PICK) return "height";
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

export const READ_ONLY = "This file is shown read only: places are moved in a world file opened from its client.";
export const OTHER_READING = "This tab's edits are on another reading of the file than the one shown. Save them in the Edit view: the page then reads the file again and places move here. Closing the tab drops them.";
export const TAKEN_OUT = "This tab's edits take a file out with its places, so the rows shown are no longer the file's: places are moved here again once those edits are saved or taken back.";
export const OBJECTS = "Objects are moved in the Edit view: the client passes over an object row whose model is not in its list, so the rows shown here are not always the file's.";
export const NOT_MOVED = "The 3D view moves placements, moving buildings, effects, ambient sounds and NPCs: this one's values are edited in the Edit view.";
export const NO_FACING = "The client reads only its position: it is moved, not turned.";

/** Why the selected row of `layer` has no handles; null when it has. `refused`: the backend's words for this file and the
 *  tab's edits; `base`: the file the tab's edits began on; `read`: the file the page shows. */
export function whyNot(layer: string, s: { editable: boolean; refused: string | null; base: string | null; read: string; ops: readonly MapOp[] }): string | null {
  if (!s.editable) return READ_ONLY;
  if (s.refused) return `Places cannot be moved here: ${s.refused}`;
  if (s.base && s.base !== s.read) return OTHER_READING;
  if (s.ops.some((o) => o.op === "delete")) return TAKEN_OUT;
  if (layer === "objects") return OBJECTS;
  return movedList(layer) ? null : NOT_MOVED;
}
