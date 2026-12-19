// A copy of another map pasted on this one, with its middle at a spot on the ground: every row checked against this map
// (crossMap.ts), what is refused said and the rest pasted once the user agrees, as one undo step of both halves.

import { errorMessage, type ServerMapView } from "../../../lib/api";
import type { MapDraft } from "../../../lib/legacy/mapEditApi";
import type { WorldDoc } from "../../world/mapModel";
import { clientCounts } from "../stamps/clientValues";
import { clientEdits, landed, landedServer, serverParts, unpairedStamp, type Floor, type Spot } from "../stamps/stampRows";
import { checked, plain, texturesUnchecked, uncheckedQuestion, type CrossBody, type There } from "./crossMap";
import { thereOf } from "./crossRead";
import type { Picked } from "./picked";
import { countOf, type RowsEdit, type Seen } from "./serverRows";

const KINDS = ["monster_areas", "npcs", "portals", "respawn_areas", "ladders", "named_areas"] as const;

export interface Here {
  tableId: number;
  /** This map's client, for its files, maps and effect sequences. */
  archiveId: number | null;
  entry: number | null;
  floor: Floor;
  /** The map as it is now: read again after each wait. */
  now: () => { view: ServerMapView | null; doc: WorldDoc | null; read: string };
  write: (parts: RowsEdit[], next: ((d: MapDraft) => MapDraft) | null, about: string, seen?: Seen) => Promise<boolean>;
  say: (words: string) => void;
  announce: (words: string) => void;
  confirm: (words: string) => boolean;
}

/** `copied` (relative to its middle) pasted with its middle at `at`; the picks of what was added, or null. */
export async function pasteAcross(copied: Promise<{ body: CrossBody; left: string[] }>, at: Spot, seen: Seen, h: Here): Promise<Picked[] | null> {
  const first = h.now();
  if (!first.view) return null;
  let body: CrossBody, left: string[], unknown: string[], refused: string[], keep: CrossBody, there: There;
  try {
    ({ body, left } = await copied);
    body = {
      server: body.server.map((r) => ({ ...landedServer(r, at, 0, h.floor, Math.random), group: r.group })),
      client: body.client.map((r) => ({ ...r, values: landed(r.values, at, 0, h.floor) })),
    };
    ({ there, unknown } = await thereOf(h.tableId, first.view, h.archiveId, h.entry, body));
    ({ keep, refused } = checked(body, there));
  } catch (e) {
    return (h.say(`Nothing was pasted: ${errorMessage(e)}`), null);
  }
  const notes = [...left.map((w) => `Not copied: ${w}`), ...refused];
  const rows = keep.server.length + keep.client.length;
  if (!rows) return (h.say(`Nothing was pasted: ${notes.join("; ") || "nothing copied can go on this map"}`), null);
  if (notes.length && !h.confirm(`These are not pasted:\n\n- ${notes.join("\n- ")}\n\nPaste the other ${rows} row${rows === 1 ? "" : "s"}?`)) return (h.say("Nothing was pasted."), null);
  // Never pasted unchecked without the user's word.
  const ask = uncheckedQuestion(texturesUnchecked(keep, there));
  if (ask && !h.confirm(ask)) return (h.say("Nothing was pasted."), null);
  const { view, doc, read } = h.now();
  if (!view) return null;
  const kept = plain(keep);
  const why = unpairedStamp(kept, { portals: view.portals.length, ladders: view.ladders.length }, doc && { portals: doc.portals.length, objects: doc.objects.length });
  if (why) return (h.say(why), null);
  const counts = Object.fromEntries(KINDS.map((k) => [k, countOf(view, k)])) as Record<(typeof KINDS)[number], number>;
  const parts = serverParts(kept.server, counts, view.editable);
  if (typeof parts === "string") return (h.say(parts), null);
  const c = kept.client.length && doc ? clientEdits(kept.client, clientCounts(doc), read) : null;
  if (!(await h.write(parts.parts, c?.next ?? null, `${rows} row${rows === 1 ? "" : "s"} pasted from another map`, seen))) return null;
  if (unknown.length) h.announce(`Not checked, as this map cannot say: ${unknown.join(", ")}`);
  return [...parts.placed.map((p) => ({ half: "server" as const, ...p })), ...(c?.placed ?? []).map((p) => ({ half: "client" as const, ...p }))];
}
