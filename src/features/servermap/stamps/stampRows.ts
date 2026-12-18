// A stamp's rows and how they are put down: rows of both halves kept relative to the middle of what was chosen, each
// height over the ground where it stood; put down on any map, every row goes after the last of its list, turned by
// quarter turns about the middle, each height over the ground where it lands. Pure: the reading is stampRead.ts and the
// writing the map's tools (useMapTools' parts and edits).

import type { MapDraft, MapOp } from "../../../lib/legacy/mapEditApi.ts";
import type { Kind } from "../shapes.ts";
import type { RowsEdit } from "../tools/serverRows.ts";
import { joinedFrom } from "../tools/clientRows.ts";

/** A row's values by their column, as the file's text. */
export type Rec = Record<string, string>;

/** A server row: its own values, and its points or monsters. `anyMonster`: the area gets one of its monsters, chosen
 *  at random each time it is put down, with all of its count. */
export interface ServerRow { list: Kind; fields: Rec; nested: { key: string; rows: Rec[] } | null; anyMonster?: boolean }

/** The client's lists a stamp adds rows to. `list`: a placement's list; `name`: the file a placement or object names,
 *  an effect's sequence, a sound's name. */
export type ClientLayer = "place" | "objects" | "effects" | "sounds" | "portals" | "npcs";
export interface ClientRow { layer: ClientLayer; list: number; name: string; values: Rec }

export interface Body { server: ServerRow[]; client: ClientRow[] }

/** Where a stamp is put down: its middle on the ground, turned by quarter turns (clockwise seen from above). */
export interface Spot { x: number; y: number; z: number }
export type Floor = (x: number, z: number, below: number) => number | null;

const X = ["x0", "x1", "x", "minX", "maxX"], Z = ["z0", "z1", "z", "minZ", "maxZ"], Y = ["y0", "y1", "y", "minY", "maxY"];
const POINTS: [string, string][] = [["x0", "z0"], ["x1", "z1"], ["x", "z"], ["minX", "minZ"], ["maxX", "maxZ"]];
const BOXES: [string, string][] = [["x0", "x1"], ["z0", "z1"], ["minX", "maxX"], ["minZ", "maxZ"]];
/** Directions: turned, never moved. */
const WAYS: [string, string][] = [["forwardX", "forwardZ"], ["upX", "upZ"]];
const QUARTER = Math.PI / 2;

const num = (s: string | undefined) => (s === undefined ? NaN : Number(s));
const text = (v: number) => String(Math.fround(v));

/** (x, z) turned by `turn` quarter turns, clockwise seen from above, as the map's Turn turns a place (move3d `turned`). */
export function turnedXZ(x: number, z: number, turn: number): [number, number] {
  const c = Math.round(Math.cos(turn * QUARTER)), s = Math.round(Math.sin(turn * QUARTER));
  return [x * c + z * s + 0, -x * s + z * c + 0]; // + 0: no -0
}

/** The middle of a row's place on the ground: of its corners or its point. null: it has none. */
export function anchorOf(r: Rec): { x: number; z: number } | null {
  const mid = (keys: string[]) => {
    const v = keys.map((k) => num(r[k])).filter(Number.isFinite);
    return v.length ? (Math.min(...v) + Math.max(...v)) / 2 : null;
  };
  const x = mid(X), z = mid(Z);
  return x === null || z === null ? null : { x, z };
}

/** `r` with its places taken by `step` and turned `turn` quarter turns (directions and an NPC's angle with them), its
 *  boxes kept low to high, and its heights raised by `lift` of its middle before and after. */
export function movedRec(r: Rec, step: (x: number, z: number) => [number, number], turn: number, lift: (before: { x: number; z: number }, after: { x: number; z: number }) => number): Rec {
  const out: Rec = { ...r }, before = anchorOf(r);
  for (const [kx, kz] of POINTS) {
    if (r[kx] === undefined || r[kz] === undefined) continue;
    const [x, z] = step(...turnedXZ(num(r[kx]), num(r[kz]), turn));
    out[kx] = text(x);
    out[kz] = text(z);
  }
  for (const [lo, hi] of BOXES) {
    if (out[lo] === undefined || out[hi] === undefined) continue;
    const a = num(out[lo]), b = num(out[hi]);
    out[lo] = text(Math.min(a, b));
    out[hi] = text(Math.max(a, b));
  }
  for (const [kx, kz] of WAYS) {
    if (r[kx] === undefined || r[kz] === undefined) continue;
    const [x, z] = turnedXZ(num(r[kx]), num(r[kz]), turn);
    out[kx] = text(x);
    out[kz] = text(z);
  }
  // The gizmo turns an NPC the same way (steps.ts `npcTurned`).
  if (r.angle !== undefined && turn) out.angle = text(Math.atan2(Math.sin(num(r.angle) - turn * QUARTER), Math.cos(num(r.angle) - turn * QUARTER)));
  const after = anchorOf(out);
  if (before && after) {
    const dy = lift(before, after);
    for (const k of Y) if (r[k] !== undefined) out[k] = text(num(r[k]) + dy);
  }
  return out;
}

/** The ground under (x, z), from above. */
const groundAt = (floor: Floor | null, at: { x: number; z: number }) => floor?.(at.x, at.z, Infinity) ?? null;

/** A row as a stamp keeps it: relative to `middle`, its heights over the ground under its own middle. */
export function relative(r: Rec, middle: Spot, floor: Floor | null): Rec {
  return movedRec(r, (x, z) => [x - middle.x, z - middle.z], 0, (b) => -(groundAt(floor, b) ?? middle.y));
}

/** A stamp's row put down at `at`, turned `turn` quarter turns, its heights over the ground where it lands. */
export function landed(r: Rec, at: Spot, turn: number, floor: Floor | null): Rec {
  return movedRec(r, (x, z) => [x + at.x, z + at.z], turn, (_, a) => groundAt(floor, a) ?? at.y);
}

/** A row of a copy put down at `at`, turned `turn`, as a stamp keeps it again: the way back of `landed`. */
export function unlanded(r: Rec, at: Spot, turn: number, floor: Floor | null): Rec {
  const back = movedRec(r, (x, z) => [x - at.x, z - at.z], 0, (b) => -(groundAt(floor, b) ?? at.y));
  return movedRec(back, (x, z) => [x, z], (4 - turn) % 4, () => 0);
}

/** The values of a server row, as the edits of a new one. */
const edits = (r: Rec) => Object.entries(r).map(([key, t]) => ({ path: [key], text: t }));

/** An area's monsters as one of them, chosen by `pick` (0 to 1), with all of their count. */
export function oneMonster(rows: readonly Rec[], pick: number): Rec[] {
  const ids = rows.map((r) => r.mob_id).filter((id): id is string => id !== undefined);
  if (!ids.length) return [...rows];
  const count = rows.reduce((n, r) => n + (Number(r.count) || 0), 0);
  return [{ ...rows[0], mob_id: ids[Math.min(ids.length - 1, Math.floor(pick * ids.length))]!, count: String(count) }];
}

/** A server row as it is put down: its own values and its points or monsters, landed. */
export function landedServer(r: ServerRow, at: Spot, turn: number, floor: Floor | null, pick: () => number): ServerRow {
  const nested = r.nested && { key: r.nested.key, rows: (r.anyMonster ? oneMonster(r.nested.rows, pick()) : r.nested.rows).map((n) => landed(n, at, turn, floor)) };
  return { list: r.list, fields: landed(r.fields, at, turn, floor), nested };
}

export interface Placed { list: Kind; row: number }

/** The parts that add `rows` (landed) after the last of their lists, as one undo step; and the row each gets.
 *  `counts`: how many rows each list has now. Refused in words when a list cannot be added to. */
export function serverParts(rows: readonly ServerRow[], counts: Record<Kind, number>, editable: readonly string[]): { parts: RowsEdit[]; placed: Placed[] } | string {
  const locked = rows.find((r) => !editable.includes(r.list));
  if (locked) return `Rows cannot be added to the ${locked.list.replace("_", " ")} of this map here`;
  const next = { ...counts }, parts: RowsEdit[] = [], placed: Placed[] = [];
  for (const r of rows) {
    const row = next[r.list]++;
    placed.push({ list: r.list, row });
    parts.push({ kind: "add", list: [r.list], duplicate: null, edits: edits(r.fields) });
    // A new row has no points or monsters of its own (studio-world stamps_tests.rs).
    for (const n of r.nested?.rows ?? []) parts.push({ kind: "add", list: [r.list, row, r.nested!.key], duplicate: null, edits: edits(n) });
  }
  return { parts, placed };
}

const NINE = ["x", "y", "z", "forwardX", "forwardY", "forwardZ", "upX", "upY", "upZ"];
const placeOf = (v: Rec) => NINE.map((k, i) => Math.fround(num(v[k]) || (i === 5 || i === 7 ? 1 : 0)));

/** The map's layer of a client row (MapSel's), and its list in the client's edits. */
export const layerOf = (r: Pick<ClientRow, "layer" | "list">) => (r.layer === "place" ? `pl:${r.list}` : r.layer);
const listOf = (r: Pick<ClientRow, "layer" | "list">) => (r.layer === "place" ? `place${r.list}` : r.layer);

/** The values a client row keeps besides its place, set after it is added. */
const SET_AFTER: Record<ClientLayer, string[] | "all"> = { place: [], objects: [], effects: [], sounds: ["radius"], portals: "all", npcs: "all" };

/** A `set` of `values` on a row, or null when there are none. */
export function setOp(list: string, row: number, values: Rec): MapOp | null {
  const [first, ...also] = Object.entries(values).map(([column, value]) => ({ column, value }));
  return first ? { op: "set", list, row, ...first, ...(also.length ? { also } : {}) } : null;
}

export interface ClientPlaced { layer: string; row: number }

/** The edits that add `rows` (landed) after the last of their lists, as one undo step, and the row each gets.
 *  `counts`: how many rows each list (by its layer) has now. */
export function clientEdits(rows: readonly ClientRow[], counts: Record<string, number>, read: string): { next: (d: MapDraft) => MapDraft; placed: ClientPlaced[] } {
  const next = { ...counts }, ops: MapOp[] = [], placed: ClientPlaced[] = [];
  for (const r of rows) {
    const layer = layerOf(r), list = listOf(r), row = next[layer] ?? 0;
    next[layer] = row + 1;
    placed.push({ layer, row });
    const after = SET_AFTER[r.layer];
    if (after === "all") ops.push({ op: "appendRow", list, like: null });
    else ops.push({ op: "add", list, name: r.name, like: null, place: placeOf(r.values) });
    const set = setOp(list, row, after === "all" ? r.values : Object.fromEntries(after.filter((k) => r.values[k] !== undefined).map((k) => [k, r.values[k]!])));
    if (set) ops.push(set);
  }
  return { next: (d) => (ops.length ? joinedFrom({ ...d, base: d.base ?? read, ops: [...d.ops, ...ops] }, d.ops.length) : d), placed };
}

/** Why a stamp's portals or ladders cannot be put down on this map, or null: each pairs with its other half by its row. */
export function unpairedStamp(body: Body, server: { portals: number; ladders: number }, client: { portals: number; objects: number } | null): string | null {
  const count = (half: "server" | "client", what: string) => (half === "server" ? body.server.filter((r) => r.list === what) : body.client.filter((r) => r.layer === what)).length;
  if (!client) return body.client.length ? "This map has no client's map open: the stamp's client rows have nowhere to go" : null;
  if (count("server", "portals") !== count("client", "portals")) return "The stamp's portals are not in pairs of both halves: a portal finds its other half by its row";
  if (count("server", "ladders") !== count("client", "objects")) return "The stamp's ladders and the client's objects are not in pairs: a ladder finds its other half by its row";
  if (count("server", "portals") && server.portals !== client.portals)
    return `The server's map has ${server.portals} portals and the client's ${client.portals}: a portal pairs by its row, so none is added until both have as many`;
  if (count("server", "ladders") && server.ladders !== client.objects)
    return `The server's map has ${server.ladders} ladders and the client's ${client.objects} objects: a ladder pairs by its row, so none is added until both have as many`;
  return null;
}
