// Alt held when a move drag starts ("duplicate and move"): the thing stays where it is and a copy of it goes where the
// drag ends, as one undo step. The rules, pure: which grip copies, the drag's step, the client's edit and why none is
// made. A server map's 3D page copies through its tool row (useMapTools `copyAll`: Duplicate's own write, both halves
// or neither); `copyLinks` is the way to it for a client place dragged by its own handles (useMove3D).

import { NO_DRAFT, type MapDraft } from "../../../lib/legacy/mapEditApi.ts";
import type { MapSel, WorldDoc } from "../../world/mapModel.ts";
import { checkDraft, moveBy, withBoxes, type Change, type Place } from "../../legacy/move3d.ts";
import { copiedMany, type By } from "./clientRows.ts";
import type { Picked } from "./picked.ts";

/** What the tool row's copy made: `server`, rows of the server's map (with their client halves), of which the copy is
 *  chosen; `client`, rows of the client's map only; false: refused and said, or nothing to do. */
export type Copied = "server" | "client" | false;

/** The tool row's copy of a server map's 3D page while it is shown, by its table: `all` copied by (dx, dz). */
export const copyLinks = new Map<number, (dx: number, dz: number, all: Picked[]) => Promise<Copied>>();

/** Whether Alt at a press on a server shape's grip (shapes.ts `gripOf`) copies it: where the drag moves it whole, not at
 *  a corner block (a resize) or a later point of a guard's way. */
export const movesWhole = (grip: { corner: number | null; point?: number } | null): boolean => !!grip && grip.corner === null && grip.point === undefined;

/** The client rows that are one thing with a row of the server's map (picked.ts `withHalves`): never copied alone there. */
export const pairs = (layer: string): boolean => layer === "npcs" || layer === "portals" || layer === "objects";

export const NEEDS_3D = "an NPC, portal or ladder of a server map is copied with its server half: hold Alt and drag it in the map's 3D view.";

/** The step a drag's `change` takes a place at `was` by, as a move ends it (Ctrl: on whole steps). */
export function copyStep(was: Place, change: Change): By {
  const to = moveBy(was, { ...change, turn: 0 }).position;
  return { x: to.x - was.position.x, y: to.y - was.position.y, z: to.z - was.position.z };
}

/** The tab's edit list after a copy of row `sel` by `by`, after the last of its list, made when its turn comes
 *  (`editInTurn`'s `next`) from the row as the list leaves it: one step, and the row itself is not written. Refused in
 *  words, the list kept, when the client keeps the count of its list or the list lets no row change (`checkDraft`). */
export function placeCopied(file: WorldDoc, read: string, sel: MapSel, by: By) {
  return (d: MapDraft): MapDraft => {
    checkDraft(d, read);
    return copiedMany(file, read, withBoxes(file, d.ops), [sel], by)(d);
  };
}

/** Why an Alt-drag makes no copy of row `sel` of `doc` (the file with the tab's edits); null when it makes one.
 *  `alone`: the row is one thing with a server map's row and that map's tool row is not there to copy both halves. */
export function copyWhy(doc: WorldDoc, read: string, sel: MapSel, alone: boolean): string | null {
  if (alone) return NEEDS_3D;
  try {
    copiedMany(doc, read, doc, [sel], { x: 0, y: 0, z: 0 })(NO_DRAFT);
    return null;
  } catch (e) {
    return e instanceof Error ? e.message : String(e);
  }
}

/** The row a copy of a row of `layer` is in `doc` once it is made: the last of its list. */
export function copyRow(doc: WorldDoc, layer: string): number {
  const rows = layer.startsWith("pl:") ? doc.placements[Number(layer.slice(3))]?.rows : layer === "objects" ? doc.objects : layer === "npcs" ? doc.npcs : doc.portals;
  return (rows?.length ?? 0) - 1;
}
