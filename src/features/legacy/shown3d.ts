// What the old-client map's 3D view marks, and what a click on the game's picture selects there, as pure rules. Thousands
// of dots, zone boxes and sound rings would bury the game's picture, so it has none at first. Studio draws the placed
// models themselves (clientDraw.ts), so their dots are off at first too, as are the rings and boxes. A map has few portals,
// and they are where players cross maps: their boxes stay.

import type { GameViewHit } from "../../lib/api.ts";
import type { MapDraft } from "../../lib/legacy/mapEditApi.ts";
import { gameEdits, NO_ROW } from "../gameview/gameView.ts";
import { AREA_LAYERS, type LayerDef, type MapSel, type WorldDoc } from "../world/mapModel.ts";
import { OTHER_READING, TAKEN_OUT } from "./move3d.ts";

/** Which of `layers` picture `on` marks: those switched by hand (`kept`), else the first ones. Every layer is said, so
 *  none falls back to the 2D map's default. */
export const shownIn = (on: "studio" | "game", layers: readonly LayerDef[], kept: Readonly<Record<string, boolean>>): Record<string, boolean> =>
  Object.fromEntries(layers.map((l) => [l.id, kept[l.id] ?? (on === "studio" && l.defaultVisible && l.id !== "sounds" && !l.id.startsWith("pl:") && (l.id === "portals" || !AREA_LAYERS.has(l.id)))]));

/** The lists a hit numbers as the file does: 0 building, 1 shape, 2 tree, 3 grass. */
const FILE_LISTS = 4;
/** The card's words when the game's picture may be older than the tab's edits. */
export const BEHIND = "Not selected: the game's picture does not show your last edits yet. Wait for it, or switch marks on to select one.";

/** The placement a click on the game's picture selects; words when it would be one but its row cannot be trusted; null for
 *  anything else.
 *
 *  A hit's `list` and `row` are the file's own: the world draw gives a placement of the
 *  file's lists 0 to 3 that list's number and its row counted over every row of it,
 *  and the studio reads the same lists in the same order, no row left out (legacy/world.rs `read_wld`). Lists 4 to 6 are never hit, and a hit's list 4 is an Entity\Object part, not the file's list 4.
 *
 *  `drawn`: the edits that picture was sent (JSON), null when not known. The page's rows are the file's as read, which the
 *  same edits leave in place: a set, a rename and heights move no row and an added place goes last (world_write.rs
 *  `add_place`); only a file taken out does. */
export function placedBy(hit: GameViewHit, s: { drawn: string | null; draft: MapDraft; read: string; doc: WorldDoc }): MapSel | string | null {
  if (hit.list >= FILE_LISTS || hit.row === NO_ROW) return null;
  const { ops, base } = s.draft;
  if (ops.length && base && base !== s.read) return OTHER_READING;
  if (ops.some((o) => o.op === "delete")) return TAKEN_OUT;
  if (s.drawn !== JSON.stringify(gameEdits(s.draft, s.read))) return BEHIND;
  return hit.row < (s.doc.placements[hit.list]?.rows.length ?? 0) ? { layer: `pl:${hit.list}`, row: hit.row } : null;
}
