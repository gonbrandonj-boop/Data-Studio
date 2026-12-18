// An effect, music zone or sound the library adds after the last of its list, and a sound zone or named box drawn on the
// ground (world_write/added_boxes.rs), drawn over the page's document as the backend writes them (world_write/added.rs
// `add_row`), so they show and can be moved at once. Pure: no imports but types.

import type { MapOp } from "../../../lib/legacy/mapEditApi";
import type { V3, WorldDoc } from "../../world/mapModel";

type Sounds = Pick<WorldDoc, "musicAssets" | "musicZones" | "soundAssets" | "soundZones" | "sounds">;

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
  if ((op.op === "addBox" || op.op === "removeRow") && op.list === "soundZones") return withZone(rows, op);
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

/** The most sounds a zone plays (added_boxes.rs `ZONE_SOUNDS`). */
export const ZONE_SOUNDS = 4;
/** A box drawn on the ground reaches this far below and above it, as a new music zone does. */
const BOX_BELOW = MUSIC_BELOW, BOX_ABOVE = MUSIC_ABOVE;
/** Control characters: no name of the client's holds one (world_write.rs `check_name`). */
const CONTROL = /[\u0000-\u001f\u007f]/;

/** `rows` with `op`'s sound zone added after the last (its new sound names after theirs), or zone `op.row` taken out. */
function withZone<D extends Sounds>(rows: D, op: Extract<MapOp, { op: "addBox" | "removeRow" }>): D {
  if (op.op === "removeRow") return rows.soundZones[op.row] ? { ...rows, soundZones: rows.soundZones.filter((_, i) => i !== op.row) } : rows;
  if (typeof boxWhy(op) === "string") return rows;
  let soundAssets: string[] = rows.soundAssets as string[];
  const sounds = op.names.map((n) => {
    const [index, names] = named(soundAssets, n);
    soundAssets = names;
    return index;
  });
  const zone = { minimum: v3(op.minimum[0]!, op.minimum[1]!, op.minimum[2]!), maximum: v3(op.maximum[0]!, op.maximum[1]!, op.maximum[2]!), sounds };
  return { ...rows, soundAssets, soundZones: [...rows.soundZones, zone] };
}

/** `doc` with `op`'s named box added after the last, or any box taken out (the save re-points the label files);
 *  `doc` itself for any other edit. */
export function withNamedBox<D extends Pick<WorldDoc, "namedBoxes">>(doc: D, op: MapOp): D {
  if (op.op === "removeRow" && op.list === "areas") return op.row >= 0 && op.row < doc.namedBoxes.length ? { ...doc, namedBoxes: doc.namedBoxes.filter((_, i) => i !== op.row) } : doc;
  if (op.op !== "addBox" || op.list !== "areas" || typeof boxWhy(op) === "string") return doc;
  const box = { minimum: v3(op.minimum[0]!, op.minimum[1]!, op.minimum[2]!), maximum: v3(op.maximum[0]!, op.maximum[1]!, op.maximum[2]!), angle: 0, name: op.names[0]!, type: op.kind ?? 0 };
  return { ...doc, namedBoxes: [...doc.namedBoxes, box] };
}

/** Why the backend would refuse `op` (added_boxes.rs), or the op. */
function boxWhy(op: Extract<MapOp, { op: "addBox" }>): string | MapOp {
  const corners = [...op.minimum, ...op.maximum];
  if (op.minimum.length !== 3 || op.maximum.length !== 3 || !corners.every((v) => Number.isFinite(v))) return "A box's corners are numbers only";
  if (op.minimum.some((v, i) => v > op.maximum[i]!)) return "A box's minimum corner lies above its maximum";
  if (op.list === "areas" && op.names.length !== 1) return "A named box takes one name";
  if (op.list === "soundZones" && (op.names.length < 1 || op.names.length > ZONE_SOUNDS)) return `A sound zone plays 1 to ${ZONE_SOUNDS} sounds`;
  if (op.list !== "areas" && op.list !== "soundZones") return "Only sound zones and named boxes are drawn as boxes";
  if (op.names.some((n) => !n)) return op.list === "areas" ? "A named box needs a name" : "A sound zone's sound needs its file's name";
  if (op.names.some((n) => CONTROL.test(n))) return "A name holds no control character";
  // shortcut: counted in characters; the backend counts the client's code page bytes and refuses past 255.
  if (op.names.some((n) => n.length > 255)) return "A name holds at most 255 bytes";
  if (op.kind !== undefined && !(Number.isInteger(op.kind) && op.kind >= 0 && op.kind <= 0xffffffff)) return "A named box's type is a whole number from 0 to 4294967295";
  return op;
}

/** The edit that adds a sound zone (`names`: its sounds) or a named box (`names`: its one name, of type `kind`) over
 *  `box` on the ground at height `y`; why not, in words. */
export function boxAdded(list: "soundZones" | "areas", box: { x0: number; z0: number; x1: number; z1: number }, y: number, names: readonly string[], kind?: number): MapOp | string {
  if (!(box.x1 > box.x0 && box.z1 > box.z0)) return "The box must have a size";
  const op: MapOp = {
    op: "addBox", list, names: names.map((n) => n.trim()),
    minimum: [box.x0, y - BOX_BELOW, box.z0].map(f), maximum: [box.x1, y + BOX_ABOVE, box.z1].map(f),
    ...(kind === undefined ? {} : { kind }),
  };
  return boxWhy(op);
}

/** Sound names typed as one text, split by commas. */
export const soundNames = (text: string): string[] => text.split(",").map((n) => n.trim()).filter(Boolean);
