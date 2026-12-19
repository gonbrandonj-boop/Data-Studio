// A portal box moved on the map tab's Client map view, with its server portal: the client's portal of row r and the
// server map's portal r are one portal (servermap/tools/portals.ts). As a ladder's object (ladderPair.ts): the client's
// half first, the server's by the box's own step after it, the client's taken back exactly when the server refuses, and
// the gesture in the map's gesture log so that one Undo (`undoBoth`, or the 3D page's) takes both. While the lists do not
// pair, or the server's portals cannot be edited, the box moves alone and that is said.

import { api, errorMessage, type ServerMapView } from "../../lib/api";
import type { MapDraft, MapOp } from "../../lib/legacy/mapEditApi";
import { useApp } from "../../stores/app";
import type { V3, WorldDoc } from "../world/mapModel";
import { portalAloneWhy, portalFollows } from "../servermap/tools/portals";
import { editRows } from "../servermap/tools/rowsApi";
import type { RowsEdit } from "../servermap/tools/serverRows";
import { logOf, recorded, withoutGesture } from "../servermap/tools/gestureLog";
import type { Halves } from "./ladderPair";
import { boxPlace, withBoxes } from "./move3d";

/** Where portal box `row` stands once the client's edits `ops` are made on `file`. */
const boxAt = (file: WorldDoc, ops: readonly MapOp[], row: number): V3 | null => boxPlace(withBoxes(file, ops), { layer: "portals", row })?.position ?? null;

/** Portal box `row` moved by `next` (the client's edit), with server portal `row` by the same step, as one gesture of both. */
export async function moveWithPortal(h: Halves, row: number, next: (d: MapDraft) => MapDraft): Promise<boolean> {
  let view: ServerMapView;
  try {
    view = await api.serverMapView(h.tableId);
  } catch (e) {
    h.say(`Portal ${row} moves on the client's map only: the server map could not be read (${errorMessage(e)})`);
    return h.edit(next, "The move was not kept: ");
  }
  const alone = portalAloneWhy(view, withBoxes(h.file, h.draft().ops), row);
  if (alone) {
    const ok = await h.edit(next, "The move was not kept: ");
    if (ok) h.say(`Portal ${row} moved on the client's map only: ${alone}`);
    return ok;
  }
  const seen = useApp.getState().tables[h.tableId]?.state.revision;
  let half: { from: number; ops: MapOp[]; part: RowsEdit | null; redo?: MapOp[][] } | null = null;
  const mine = (d: MapDraft) => {
    const out = next(d), was = boxAt(h.file, d.ops, row), now = boxAt(h.file, out.ops, row);
    half = { from: d.ops.length, ops: out.ops.slice(d.ops.length), part: was && now ? portalFollows(view, row, { x: now.x - was.x, y: now.y - was.y, z: now.z - was.z }) : null, redo: d.undone };
    return out;
  };
  if (!(await h.edit(mine, "The move was not kept: "))) return false;
  const client = half as { from: number; ops: MapOp[]; part: RowsEdit | null; redo?: MapOp[][] } | null;
  if (!client?.part || !client.ops.length) return true;
  try {
    const { state } = await editRows(h.tableId, [client.part], seen);
    useApp.getState().setTableState(h.tableId, state);
    recorded(logOf(h.tableId), { revision: state.revision, from: client.from, ops: client.ops, about: `Portal ${row} moved, with its server portal` });
    return true;
  } catch (e) {
    const back = await h.edit((d) => withoutGesture(d, client, client.redo), "The client's half could not be taken back: ");
    h.say(`${errorMessage(e)}. ${back ? "The server's half was refused, so the client's half was taken back: nothing changed" : "The server's half was refused and the client's half stays: Undo takes it back"}`);
    return false;
  }
}
