// An old client's meshes: .3DC, .3DO, .SMOD, .VANI and .DG read as the client reads them. Each
// opened is a model viewer document: api.modelFrame, api.modelTexture and api.modelClose work on it.

import { invoke } from "@tauri-apps/api/core";
import type { ModelInfo } from "../api";

/** The client's readers: a character mesh, a cloak's cloth, an item mesh, a static model, a vertex-frame model, a dungeon. */
export type MeshReader = "character" | "cloth" | "item" | "static" | "morph" | "dungeon";

export interface LegacyModel {
  info: ModelInfo;
  /** The reader that read it. */
  reader: MeshReader;
  /** The one its path gives; null when none does. */
  byPath: MeshReader | null;
}

export const modelsApi = {
  /** `reader`: one chosen by hand instead of the path's. */
  open: (archiveId: number, entry: number, reader?: MeshReader) => invoke<LegacyModel>("legacy_model_open", { archiveId, entry, reader: reader ?? null }),
  /** The alpha byte of the row that draws the mesh (`alphaCut`), for a mesh shown already; null when no row does. */
  alpha: (archiveId: number, entry: number, reader: MeshReader) => invoke<number | null>("legacy_model_alpha", { archiveId, entry, reader }),
  /** Makes `frame` the VANI's shown frame: api.modelFrame(modelId, null, null) gives it. */
  frame: (modelId: number, frame: number) => invoke<void>("legacy_model_frame", { modelId, frame }),
  /** Copy as text: every vertex and triangle as the client reads them. */
  text: (archiveId: number, entry: number, reader: MeshReader, frame: number) => invoke<string>("legacy_model_text", { archiveId, entry, reader, frame }),
  /** Another texture: the client's file `path` on every mesh. */
  texture: (modelId: number, path: string) => invoke<ModelInfo>("legacy_model_texture", { modelId, path, slot: null }),
  /** An .EFT, .3DE or .Seff in the effect inspector: api.modelFrame and api.modelClose work on it. */
  effect: (archiveId: number, entry: number) => invoke<ModelInfo>("legacy_effect_open", { archiveId, entry }),
};
