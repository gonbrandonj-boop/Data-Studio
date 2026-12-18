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

/** For each model and effect sequence asked about, the texture files the client lacks; null: not told (the model is not
 *  there or does not read, or no such sequence). */
export interface TexturesMissing {
  models: (string[] | null)[];
  effects: (string[] | null)[];
}

export const libraryApi = {
  /** Read once for the client and kept. */
  use: (archiveId: number) => invoke<ArtUse>("legacy_art_use", { archiveId }),
  sequences: (archiveId: number, entry: number) => invoke<Sequences>("legacy_art_sequences", { archiveId, entry }),
  /** The textures the models (by list and name) and effect sequences would draw with on map `entry` that its client
   *  lacks (legacy_art_textures.rs). At most 256 of each. */
  missingTextures: (archiveId: number, entry: number, models: { list: string; name: string }[], sequences: number[]) =>
    invoke<TexturesMissing>("legacy_art_missing_textures", { archiveId, entry, models, sequences }),
  /** The SHA-256 of each entry as the client reads it now; null for one that does not read. At most 256 at once. */
  hashes: (archiveId: number, entries: number[]) => invoke<(string | null)[]>("legacy_art_hashes", { archiveId, entries }),
};
