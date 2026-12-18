// An old client's world files: .wld, .zon, .wtr, .mani and .env read as the client reads them, a
// .wld by its client's episode first. Shown read only in the map inspector's layers (features/legacy/LegacyMap).

import { invoke } from "@tauri-apps/api/core";
import type { MapTerrain, MapView } from "../api";

export interface LegacyMap {
  title: string;
  /** The map as the inspector reads it. */
  view: MapView;
  /** How it was read: the form, and for a .wld the episode whose environment rule read it. */
  layout: string;
  /** What the reading noted: the other episode's rule read it, when its own did not. */
  notes: string[];
  /** The SHA-256 of the bytes read, as the Edit view's `base` names the file its edits begin on. */
  sha256: string;
}

export interface MapSources {
  server: string | null;
  clientSvmap: number | null;
  wld: number | null;
}

export const mapsApi = {
  open: (archiveId: number, entry: number) => invoke<LegacyMap>("legacy_map_open", { archiveId, entry }),
  /** The entry of the client's world\<number>.wld, the ground of its map `number`; null without one. */
  world: (archiveId: number, number: number) => invoke<number | null>("legacy_map_world", { archiveId, number }),
  /** The files of map `number`: the linked server's map (a path), the client's own .svmap and its world\<number>.wld
   *  (entries), each null when there is none (legacy/map_sources.rs). */
  sources: (archiveId: number, number: number) => invoke<MapSources>("legacy_map_sources", { archiveId, number }),
  /** A field's grid, laid out as u32 side, u32 extent, f32 heights, u8 materials. */
  terrain: async (archiveId: number, entry: number): Promise<MapTerrain | null> => {
    const buf = await invoke<ArrayBuffer>("legacy_map_terrain", { archiveId, entry });
    if (buf.byteLength < 8) return null;
    const [side, extent] = new Uint32Array(buf, 0, 2) as unknown as [number, number];
    const n = side * side;
    return {
      side,
      extent,
      heights: new Float32Array(buf.slice(8, 8 + n * 4)),
      materials: new Uint8Array(buf.slice(8 + n * 4, 8 + n * 5)),
    };
  },
};

const stamps = new WeakMap<object, number>();
let stamped = 0;
/** What the ground of the old client `archiveId` is read from, as an id: the same while its `archive` (a
 *  save or a refresh makes a new one) and its change `list` are the same objects, so a map's tab opened again keeps its
 *  ground, and any change reads it anew. */
export function groundId(archiveId: number | null, archive: object | undefined, list: object | undefined): string {
  const stamp = (o: object | undefined) => (o === undefined ? 0 : (stamps.get(o) ?? (stamps.set(o, ++stamped), stamped)));
  return `client ${archiveId} ${stamp(archive)} ${stamp(list)}`;
}

/** The title of a failed open: the studio's own refusals (a size limit, a name it does not read)
 *  are not the client's; only a reader's refusal (code invalid_data) is; anything else (the entry gone, the file
 *  unreadable) is neither. */
export function failureTitle(message: string, code: string | undefined): string {
  if (/\bstudio\b|is not a world file/i.test(message)) return "The studio does not read this file";
  if (code !== "invalid_data") return "The file could not be read";
  return "The client does not read this file";
}
