// A dungeon's floors (src-tauri legacy/map_edit_dungeon_floor.rs): the triangles of an old client's .DG that a thing
// can stand on, its storeys and its small map. The backend reads which triangles are floor (the collision's where it
// has any, else what is drawn) and what each is; the view only looks them up. Nothing here writes the .DG.

import { invoke } from "@tauri-apps/api/core";

/** Which of the file's triangles the floors are read from. */
/** `both`: the collision, and what is drawn in the nodes that have no collision of their own. */
export type FloorSource = "collision" | "drawn" | "both";

/** What a triangle is: level floor, a slope that can be stood on, a wall, a ceiling. */
export const FLAT = 0, SLOPE = 1, WALL = 2, CEILING = 3;

/** A storey: the height of its floor and its band of heights, `from` up to `to`; `area` of floor in square steps. */
export interface FloorLevel { floor: number; from: number; to: number; area: number }

export interface FloorCounts { nodes: number; nodesWithCollision: number; collision: number; collisionWalkable: number; drawn: number; drawnUnverified: number }

export interface DungeonFloors {
  title: string;
  source: FloorSource;
  levels: FloorLevel[];
  counts: FloorCounts;
  /** The box of every triangle given; null without one. */
  bounds: [[number, number, number], [number, number, number]] | null;
  /** Nine numbers a triangle: its three corners, in the game's steps. */
  triangles: Float32Array;
  /** A byte a triangle: FLAT, SLOPE, WALL or CEILING. */
  kinds: Uint8Array;
}

/** A small map: `side` by `side` RGBA, the first row the far edge (the largest z), of the square of the map from
 *  (`x`, `z`), `size` steps wide. */
export interface FloorMinimap { side: number; x: number; z: number; size: number; rgba: Uint8ClampedArray }

/** The answer's bytes: u32 the JSON's length, the JSON padded to 4 bytes, nine f32 a triangle, a byte a triangle. */
export function readFloors(buf: ArrayBuffer): DungeonFloors {
  const view = new DataView(buf), json = view.getUint32(0, true), at = 4 + json + ((4 - (json % 4)) % 4);
  const head = JSON.parse(new TextDecoder().decode(new Uint8Array(buf, 4, json))) as Omit<DungeonFloors, "triangles" | "kinds"> & { triangles: number };
  const n = head.triangles;
  if (!Number.isInteger(n) || n < 0 || buf.byteLength < at + n * 37) throw new Error("The dungeon's floors came back cut short");
  return { ...head, triangles: new Float32Array(buf.slice(at, at + n * 36)), kinds: new Uint8Array(buf.slice(at + n * 36, at + n * 37)) };
}

export function readMinimap(buf: ArrayBuffer): FloorMinimap {
  const view = new DataView(buf), side = view.getUint32(0, true);
  if (buf.byteLength !== 16 + side * side * 4) throw new Error("The small map came back cut short");
  return { side, x: view.getFloat32(4, true), z: view.getFloat32(8, true), size: view.getFloat32(12, true), rgba: new Uint8ClampedArray(buf.slice(16)) };
}

export const floorsApi = {
  /** The floors of the .DG at `entry`, read from `source` (null: the collision where any can be stood on, else what
   *  is drawn). */
  read: async (archiveId: number, entry: number, source: FloorSource | null): Promise<DungeonFloors> => readFloors(await invoke<ArrayBuffer>("legacy_dungeon_floors", { archiveId, entry, source })),
  /** The floors between the heights `from` and `to`, from above. */
  minimap: async (archiveId: number, entry: number, source: FloorSource | null, from: number, to: number, side: number): Promise<FloorMinimap> =>
    readMinimap(await invoke<ArrayBuffer>("legacy_dungeon_minimap", { archiveId, entry, source, from, to, side })),
  /** The same picture saved as a PNG at `path`, the save dialog's choice. The bytes written. */
  minimapSave: (archiveId: number, entry: number, source: FloorSource | null, from: number, to: number, side: number, path: string) =>
    invoke<number>("legacy_dungeon_minimap_save", { archiveId, entry, source, from, to, side, path }),
};
