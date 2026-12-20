// Choosing many things on a server map's 3D page by a rule: those whose box on the screen meets a rectangle, those
// inside a line drawn round them, those of a model's name, of a kind, within a distance, and all but those chosen.
// Things hidden or locked are never chosen this way. Pure.

import type { LayerDef, MapSel, WorldDoc } from "../../world/mapModel.ts";
import type { Layer } from "../shapes.ts";
import { clientPick, clientSpot, samePick, serverPick, serverSpot, type Picked, type Rect, type Spot } from "./picked.ts";

type P2 = { x: number; y: number };
/** What is shown of both halves. */
export interface Shown { server: readonly Layer[]; client: { doc: WorldDoc; layers: readonly LayerDef[] } | null }
/** A pick's key: its half, its list and its row. */
export const pickKey = (p: Picked): string => (p.half === "server" ? `s:${p.list}:${p.row}` : `c:${p.layer}:${p.row}`);

/** Everything shown, each with where it stands. */
export function everything(shown: Shown): { pick: Picked; spot: Spot }[] {
  const out: { pick: Picked; spot: Spot }[] = [];
  for (const l of shown.server) {
    if (!l.on) continue;
    for (const s of l.shapes) {
      const spot = serverSpot(shown.server, l.list, s.row);
      if (spot) out.push({ pick: serverPick(l.list, s.row), spot });
    }
  }
  if (shown.client)
    for (const l of shown.client.layers)
      for (const row of l.rows) {
        const spot = clientSpot(shown.client.doc, { layer: l.id, row });
        if (spot) out.push({ pick: clientPick({ layer: l.id, row }), spot });
      }
  return out;
}

/** The rectangle around points on the screen; null when one is behind the camera or there are none. */
export function screenBox(points: readonly (P2 | null)[]): Rect | null {
  if (!points.length || points.some((p) => !p)) return null;
  const xs = points.map((p) => p!.x), ys = points.map((p) => p!.y);
  return { x0: Math.min(...xs), y0: Math.min(...ys), x1: Math.max(...xs), y1: Math.max(...ys) };
}
export const rectsMeet = (a: Rect, b: Rect): boolean => a.x0 <= b.x1 && b.x0 <= a.x1 && a.y0 <= b.y1 && b.y0 <= a.y1;

/** Everything shown whose box on the screen meets `rect`: the corners of its model's box where it draws one
 *  (`corners`), else its place. `screen`: a game place on the screen, null behind the camera. */
export function inRectByBounds(rect: Rect, screen: (s: Spot) => P2 | null, shown: Shown, corners: (s: MapSel) => readonly Spot[] | null): Picked[] {
  return everything(shown).flatMap(({ pick, spot }) => {
    const around = pick.half === "client" ? corners(pick) : null;
    const box = screenBox((around ?? [spot]).map(screen));
    return box && rectsMeet(box, rect) ? [pick] : [];
  });
}

/** Whether `p` is inside the closed line through `line` (even-odd). */
export function insideLine(p: P2, line: readonly P2[]): boolean {
  let inside = false;
  for (let i = 0, j = line.length - 1; i < line.length; j = i++) {
    const a = line[i]!, b = line[j]!;
    if (a.y > p.y !== b.y > p.y && p.x < ((b.x - a.x) * (p.y - a.y)) / (b.y - a.y) + a.x) inside = !inside;
  }
  return inside;
}
/** Everything shown whose place on the screen is inside the line drawn round it. A line of fewer than three points
 *  holds nothing. */
export function inLasso(line: readonly P2[], screen: (s: Spot) => P2 | null, shown: Shown): Picked[] {
  if (line.length < 3) return [];
  return everything(shown).flatMap(({ pick, spot }) => {
    const p = screen(spot);
    return p && insideLine(p, line) ? [pick] : [];
  });
}

/** The model file a client row places; null for rows that place none. */
export function modelName(doc: WorldDoc, s: MapSel): string | null {
  if (s.layer.startsWith("pl:")) {
    const list = doc.placements[Number(s.layer.slice(3))], row = list?.rows[s.row];
    return row ? (list.names[row.index] ?? null) : null;
  }
  return s.layer === "objects" ? (doc.objects[s.row]?.model ?? null) : null;
}
/** Every client place shown whose model's file name has `text` in it, whatever the case. Empty text finds none. */
export function byName(text: string, shown: Shown): Picked[] {
  const find = text.trim().toLowerCase(), c = shown.client;
  if (!find || !c) return [];
  return c.layers.flatMap((l) => l.rows.flatMap((row) => (modelName(c.doc, { layer: l.id, row })?.toLowerCase().includes(find) ? [clientPick({ layer: l.id, row })] : [])));
}

/** The kinds that can be chosen whole: each list shown of either half, with its name and how many it has. */
export function kindsOf(shown: Shown, serverNames: Record<string, string>): { key: string; name: string; count: number }[] {
  const server = shown.server.filter((l) => l.on && l.shapes.length).map((l) => ({ key: `s:${l.list}`, name: `${serverNames[l.list] ?? l.list} (server)`, count: l.shapes.length }));
  const client = (shown.client?.layers ?? []).filter((l) => l.rows.length).map((l) => ({ key: `c:${l.id}`, name: `${l.label} (client)`, count: l.rows.length }));
  return [...server, ...client];
}
/** Everything shown of kind `key` (`kindsOf`). */
export const byKind = (key: string, shown: Shown): Picked[] => everything(shown).flatMap(({ pick }) => (pickKey(pick).startsWith(`${key}:`) ? [pick] : []));

/** Everything shown within `radius` steps of `from`, over the ground (x and z). */
export function withinRadius(from: Spot, radius: number, shown: Shown): Picked[] {
  if (!(radius >= 0)) return [];
  return everything(shown).flatMap(({ pick, spot }) => (Math.hypot(spot.x - from.x, spot.z - from.z) <= radius ? [pick] : []));
}

/** Everything shown that is not in `chosen`. */
export const inverted = (chosen: readonly Picked[], shown: Shown): Picked[] => everything(shown).flatMap(({ pick }) => (chosen.some((c) => samePick(c, pick)) ? [] : [pick]));

/** `picks` without those of `keys` (the locked: never chosen by a rule or a click). */
export const without = (picks: readonly Picked[], keys: ReadonlySet<string>): Picked[] => (keys.size ? picks.filter((p) => !keys.has(pickKey(p))) : [...picks]);

/** `shown` without the things of `keys` (the hidden: not drawn, not picked). */
export function unhidden(shown: Shown, keys: ReadonlySet<string>): Shown {
  if (!keys.size) return shown;
  const server = shown.server.map((l) => ({ ...l, shapes: l.shapes.filter((s) => !keys.has(`s:${l.list}:${s.row}`)) }));
  const client = shown.client && { doc: shown.client.doc, layers: shownLayers(shown.client.layers, keys) };
  return { server, client };
}

/** The server's layers without the rows of `keys`. */
export const shownServer = (layers: readonly Layer[], keys: ReadonlySet<string>): Layer[] => (keys.size ? layers.map((l) => ({ ...l, shapes: l.shapes.filter((s) => !keys.has(`s:${l.list}:${s.row}`)) })) : [...layers]);
/** The client's layers without the rows of `keys`: a row's shape goes with it. */
export function shownLayers(layers: readonly LayerDef[], keys: ReadonlySet<string>): LayerDef[] {
  if (!keys.size) return [...layers];
  return layers.map((l) => {
    const keep = l.rows.map((row) => !keys.has(`c:${l.id}:${row}`));
    return keep.every(Boolean) ? l : { ...l, rows: l.rows.filter((_, i) => keep[i]), shapes: l.shapes.filter((_, i) => keep[i]) };
  });
}
