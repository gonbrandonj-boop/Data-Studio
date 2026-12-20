// The Place panel's rules: the client's art by kind (each placement list's folder, the objects and ladders, the map's
// effect sequences, its music and sounds), searched and filtered by "on this map" and "in N maps", and the edit that
// places one at a point on the ground, with the row it makes, so the tools can take it at once. Pure: no imports but
// types, so the tests run it.

import type { MapOp } from "../../../lib/legacy/mapEditApi";
import type { ClientRow } from "../../../lib/legacy/openApi";
import type { MapSel, WorldDoc } from "../../world/mapModel";

/** Where a kind's items come from: files of a client folder, or the map's effect file's sequences. */
export type Source = "models" | "audio" | "sequences";

export interface Kind {
  id: string;
  label: string;
  /** The `.wld` list a new row goes to. */
  list: string;
  /** The 3D view's layer of its rows. */
  layer: string;
  source: Source;
  /** The client folder its files are in (their names are given below it). */
  folder: string | null;
  /** What the panel says of what it adds. */
  note?: string;
}

const PLACED = (k: number, id: string, label: string, folder: string): Kind => ({ id, label, list: `place${k}`, layer: `pl:${k}`, source: "models", folder });

export const KINDS: readonly Kind[] = [
  PLACED(0, "buildings", "Buildings", "Entity\\Building"),
  PLACED(1, "shapes", "Shapes", "Entity\\Shape"),
  PLACED(2, "trees", "Trees", "Entity\\Tree"),
  PLACED(3, "grass", "Grass", "Entity\\Grass"),
  PLACED(4, "vani3", "Moving models (type 3)", "Entity\\VAni"),
  PLACED(5, "vani0", "Moving models (type 0)", "Entity\\VAni"),
  PLACED(6, "dungeon", "Dungeon pieces", "World\\Dungeon"),
  {
    id: "objects", label: "Objects and ladders", list: "objects", layer: "objects", source: "models", folder: "Entity\\Object",
    note: "A ladder pairs with the server map's ladder of the same place in its list: on a server map's page that row is added, moved and taken out with it.",
  },
  { id: "effects", label: "Effects", list: "effects", layer: "effects", source: "sequences", folder: null },
  // The folders the clients at hand keep the files of their maps' music and sound names in (atmosphere.ts `pathsOf`).
  { id: "music", label: "Music", list: "music", layer: "music", source: "audio", folder: "Sound\\Music", note: "A music zone is added around the spot; resize it with Size." },
  { id: "sounds", label: "Sounds", list: "sounds", layer: "sounds", source: "audio", folder: "Sound\\Back" },
];

/** One thing the panel offers. */
export interface Item {
  /** The name the row takes: a file's path below its kind's folder, or an effect sequence's number. */
  name: string;
  /** What is shown; the name when no other. */
  label: string;
  /** The client's entry of a file; null for a sequence. */
  entry: number | null;
  /** Whether this map names it already. */
  here: boolean;
  /** How many of the client's maps name it; null when not counted. */
  maps: number | null;
}

/** Whether a client file is one of `source`'s. */
export function fileFits(row: Pick<ClientRow, "category" | "extension">, source: Source): boolean {
  if (source === "audio") return row.category === "audio";
  return row.category === "model" || row.extension.toLowerCase() === "vani";
}

/** The names this map's list of `kind` holds, lower case. */
export function namesHere(doc: WorldDoc, kind: Kind): Set<string> {
  const lower = (names: readonly string[]) => new Set(names.map((n) => n.toLowerCase()));
  const k = /^place([0-6])$/.exec(kind.list)?.[1];
  if (k !== undefined) return lower(doc.placements[Number(k)]?.names ?? []);
  if (kind.list === "objects") return lower(doc.objects.map((o) => o.model));
  if (kind.list === "music") return lower(doc.musicAssets);
  if (kind.list === "sounds") return lower(doc.soundAssets);
  return new Set(doc.effects.map((e) => String(e.sequence)));
}

/** Files of a kind as items: `files` are named below the kind's folder; `use` counts names by map, lower case. */
export function fileItems(files: readonly { name: string; entry: number }[], here: Set<string>, use: Record<string, number> | undefined): Item[] {
  return files.map((f) => {
    const key = f.name.toLowerCase();
    return { name: f.name, label: f.name, entry: f.entry, here: here.has(key), maps: use ? (use[key] ?? 0) : null };
  });
}

/** The map's effect sequences as items, by number. */
export const sequenceItems = (names: readonly string[], here: Set<string>): Item[] =>
  names.map((n, i) => ({ name: String(i), label: n ? `${i}: ${n}` : `Sequence ${i}`, entry: null, here: here.has(String(i)), maps: null }));

export interface Filter {
  text: string;
  /** Only what this map names already. */
  here: boolean;
  /** Only what at least this many maps name (0: any). */
  least: number;
}

/** The items `f` lets through, most used first, then by name. */
export function filtered(items: readonly Item[], f: Filter): Item[] {
  const words = f.text.toLowerCase().split(/\s+/).filter(Boolean);
  return items
    .filter((i) => (!f.here || i.here) && (f.least <= 0 || (i.maps ?? 0) >= f.least) && words.every((w) => i.label.toLowerCase().includes(w)))
    .sort((a, b) => (b.maps ?? 0) - (a.maps ?? 0) || a.label.localeCompare(b.label));
}

/** A spot on the ground, in the client's space. */
export interface Spot { x: number; y: number; z: number }

/** The rows `doc` has in `kind`'s list now: the new one's number. */
export function rowsIn(doc: WorldDoc, kind: Kind): number {
  const k = /^place([0-6])$/.exec(kind.list)?.[1];
  if (k !== undefined) return doc.placements[Number(k)]?.rows.length ?? 0;
  const counts: Record<string, number> = { objects: doc.objects.length, effects: doc.effects.length, music: doc.musicZones.length, sounds: doc.sounds.length };
  return counts[kind.list] ?? 0;
}

/** The edit that places `item` of `kind` at `at`, facing +z and standing up, and the row it makes. Music and sounds copy
 *  the list's last row's size and radius, when there is one. */
export function placedAt(doc: WorldDoc, kind: Kind, item: Item, at: Spot): { op: MapOp; sel: MapSel } {
  const row = rowsIn(doc, kind);
  const like = (kind.list === "music" || kind.list === "sounds") && row > 0 ? row - 1 : null;
  const place = [at.x, at.y, at.z, 0, 0, 1, 0, 1, 0].map(Math.fround);
  return { op: { op: "add", list: kind.list, name: item.name, like, place }, sel: { layer: kind.layer, row } };
}

/** `d` with `op` after its edits, on the reading `read` when it has none yet. */
export const withOp = (read: string, op: MapOp) => <D extends { base: string | null; ops: MapOp[] }>(d: D): D => ({ ...d, base: d.base ?? read, ops: [...d.ops, op] });

/** How a count of maps is said. */
export const mapsWords = (n: number | null): string | null => (n === null ? null : n === 0 ? "in no map" : n === 1 ? "in 1 map" : `in ${n} maps`);
