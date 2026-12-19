// The dungeon builder: an old client's .DG edited piece by piece (src-tauri legacy/map_edit_dungeon.rs). As a .wld's
// edits, the panel keeps its edits as a list and each call applies them to the file as it is now; Undo drops the last.

import { invoke } from "@tauri-apps/api/core";
import type { ClientChanges } from "./editApi";

/** A piece: object `object` of octree node `node` (depth first), as the reader names it. */
export interface DungeonPiece {
  node: number;
  object: number;
  texture: string;
  meshes: number;
  vertices: number;
  triangles: number;
  /** The lightmap of its first mesh; null when it has none the client uses. */
  lightmap: number | null;
  min: [number, number, number];
  max: [number, number, number];
}

export type V3 = [number, number, number];

/** Pieces are named as the dungeon holds them after the edits before. */
export type DungeonOp =
  | { op: "move"; node: number; object: number; by: V3 }
  /** Quarter turns seen from above, about the middle of the piece's box. */
  | { op: "turn"; node: number; object: number; quarters: number }
  | { op: "delete"; node: number; object: number }
  /** A copy of a piece of the .DG at entry `from` (null: this one), its box's low corner at `at`. */
  | { op: "place"; from: number | null; fromName: string | null; source: { node: number; object: number; mesh: number | null }; at: V3; quarters: number; solid: boolean };

export interface DungeonView {
  title: string;
  seen: string;
  base: string;
  changed: boolean;
  notes: string[];
  pieces: DungeonPiece[];
  textures: string[];
  lightmaps: number;
  /** The lightmap files a save adds, brought with pieces of other dungeons. */
  newLightmaps: string[];
}

/** The builder's unsaved edits of one .DG as kept on disk (src-tauri legacy/map_edit_dungeon_draft.rs): `revision` 0
 *  and `draft` null when none was ever kept. */
export interface DungeonKeptDraft {
  name: string;
  revision: number;
  draft: unknown;
}

interface DungeonSaved {
  message: string;
  changes: ClientChanges | null;
}

export const dungeonApi = {
  edit: (archiveId: number, entry: number, name: string | null, base: string | null, ops: DungeonOp[]) =>
    invoke<DungeonView>("legacy_dungeon_edit", { archiveId, entry, name, base, ops }),
  /** Into the client's change list. */
  save: (archiveId: number, entry: number, name: string, seen: string, base: string, ops: DungeonOp[]) =>
    invoke<DungeonSaved>("legacy_dungeon_save", { archiveId, entry, name, seen, base, ops }),
  draft: (archiveId: number, name: string) => invoke<DungeonKeptDraft>("legacy_dungeon_draft", { archiveId, name }),
  /** Kept when the kept draft is still `revision`; else refused (`kept` false) and the kept one given. */
  putDraft: (archiveId: number, name: string, revision: number, draft: unknown) =>
    invoke<{ kept: boolean; draft: DungeonKeptDraft }>("legacy_dungeon_draft_put", { archiveId, name, revision, draft }),
};
