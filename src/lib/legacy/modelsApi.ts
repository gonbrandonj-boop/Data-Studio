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

/** A vertex-frame model's frames: the file's milliseconds a frame, and frame after frame each mesh's positions and normals. */
export interface VaniFrames { milliseconds: number; frames: { positions: Float32Array; normals: Float32Array }[][] }

/** A body's poses through a clip: pose k is the game's frame `k * step` of its `frames`; each pose gives every mesh's
 *  positions and normals. */
export interface ClipPoses { frames: number; step: number; poses: { positions: Float32Array; normals: Float32Array }[][] }

/** The answer of `legacy_model_frames` or `legacy_model_clip_poses` from `at` on: `meshes` vertex counts, then `count` times
 *  every mesh's positions and normals. */
function buffersOf(buf: ArrayBuffer, at: number, meshes: number, count: number) {
  // The counts are the answer's own words: nothing is made from them before the answer is seen to hold what they say.
  const short = () => new Error("the answer does not hold the frames it says it has");
  if (at + meshes * 4 > buf.byteLength) throw short();
  const view = new DataView(buf), sizes = Array.from({ length: meshes }, (_, k) => view.getUint32(at + k * 4, true) * 3);
  at += meshes * 4;
  const each = sizes.reduce((sum, n) => sum + n * 8, 0);
  if (each === 0) return []; // no vertex in any mesh: nothing to play
  if (at + each * count !== buf.byteLength) throw short();
  const take = (n: number) => new Float32Array(buf.slice(at, (at += n * 4)));
  return Array.from({ length: count }, () => sizes.map((n) => ({ positions: take(n), normals: take(n) })));
}

/** One collision mesh of a static model, in the client's space: three numbers a position, three indices a triangle. */
export interface CollisionMesh { positions: number[]; indices: number[] }
/** A file's collision meshes, or why it gave none (`problem`). A file that is no .SMOD gives none and no problem. */
export interface FileCollision { meshes: CollisionMesh[]; problem: string | null }

export const modelsApi = {
  /** The collision meshes of the static models at `entries`, in that order: what the game's world view collides with
   *  and never draws. At most 4,096 entries a call. */
  collision: (archiveId: number, entries: number[]) => invoke<FileCollision[]>("legacy_model_collision", { archiveId, entries }),
  /** `reader`: one chosen by hand instead of the path's. */
  open: (archiveId: number, entry: number, reader?: MeshReader) => invoke<LegacyModel>("legacy_model_open", { archiveId, entry, reader: reader ?? null }),
  /** The alpha byte of the row that draws the mesh (`alphaCut`), for a mesh shown already; null when no row does. */
  alpha: (archiveId: number, entry: number, reader: MeshReader) => invoke<number | null>("legacy_model_alpha", { archiveId, entry, reader }),
  /** Makes `frame` the VANI's shown frame: api.modelFrame(modelId, null, null) gives it. */
  frame: (modelId: number, frame: number) => invoke<void>("legacy_model_frame", { modelId, frame }),
  /** Every frame of an open VANI: per frame and mesh the positions and the normals, as api.modelFrame gives one frame's. */
  frames: async (modelId: number): Promise<VaniFrames> => {
    const buf = await invoke<ArrayBuffer>("legacy_model_frames", { modelId });
    const view = new DataView(buf);
    return { milliseconds: view.getInt32(4, true), frames: buffersOf(buf, 12, view.getUint32(8, true), view.getUint32(0, true)) };
  },
  /** At most `most` poses of the parts of a monster or NPC through `clip`, read and posed once for all of them. */
  clipPoses: async (archiveId: number, parts: unknown[], clip: string, most: number): Promise<ClipPoses> => {
    const buf = await invoke<ArrayBuffer>("legacy_model_clip_poses", { archiveId, parts, clip, most });
    const view = new DataView(buf);
    return { frames: view.getUint32(4, true), step: view.getUint32(8, true), poses: buffersOf(buf, 16, view.getUint32(12, true), view.getUint32(0, true)) };
  },
  /** Copy as text: every vertex and triangle as the client reads them. */
  text: (archiveId: number, entry: number, reader: MeshReader, frame: number) => invoke<string>("legacy_model_text", { archiveId, entry, reader, frame }),
  /** Another texture: the client's file `path` on every mesh. */
  texture: (modelId: number, path: string) => invoke<ModelInfo>("legacy_model_texture", { modelId, path, slot: null }),
  /** An .EFT, .3DE or .Seff in the effect inspector: api.modelFrame and api.modelClose work on it. */
  effect: (archiveId: number, entry: number) => invoke<ModelInfo>("legacy_effect_open", { archiveId, entry }),
};
