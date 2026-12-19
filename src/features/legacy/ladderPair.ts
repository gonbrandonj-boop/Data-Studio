// A ladder's client object moved on the map tab's Client map view, with its server ladder: the object of row r and the
// server map's ladder r are one ladder (servermap/tools/ladders.ts). The client's half is made first, the server's after
// it, and the client's is taken back exactly when the server refuses; the gesture goes into the map's gesture log, so one
// Undo (here, or on the map's 3D page) takes both. While the lists do not pair, or the server's ladders cannot be edited,
// the object moves alone and that is said. Undo and Redo of a gesture of both halves: `undoBoth`, `redoBoth`.

import { api, errorMessage, type ServerMapView } from "../../lib/api";
import { NO_DRAFT, type MapDraft, type MapOp } from "../../lib/legacy/mapEditApi";
import { useApp } from "../../stores/app";
import { isClientHalf } from "../../lib/drafts";
import type { V3, WorldDoc } from "../world/mapModel";
import { ladderAloneWhy, ladderFollows } from "../servermap/tools/ladders";
import { editRows } from "../servermap/tools/rowsApi";
import type { RowsEdit } from "../servermap/tools/serverRows";
import { logOf, next as nextGesture, recorded, stepped, withGesture, withoutGesture } from "../servermap/tools/gestureLog";
import { withMoves } from "./move3d";

/** Where object `row` is once the client's edits `ops` are made on `file`. */
const objectAt = (file: WorldDoc, ops: readonly MapOp[], row: number): V3 | null => withMoves(file, ops).objects[row]?.placement.position ?? null;

export interface Halves {
  tableId: number;
  file: WorldDoc;
  /** The tab's list as it is now. */
  draft: () => MapDraft;
  /** The client's edit, in turn; whether it was made (a refusal is said with `about`). */
  edit: (next: (d: MapDraft) => MapDraft, about: string) => Promise<boolean>;
  say: (words: string) => void;
}

/** What a step of both halves needs of a view: its table, the tab's list, and its way to edit it. */
export type Pair = Pick<Halves, "tableId" | "draft" | "edit" | "say">;

/** The server map's table whose other half the client map tab `tabKey` is; null for a tab of its own. */
export function pairTableOf(tabKey: string | null): number | null {
  const id = tabKey && isClientHalf(tabKey) ? Number(tabKey.slice(tabKey.indexOf(":") + 1)) : NaN;
  return Number.isInteger(id) ? id : null;
}

const revisionOf = (tableId: number) => useApp.getState().tables[tableId]?.state.revision;
/** The paired table's revision, read so that a view is drawn again after a step of both halves. */
export const useRevision = (tableId: number | null) => useApp((s) => (tableId === null ? undefined : s.tables[tableId]?.state.revision));

/** Object `row` moved by `next` (the client's edit), with server ladder `row` by the same step, as one gesture of both. */
export async function moveWithLadder(h: Halves, row: number, next: (d: MapDraft) => MapDraft): Promise<boolean> {
  let view: ServerMapView;
  try {
    view = await api.serverMapView(h.tableId);
  } catch (e) {
    h.say(`Ladder ${row} moves on the client's map only: the server map could not be read (${errorMessage(e)})`);
    return h.edit(next, "The move was not kept: ");
  }
  const alone = ladderAloneWhy(view, withMoves(h.file, h.draft().ops), row);
  if (alone) {
    const ok = await h.edit(next, "The move was not kept: ");
    if (ok) h.say(`Ladder ${row} moved on the client's map only: ${alone}`);
    return ok;
  }
  const seen = revisionOf(h.tableId);
  let half: { from: number; ops: MapOp[]; part: RowsEdit | null; redo?: MapOp[][] } | null = null;
  const mine = (d: MapDraft) => {
    const out = next(d), ops = out.ops.slice(d.ops.length), was = objectAt(h.file, d.ops, row), now = objectAt(h.file, out.ops, row);
    half = { from: d.ops.length, ops, part: was && now ? ladderFollows(view, row, was, now) : null, redo: d.undone };
    return out;
  };
  if (!(await h.edit(mine, "The move was not kept: "))) return false;
  const client = half as { from: number; ops: MapOp[]; part: RowsEdit | null; redo?: MapOp[][] } | null;
  if (!client?.part || !client.ops.length) return true; // a turn: the server's ladder has no facing
  try {
    const { state } = await editRows(h.tableId, [client.part], seen);
    useApp.getState().setTableState(h.tableId, state);
    recorded(logOf(h.tableId), { revision: state.revision, from: client.from, ops: client.ops, about: `Ladder ${row} moved, with its server ladder` });
    return true;
  } catch (e) {
    const back = await h.edit((d) => withoutGesture(d, client, client.redo), "The client's half could not be taken back: ");
    h.say(`${errorMessage(e)}. ${back ? "The server's half was refused, so the client's half was taken back: nothing changed" : "The server's half was refused and the client's half stays: Undo takes it back"}`);
    return false;
  }
}

/** Undo (or Redo) of the last gesture when it moved both halves (the map's gesture log): both step as one. false: the
 *  next step is the client's own. */
async function stepBoth(h: Pair, verb: "Undo" | "Redo"): Promise<boolean> {
  const log = logOf(h.tableId), g = nextGesture(log, verb, revisionOf(h.tableId), h.draft() ?? NO_DRAFT);
  if (!g) return false;
  const [there, back] = verb === "Undo" ? [withoutGesture, withGesture] : [withGesture, withoutGesture];
  if (!(await h.edit((d) => there(d, g), `${verb} of "${g.about}" was not done: `))) return true;
  try {
    const state = await (verb === "Undo" ? api.tableUndo : api.tableRedo)(h.tableId);
    // The log first: the views draw their Redo button again on the table's new revision (`useRevision`).
    stepped(log, verb, g, state.revision, h.draft()?.undone?.length ?? 0);
    useApp.getState().setTableState(h.tableId, state);
  } catch (e) {
    const put = await h.edit((d) => back(d, g), "The client's half could not be put back: ");
    h.say(`${errorMessage(e)}. ${put ? `${verb} of "${g.about}" was refused by the server map: neither half changed` : `${verb} of "${g.about}" stepped the client's half only`}`);
  }
  return true;
}
export const undoBoth = (h: Pair) => stepBoth(h, "Undo");
export const redoBoth = (h: Pair) => stepBoth(h, "Redo");
/** Whether the next Redo is one of both halves. */
export const redoesBoth = (h: Pair) => nextGesture(logOf(h.tableId), "Redo", revisionOf(h.tableId), h.draft() ?? NO_DRAFT) !== null;
