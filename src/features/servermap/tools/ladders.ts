// A ladder's two halves: the server map's ladder and the client's `objects` row of the same place in their lists, at the
// same point (measured on two clients' maps: each of the 98 ladders that lie on a client object lies on the object of
// its own row). A ladder placed from the library adds both rows, a move of many moves both, and a delete takes both
// (picked.ts `withHalves`). Pure.

import type { ServerMapView } from "../../../lib/api.ts";
import type { MapOp } from "../../../lib/legacy/mapEditApi.ts";
import type { WorldDoc } from "../../world/mapModel.ts";
import { moved, stored, type Floor } from "../shapes.ts";
import type { Picked } from "./picked.ts";
import type { RowsEdit } from "./serverRows.ts";

const f = (v: number) => String(Math.fround(v));

/** Why a new ladder of the client's map gets no server row: the lists are not in pairs; null when it gets one. */
export function ladderUnpaired(view: Pick<ServerMapView, "ladders" | "editable">, doc: Pick<WorldDoc, "objects">): string | null {
  if (!view.editable.includes("ladders")) return "the server map's ladders cannot be added to here";
  if (view.ladders.length !== doc.objects.length)
    return `the server's map has ${view.ladders.length} ladders and the client's ${doc.objects.length} objects, and a ladder pairs with the object of its row`;
  return null;
}

/** The server's new ladder at the point of a client object placed by `op` (its `place`, nine numbers). */
export function ladderAdded(op: MapOp): RowsEdit | null {
  if (op.op !== "add" || op.list !== "objects") return null;
  const [x, y, z] = op.place ?? [];
  if (![x, y, z].every((v) => typeof v === "number" && Number.isFinite(v))) return null;
  return { kind: "add", list: ["ladders"], duplicate: null, edits: [["x", x!], ["y", y!], ["z", z!]].map(([k, v]) => ({ path: [k as string], text: f(v as number) })) };
}

/** `picks` with the other half of each ladder: server ladder `r` and the client's object `r`. */
export function ladderHalves(picks: readonly Picked[], view: Pick<ServerMapView, "ladders">, doc: Pick<WorldDoc, "objects"> | null): Picked[] {
  const out = [...picks];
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
export function objectsMoved(view: ServerMapView, doc: Pick<WorldDoc, "objects">, rows: readonly number[], dx: number, dz: number, map: Floor): MapOp[] {
  return rows.flatMap((row) => {
    const o = doc.objects[row]?.placement.position, was = stored(view, { list: "ladders", row }), change = moved(view, { list: "ladders", row }, dx, dz, map);
    if (!o || !was || !change) return [];
    const now = { ...was.now, ...Object.fromEntries(change.edits.map((e) => [String(e.path.at(-1)), Number(e.text)])) };
    const by = (k: "x" | "y" | "z") => (now[k] ?? 0) - (was.now[k] ?? 0);
    return [{ op: "set" as const, list: "objects", row, column: "x", value: f(o.x + by("x")), also: [{ column: "y", value: f(o.y + by("y")) }, { column: "z", value: f(o.z + by("z")) }] }];
  });
}
