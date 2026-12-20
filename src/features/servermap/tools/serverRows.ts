// The server half of a gesture on many rows, as the parts of one undo step (`table_edit_rows`): moved by whole steps,
// copied to a new place, taken out, an area drawn on the ground, a guard's points added and taken out. Pure: the numbers
// come from the view, and the session checks every part again.

import type { FieldEdit, ServerMapView, Step } from "../../../lib/api.ts";
import { moved, stored, type Floor, type Kind } from "../shapes.ts";

export type RowsEdit =
  | { kind: "set"; row: Step[]; edits: FieldEdit[] }
  | { kind: "add"; list: Step[]; duplicate: number | null; edits: FieldEdit[] }
  | { kind: "remove"; list: Step[]; rows: number[] };

export interface Row { list: Kind; row: number }

/** What a gesture was worked out on: the table's revision and the reading of the client's file. */
export interface Seen { revision: number; read: string }
/** Why a gesture worked out on `seen` is not written on the map as it is now (`base`: the tab's edits' reading), else null. */
export function staleWhy(seen: Seen, revision: number | undefined, read: string, base: string | null): string | null {
  if (seen.revision === revision && seen.read === read && (!base || base === read)) return null;
  return "The map changed after this was worked out: it is worked out again on the map as it is, then approve it once more";
}

/** Server lists numbered by their place: a row only goes after the last, and only the last goes (svmap rules). */
const BY_PLACE: ReadonlySet<Kind> = new Set(["portals", "ladders"]);

/** The edits that take row `r` by (dx, dz) whole steps, on the floor; every point of a guard's way. [] when it stays. */
export function shifted(view: ServerMapView, r: Row, dx: number, dz: number, map: Floor): FieldEdit[] {
  const points = r.list === "npcs" ? Math.max(1, view.npcs[r.row]?.path.length ?? 1) : 1;
  return Array.from({ length: points }, (_, k) => moved(view, r, dx, dz, map, k)?.edits ?? []).flat();
}

/** Every row moved by the same step: one set part each. */
export function movedRows(view: ServerMapView, rows: readonly Row[], dx: number, dz: number, map: Floor): RowsEdit[] {
  return rows.flatMap((r) => {
    const edits = shifted(view, r, dx, dz, map);
    return edits.length ? [{ kind: "set" as const, row: [r.list, r.row], edits }] : [];
  });
}

/** Copies of `rows` after the last of their lists, by (dx, dz). Refused in words when a list is not editable. */
export function copiedRows(view: ServerMapView, rows: readonly Row[], dx: number, dz: number, map: Floor): RowsEdit[] | string {
  const locked = rows.find((r) => !view.editable.includes(r.list));
  if (locked) return `The ${locked.list.replace("_", " ")} of this map cannot be added to here`;
  return rows.map((r) => ({ kind: "add" as const, list: [r.list], duplicate: r.row, edits: shifted(view, r, dx, dz, map) }));
}

/** How many rows each list has in the view. */
export const countOf = (view: ServerMapView, list: Kind): number =>
  ({ monster_areas: view.areas, npcs: view.npcs, portals: view.portals, respawn_areas: view.respawns, ladders: view.ladders, named_areas: view.named })[list].length;

/** `rows` taken out, one part per list. Portals and ladders only from the end: else refused in words. */
export function removedRows(view: ServerMapView, rows: readonly Row[]): RowsEdit[] | string {
  const lists = [...new Set(rows.map((r) => r.list))];
  for (const list of lists) {
    const mine = rows.filter((r) => r.list === list).map((r) => r.row).sort((a, b) => a - b), n = countOf(view, list);
    if (!view.editable.includes(list)) return `The ${list.replace("_", " ")} of this map cannot be taken out here`;
    if (BY_PLACE.has(list) && mine.some((row, i) => row !== n - mine.length + i))
      return `Only the last ${list === "portals" ? "portals" : "ladders"} can be taken out: the game finds them by their place in the list, so any other would move the rows after it`;
  }
  return lists.map((list) => ({ kind: "remove" as const, list: [list], rows: rows.filter((r) => r.list === list).map((r) => r.row) }));
}

/** A box on the ground in whole steps, inside the map; null when it has no width. */
export function groundBox(a: { x: number; z: number }, b: { x: number; z: number }, size: number): { x0: number; z0: number; x1: number; z1: number } | null {
  const clamp = (v: number) => Math.min(size, Math.max(0, Math.round(v)));
  const x0 = clamp(Math.min(a.x, b.x)), x1 = clamp(Math.max(a.x, b.x)), z0 = clamp(Math.min(a.z, b.z)), z1 = clamp(Math.max(a.z, b.z));
  return x1 > x0 && z1 > z0 ? { x0, z0, x1, z1 } : null;
}

/** How high a monster area drawn in a map that has none is: what 11,828 of the 14,197 monster areas of the Episode 6
 *  client's server maps and 12,998 of the 15,794 of Episode 8's hold between their two heights (counted by the real
 *  test in client_map_real_tests.rs). The game client reads the two heights and does not use them (FORMAT_SPEC.md). */
const AREA_HIGH = 2;

/** Heights are told apart to this part of a step: the file's are differences of two short numbers, so those of areas
 *  made alike differ in their last places (2, 1.9999905, 2.0000038 in the real maps). */
const HEIGHT_PARTS = 1000;

/** How high most of the map's monster areas are, which a new one is too: the file's own, else [`AREA_HIGH`]. */
export function usualHeight(view: ServerMapView): number {
  const seen = new Map<number, number>();
  for (const { box } of view.areas) {
    const high = Math.round(Math.abs((box.y1 ?? 0) - (box.y0 ?? 0)) * HEIGHT_PARTS) / HEIGHT_PARTS;
    seen.set(high, (seen.get(high) ?? 0) + 1);
  }
  let most = AREA_HIGH, times = 0;
  for (const [high, n] of seen) if (n > times) [most, times] = [high, n];
  return most;
}

/** A new monster or respawn area over `box`, after the last: a copy of row `like` (its monsters or faction), or for a
 *  monster area an empty one. Its foot is the floor's height at its middle; it is as high as the row it copies, an
 *  empty one as most of the map's are. Refused in words when it cannot be made. */
export function newArea(view: ServerMapView, list: "monster_areas" | "respawn_areas", box: { x0: number; z0: number; x1: number; z1: number }, like: number | null, map: Floor): RowsEdit | string {
  if (!view.editable.includes(list)) return "Areas cannot be added to this map here";
  if (list === "respawn_areas" && like === null) return "A respawn area is made as a copy of one: this map has none to copy. Add one in the table first";
  const inside = list === "respawn_areas" ? ["boxes", 0] : [];
  const was = like === null ? null : stored(view, { list, row: like });
  const floor = map.floor((box.x0 + box.x1) / 2, (box.z0 + box.z1) / 2, Infinity) ?? was?.now.y0 ?? 0;
  const high = was ? Math.abs((was.now.y1 ?? 0) - (was.now.y0 ?? 0)) : list === "monster_areas" ? usualHeight(view) : 0;
  const values: Record<string, number> = { ...box, y0: Math.fround(floor), y1: Math.fround(floor + high) };
  const edits = Object.entries(values).map(([key, v]) => ({ path: [...inside, key], text: String(Math.fround(v)) }));
  return { kind: "add", list: [list], duplicate: like, edits };
}

/** A point after the last of NPC `row`'s way, two steps on from it. Refused in words when it has none. */
export function pointAdded(view: ServerMapView, row: number, size: number): RowsEdit | string {
  const path = view.npcs[row]?.path ?? [];
  const lastX = path.at(-1)?.[0];
  if (lastX === null || lastX === undefined) return "This NPC has no point to go on from";
  const x = Math.min(size, Math.max(0, Math.round(lastX) + 2));
  return { kind: "add", list: ["npcs", row, "points"], duplicate: path.length - 1, edits: [{ path: ["x"], text: String(Math.fround(x)) }] };
}

/** Point `point` of NPC `row`'s way taken out. The first is where the NPC stands, paired with the client's: it stays. */
export function pointRemoved(view: ServerMapView, row: number, point: number): RowsEdit | string {
  const n = view.npcs[row]?.path.length ?? 0;
  if (point <= 0) return "The first point is where the NPC stands, which the client's map has too: it stays. Choose a later point";
  if (point >= n) return "This NPC has no such point";
  return { kind: "remove", list: ["npcs", row, "points"], rows: [point] };
}
