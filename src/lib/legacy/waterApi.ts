// A field's water layout and the pictures of its frames and of a map's sky (src-tauri legacy/map_edit_water.rs,
// commands/legacy_map_draw.rs). Only read here: a setting of one map's water is an edit of the map (`MapOp` "water"),
// and its layout's file is written when the map is saved.

import { invoke } from "@tauri-apps/api/core";

/** What the client holds for a water layout, and what a setting of this map's own water would be written under. */
export interface WaterInfo {
  /** The layout asked about; empty: the map names none. */
  name: string;
  /** Where the client has it; null when it does not. */
  path: string | null;
  /** The change list adds it: the client's own files do not hold it until the client is saved. */
  staged: boolean;
  /** Steps a repeat counts by (water.ts `waterRepeats`). */
  tile: number | null;
  /** 0xAARRGGBB. */
  color: number | null;
  /** A frame lasts half of it, in milliseconds. */
  interval: number | null;
  /** The frames' textures in order; an empty name is a frame without one. */
  frames: string[];
  /** The other maps that name it. */
  sharedBy: string[];
  /** The map's own already: another setting is written into it, not into a new copy. */
  own: boolean;
  /** The name a setting of this map's water is written under: `name` when it is its own, else a name no file has. */
  to: string;
  /** Every layout the map can name. */
  layouts: string[];
  /** Every file of the folder the game reads a map's sky and clouds from. */
  skies: string[];
  /** The map's file holds its three sky names; a dungeon's may hold none, and none is ever added to a file. */
  skyNames: boolean;
  /** Why the layout cannot be shown or copied. */
  problem: string | null;
}

export interface Picture { width: number; height: number; rgba: Uint8Array }
/** The pictures asked for, null for one not drawn, and one line for each of those saying why. */
export interface Pictures { pictures: (Picture | null)[]; missing: string[] }

/** The answer's words when it ends before what it says it holds. */
export const CUT_SHORT = "The pictures' answer was cut short";

/** The answer's bytes: u32 count, then u32 width, u32 height and the RGBA each, then the lines as UTF-8. One that
 *  ends before the pictures it counts is refused whole, so no picture is ever drawn from fewer bytes than its size. */
export function readPictures(buf: ArrayBuffer): Pictures {
  const view = new DataView(buf), pictures: (Picture | null)[] = [];
  if (buf.byteLength < 4) throw new Error(CUT_SHORT);
  let at = 4;
  for (let i = 0, n = view.getUint32(0, true); i < n; i++) {
    if (at + 8 > buf.byteLength) throw new Error(CUT_SHORT);
    const width = view.getUint32(at, true), height = view.getUint32(at + 4, true), size = width * height * 4;
    if (at + 8 + size > buf.byteLength) throw new Error(CUT_SHORT);
    pictures.push(size > 0 ? { width, height, rgba: new Uint8Array(buf.slice(at + 8, at + 8 + size)) } : null);
    at += 8 + size;
  }
  const words = new TextDecoder().decode(buf.slice(at));
  return { pictures, missing: words ? words.split("\n") : [] };
}

export const waterApi = {
  /** The layout `name` as the client `archiveId` has it now, for the map at `entry`. */
  info: (archiveId: number, entry: number, name: string) => invoke<WaterInfo>("legacy_water_info", { archiveId, entry, name }),
  /** The pictures at `paths` (as the game reads them), no side over `most`. */
  pictures: async (archiveId: number, paths: string[], most: number): Promise<Pictures> => readPictures(await invoke<ArrayBuffer>("legacy_map_pictures", { archiveId, paths, most })),
};
