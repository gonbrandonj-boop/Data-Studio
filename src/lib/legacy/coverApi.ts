// A field's coverage textures and its ground slots, edited from the 3D view (src-tauri legacy/map_edit_cover.rs). The
// coverage of a slot on a tile is the client's own world\Field\<map>\<map>_<rowZ><colX>_A<slot>.dds: its alpha is how
// much of the slot's detail texture the game draws there, its colour is added to that texture (FORMAT_SPEC.md, "A
// field's coverage and light textures"). The light textures are read to draw the ground as the game lights it.

import { invoke } from "@tauri-apps/api/core";
import type { GroundSlot } from "./mapsApi";

/** The ground slots the client draws: 0 to 7. */
export const SLOTS = 8;
/** A tile's side in game units. */
export const TILE = 1024;
/** An alpha that leaves its texel as it is. */
export const KEEP_ALPHA = -1;

/** The alpha of slot `slot` over a box of texels counted over the whole map at `side` texels a tile, `w` across, row
 *  by row; -1 leaves a texel. */
export interface Cover { slot: number; side: number; x: number; z: number; w: number; alpha: number[] }

export type CoverOp =
  /** One stroke of the coverage brush: the alpha it left on each slot it touched, and the samples of the map's slot
   *  grid it named the slot at so the client draws it there (255 leaves a sample). */
  | { op: "cover"; covers: Cover[]; grid?: { x: number; z: number; w: number; slots: number[] } }
  /** A ground slot given a texture and a tile size; with no texture, the slot's texture taken out. */
  | { op: "layer"; slot: number; texture?: string; tile?: number };

/** A field's coverage as read, with a tab's strokes laid on it. */
export interface Coverage {
  /** Tiles a side; 0: the client has no coverage for the field. */
  n: number;
  /** Texels a tile side. */
  side: number;
  /** By tile * 8 + slot (tiles row by row, the row along z): how the file holds its alpha (0: no file, 1: four bits a
   *  texel, 2: two ends and the steps between). */
  forms: Uint8Array;
  /** By tile * 8 + slot: the picture as RGBA, row by row from the tile's low z; null where there is no file. */
  planes: (Uint8Array | null)[];
}

/** A field's light textures as sent (no side over 512), by tile; null where there is none or it does not read. */
export interface Lights { n: number; tiles: ({ width: number; height: number; rgba: Uint8Array } | null)[]; unread: string[] }

/** What a stroke of the coverage brush did, in words. */
export function coverWords(op: CoverOp): string {
  if (op.op === "layer") return op.texture ? `Ground slot ${op.slot + 1}: ${op.texture}, repeated every ${op.tile} units` : `Ground slot ${op.slot + 1}: its texture taken out`;
  const slots = [...new Set(op.covers.map((c) => c.slot + 1))].sort((a, b) => a - b);
  return `Coverage painted on slot${slots.length === 1 ? "" : "s"} ${slots.join(", ")}${op.grid ? ", with the slot grid naming it" : ""}`;
}

/** A ground slot as the map names it. */
export interface SlotLayer { texture: string; tileSize: number; associatedReference: string }

/** The map's ground slots with the tab's slot edits `ops`, as the Rust side applies them (world_write/layers.rs): a
 *  slot given a texture keeps its associated reference, the next slot is added after the last, and a slot taken out
 *  keeps its place with nothing in it. */
export function layersWith<L extends SlotLayer>(layers: readonly L[], ops: readonly { op: string }[]): SlotLayer[] {
  const out: SlotLayer[] = layers.map((l) => ({ texture: l.texture, tileSize: l.tileSize, associatedReference: l.associatedReference }));
  for (const op of ops as readonly CoverOp[]) {
    if (op.op !== "layer" || op.slot < 0 || op.slot > out.length || op.slot >= SLOTS) continue;
    if (op.texture) out[op.slot] = { texture: op.texture, tileSize: op.tile ?? 0, associatedReference: out[op.slot]?.associatedReference ?? "" };
    else if (out[op.slot]) out[op.slot] = { texture: "", tileSize: 0, associatedReference: "" };
  }
  return out;
}

/** Reads `legacy_map_coverage`'s answer. */
export function readCoverage(buf: ArrayBuffer): Coverage {
  const view = new DataView(buf), n = buf.byteLength >= 8 ? view.getUint32(0, true) : 0, side = n ? view.getUint32(4, true) : 0;
  const forms = new Uint8Array(buf.slice(8, 8 + n * n * SLOTS)), size = side * side * 4;
  let at = 8 + forms.length;
  const planes = [...forms].map((form) => {
    if (!form) return null;
    const plane = new Uint8Array(buf.slice(at, at + size));
    at += size;
    return plane;
  });
  return { n, side, forms, planes };
}

/** Reads `legacy_map_lights`'s answer. */
export function readLights(buf: ArrayBuffer): Lights {
  const view = new DataView(buf), n = buf.byteLength >= 4 ? view.getUint32(0, true) : 0, tiles: Lights["tiles"] = [];
  let at = 4;
  for (let i = 0; i < n * n; i++) {
    const width = view.getUint32(at, true), height = view.getUint32(at + 4, true), size = width * height * 4;
    tiles.push(size ? { width, height, rgba: new Uint8Array(buf.slice(at + 8, at + 8 + size)) } : null);
    at += 8 + size;
  }
  const words = new TextDecoder().decode(buf.slice(at));
  return { n, tiles, unread: words ? words.split("\n") : [] };
}

/** Reads `legacy_map_details`'s answer: each name's picture (null: not drawn), and why for those not drawn. */
export function readDetails(buf: ArrayBuffer): { pictures: GroundSlot["picture"][]; missing: string[] } {
  const view = new DataView(buf), n = buf.byteLength >= 4 ? view.getUint32(0, true) : 0, pictures: GroundSlot["picture"][] = [];
  let at = 4;
  for (let i = 0; i < n; i++) {
    const width = view.getUint32(at, true), height = view.getUint32(at + 4, true), size = width * height * 4;
    pictures.push(size ? { width, height, rgba: new Uint8Array(buf.slice(at + 8, at + 8 + size)) } : null);
    at += 8 + size;
  }
  const words = new TextDecoder().decode(buf.slice(at));
  return { pictures, missing: words ? words.split("\n") : [] };
}

/** `text` as the hex of its UTF-8: a path sent in a header, which holds plain characters only. */
const hexOf = (text: string) => [...new TextEncoder().encode(text)].map((b) => b.toString(16).padStart(2, "0")).join("");

export const coverApi = {
  /** The coverage of the field at `entry` with the strokes of the tab's edits `ops`. */
  coverage: async (archiveId: number, entry: number, ops: unknown[]): Promise<Coverage> => readCoverage(await invoke<ArrayBuffer>("legacy_map_coverage", { archiveId, entry, ops })),
  /** The light textures of the field at `entry`. */
  lights: async (archiveId: number, entry: number): Promise<Lights> => readLights(await invoke<ArrayBuffer>("legacy_map_lights", { archiveId, entry })),
  /** The detail textures the client draws for the names a ground slot would hold, no side over 256. */
  details: async (archiveId: number, names: string[]) => readDetails(await invoke<ArrayBuffer>("legacy_map_details", { archiveId, names })),
  /** Saves a baked ground (`side` by `side` RGBA) as a PNG at `path`, the save dialog's choice. The bytes written. */
  bakeSave: (path: string, side: number, rgba: Uint8Array) => invoke<number>("legacy_map_bake_save", rgba, { headers: { side: String(side), path: hexOf(path) } }),
};
