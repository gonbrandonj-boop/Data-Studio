// A field's water and air as pure rules: what the Episode 6 game draws from a water layout (its quad, its repeat, the
// frame shown at a time), the fog distances the game itself uses, the layout the tab's edits leave the map naming, and
// the edits the Water and environment window makes. No imports but types and the edit's own words, so the tests run it.
//
// The game's rules are read from Game.exe of Episode 6 (sha256 59837bdf...3d3f); each is cited where it is used.

import type { MapOp } from "../../../lib/legacy/mapEditApi";
import { colourHex, type WaterShown } from "../../../lib/legacy/waterOp.ts";

/** The water's height: the constant 0 in every map (0x5d9d34, `fldz`). No file, member or setting feeds it. */
export const WATER_HEIGHT = 0;
/** The quad's near corner on x and z (0x5d6fcc), in the game's steps. */
export const WATER_FROM = -2048;
/** The quad's far corner is this many times the map's size (0x451880). */
export const WATER_SIZES = 3;
/** The game counts this many milliseconds a millisecond of a layout's interval: a frame lasts half the interval
 *  (0x456bd8: elapsed seconds times 2000 are added up to the interval, 0x5d71e7). */
export const INTERVAL_SPEED = 2;
/** The tile sizes the studio writes (water_write.rs). */
export const TILE_LEAST = 0.01, TILE_MOST = 100000;

/** The quad the game draws for a field of `size` steps a side (the number after `FLD` in its .wld): from `from` to `to`
 *  on x and z, in the game's steps. */
export const waterQuad = (size: number) => ({ from: WATER_FROM, to: WATER_SIZES * size });

/** How often the texture repeats from the near corner to the far one: `3 * size / tile` (0x5d706f). The quad is longer
 *  than `3 * size` by the 2048 steps before the map, so one repeat covers a little more than `tile` steps. */
export function waterRepeats(size: number, tile: number): number {
  return tile > 0 && Number.isFinite(tile) ? (WATER_SIZES * size) / tile : 0;
}

/** The steps one repeat of the texture covers on a field of `size` steps: what the tile size comes to on the ground. */
export function stepsARepeat(size: number, tile: number): number {
  const repeats = waterRepeats(size, tile);
  return repeats > 0 ? (WATER_SIZES * size - WATER_FROM) / repeats : 0;
}

/** The frame shown `ms` milliseconds in: each lasts half the layout's interval, then the first again (0x5d71e7; the
 *  game adds whole frames' time and drops the rest, which a steady clock does not show). */
export function frameAt(ms: number, interval: number, count: number): number {
  if (count <= 0) return 0;
  const each = Math.max(1, interval) / INTERVAL_SPEED;
  return Math.floor(Math.max(0, ms) / each) % count;
}

/** A layout's colour (0xAARRGGBB, each corner's diffuse, 0x5d70e2) as three.js takes it: `rgb` and its alpha 0 to 1. */
export const waterColour = (argb: number) => ({ rgb: argb & 0xffffff, alpha: ((argb >>> 24) & 0xff) / 255 });

/** The fog distances the game uses, which are the player's own setting and no map's (0x40600b): start and end in steps
 *  from the eye. The .wld's own two distances are read and used by nothing (0x45ba29, 0x45ba39). */
export const GAME_FOG = [
  { key: "near", label: "The game's nearest (150 to 200)", fog: [150, 200] },
  { key: "middle", label: "The game's middle (200 to 300)", fog: [200, 300] },
  { key: "far", label: "The game's farthest (200 to 400)", fog: [200, 400] },
] as const;
export type FogShown = "off" | "file" | (typeof GAME_FOG)[number]["key"];

/** The fog drawn for the choice `shown`: null for none (the studio's clear air). `file` is the map's own two numbers,
 *  when they are a fog (start at least 0 and before the end). */
export function fogOf(shown: FogShown, fileStart: number, fileEnd: number): [number, number] | null {
  if (shown === "off") return null;
  if (shown === "file") return Number.isFinite(fileStart) && Number.isFinite(fileEnd) && fileStart >= 0 && fileStart < fileEnd ? [fileStart, fileEnd] : null;
  const game = GAME_FOG.find((g) => g.key === shown);
  return game ? [game.fog[0], game.fog[1]] : null;
}

/** A colour channel as the game takes it from the .wld's float: cut to a whole number, then a byte (0x45b9cc). */
export const channel = (v: number) => (Number.isFinite(v) ? Math.trunc(v) & 0xff : 0);
/** The fog's colour (the third of the .wld's three: red, green, blue as floats 0 to 255) as 0xRRGGBB. */
export const fogHex = (c: { x: number; y: number; z: number }) => (channel(c.x) << 16) | (channel(c.y) << 8) | channel(c.z);
/** 0xRRGGBB as `#rrggbb`, and back; null for text that is no colour. */
export const cssOf = (hex: number) => `#${(hex & 0xffffff).toString(16).padStart(6, "0")}`;
export const hexOf = (css: string) => (/^#[0-9a-f]{6}$/i.test(css) ? parseInt(css.slice(1), 16) : null);

/** The edit that sets the fog's colour to 0xRRGGBB: its three channels of the map's one colour row, as one edit. */
export function fogColourOp(hex: number): MapOp {
  const c = (shift: number) => String((hex >> shift) & 0xff);
  return { op: "set", list: "fogColour", row: 0, column: "red", value: c(16), also: [{ column: "green", value: c(8) }, { column: "blue", value: c(0) }] };
}

/** What edits set in a layout: each of its settings one of them named, null for one none did. */
export interface WaterSet { tile: number | null; color: number | null; interval: number | null; frames: string[] | null }
const NOTHING_SET: WaterSet = { tile: null, color: null, interval: null, frames: null };

/** The water layout the tab's edits leave the map naming, and what they made of it: `origin` when an edit gave the map
 *  a layout of its own that is not saved yet (a copy of `origin`, made when the map is saved), with each setting as
 *  the last edit that named it left it. The same rule as the save's (`map_edit_water.rs` `wanted`). */
export interface WaterNamed extends WaterSet { name: string; origin: string | null }

const same = (a: string, b: string) => a.toLowerCase() === b.toLowerCase();

export function waterNamed(fileWater: string, ops: readonly MapOp[]): WaterNamed {
  let name = fileWater, made: ({ origin: string; to: string } & WaterSet) | null = null;
  for (const op of ops) {
    if (op.op === "rename" && op.names === "water" && op.at === 0) name = op.name;
    else if (op.op === "water") {
      // Edits made one after another on the map's own layout are one copy; one on another layout starts again.
      const before: WaterSet = made && same(made.to, op.from) ? made : NOTHING_SET;
      made = {
        origin: made && same(made.to, op.from) ? made.origin : op.from,
        to: op.to,
        tile: op.tile ?? before.tile,
        color: op.color ?? before.color,
        interval: op.interval ?? before.interval,
        frames: op.frames ?? before.frames,
      };
      name = op.to;
    }
  }
  if (!made || !same(made.to, name)) return { name, origin: null, ...NOTHING_SET };
  return { name, origin: made.origin, tile: made.tile, color: made.color, interval: made.interval, frames: made.frames };
}

/** The layout's settings as the tab's edits leave them: what they set, else what the client holds for the layout
 *  (`held`). Null until the layout is read, or when it does not read. */
export function waterShown(named: WaterSet, held: { tile: number | null; color: number | null; interval: number | null; frames: string[] } | null): WaterShown | null {
  if (!held || held.tile === null || held.color === null || held.interval === null) return null;
  return { tile: named.tile ?? held.tile, color: named.color ?? held.color, interval: named.interval ?? held.interval, frames: named.frames ?? held.frames };
}

/** What the tab's edits set in the map's own layout, in words: `the tile size 32, the colour 0x80FFFFFF`. */
export function setWords(named: WaterSet): string {
  const parts: string[] = [];
  if (named.tile !== null) parts.push(`the tile size ${named.tile}`);
  if (named.color !== null) parts.push(`the colour ${colourHex(named.color)}`);
  if (named.interval !== null) parts.push(`the frame time ${named.interval}`);
  if (named.frames !== null) parts.push(`${named.frames.length} frame${named.frames.length === 1 ? "" : "s"} as listed`);
  return parts.join(", ");
}

/** Why `tile` is not a tile size the studio writes; null when it is. */
export function tileWhy(tile: number): string | null {
  if (!Number.isFinite(tile)) return "it is not a number";
  if (tile < TILE_LEAST || tile > TILE_MOST) return `a water texture covers ${TILE_LEAST} to ${TILE_MOST} steps`;
  return null;
}

/** The edit that gives the map the tile size `tile`: its water layout becomes `to`, a copy of the one it names (`now`)
 *  with that tile size, or `now` itself when that is the map's own already. */
export const waterOp = (now: string, to: string, tile: number): MapOp => ({ op: "water", from: now, to, tile: Math.fround(tile) });

/** The edit that sets `change` in the map's water: its layout becomes `to`, a copy of the one it names (`named.name`),
 *  or that one itself when it is the map's own already. It names every setting the tab's edits before it set too, so
 *  the last edit says all the tab wants of the layout, and no setting the tab did not touch. `shown`: the layout as
 *  the page shows it now, which the edit's words are made from. */
export function waterSetOp(named: WaterNamed, to: string, shown: WaterShown, change: Partial<WaterShown>): MapOp {
  const set = { ...(named.tile !== null && { tile: named.tile }), ...(named.color !== null && { color: named.color }), ...(named.interval !== null && { interval: named.interval }), ...(named.frames !== null && { frames: named.frames }), ...change };
  return { op: "water", from: named.name, to, ...set, ...(set.tile !== undefined && { tile: Math.fround(set.tile) }), was: shown };
}

/** A layout's colour as its four bytes lie in the file, the lowest first: `FF FF FF 98` for the number 0x98FFFFFF. */
export const colourBytes = (color: number) => [0, 8, 16, 24].map((shift) => ((color >>> shift) & 0xff).toString(16).toUpperCase().padStart(2, "0")).join(" ");
/** The number four bytes typed in the file's order stand for; null for text that is not four bytes of two hex digits. */
export function colourTyped(text: string): number | null {
  const digits = text.replace(/\s+/g, "");
  if (!/^[0-9a-f]{8}$/i.test(digits)) return null;
  const byte = (at: number) => parseInt(digits.slice(2 * at, 2 * at + 2), 16);
  return ((byte(3) << 24) | (byte(2) << 16) | (byte(1) << 8) | byte(0)) >>> 0;
}

/** The largest frame time the file's four bytes hold. */
export const INTERVAL_MOST = 0x7fffffff;
/** Why `interval` is not a frame time the studio writes; null when it is. The refusal of 0 and less is the studio's
 *  own: the reader takes any number (world_extras.rs:23). */
export function intervalWhy(interval: number): string | null {
  if (!Number.isInteger(interval)) return "a frame time is a whole number";
  if (interval <= 0) return "what the game does with a frame time of 0 or less is not known, so the studio writes none";
  if (interval > INTERVAL_MOST) return `the file holds a frame time up to ${INTERVAL_MOST}`;
  return null;
}

/** The most characters of a frame's name the studio writes, and the most frames a layout holds (water_write.rs). */
export const FRAME_NAME_MOST = 255, FRAMES_MOST = 0x10000;
/** Why `name` is not a frame's name the studio writes; null when the page finds nothing against it (the save still
 *  refuses a character the file's Windows-1252 bytes cannot hold). The refusal of a name that fills its place is the
 *  studio's own: the file holds 256 bytes for a name. */
export function frameNameWhy(name: string): string | null {
  if (name.includes("\0")) return "a name holds no NUL";
  if (name.length > FRAME_NAME_MOST) return `a frame's name holds at most ${FRAME_NAME_MOST} characters: what the game does with one that fills all 256 bytes of its place is not known`;
  return null;
}
/** `name` as the game reads it from a layout: the last three characters of a name of three or more are read as `dds`,
 *  whatever they are written as (world_extras.rs:33). */
export const nameAsRead = (name: string) => (name.length >= 3 ? `${name.slice(0, -3)}dds` : name);

/** A layout's frames with frame `at` named `name`, with a frame `name` after the last, and without the last. */
export const frameNamed = (frames: readonly string[], at: number, name: string) => frames.map((f, i) => (i === at ? name : f));
export const frameAdded = (frames: readonly string[], name: string) => [...frames, name];
export const lastFrameGone = (frames: readonly string[]) => frames.slice(0, -1);
/** The edit that has the map name the layout `name` as it is, shared with every map that names it; empty: no water. */
export const layoutOp = (name: string): MapOp => ({ op: "rename", names: "water", at: 0, name });

/** Where the game reads a layout and its frames, and a map's sky and clouds (0x45b3ce, 0x5d6a73, 0x57e133). */
export const WATER_FOLDER = "Entity\\Water", SKY_FOLDER = "Sky";
export const waterPath = (name: string) => `${WATER_FOLDER}\\${name}`;
export const skyPath = (name: string) => `${SKY_FOLDER}\\${name}`;

/** The two cloud sheets the game draws: flat squares reaching this far to each side, at these heights, their texture
 *  repeated this often (0x57e30c, 0x57e458, 0x57e913). Whether the game moves them with the eye was not read: the
 *  preview keeps them over the camera, and says that it does. */
export const CLOUD_REACH = 10000, CLOUD_REPEATS = 4, CLOUD_HEIGHTS = [1000, 1100] as const;
