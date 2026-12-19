// A portal's two halves: the server map's portal row and the client's world\<n>.wld portal box of the same row (the client
// sends the server its portal's row, halves.ts). A move of either half on the server map's 3D page or on the Client map
// view moves the other by the same step, as one undo step of both. They pair only while both lists have as many rows;
// else the half that was moved moves alone, said. Pure.

import type { ServerMapView } from "../../../lib/api.ts";
import type { MapDraft } from "../../../lib/legacy/mapEditApi.ts";
import { boxShift, throughBox } from "../../legacy/move3d.ts";
import type { V3, WorldDoc } from "../../world/mapModel.ts";
import { moved, stored, type Change, type Floor } from "../shapes.ts";
import type { Picked } from "./picked.ts";
import type { RowsEdit } from "./serverRows.ts";

/** Why the server's portals and the client's portal boxes do not pair by row: their counts differ; null when they pair. */
export function portalsOutOfPair(view: Pick<ServerMapView, "portals">, doc: Pick<WorldDoc, "portals">): string | null {
  return view.portals.length === doc.portals.length ? null : `the server's map has ${view.portals.length} portals and the client's ${doc.portals.length}, and a portal pairs with the client's portal of its row`;
}

/** Why server portal `row` does not move with its client box; null when it does. */
export function portalAloneWhy(view: Pick<ServerMapView, "portals" | "editable">, doc: Pick<WorldDoc, "portals">, row: number): string | null {
  if (!view.editable.includes("portals")) return "the server map's portals cannot be edited";
  return portalsOutOfPair(view, doc) ?? (view.portals[row] ? null : `the server's map has no portal ${row}`);
}

/** `picks` with the other half of each portal; none while the lists' counts differ. */
export function portalHalves(picks: readonly Picked[], view: Pick<ServerMapView, "portals">, doc: Pick<WorldDoc, "portals"> | null): Picked[] {
  const out = [...picks];
  if (!doc || portalsOutOfPair(view, doc)) return out;
  const has = (p: Picked) => out.some((q) => q.half === p.half && q.row === p.row && (q.half === "server" ? q.list === (p as { list: string }).list : q.layer === (p as { layer: string }).layer));
  for (const p of picks) {
    const other: Picked | null =
      p.half === "server" && p.list === "portals" && doc.portals[p.row] ? { half: "client", layer: "portals", row: p.row }
      : p.half === "client" && p.layer === "portals" && view.portals[p.row] ? { half: "server", list: "portals", row: p.row }
      : null;
    if (other && !has(other)) out.push(other);
  }
  return out;
}

/** Whether the pointer's `ray` (the page's, in game numbers) passes through the client's portal box `row`. */
export function portalHeld(doc: Pick<WorldDoc, "portals">, row: number, ray: { from: readonly number[]; way: readonly number[] }): boolean {
  const b = doc.portals[row], [fx, fy, fz] = ray.from, [wx, wy, wz] = ray.way;
  return !!b && throughBox({ from: { x: fx!, y: fy!, z: fz! }, way: { x: wx!, y: wy!, z: wz! } }, { minimum: b.minimum, maximum: b.maximum, angle: 0 }) !== null;
}

/** How far `change` takes server portal `row`, in x, y, z; null when it has no numbers or does not move. */
export function portalStep(view: ServerMapView, row: number, change: Change): V3 | null {
  const was = stored(view, { list: "portals", row });
  if (!was) return null;
  const now = { ...was.now, ...Object.fromEntries(change.edits.map((e) => [String(e.path.at(-1)), Number(e.text)])) };
  const by = { x: (now.x ?? 0) - (was.now.x ?? 0), y: (now.y ?? 0) - (was.now.y ?? 0), z: (now.z ?? 0) - (was.now.z ?? 0) };
  return Object.values(by).every(Number.isFinite) && Object.values(by).some((v) => v !== 0) ? by : null;
}

/** The client's portal boxes of `rows` moved as their server portals move by (dx, dz) whole steps on the floor, by each
 *  server half's own step; one edit each. A box whose server portal does not move stays. */
export function portalsMoved(view: ServerMapView, file: WorldDoc, read: string, rows: readonly number[], dx: number, dz: number, map: Floor) {
  return (d: MapDraft): MapDraft =>
    rows.reduce((next, row) => {
      const change = moved(view, { list: "portals", row }, dx, dz, map), by = change && portalStep(view, row, change);
      return by ? boxShift(file, read, row, by)(next) : next;
    }, d);
}

/** Server portal `row` moved by `by` (its client box's step): one set of x, y, z. null when it has no numbers, the
 *  server's portals are not edited here, or nothing changes. */
export function portalFollows(view: ServerMapView, row: number, by: V3): RowsEdit | null {
  const was = view.editable.includes("portals") ? stored(view, { list: "portals", row }) : null;
  if (!was) return null;
  const edits = (["x", "y", "z"] as const).flatMap((k) => {
    const from = was.now[k], to = from === undefined ? NaN : Math.fround(from + by[k]);
    return Number.isFinite(to) && to !== Math.fround(from!) ? [{ path: [k], text: String(to) }] : [];
  });
  return edits.length ? { kind: "set", row: ["portals", row], edits } : null;
}
