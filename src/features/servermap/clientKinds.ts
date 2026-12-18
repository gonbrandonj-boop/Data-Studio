// The client half of a server map's page, as pure rules: a switch for each kind of the client's places with its count,
// what the card of a chosen place says, and when a chosen place is let go. An old client's place is chosen by its list
// and row: the .wld page and its edit list know a place by nothing else.

import type { PlacementListInfo } from "../../lib/api";
import { describe, objectBox, objectPoint, type LayerDef, type MapSel, type V3, type WorldDoc } from "../world/mapModel.ts";

/** Kept with the page's other switches (useKept), beside the server's "server-maps:kinds". Only the switches turned by hand. */
export const CLIENT_KEPT = "server-maps:client-kinds";
/** Zones and named boxes lie over everything else, so they are shown by choice, as the server's named areas are. Portals
 *  are few and are where players cross maps: they are shown. */
const BY_CHOICE = new Set(["music", "soundZones", "boxes", "labels"]);

/** Which client kinds are drawn: those turned by hand (`kept`), else the first ones. The placed models are drawn by both
 *  pictures, so their thousands of dots are off at first, as on the .wld page; effects are on, as the private studio has them. */
export const clientShown = (layers: readonly LayerDef[], kept: Readonly<Record<string, boolean>>): Record<string, boolean> =>
  Object.fromEntries(layers.map((l) => [l.id, kept[l.id] ?? (!BY_CHOICE.has(l.id) && !l.id.startsWith("pl:") && (l.defaultVisible || l.id === "effects"))]));

export interface ClientSwitch {
  id: string;
  name: string;
  colour: string;
  count: number;
  on: boolean;
}

/** A switch for each kind the client's file has rows of, in the layers' order. */
export const clientSwitches = (layers: readonly LayerDef[], shown: Readonly<Record<string, boolean>>): ClientSwitch[] =>
  layers.filter((l) => l.total > 0).map((l) => ({ id: l.id, name: l.label, colour: l.color, count: l.total, on: !!shown[l.id] }));

/** The rows of each layer in the document. */
const LISTS: Record<string, keyof WorldDoc> = {
  objects: "objects", mani: "maniRows", effects: "effects", music: "musicZones", soundZones: "soundZones", sounds: "sounds",
  boxes: "namedBoxes", labels: "namedBoxes", portals: "portals", npcs: "npcs",
};

/** The row a selection is, as read; undefined when it is not there. */
export function rowOf(doc: WorldDoc, sel: MapSel): unknown {
  if (sel.layer.startsWith("pl:")) return doc.placements[Number(sel.layer.slice(3))]?.rows[sel.row];
  const key = LISTS[sel.layer], rows = key ? doc[key] : undefined;
  return Array.isArray(rows) ? rows[sel.row] : undefined;
}

/** `sel`, chosen on `before`, after the page reads the file again as `after`: kept while its row holds the same values,
 *  as the page showed them (its own saved moves included); let go when the row is gone or something else changed it,
 *  since that row may now be another place. */
export function keptAfter(sel: MapSel, before: WorldDoc, after: WorldDoc): MapSel | null {
  const was = rowOf(before, sel), now = rowOf(after, sel);
  return now !== undefined && JSON.stringify(was) === JSON.stringify(now) ? sel : null;
}

export interface ClientCardData {
  kind: string;
  row: number;
  name: string;
  values: [string, string][];
}

/** What the card of a chosen place says: its kind, its row, its name and its values; null when it is not there. */
export function cardOf(doc: WorldDoc, sel: MapSel, layers: readonly LayerDef[], lists: PlacementListInfo[]): ClientCardData | null {
  const d = describe(doc, sel, lists), layer = layers.find((l) => l.id === sel.layer);
  return d && layer ? { kind: layer.label, row: sel.row, name: d.title, values: d.values } : null;
}

/** The nearest the camera comes to a mark. */
const NEAR = 8;

/** Where "Look at it" looks, in client space, and how much it shows; null for a place with no finite spot. */
export function lookOf(doc: WorldDoc, sel: MapSel): { at: V3; size: number } | null {
  const p = objectPoint(doc, sel);
  if (p) return [p.x, p.y, p.z].every(Number.isFinite) ? { at: p, size: NEAR } : null;
  const b = objectBox(doc, sel);
  if (!b) return null;
  const w = b.maximum.x - b.minimum.x, d = b.maximum.z - b.minimum.z, c = Math.cos(b.angle || 0), n = Math.sin(b.angle || 0);
  // The middle of a box turned about its minimum corner (WorldMap2D `rotatedCorners`).
  const at = { x: b.minimum.x + (w / 2) * c + (d / 2) * n, y: b.minimum.y, z: b.minimum.z + (d / 2) * c - (w / 2) * n };
  return [at.x, at.y, at.z, w, d].every(Number.isFinite) ? { at, size: Math.max(NEAR, Math.abs(w), Math.abs(d)) } : null;
}
