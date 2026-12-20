// The world editor's library (the Place panel): how many maps use each name, a map's effect sequences, and the hashes
// its thumbnails are kept by (src-tauri/src/commands/legacy_art.rs).

import { invoke } from "@tauri-apps/api/core";

/** Each list's names, lower case, with how many of the client's maps hold them. */
export interface ArtUse {
  maps: number;
  unread: string[];
  /** By list key: `place0`..`place6`, `objects`, `music`, `sounds`. */
  lists: Record<string, Record<string, number>>;
}

/** A map's effect file and its sequences by number; `problem` says why there are none. */
export interface Sequences {
  file: string;
  names: string[];
  problem: string | null;
}

/** A detail texture the map's terrain names that the client's terrain detail folder lacks: the slots that name it, the
 *  name as the map spells it, the file the game reads for it, and the client's files of that name in other folders
 *  (where the game does not read a terrain texture). */
export interface DetailMissing { slots: number[]; name: string; path: string; elsewhere: string[] }

/** For each model and effect sequence asked about, the texture files the client lacks; null: not told (the model is not
 *  there or does not read, or no such sequence). `terrain`: whatever was asked about, the map's terrain textures the
 *  client lacks. */
export interface TexturesMissing {
  models: (string[] | null)[];
  effects: (string[] | null)[];
  terrain: DetailMissing[];
}

/** A texture a model names, where the client would read it (null: the name gives no file), and whether it has it. */
export interface TextureUse { name: string; path: string | null; there: boolean }
/** What a model needs: its file (null for a list of no files) and the textures the file names; `problem`: why they
 *  are not told, for a file that is there and does not read. */
export interface Depends { file: string | null; there: boolean; problem: string | null; textures: TextureUse[] }

/** A file a map names: as the map spells it, where the client would read it, and whether the client has it. */
export interface FileUse { name: string; path: string; there: boolean }

/** The detail texture of one or more terrain slots: found in the terrain detail folder alone. */
export interface TerrainUse { slots: number[]; name: string; path: string; there: boolean }

/** The map's effect file and what the sequences its effect rows name draw with. `problem`: why that is not told, for
 *  a file that is there and does not read; `noSequence`: the sequences the rows name that the file does not have. */
export interface EffectUse { file: FileUse; problem: string | null; noSequence: number[]; textures: FileUse[]; meshes: FileUse[] }

/** What a map needs beside its models (legacy_art_map.rs). `effect` is null for a map that names no effect file. */
export interface MapDepends { terrain: TerrainUse[]; effect: EffectUse | null; music: FileUse[]; sounds: FileUse[] }

export const libraryApi = {
  /** What map `entry` needs beside its models, as the client's file names it now: its terrain textures, its effect
   *  file with what its rows draw with, its music and its sounds. */
  mapDepends: (archiveId: number, entry: number) => invoke<MapDepends>("legacy_art_map_depends", { archiveId, entry }),
  /** What each model (by list and name) of map `entry` needs to be drawn (legacy_art_textures.rs). At most 256. */
  depends: (archiveId: number, entry: number, models: { list: string; name: string }[]) => invoke<Depends[]>("legacy_art_depends", { archiveId, entry, models }),
  /** Read once for the client and kept. */
  use: (archiveId: number) => invoke<ArtUse>("legacy_art_use", { archiveId }),
  /** The client's world files that name `name` in list `list` (a key of `ArtUse.lists`), as the client names them:
   *  from the same reading as `use`. */
  maps: (archiveId: number, list: string, name: string) => invoke<string[]>("legacy_art_maps", { archiveId, list, name }),
  sequences: (archiveId: number, entry: number) => invoke<Sequences>("legacy_art_sequences", { archiveId, entry }),
  /** The textures the models (by list and name) and effect sequences would draw with on map `entry` that its client
   *  lacks (legacy_art_textures.rs). At most 256 of each. */
  missingTextures: (archiveId: number, entry: number, models: { list: string; name: string }[], sequences: number[]) =>
    invoke<TexturesMissing>("legacy_art_missing_textures", { archiveId, entry, models, sequences }),
  /** The SHA-256 of each entry as the client reads it now; null for one that does not read. At most 256 at once. */
  hashes: (archiveId: number, entries: number[]) => invoke<(string | null)[]>("legacy_art_hashes", { archiveId, entries }),
};
