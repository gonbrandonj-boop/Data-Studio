// An old client's mesh viewer's rules: the readers a file may be read with by hand, the Box,
// and the first and third person walk. Pure: no React, no three.js, no Tauri.

import type { ModelInfo } from "../../lib/api";
import type { MeshReader } from "../../lib/legacy/modelsApi";
import { formatCount } from "../../lib/format.ts";

export const READER_LABEL: Record<MeshReader, string> = {
  character: "Character mesh",
  cloth: "Cloak cloth",
  item: "Item mesh",
  static: "Static model",
  morph: "Vertex-frame model",
  dungeon: "Dungeon",
};

export { readerOfName } from "./meshNames.ts";

/** The readers a file may be read with: a .3DC or .3DO by any of the client's three character-asset readers (the
 *  old tools' raw format choice); any other by its own only. */
export function readersFor(byPath: MeshReader | null): MeshReader[] {
  const characterAssets: MeshReader[] = ["character", "cloth", "item"];
  if (byPath === null || characterAssets.includes(byPath)) return characterAssets;
  return [byPath];
}

const fixed = (v: number) => (Number.isInteger(v) ? String(v) : v.toFixed(3));
const triple = (v: readonly number[]) => v.map(fixed).join(", ");

/** The Box: counts and the bounding box, as lines. */
export function boxLines(info: ModelInfo): string[] {
  const vertices = info.meshes.reduce((n, m) => n + m.vertices, 0);
  const triangles = info.meshes.reduce((n, m) => n + m.triangles, 0);
  const lines = [
    `${formatCount(info.meshes.length)} meshes, ${formatCount(vertices)} vertices, ${formatCount(triangles)} triangles`,
    `${formatCount(info.textures.length)} textures${info.joints ? `, ${formatCount(info.joints)} bones` : ""}`,
  ];
  if (info.morph) lines.push(`${formatCount(info.morph.frameCount)} frames of ${info.morph.frameMilliseconds} ms`);
  if (info.bounds) {
    const [lo, hi] = info.bounds;
    lines.push(`Box ${triple(lo)} to ${triple(hi)}`, `Size ${triple(hi.map((h, i) => h - lo[i]!))}`);
  }
  return lines;
}

/** Where one walks and where one looks: yaw turns about the up axis (0 looks down -z), pitch up and down. */
export interface Walker {
  x: number;
  y: number;
  z: number;
  yaw: number;
  pitch: number;
}

export interface Keys {
  forward: boolean;
  back: boolean;
  left: boolean;
  right: boolean;
  up: boolean;
  down: boolean;
}

export const NO_KEYS: Keys = { forward: false, back: false, left: false, right: false, up: false, down: false };

/** The keys held, by `KeyboardEvent.code`: W A S D or the arrows walk, E and Q rise and sink. */
export function keyOf(code: string): keyof Keys | null {
  const map: Record<string, keyof Keys> = {
    KeyW: "forward", ArrowUp: "forward", KeyS: "back", ArrowDown: "back",
    KeyA: "left", ArrowLeft: "left", KeyD: "right", ArrowRight: "right",
    KeyE: "up", KeyQ: "down",
  };
  return map[code] ?? null;
}

const LIMIT = Math.PI / 2 - 0.01;

/** `w` turned by a pointer move of `dx`, `dy` pixels: right turns right, up looks up; the pitch stops short of straight. */
export function look(w: Walker, dx: number, dy: number, perPixel = 0.005): Walker {
  return { ...w, yaw: w.yaw - dx * perPixel, pitch: Math.max(-LIMIT, Math.min(LIMIT, w.pitch - dy * perPixel)) };
}

/** `w` after `seconds` at `speed` units a second with `keys` held: level, along where it looks. */
export function step(w: Walker, keys: Keys, seconds: number, speed: number): Walker {
  const along = Number(keys.forward) - Number(keys.back);
  const across = Number(keys.right) - Number(keys.left);
  const rise = Number(keys.up) - Number(keys.down);
  const d = seconds * speed;
  const [sin, cos] = [Math.sin(w.yaw), Math.cos(w.yaw)];
  // Forward is (-sin, -cos) on x and z; right is (cos, -sin).
  return {
    ...w,
    x: w.x + d * (-sin * along + cos * across),
    y: w.y + d * rise,
    z: w.z + d * (-cos * along - sin * across),
  };
}

/** Where `w` looks from and at: its eye in first person; behind and above it, looking at it, in third. */
export function eye(w: Walker, third: boolean, distance: number): { from: [number, number, number]; at: [number, number, number] } {
  const dir: [number, number, number] = [-Math.sin(w.yaw) * Math.cos(w.pitch), Math.sin(w.pitch), -Math.cos(w.yaw) * Math.cos(w.pitch)];
  if (!third) return { from: [w.x, w.y, w.z], at: [w.x + dir[0], w.y + dir[1], w.z + dir[2]] };
  return { from: [w.x - dir[0] * distance, w.y - dir[1] * distance + distance * 0.3, w.z - dir[2] * distance], at: [w.x, w.y, w.z] };
}

/** Where a walk starts: at the box's near edge, at a person's height above its floor, looking in across it. */
export function startOf(bounds: ModelInfo["bounds"]): Walker {
  if (!bounds) return { x: 0, y: 1.7, z: 5, yaw: 0, pitch: 0 };
  const [lo, hi] = bounds;
  const size = Math.max(hi[0] - lo[0], hi[1] - lo[1], hi[2] - lo[2], 1);
  return { x: (lo[0] + hi[0]) / 2, y: lo[1] + Math.min(1.7, size / 4), z: hi[2] + size * 0.1, yaw: 0, pitch: 0 };
}
