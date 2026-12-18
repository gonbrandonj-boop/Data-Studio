// A client row of the map as a stamp keeps it: its list, the file or sequence it names, and its values by the columns of
// the client's edits (world_write layout.rs). Pure.

import type { V3, WorldDoc } from "../../world/mapModel.ts";
import type { ClientLayer, ClientRow, Rec } from "./stampRows.ts";

const t = (v: number) => String(Math.fround(v));
const point = (p: V3, x = "x", y = "y", z = "z"): Rec => ({ [x]: t(p.x), [y]: t(p.y), [z]: t(p.z) });
const place = (p: { position: V3; forward: V3; up: V3 }): Rec => ({ ...point(p.position), ...point(p.forward, "forwardX", "forwardY", "forwardZ"), ...point(p.up, "upX", "upY", "upZ") });

/** Why the client's rows of a layer are not kept in a stamp, or null when they are. */
export function notStamped(layer: string): string | null {
  if (/^pl:[0-6]$/.test(layer) || ["objects", "effects", "sounds", "portals", "npcs"].includes(layer)) return null;
  return "music zones, sound zones and named boxes are drawn on each map by hand: a stamp does not keep them";
}

/** Row `row` of the client's `layer` (a MapSel's) as a stamp keeps it; null when there is no such row. */
export function clientRow(doc: WorldDoc, layer: string, row: number): ClientRow | null {
  const k = /^pl:([0-6])$/.exec(layer)?.[1];
  if (k !== undefined) {
    const list = doc.placements[Number(k)], r = list?.rows[row], name = r && list.names[r.index];
    return r && name ? { layer: "place", list: Number(k), name, values: place(r.placement) } : null;
  }
  const at = (l: ClientLayer, name: string, values: Rec): ClientRow => ({ layer: l, list: -1, name, values });
  switch (layer) {
    case "objects": {
      const o = doc.objects[row];
      return o ? at("objects", o.model, place(o.placement)) : null;
    }
    case "effects": {
      const e = doc.effects[row];
      return e ? at("effects", String(e.sequence), place(e)) : null;
    }
    case "sounds": {
      const s = doc.sounds[row], name = s && doc.soundAssets[s.asset];
      return s && name ? at("sounds", name, { ...point(s.center), radius: t(s.radius) }) : null;
    }
    case "portals": {
      const p = doc.portals[row];
      if (!p) return null;
      const levels: Rec = p.levels ? { minLevel: String(p.levels[0]), maxLevel: String(p.levels[1]) } : {};
      return at("portals", "", {
        ...point(p.minimum, "minX", "minY", "minZ"), ...point(p.maximum, "maxX", "maxY", "maxZ"), radius: t(p.radius),
        faction: String(p.faction), ...levels, map: String(p.destinationMap), ...point(p.destination, "toX", "toY", "toZ"),
      });
    }
    case "npcs": {
      const n = doc.npcs[row];
      return n ? at("npcs", "", { type: String(n.type), id: String(n.id), ...point(n.position) }) : null;
    }
    default:
      return null;
  }
}

/** How many rows each layer of the client's map has, by the layers `clientRow` reads. */
export function clientCounts(doc: WorldDoc): Record<string, number> {
  const out: Record<string, number> = { objects: doc.objects.length, effects: doc.effects.length, sounds: doc.sounds.length, portals: doc.portals.length, npcs: doc.npcs.length };
  doc.placements.forEach((p, k) => (out[`pl:${k}`] = p.rows.length));
  return out;
}
