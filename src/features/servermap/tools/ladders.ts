// A ladder's two halves: the server map's ladder and the client's `objects` row of the same place in their lists, at the
// same point (measured on two clients' maps: each of the 98 ladders that lie on a client object lies on the object of
// its own row). A ladder placed from the library adds both rows, a move (of one or many) moves both, and a delete takes
// both (picked.ts `withHalves`). They pair only while both lists have as many rows. Pure.

import type { ServerMapView } from "../../../lib/api.ts";
import type { MapDraft, MapOp } from "../../../lib/legacy/mapEditApi.ts";
import { checkDraft } from "../../legacy/move3d.ts";
import { objectFileRow, type V3, type WorldDoc } from "../../world/mapModel.ts";
import { moved, stored, type Change, type Floor } from "../shapes.ts";
import type { Picked } from "./picked.ts";
import type { RowsEdit } from "./serverRows.ts";

const f = (v: number) => String(Math.fround(v));

/** Why the server's ladders and the client's objects do not pair by row: their counts differ; null when they pair. */
export function laddersOutOfPair(view: Pick<ServerMapView, "ladders">, doc: Pick<WorldDoc, "objects">): string | null {
  return view.ladders.length === doc.objects.length ? null : `the server's map has ${view.ladders.length} ladders and the client's ${doc.objects.length} objects, and a ladder pairs with the object of its row`;
}

/** Why a new ladder of the client's map gets no server row: the lists are not in pairs; null when it gets one. */
export function ladderUnpaired(view: Pick<ServerMapView, "ladders" | "editable">, doc: Pick<WorldDoc, "objects">): string | null {
  if (!view.editable.includes("ladders")) return "the server map's ladders cannot be added to here";
  return laddersOutOfPair(view, doc);
}

/** The server's new ladder at the point of a client object placed by `op` (its `place`, nine numbers). */
export function ladderAdded(op: MapOp): RowsEdit | null {
  if (op.op !== "add" || op.list !== "objects") return null;
  const [x, y, z] = op.place ?? [];
  if (![x, y, z].every((v) => typeof v === "number" && Number.isFinite(v))) return null;
  return { kind: "add", list: ["ladders"], duplicate: null, edits: [["x", x!], ["y", y!], ["z", z!]].map(([k, v]) => ({ path: [k as string], text: f(v as number) })) };
}

/** `picks` with the other half of each ladder: server ladder `r` and the client's object `r`; none while the lists'
 *  counts differ (`laddersOutOfPair`). */
export function ladderHalves(picks: readonly Picked[], view: Pick<ServerMapView, "ladders">, doc: Pick<WorldDoc, "objects"> | null): Picked[] {
  const out = [...picks];
  if (!doc || laddersOutOfPair(view, doc)) return out;
  const has = (p: Picked) => out.some((q) => q.half === p.half && q.row === p.row && (q.half === "server" ? q.list === (p as { list: string }).list : q.layer === (p as { layer: string }).layer));
  for (const p of picks) {
    const other: Picked | null =
      p.half === "server" && p.list === "ladders" && doc?.objects[p.row] ? { half: "client", layer: "objects", row: p.row }
      : p.half === "client" && p.layer === "objects" && view.ladders[p.row] ? { half: "server", list: "ladders", row: p.row }
      : null;
    if (other && !has(other)) out.push(other);
  }
  return out;
}

/** The client's objects of `rows` moved as their server ladders move by (dx, dz) whole steps on the floor: one `set` of
 *  x, y, z each. An object with no ladder of its row does not move. */
export function objectsMoved(view: ServerMapView, doc: Pick<WorldDoc, "objects" | "skippedObjects">, rows: readonly number[], dx: number, dz: number, map: Floor): MapOp[] {
  return rows.flatMap((row) => {
    const change = moved(view, { list: "ladders", row }, dx, dz, map), op = change && objectFollows(view, doc, row, change);
    return op ? [op] : [];
  });
}

/** The client's object `row` moved as `change` moves server ladder `row` (a drag, an arrow step or End on the server's
 *  half): one `set` of x, y, z by the ladder's own step, on the object's file row; null when either half is not there
 *  or nothing moves. */
export function objectFollows(view: ServerMapView, doc: Pick<WorldDoc, "objects" | "skippedObjects">, row: number, change: Change): MapOp | null {
  const o = doc.objects[row]?.placement.position, was = stored(view, { list: "ladders", row });
  if (!o || !was) return null;
  const now = { ...was.now, ...Object.fromEntries(change.edits.map((e) => [String(e.path.at(-1)), Number(e.text)])) };
  const by = (k: "x" | "y" | "z") => (now[k] ?? 0) - (was.now[k] ?? 0);
  if (!(["x", "y", "z"] as const).every((k) => Number.isFinite(by(k))) || (["x", "y", "z"] as const).every((k) => by(k) === 0)) return null;
  return { op: "set" as const, list: "objects", row: objectFileRow(doc, row), column: "x", value: f(o.x + by("x")), also: [{ column: "y", value: f(o.y + by("y")) }, { column: "z", value: f(o.z + by("z")) }] };
}

/** The client's objects of `rows` moved by (dx, dz) whole steps on their own (their ladders do not pair), their height
 *  kept over the floor where there is one. */
export function objectsShifted(doc: Pick<WorldDoc, "objects" | "skippedObjects">, rows: readonly number[], dx: number, dz: number, map: Floor): MapOp[] {
  return rows.flatMap((row) => {
    const o = doc.objects[row]?.placement.position;
    if (!o || (!dx && !dz)) return [];
    const was = map.floor(o.x, o.z, o.y + 1), now = map.floor(o.x + dx, o.z + dz, Infinity);
    const y = was !== null && now !== null ? o.y + (now - was) : o.y;
    return [{ op: "set" as const, list: "objects", row: objectFileRow(doc, row), column: "x", value: f(o.x + dx), also: [{ column: "y", value: f(y) }, { column: "z", value: f(o.z + dz) }] }];
  });
}

/** `d` with the ladders' client objects' edits `ops` after its own, on the file read as `read`. Refused in words (move3d
 *  `checkDraft`) when the tab's edits take a file out or began on another reading: the object rows may then be other
 *  rows, and the gesture is refused before its server half is written. */
export const withObjects = (read: string, ops: readonly MapOp[]) => (d: MapDraft): MapDraft => {
  checkDraft(d, read);
  return { ...d, base: d.base ?? read, ops: [...d.ops, ...ops] };
};

// The Client map view's side (legacy/ladderPair.ts): a ladder's object moved there takes its server ladder with it.
/** The server's edit that moves ladder `row` as its object moved from `was` to `now`; null when it does not move. */
export function ladderFollows(view: Pick<ServerMapView, "ladders">, row: number, was: V3, now: V3): RowsEdit | null {
  const l = view.ladders[row];
  if (!l) return null;
  const by = { x: now.x - was.x, y: now.y - was.y, z: now.z - was.z };
  if (![by.x, by.y, by.z].every(Number.isFinite) || (!by.x && !by.y && !by.z)) return null;
  const axes = (["x", "y", "z"] as const).filter((k) => by[k]);
  if (axes.some((k) => l[k] === null)) return null; // a value that is no number is not moved
  return { kind: "set", row: ["ladders", row], edits: axes.map((k) => ({ path: [k], text: f(l[k]! + by[k]) })) };
}

/** Why ladder `row`'s server half does not move with its object; null when it does. */
export function ladderAloneWhy(view: Pick<ServerMapView, "ladders" | "editable">, doc: Pick<WorldDoc, "objects">, row: number): string | null {
  if (!view.editable.includes("ladders")) return "the server map's ladders cannot be edited";
  return laddersOutOfPair(view, doc) ?? (view.ladders[row] ? null : `the server's map has no ladder ${row}`);
}
