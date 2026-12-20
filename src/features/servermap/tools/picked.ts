// What is selected on a server map's 3D page when it is more than one thing: rows of either half, each by its list
// and row. Where each stands, whether it lies in a box drawn on the screen, and "all like this". Pure.

import type { LayerDef, MapSel, WorldDoc } from "../../world/mapModel.ts";
import { objectBox, objectPoint } from "../../world/mapModel.ts";
import type { ServerMapView } from "../../../lib/api.ts";
import type { ServerNpc } from "../../../lib/legacy/mapEditApi.ts";
import type { Kind, Layer } from "../shapes.ts";
import { pairsOf, serverNpc } from "../halves.ts";
import { laddersOutOfPair } from "./ladders.ts";

export type Picked = { half: "server"; list: Kind; row: number } | { half: "client"; layer: string; row: number };

export const serverPick = (list: Kind, row: number): Picked => ({ half: "server", list, row });
export const clientPick = (s: MapSel): Picked => ({ half: "client", layer: s.layer, row: s.row });

export const samePick = (a: Picked, b: Picked) =>
  a.half === b.half && a.row === b.row && (a.half === "server" ? a.list === (b as { list: Kind }).list : a.layer === (b as { layer: string }).layer);

/** `all` with `p` taken out when it is in, else put in. */
export const toggled = (all: readonly Picked[], p: Picked): Picked[] => (all.some((q) => samePick(q, p)) ? all.filter((q) => !samePick(q, p)) : [...all, p]);

export interface Spot { x: number; y: number; z: number }

/** Where a server row stands: its place, or the middle of its first box. null without one. */
export function serverSpot(layers: readonly Layer[], list: Kind, row: number): Spot | null {
  const s = layers.find((l) => l.list === list)?.shapes.find((x) => x.row === row);
  if (!s) return null;
  if (s.at) return { x: s.at[0], y: s.at[1], z: s.at[2] };
  const b = s.boxes[0];
  return b ? { x: (b.x0 + b.x1) / 2, y: b.y0, z: (b.z0 + b.z1) / 2 } : null;
}

/** Where a client row stands: its point, or the middle of its box (turned about its minimum corner). */
export function clientSpot(doc: WorldDoc, s: MapSel): Spot | null {
  const p = objectPoint(doc, s);
  if (p) return p;
  const b = objectBox(doc, s);
  if (!b) return null;
  const c = Math.cos(b.angle || 0), n = Math.sin(b.angle || 0), hx = (b.maximum.x - b.minimum.x) / 2, hz = (b.maximum.z - b.minimum.z) / 2;
  return { x: b.minimum.x + hx * c + hz * n, y: b.minimum.y, z: b.minimum.z - hx * n + hz * c };
}

export const spotOf = (p: Picked, layers: readonly Layer[], doc: WorldDoc | null): Spot | null =>
  p.half === "server" ? serverSpot(layers, p.list, p.row) : doc ? clientSpot(doc, p) : null;

/** What a pick holds now, as text: its row's values (a client row's, else its place). A row number that names another row
 *  after a delete or an undo elsewhere gives another text, so a pick kept for later is checked with it before use. */
export function keyOf(p: Picked, view: ServerMapView, doc: WorldDoc | null): string {
  if (p.half === "server") {
    const rows = { monster_areas: view.areas, npcs: view.npcs, portals: view.portals, respawn_areas: view.respawns, ladders: view.ladders, named_areas: view.named }[p.list];
    return JSON.stringify(rows[p.row] ?? null);
  }
  if (!doc) return "";
  const list = p.layer.startsWith("pl:") ? doc.placements[Number(p.layer.slice(3))]?.rows : (doc as unknown as Record<string, unknown>)[p.layer];
  return JSON.stringify([Array.isArray(list) ? (list[p.row] ?? null) : null, clientSpot(doc, p)]);
}

/** A rectangle on the screen, in pixels. */
export interface Rect { x0: number; y0: number; x1: number; y1: number }
export const rectOf = (a: { x: number; y: number }, b: { x: number; y: number }): Rect => ({ x0: Math.min(a.x, b.x), y0: Math.min(a.y, b.y), x1: Math.max(a.x, b.x), y1: Math.max(a.y, b.y) });

/** Everything shown whose place is inside `rect` on the screen. `screen`: a game place on the screen, null behind the
 *  camera. Client rows come from the layers shown. */
export function inRect(rect: Rect, screen: (s: Spot) => { x: number; y: number } | null, server: readonly Layer[], client: { doc: WorldDoc; layers: readonly LayerDef[] } | null): Picked[] {
  const inside = (s: Spot | null) => {
    const p = s && screen(s);
    return !!p && p.x >= rect.x0 && p.x <= rect.x1 && p.y >= rect.y0 && p.y <= rect.y1;
  };
  const out: Picked[] = [];
  for (const l of server) if (l.on) for (const s of l.shapes) if (inside(serverSpot(server, l.list, s.row))) out.push(serverPick(l.list, s.row));
  if (client) for (const l of client.layers) for (const row of l.rows) if (inside(clientSpot(client.doc, { layer: l.id, row }))) out.push({ half: "client", layer: l.id, row });
  return out;
}

/** The model a client row places, by its name; null for rows that place none. */
function modelOf(doc: WorldDoc, s: MapSel): string | null {
  if (s.layer.startsWith("pl:")) {
    const list = doc.placements[Number(s.layer.slice(3))], row = list?.rows[s.row];
    return row ? (list.names[row.index] ?? null)?.toLowerCase() ?? null : null;
  }
  if (s.layer === "objects") return doc.objects[s.row]?.model.toLowerCase() ?? null;
  return null;
}

/** Every row like `p`: of a server list, its rows shown; of a client list, those of the same model (else all of it). */
export function likeThis(p: Picked, server: readonly Layer[], client: { doc: WorldDoc; layers: readonly LayerDef[] } | null): Picked[] {
  if (p.half === "server") return (server.find((l) => l.list === p.list)?.shapes ?? []).map((s) => serverPick(p.list, s.row));
  const layer = client?.layers.find((l) => l.id === p.layer);
  if (!client || !layer) return [p];
  const model = modelOf(client.doc, p);
  return layer.rows.filter((row) => model === null || modelOf(client.doc, { layer: p.layer, row }) === model).map((row) => ({ half: "client" as const, layer: p.layer, row }));
}

/** The middle of `spots` and how wide they lie, for F. null without any. */
export function boundsOf(spots: readonly (Spot | null)[]): { x: number; y: number; z: number; size: number } | null {
  const all = spots.filter((s): s is Spot => !!s);
  if (all.length === 0) return null;
  const low = (k: "x" | "z") => Math.min(...all.map((s) => s[k])), high = (k: "x" | "z") => Math.max(...all.map((s) => s[k]));
  return { x: (low("x") + high("x")) / 2, y: Math.min(...all.map((s) => s.y)), z: (low("z") + high("z")) / 2, size: Math.max(high("x") - low("x"), high("z") - low("z")) };
}

/** The other halves of portals, NPCs and ladders in `picks`: portals and ladders pair by their row, NPCs as halves.ts
 *  finds them. A ladder pairs with the object the client holds at its row (the rows the client passes over are not
 *  counted); an edit of that object goes to its file row (mapModel `objectFileRow`). */
export function withHalves(picks: readonly Picked[], view: ServerMapView, doc: WorldDoc): Picked[] {
  const pairs = pairsOf(view, doc), out = [...picks];
  const add = (p: Picked) => out.some((q) => samePick(q, p)) || out.push(p);
  for (const p of picks) {
    if (p.half === "server" && p.list === "portals" && doc.portals[p.row]) add({ half: "client", layer: "portals", row: p.row });
    if (p.half === "server" && p.list === "ladders" && doc.objects[p.row] && !laddersOutOfPair(view, doc)) add({ half: "client", layer: "objects", row: p.row });
    if (p.half === "client" && p.layer === "portals" && view.portals[p.row]) add(serverPick("portals", p.row));
    if (p.half === "client" && p.layer === "objects" && view.ladders[p.row] && !laddersOutOfPair(view, doc)) add(serverPick("ladders", p.row));
    const npc = pairs.find((q) => q.kind === "npcs" && (p.half === "server" ? p.list === "npcs" && q.server === p.row : p.layer === "npcs" && q.client === p.row));
    if (npc) add(p.half === "server" ? { half: "client", layer: "npcs", row: npc.client } : serverPick("npcs", npc.server));
  }
  return out;
}

/** The client NPCs of `picks` whose server half is in `picks` too (a delete of one adds its other, `withHalves`), each
 *  by its row with the server's NPC as its edit names it: only these leave the middle of the client's list
 *  (clientRows.ts `removedMany`). */
export function npcHalves(picks: readonly Picked[], view: ServerMapView, doc: WorldDoc): Map<number, ServerNpc> {
  const out = new Map<number, ServerNpc>();
  const has = (p: Picked) => picks.some((q) => samePick(q, p));
  for (const pair of pairsOf(view, doc)) {
    if (pair.kind !== "npcs" || !has(serverPick("npcs", pair.server)) || !has({ half: "client", layer: "npcs", row: pair.client })) continue;
    const npc = serverNpc(view, pair.server);
    if (npc) out.set(pair.client, npc);
  }
  return out;
}

/** Why rows that pair by their place cannot be added to this map, or null. */
export function unpaired(picks: readonly Picked[], view: ServerMapView, doc: WorldDoc): string | null {
  const has = (list: Kind) => picks.some((p) => p.half === "server" && p.list === list);
  if (has("portals") && view.portals.length !== doc.portals.length)
    return `The server's map has ${view.portals.length} portals and the client's ${doc.portals.length}: a portal pairs with its other half by its row, so none is added until both have as many`;
  if (has("ladders") && view.ladders.length !== doc.objects.length)
    return `The server's map has ${view.ladders.length} ladders and the client's ${doc.objects.length} objects: a ladder pairs by its row, so none is added until both have as many`;
  return null;
}

/** The one thing chosen moves by the tool row's own gestures, with its other half: a ladder's client object or a client
 *  portal box, which useMove3D does not move on a server map's page. */
export const movesAlone = (picks: readonly Picked[]): boolean => {
  const [p] = picks;
  return picks.length === 1 && p!.half === "client" && (p!.layer === "objects" || p!.layer === "portals");
};

/** The things a press may hold to move many together: only those the user chose (`many`), never a half that moves along
 *  with them (picked.ts `withHalves`, added when the move is made); the one chosen thing when it moves alone. */
export function grabbable(many: readonly Picked[], picks: readonly Picked[], alone: boolean): readonly Picked[] {
  return many.length > 1 ? many : alone ? picks : [];
}
