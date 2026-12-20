// The client half of a gesture on many rows: the edits of the tab's list for the client's world\<n>.wld, joined into one
// step that Undo takes back together (`MapDraft.joined`). Moved, copied to a new place, taken out, a box resized. Rows
// that the backend adds and takes out (map_edit_rows.rs): placements and objects anywhere and at the end, portals and NPCs
// after the last; a placement goes from anywhere, a portal, NPC or object only from the end. Pure.

import type { MapDraft, MapOp, ServerNpc } from "../../../lib/legacy/mapEditApi.ts";
import { objectBox, objectFileRow, type MapSel, type V3, type WorldDoc } from "../../world/mapModel.ts";
import { BOX_LISTS, boxShift, moveInTurn, movedList, withMoves, type Floor } from "../../legacy/move3d.ts";

/** The step of a gesture, in the client's x, y, z. */
export interface By { x: number; y: number; z: number }

/** `d` with its edits from `start` on joined into one step. */
export function joinedFrom(d: MapDraft, start: number): MapDraft {
  const more = Array.from({ length: Math.max(0, d.ops.length - start - 1) }, (_, i) => start + 1 + i);
  return more.length ? { ...d, joined: [...(d.joined ?? []).filter((i) => i < start), ...more] } : d;
}

/** Why a client row cannot be moved by a gesture of many; null when it can. */
export function unmoved(layer: string): string | null {
  // A ladder's object moves with its server half (ladders.ts), not with the rows of many.
  if (layer === "objects") return "Objects (ladders) are moved one at a time in the Edit view";
  if (layer === "portals" || movedList(layer)) return null;
  return "The client keeps the count and place of these in its file: they are moved in the Edit view";
}

/** Every row of `sels` moved by `by`, as one step; the rows that cannot be moved are left. Throws the move's own words
 *  (move3d `moveInTurn`) when the tab's edits do not let rows move. */
export function movedMany(file: WorldDoc, read: string, sels: readonly MapSel[], by: By) {
  return (d: MapDraft): MapDraft => {
    const start = d.ops.length;
    let next = d;
    for (const s of sels) {
      if (unmoved(s.layer)) continue;
      next = s.layer === "portals" ? boxShift(file, read, s.row, by)(next) : moveInTurn(file, read, s, { dx: by.x, dy: by.y, dz: by.z, turn: 0 })(next);
    }
    return joinedFrom(next, start);
  };
}

/** A place of `p` taken by `by`, its height kept over the floor where there is one. */
function placed(p: { position: V3; forward: V3; up: V3 }, by: By, floor?: Floor): number[] {
  const { x, y, z } = p.position, nx = x + by.x, nz = z + by.z;
  const was = floor?.(x, z, y + 1), now = floor?.(nx, nz, Infinity);
  const ny = was !== null && was !== undefined && now !== null && now !== undefined ? y + (now - was) + by.y : y + by.y;
  return [nx, ny, nz, p.forward.x, p.forward.y, p.forward.z, p.up.x, p.up.y, p.up.z].map(Math.fround);
}

/** Copies of `sels` (rows of `doc`) by `by`, after the last of their lists, as one step: an effect's copy plays the
 *  same sequence. Rows of lists the client keeps the count of are refused in words, the whole copy with them. */
export function copiedMany(file: WorldDoc, read: string, doc: WorldDoc, sels: readonly MapSel[], by: By, floor?: Floor) {
  return (d: MapDraft): MapDraft => {
    const start = d.ops.length;
    let next = d;
    const push = (op: MapOp) => (next = { ...next, base: next.base ?? read, ops: [...next.ops, op] });
    for (const s of sels) {
      const now = withMoves(file, next.ops);
      if (s.layer.startsWith("pl:") || s.layer === "objects") {
        const k = s.layer.slice(3), list = s.layer === "objects" ? "objects" : `place${k}`;
        const row = s.layer === "objects" ? doc.objects[s.row] : doc.placements[Number(k)]?.rows[s.row];
        const name = s.layer === "objects" ? (row as WorldDoc["objects"][number] | undefined)?.model : doc.placements[Number(k)]?.names[(row as { index: number } | undefined)?.index ?? -1];
        if (!row || !name) throw new Error(`Row ${s.row} of ${s.layer === "objects" ? "the objects" : "its list"} names no file: it is not copied`);
        push({ op: "add", list, name, like: null, place: placed(row.placement, by, floor) });
      } else if (s.layer === "npcs" || s.layer === "portals") {
        const n = s.layer === "npcs" ? now.npcs.length : now.portals.length;
        push({ op: "appendRow", list: s.layer, like: s.row });
        next = s.layer === "portals" ? boxShift(file, read, n, by)(next) : moveInTurn(file, read, { layer: "npcs", row: n }, { dx: by.x, dy: by.y, dz: by.z, turn: 0 })(next);
      } else if (s.layer === "effects") {
        const row = doc.effects[s.row];
        if (!row) throw new Error(`The map has no effect ${s.row}: it is not copied`);
        push({ op: "add", list: "effects", name: String(row.sequence), like: null, place: placed(row, by, floor) });
      } else throw new Error("These rows keep their count in the client's file: the studio does not add them");
    }
    return joinedFrom(next, start);
  };
}

/** The lists besides the placements a row is taken out of anywhere. */
const ANYWHERE = new Set(["effects", "soundZones", "areas"]);

/** `sels` taken out, as one step: placements, effects, sound zones and named boxes from anywhere (the save re-points
 *  the label files that name a box by its row; the game keeps no effect by its row, world_write/added.rs
 *  `remove_effect`); portals, NPCs and objects only the last ones. Refused in words otherwise, the whole delete with
 *  them. `withServer`: the NPCs whose server half goes in the same step, by their rows (picked.ts `npcHalves`): these
 *  go from anywhere in the list, each edit naming its server NPC. */
export function removedMany(doc: WorldDoc, read: string, sels: readonly MapSel[], withServer?: ReadonlyMap<number, ServerNpc>) {
  const ends: Record<string, number> = { npcs: doc.npcs.length, portals: doc.portals.length, objects: doc.objects.length };
  const lists = new Map<string, number[]>();
  for (const s of sels) {
    const list = s.layer.startsWith("pl:") ? `place${s.layer.slice(3)}` : s.layer === "labels" || s.layer === "boxes" ? "areas" : s.layer;
    if (!list.startsWith("place") && !ANYWHERE.has(list) && ends[list] === undefined) throw new Error("These rows keep their count in the client's file: the studio does not take them out");
    lists.set(list, [...(lists.get(list) ?? []), s.row]);
  }
  for (const [list, rows] of lists) {
    const sorted = [...new Set(rows)].sort((a, b) => a - b);
    // From the last row back, as the edits are made: a row goes when it is the last by then, or its server half goes too.
    let end = ends[list];
    for (const r of end === undefined ? [] : [...sorted].reverse()) {
      if (r !== end! - 1 && !(list === "npcs" && withServer?.has(r)))
        throw new Error(`Only the last ${list === "objects" ? "objects (ladders)" : list === "npcs" ? "NPCs" : "portals"} of the client's map can be taken out: the game finds them by their place in the list${list === "npcs" ? ". An NPC that is not the last is taken out with its row of the server's map: this one has none there" : ""}`);
      end!--;
    }
    // An object's edit names its file row: the rows the client passes over are not shown.
    lists.set(list, list === "objects" ? sorted.map((r) => objectFileRow(doc, r)) : sorted);
  }
  return (d: MapDraft): MapDraft => {
    const start = d.ops.length;
    // From the last row back, so each row number still names the row it was made on.
    const with_ = (list: string, row: number) => (list === "npcs" ? withServer?.get(row) : undefined);
    const ops: MapOp[] = [...lists].flatMap(([list, rows]) => rows.map((row) => ({ op: "removeRow" as const, list, row, ...(with_(list, row) ? { withServer: with_(list, row) } : {}) }))).sort((a, b) => b.row - a.row);
    return joinedFrom({ ...d, base: d.base ?? read, ops: [...d.ops, ...ops] }, start);
  };
}

/** A box's list and its cells (layout.rs `boxed!`), by the 3D view's layer: move3d.ts moves them too. */
export { BOX_LISTS } from "../../legacy/move3d.ts";

/** The edit that sets a box's corners to `min` and `max` (x and z), or a sound's radius to `radius`. null: no change. */
export function resizedBox(layer: string, row: number, was: { minimum: V3; maximum: V3 }, min: { x: number; z: number }, max: { x: number; z: number }): MapOp | null {
  const list = BOX_LISTS[layer];
  if (!list) return null;
  const cells = ([["minX", was.minimum.x, min.x], ["minZ", was.minimum.z, min.z], ["maxX", was.maximum.x, max.x], ["maxZ", was.maximum.z, max.z]] as const)
    .filter(([, a, b]) => Number.isFinite(b) && Math.fround(a) !== Math.fround(b))
    .map(([column, , b]) => ({ column, value: String(Math.fround(b)) }));
  const [first, ...also] = cells;
  return first ? { op: "set", list, row, ...first, ...(also.length ? { also } : {}) } : null;
}

export const radiusSet = (row: number, was: number, now: number): MapOp | null =>
  Number.isFinite(now) && now > 0 && Math.fround(now) !== Math.fround(was) ? { op: "set", list: "sounds", row, column: "radius", value: String(Math.fround(now)) } : null;

/** A client row the Size tool resizes: its corners (all four when it is not turned, else the far one), or a sound's ring. */
export function sizeOf(doc: WorldDoc, s: MapSel): { corners: { spot: V3; at: [0 | 1, 0 | 1] }[]; ring: { center: V3; radius: number } | null } | null {
  if (s.layer === "sounds") {
    const sound = doc.sounds[s.row];
    return sound ? { corners: [], ring: { center: sound.center, radius: sound.radius } } : null;
  }
  const b = BOX_LISTS[s.layer] ? objectBox(doc, s) : null;
  if (!b) return null;
  const a = b.angle || 0, c = Math.cos(a), n = Math.sin(a), ex = b.maximum.x - b.minimum.x, ez = b.maximum.z - b.minimum.z;
  const world = (lx: number, lz: number): V3 => ({ x: b.minimum.x + lx * c + lz * n, y: b.minimum.y, z: b.minimum.z - lx * n + lz * c });
  const all: [0 | 1, 0 | 1][] = a ? [[1, 1]] : [[0, 0], [1, 0], [1, 1], [0, 1]];
  return { corners: all.map((at) => ({ spot: world(at[0] * ex, at[1] * ez), at })), ring: null };
}

/** Corner `at` of box `b` dragged to `to` on its floor: its corners after, and where the corner is drawn. A turned box
 *  has one, its far corner, set in the box's own frame. */
export function cornerTo(b: { minimum: V3; maximum: V3; angle: number }, at: [0 | 1, 0 | 1], to: { x: number; z: number }) {
  const angle = b.angle || 0, c = Math.cos(angle), n = Math.sin(angle);
  if (angle) {
    const dx = to.x - b.minimum.x, dz = to.z - b.minimum.z;
    const max = { x: b.minimum.x + dx * c - dz * n, z: b.minimum.z + dx * n + dz * c };
    return { min: { x: b.minimum.x, z: b.minimum.z }, max, spot: { x: to.x, y: b.minimum.y, z: to.z } };
  }
  const min = { x: at[0] ? b.minimum.x : to.x, z: at[1] ? b.minimum.z : to.z }, max = { x: at[0] ? to.x : b.maximum.x, z: at[1] ? to.z : b.maximum.z };
  return { min, max, spot: { x: at[0] ? max.x : min.x, y: b.minimum.y, z: at[1] ? max.z : min.z } };
}
