// The map tab's proof tools kept in the map's own folder (src-tauri commands/world_proof.rs): what changed between two
// versions with where it stands, camera spots, and the "walked since edit" mark.
import { invoke } from "@tauri-apps/api/core";
import type { Half, MapRef } from "../../../lib/legacy/worldApi.ts";

export type How = "moved" | "appeared" | "gone" | "changed";
/** A row not as it was: `row` its row now (before, for one gone); `from`, `to` where it stood and stands (x, z). */
export interface Moved { list: string; label: string; row: number | null; how: How; from: [number, number] | null; to: [number, number] | null }
export interface Diffed { half: Half; items: Moved[]; more: number; problem: string | null }
/** A named view: the camera's place (the game's x, y, z) and its turn (three.js's quaternion). */
export interface Spot { id: number; name: string; at: [number, number, number]; turn: [number, number, number, number] }
/** When an edit that matters was last saved and what it changed, and when the map was last walked (ms since 1970). */
export interface Mark { edited: number | null; what: string[]; walked: number | null }
export interface WalkedRow { number: number; mark: Mark | null; problem: string | null }

/** Edited after it was last walked. */
export const isRed = (m: Mark | null | undefined): boolean => !!m && m.edited !== null && (m.walked === null || m.walked < m.edited);

/** Said when a record of the map's history was kept (useWorldRecord), so the walked mark is read again. */
export const RECORDED = "studio:world-recorded";

export const proofApi = {
  /** `to` null: the map now. */
  diff: (map: MapRef, from: number, to: number | null) => invoke<Diffed[]>("world_diff", { map, from, to }),
  spots: (map: MapRef) => invoke<Spot[]>("world_spots", { map }),
  spotAdd: (map: MapRef, name: string, at: Spot["at"], turn: Spot["turn"]) => invoke<Spot[]>("world_spot_add", { map, name, at, turn }),
  spotRemove: (map: MapRef, id: number) => invoke<Spot[]>("world_spot_remove", { map, id }),
  walked: (map: MapRef) => invoke<Mark>("world_walked", { map }),
  walkedNow: (map: MapRef) => invoke<Mark>("world_walked_now", { map }),
  walkedList: (archiveId: number) => invoke<WalkedRow[]>("world_walked_list", { archiveId }),
};
