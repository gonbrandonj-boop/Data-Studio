// The asset index of an open client (legacy_assets.rs): its files by the folder the game reads each kind from, with
// the spellings the client really uses, and the file names that stand in more than one folder. Read only; the studio
// makes it once for the client and makes it again when the client's change list moves.

import { invoke } from "@tauri-apps/api/core";

/** A kind of file by the folder it is read from (assets.rs `Category`). */
export type AssetCategory =
  | "world" | "dungeon" | "field" | "building" | "shape" | "tree" | "grass" | "movingModel" | "movingBuilding" | "object"
  | "entityTexture" | "water" | "terrainDetail" | "effect" | "character" | "monster" | "npc" | "sky" | "sound" | "music" | "soundBack";

/** One way the client spells a category's folder (a root `data\` included), with its files. */
export interface AssetSpelling { path: string; files: number }

/** A category: the folder below the data root, how many files it has, and every spelling of it in this client. */
export interface AssetCategorySummary { category: AssetCategory; folder: string; files: number; spellings: AssetSpelling[] }

/** A file name that stands in more than one folder, with each file's entry and path. */
export interface AssetDuplicate { name: string; entries: number[]; paths: string[] }

export interface AssetsSummary {
  files: number;
  categories: AssetCategorySummary[];
  /** How many file names stand in more than one folder; `duplicates` lists the first of them. */
  duplicateNames: number;
  duplicates: AssetDuplicate[];
}

export const assetsApi = {
  summary: (archiveId: number) => invoke<AssetsSummary>("legacy_assets", { archiveId }),
};
