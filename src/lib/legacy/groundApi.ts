// A field's ground edited from the 3D view (src-tauri legacy/map_edit_ground.rs): brush and paint strokes are edits of a
// box of samples; roads and rivers, and the places a rule makes, are layers laid over the hand work, the latest edit of
// each line or rule winning. The lightmaps and the minimap are not rebuilt.

import { invoke } from "@tauri-apps/api/core";
import type { MapTerrain } from "../api";
import { coverWords, type CoverOp } from "./coverApi.ts";
import type { MapOp } from "./mapEditApi";

/** One place a rule makes: game x and z, its height above the ground, its turn in radians, and whether it was placed or
 *  moved by hand (a rule run again keeps it). `of`: which of the rule's models stands here (0 or none: its first). */
export interface GroundSpot { x: number; z: number; lift: number; turn: number; hand: boolean; of?: number }

export type GroundOp =
  /** What a brush stroke added to each height of the box from sample (x, z), `w` wide, row by row (-32768..32767). */
  | { op: "ground"; x: number; z: number; w: number; rise: number[]; follow: boolean }
  /** The slot of each sample of the box; 255 leaves it. */
  | { op: "paint"; x: number; z: number; w: number; slots: number[] }
  /** A road or river by its name: no points takes it away. */
  | { op: "line"; line: string; points: [number, number][]; width: number; depth: number; slot: number | null; follow: boolean }
  /** A rule's places of `name` in placement list `list`; `more`: the other models of a rule that places a group, a
   *  place's `of` naming which (1: the first of them). */
  | { op: "scatter"; rule: string; list: string; name: string; places: GroundSpot[]; more?: { list: string; name: string }[]; weights?: number[] }
  /** The coverage painted, or a ground slot changed (coverApi.ts). */
  | CoverOp;

export type LineOp = Extract<GroundOp, { op: "line" }>;
export type RuleOp = Extract<GroundOp, { op: "scatter" }>;

/** Whether `op` is an edit of the ground. */
export const isGround = (op: MapOp): op is GroundOp => op.op === "ground" || op.op === "paint" || op.op === "line" || op.op === "scatter" || op.op === "cover" || op.op === "layer";

/** What `op` does, in words. */
export function groundWords(op: GroundOp): string {
  switch (op.op) {
    case "ground":
      return `The ground shaped over ${op.w} by ${op.rise.length / op.w} samples from (${op.x}, ${op.z})`;
    case "paint":
      return `The ground painted over ${op.w} by ${op.slots.length / op.w} samples from (${op.x}, ${op.z})`;
    case "line":
      return op.points.length ? `Line ${op.line}: ${op.points.length} points, ${op.width} wide` : `Line ${op.line}: taken away`;
    case "scatter":
      return op.more?.length ? `Rule ${op.rule}: ${op.places.length} of ${op.more.length + 1} models (${op.name}, ...)` : `Rule ${op.rule}: ${op.places.length} of ${op.name} in ${op.list}`;
    case "cover":
    case "layer":
      return coverWords(op);
  }
}

/** The latest edit of each line and each rule in `ops`, in the order each was first made, as the Rust side lays them. */
export function latestLayers(ops: readonly MapOp[]): { lines: LineOp[]; rules: RuleOp[] } {
  const lines = new Map<string, LineOp>(), rules = new Map<string, RuleOp>();
  for (const op of ops) {
    if (op.op === "line") lines.set(op.line, op);
    if (op.op === "scatter") rules.set(op.rule, op);
  }
  return { lines: [...lines.values()].filter((l) => l.points.length), rules: [...rules.values()].filter((r) => r.places.length) };
}

export const groundApi = {
  /** The field's ground with the tab's edits `ops`, as `mapsApi.terrain` gives it. */
  edited: async (archiveId: number, entry: number, base: string | null, ops: MapOp[]): Promise<MapTerrain | null> => {
    const buf = await invoke<ArrayBuffer>("legacy_map_ground_edit", { archiveId, entry, base, ops });
    if (buf.byteLength < 8) return null;
    const [side, extent] = new Uint32Array(buf, 0, 2) as unknown as [number, number];
    const n = side * side;
    return { side, extent, heights: new Float32Array(buf.slice(8, 8 + n * 4)), materials: new Uint8Array(buf.slice(8 + n * 4, 8 + n * 5)) };
  },
};
