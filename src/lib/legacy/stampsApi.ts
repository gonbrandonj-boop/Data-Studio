// A client's stamps, the copies linked to them on a map, and a .glb or .obj made into a static model of the client's change list
// (src-tauri commands/world_stamps.rs, crates/studio-world stamps.rs, linked.rs, model_import.rs).

import { invoke } from "@tauri-apps/api/core";
import type { ClientChanges } from "./editApi";
import type { MapRef } from "./worldApi";
import type { Body } from "../../features/servermap/stamps/stampRows";
import type { CopyRows } from "../../features/servermap/stamps/linkedRows";

export interface StampVersion { version: number; at: number; rows: Body }
/** `kind`: what it is (a village, a camp, a forest cluster), to find it by; none when not said. */
export interface Stamp { id: number; name: string; made: number; version: number; picture: string | null; kind?: string | null; versions: StampVersion[] }
/** `id` 0: a new copy. `turn`: quarter turns. `cut`: why it no longer follows its stamp. */
export interface LinkedCopy { id: number; stamp: number; version: number; at: [number, number, number]; turn: number; rows: CopyRows; cut?: string | null }
export interface ModelImported { name: string; list: number; vertices: number; triangles: number; notes: string[]; changes: ClientChanges }

export const stampsApi = {
  list: (map: MapRef) => invoke<Stamp[]>("world_stamps", { map }),
  /** With `id`, a new version of that stamp. */
  save: (map: MapRef, id: number | null, name: string, picture: string | null, rows: Body, kind: string | null = null) => invoke<Stamp[]>("world_stamp_save", { map, id, name, kind, picture, rows }),
  set: (map: MapRef, id: number, name: string | null, remove: boolean) => invoke<Stamp[]>("world_stamp_set", { map, id, name, remove }),
  linked: (map: MapRef) => invoke<LinkedCopy[]>("world_linked", { map }),
  linkedPut: (map: MapRef, copy: LinkedCopy) => invoke<LinkedCopy[]>("world_linked_put", { map, copy }),
  linkedRemove: (map: MapRef, id: number) => invoke<LinkedCopy[]>("world_linked_remove", { map, id }),
  modelImport: (map: MapRef, path: string, list: number) => invoke<ModelImported>("world_model_import", { map, path, list }),
};

/** Said to every open map when a stamp changes, so that their linked copies follow it. */
export const STAMPS_CHANGED = "studio:stamps-changed";
export const stampsChanged = () => window.dispatchEvent(new CustomEvent(STAMPS_CHANGED));
