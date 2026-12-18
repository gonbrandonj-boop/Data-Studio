// The reading of a paste from another map: what was copied, read whole as a stamp keeps it (the rules: crossMap.ts),
// and what the map it goes to has, for the checks.

import type { ServerMapView } from "../../../lib/api";
import { libraryApi } from "../../../lib/legacy/libraryApi";
import { mapsApi } from "../../../lib/legacy/mapsApi";
import type { WorldDoc } from "../../world/mapModel";
import { pairsOf } from "../halves";
import { KINDS } from "../library/library";
import { kindFiles } from "../library/kindFiles";
import { clientRow, notStamped } from "../stamps/clientValues";
import { serverRows } from "../stamps/stampRead";
import { relative, type Floor, type Spot } from "../stamps/stampRows";
import { groupOf, idsOf, type CrossBody, type There } from "./crossMap";
import type { Picked } from "./picked";
import { keysNamed } from "./rowsApi";

/** `picks` (with their other halves) of map `tableId`, relative to `at`; and the words of what a body does not keep. */
export async function bodyOf(tableId: number, view: ServerMapView, doc: WorldDoc | null, picks: readonly Picked[], at: Spot, floor: Floor | null): Promise<{ body: CrossBody; left: string[] }> {
  const npcs = doc ? pairsOf(view, doc) : [];
  const server = picks.flatMap((p) => (p.half === "server" ? [p] : []));
  const read = await serverRows(tableId, server.map((p) => ({ list: p.list, row: p.row })));
  const left = new Set<string>();
  const body: CrossBody = {
    server: read.flatMap((r, i) => (r ? [{ ...r, fields: relative(r.fields, at, floor), nested: r.nested && { key: r.nested.key, rows: r.nested.rows.map((n) => relative(n, at, floor)) }, group: groupOf(server[i]!, npcs) }] : [])),
    client: picks.flatMap((p) => {
      if (p.half !== "client") return [];
      const not = notStamped(p.layer);
      if (not) return (left.add(not), []);
      const r = doc && clientRow(doc, p.layer, p.row);
      return r ? [{ ...r, values: relative(r.values, at, floor), group: groupOf(p, npcs) }] : [];
    }),
  };
  return { body, left: [...left] };
}

const lower = (files: { name: string }[] | null) => files && new Set(files.map((f) => f.name.toLowerCase()));

/** What map `tableId` (its client `archiveId`, its `.wld` `entry`) has of what `body` names. A part that cannot be
 *  read is null, not checked, and said in `unknown`. */
export async function thereOf(tableId: number, view: ServerMapView, archiveId: number | null, entry: number | null, body: CrossBody): Promise<{ there: There; unknown: string[] }> {
  const unknown: string[] = [];
  const quiet = async <T,>(what: string, p: Promise<T> | null): Promise<T | null> => {
    if (!p) return (unknown.push(what), null);
    try {
      return await p;
    } catch {
      return (unknown.push(what), null);
    }
  };
  const ids = idsOf(body);
  const lists = [...new Set(body.client.flatMap((r) => (r.layer === "place" ? [`place${r.list}`] : r.layer === "objects" || r.layer === "sounds" ? [r.layer] : [])))];
  const named = async (target: "monster" | "npc", keys: number[]) => {
    if (!keys.length) return null;
    const known = await quiet(`the ${target}s`, keysNamed(tableId, target, keys));
    if (!known) return (unknown.includes(`the ${target}s`) || unknown.push(`the ${target}s`), null);
    return new Set(keys.filter((_, i) => known[i]));
  };
  const hasPortals = body.server.some((r) => r.list === "portals") || body.client.some((r) => r.layer === "portals");
  const [maps, monsters, npcs, sequences, ...files] = await Promise.all([
    hasPortals ? quiet("the maps portals lead to", archiveId === null ? null : mapsApi.list(archiveId)) : null,
    named("monster", ids.monsters),
    named("npc", ids.npcs),
    body.client.some((r) => r.layer === "effects") ? quiet("the effect sequences", archiveId === null || entry === null ? null : libraryApi.sequences(archiveId, entry)) : null,
    ...lists.map((list) => {
      const kind = KINDS.find((k) => k.list === list);
      return quiet(`the client's ${kind?.label.toLowerCase() ?? list}`, archiveId === null || !kind ? null : kindFiles(archiveId, kind));
    }),
  ]);
  const there: There = {
    size: view.size,
    maps: maps && new Set(maps.map((m) => m.number)),
    monsters,
    npcs,
    files: Object.fromEntries(lists.map((list, i) => [list, lower(files[i] ?? null)])),
    sequences: sequences && !sequences.problem ? sequences.names.length : null,
  };
  return { there, unknown };
}
