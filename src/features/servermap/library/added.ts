// An effect, music zone or sound the library adds after the last of its list, drawn over the page's document as the
// backend writes it (world_write/added.rs `add_row`), so it shows and can be moved at once. Pure: no imports but types.

import type { MapOp } from "../../../lib/legacy/mapEditApi";
import type { V3, WorldDoc } from "../../world/mapModel";

type Sounds = Pick<WorldDoc, "musicAssets" | "musicZones" | "soundAssets" | "sounds">;

/** As added.rs: a sound's radius, and a music zone's half side and height below and above, when no row is copied. */
const SOUND_RADIUS = 10, MUSIC_HALF = 32, MUSIC_BELOW = 50, MUSIC_ABOVE = 200;

const f = Math.fround;
const v3 = (x: number, y: number, z: number): V3 => ({ x: f(x), y: f(y), z: f(z) });

/** The index of `name` in `names` (any case), and the names with it after the last when they do not hold it. */
function named(names: readonly string[], name: string): [number, string[]] {
  const found = names.findIndex((n) => n.toLowerCase() === name.toLowerCase());
  return found >= 0 ? [found, names as string[]] : [names.length, [...names, name]];
}

/** A place given as nine numbers (position, forward, up), or null. */
function placeOf(op: Extract<MapOp, { op: "add" }>): number[] | null {
  const p = op.place ?? [0, 0, 0, 0, 0, 1, 0, 1, 0];
  return p.length === 9 && p.every((v) => Number.isFinite(v)) ? p : null;
}

/** `doc` with `op`'s effect added (move3d `withMoves` draws it); `doc` itself for any other edit, or one refused. */
export function withEffect<D extends Pick<WorldDoc, "effects">>(doc: D, op: MapOp): D {
  if (op.op !== "add" || op.list !== "effects") return doc;
  const p = placeOf(op), text = op.name.trim(), sequence = Number(text);
  if (!p || !/^\d+$/.test(text) || sequence > 0x7fffffff) return doc;
  return { ...doc, effects: [...doc.effects, { position: v3(p[0]!, p[1]!, p[2]!), forward: v3(p[3]!, p[4]!, p[5]!), up: v3(p[6]!, p[7]!, p[8]!), sequence }] };
}

/** `rows` with `op`'s music zone or sound added (`atmosphereOf` draws them, before their moves); `rows` itself for any
 *  other edit, or one refused. */
export function withSound<D extends Sounds>(rows: D, op: MapOp): D {
  if (op.op !== "add" || (op.list !== "music" && op.list !== "sounds") || !op.name) return rows;
  const p = placeOf(op);
  if (!p) return rows;
  const [x, y, z] = p as [number, number, number];
  if (op.list === "sounds") {
    const like = op.like === null ? undefined : rows.sounds[op.like];
    if (op.like !== null && !like) return rows;
    const [asset, soundAssets] = named(rows.soundAssets, op.name);
    return { ...rows, soundAssets, sounds: [...rows.sounds, { asset, center: v3(x, y, z), radius: like?.radius ?? SOUND_RADIUS }] };
  }
  const like = op.like === null ? undefined : rows.musicZones[op.like];
  if (op.like !== null && !like) return rows;
  const [asset, musicAssets] = named(rows.musicAssets, op.name);
  const hx = like ? (like.maximum.x - like.minimum.x) / 2 : MUSIC_HALF, hz = like ? (like.maximum.z - like.minimum.z) / 2 : MUSIC_HALF;
  const low = like ? like.minimum.y : y - MUSIC_BELOW, high = like ? like.maximum.y : y + MUSIC_ABOVE;
  const zone = { minimum: v3(x - hx, low, z - hz), maximum: v3(x + hx, high, z + hz), angle: like?.angle ?? 0, asset, originalValue: like?.originalValue ?? 0 };
  return { ...rows, musicAssets, musicZones: [...rows.musicZones, zone] };
}
