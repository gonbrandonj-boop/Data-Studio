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
  /** Why the file is shown and not edited (it is among `notes` too): a map with bytes after its last list, or one
   *  whose spawn counts do not fit. Null for a file read as the game reads it. */
  readOnly: string | null;
  /** The SHA-256 of the bytes read, as the Edit view's `base` names the file its edits begin on. */
  sha256: string;
}

/** One terrain slot: world units per repeat, and its texture as RGBA (null: none, drawn in its slot colour). */
export interface GroundSlot { tile: number; picture: { width: number; height: number; rgba: Uint8Array } | null }
/** A field's slots and the textures not drawn, one line each. */
export interface GroundTextures { slots: GroundSlot[]; missing: string[] }
/** The parts a monster or NPC is drawn with, and the clip it stands in first. */
export interface CreatureLook { parts: { mesh: string; reader: string; texture: string | null; alpha: number }[]; clip: string | null }
export interface CreatureLooks { monsters: (CreatureLook | null)[]; npcs: (CreatureLook | null)[]; problems: string[] }

export interface MapSources {
  server: string | null;
  clientSvmap: number | null;
  wld: number | null;
}

/** One map of the client and its linked server: its number, the client's name for it, and its files as `sources` gives
 *  them (legacy/map_sources.rs `list`). */
export interface MapRow extends MapSources {
  number: number;
  name: string | null;
}

export const mapsApi = {
  /** Every map of the client and its linked server, by number. */
  list: (archiveId: number) => invoke<MapRow[]>("legacy_map_list", { archiveId }),
  open: (archiveId: number, entry: number) => invoke<LegacyMap>("legacy_map_open", { archiveId, entry }),
  /** The entry of the client's world\<number>.wld, the ground of its map `number`; null without one. */
  world: (archiveId: number, number: number) => invoke<number | null>("legacy_map_world", { archiveId, number }),
  /** The files of map `number`: the linked server's map (a path), the client's own .svmap and its world\<number>.wld
   *  (entries), each null when there is none (legacy/map_sources.rs). */
  sources: (archiveId: number, number: number) => invoke<MapSources>("legacy_map_sources", { archiveId, number }),
  /** Each terrain slot's texture of a field's .wld, no side over 256 (legacy_map_draw.rs). */
  groundTextures: async (archiveId: number, entry: number): Promise<GroundTextures> => {
    const buf = await invoke<ArrayBuffer>("legacy_map_ground_textures", { archiveId, entry });
    const view = new DataView(buf), slots: GroundSlot[] = [];
    let at = 4;
    for (let i = 0, n = buf.byteLength >= 4 ? view.getUint32(0, true) : 0; i < n; i++) {
      const tile = view.getFloat32(at, true), width = view.getUint32(at + 4, true), height = view.getUint32(at + 8, true), size = width * height * 4;
      slots.push({ tile, picture: size > 0 ? { width, height, rgba: new Uint8Array(buf.slice(at + 12, at + 12 + size)) } : null });
      at += 12 + size;
    }
    const words = new TextDecoder().decode(buf.slice(at));
    return { slots, missing: words ? words.split("\n") : [] };
  },
  /** The entries the client reads as `paths`; null for one it does not have. */
  files: (archiveId: number, paths: string[]) => invoke<(number | null)[]>("legacy_map_files", { archiveId, paths }),
  /** The looks of monsters (mob ids) and NPCs (type << 16 | id) in the client's own tables. */
  creatures: (archiveId: number, monsters: number[], npcs: number[]) => invoke<CreatureLooks>("legacy_map_creatures", { archiveId, monsters, npcs }),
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
