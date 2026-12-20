// A map's atmosphere and sound as pure rules: the values the tab's edits leave (fog, sky, music and sound rows), the
// edits the panel makes, and what is heard where the camera is. No imports but types, so the tests run it.

import type { MapOp } from "../../../lib/legacy/mapEditApi";
import type { V3, WorldDoc } from "../../world/mapModel";
import { withSound } from "../library/added.ts";
import { withReplacedSound } from "../library/replace.ts";

/** No music: a music zone's file index (`MusicZone.asset`). */
export const NO_MUSIC = 0xffffffff;
/** An ambient sound is heard while the camera is nearer than its radius times this (`AmbientSound`). */
export const HEARD_TIMES = 20;

type Rows = Pick<WorldDoc, "fogStart" | "fogEnd" | "colors" | "water" | "skyClouds" | "musicAssets" | "musicZones" | "soundAssets" | "soundZones" | "sounds">;

/** The third of the map's three colours is the fog's (world_write/atmosphere.rs `FOG_COLOUR`). */
const FOG_COLOUR = 2, CHANNEL = { red: "x", green: "y", blue: "z" } as const;

const BOX = { minX: ["minimum", "x"], minY: ["minimum", "y"], minZ: ["minimum", "z"], maxX: ["maximum", "x"], maxY: ["maximum", "y"], maxZ: ["maximum", "z"] } as const;

/** A box row with one of its corner cells set; the row itself when `column` is no corner. */
function boxCell<R extends { minimum: V3; maximum: V3 }>(row: R, column: string, value: number): R {
  const cell = BOX[column as keyof typeof BOX];
  return cell ? { ...row, [cell[0]]: { ...row[cell[0]], [cell[1]]: value } } : row;
}

/** One set of `op` drawn over `rows`. */
function withSet(rows: Rows, op: Extract<MapOp, { op: "set" }>): Rows {
  const cells = [{ column: op.column, value: op.value }, ...(op.also ?? [])];
  const num = (v: string) => Math.fround(Number(v));
  let out = rows;
  for (const { column, value } of cells) {
    const v = num(value);
    if (!Number.isFinite(v)) continue;
    if (op.list === "fog" && op.row === 0 && (column === "start" || column === "end")) out = { ...out, [column === "start" ? "fogStart" : "fogEnd"]: v };
    else if (op.list === "fogColour" && op.row === 0 && column in CHANNEL && out.colors[FOG_COLOUR])
      out = { ...out, colors: out.colors.map((c, i) => (i === FOG_COLOUR ? { ...c, [CHANNEL[column as keyof typeof CHANNEL]]: v } : c)) };
    else if (op.list === "music" && out.musicZones[op.row]) {
      const z = out.musicZones[op.row]!, next = column === "file" ? { ...z, asset: v } : column === "angle" ? { ...z, angle: v } : boxCell(z, column, v);
      out = { ...out, musicZones: out.musicZones.map((r, i) => (i === op.row ? next : r)) };
    } else if (op.list === "soundZones" && out.soundZones[op.row]) out = { ...out, soundZones: out.soundZones.map((r, i) => (i === op.row ? boxCell(r, column, v) : r)) };
    else if (op.list === "sounds" && out.sounds[op.row] && (column === "file" || column === "radius")) {
      const s = out.sounds[op.row]!, next = column === "file" ? { ...s, asset: v } : { ...s, radius: v };
      out = { ...out, sounds: out.sounds.map((r, i) => (i === op.row ? next : r)) };
    }
  }
  return out;
}

const renamed = (names: string[], at: number, name: string) => names.map((n, i) => (i === at ? name : n));

/** The atmosphere and sound rows of `doc` as the tab's edits `ops` leave them, in their order. */
export function atmosphereOf<D extends Rows>(doc: D, ops: readonly MapOp[]): D {
  let out: Rows = doc;
  for (const op of ops) {
    if (op.op === "set") out = withSet(out, op);
    else if (op.op === "add" || op.op === "addBox" || op.op === "removeRow") out = withSound(out, op);
    else if (op.op === "replace") out = withReplacedSound(out, op);
    else if (op.op === "rename" && op.names === "sky") out = { ...out, skyClouds: renamed(out.skyClouds, op.at, op.name) };
    else if (op.op === "rename" && op.names === "water" && op.at === 0) out = { ...out, water: op.name };
    else if (op.op === "water") out = { ...out, water: op.to };
    else if (op.op === "rename" && op.names === "music") out = { ...out, musicAssets: renamed(out.musicAssets, op.at, op.name) };
    else if (op.op === "rename" && op.names === "sounds") out = { ...out, soundAssets: renamed(out.soundAssets, op.at, op.name) };
  }
  return out === doc ? doc : { ...doc, ...out };
}

/** The edit that sets `column` of row `row` of `list` to the number `value`. */
export const setOp = (list: string, row: number, column: string, value: number): MapOp => ({ op: "set", list, row, column, value: String(value) });
/** The edit that names sky layer `at` (0 dome, 1 lower cloud, 2 upper cloud) `name`; empty: none. */
export const skyOp = (at: number, name: string): MapOp => ({ op: "rename", names: "sky", at, name });

/** Why a fog of `start` to `end` is not drawn as the map's: null when it is. The game's own rule (studio-worldview
 *  `scene.rs`): both finite, start at least 0 and before end; else a fog of its own. */
export function fogWhy(start: number, end: number): string | null {
  if (!Number.isFinite(start) || !Number.isFinite(end)) return "a distance is not a number";
  if (start < 0) return "the start is below 0";
  if (start >= end) return "the start is not before the end";
  return null;
}

/** Where `p` lies in a box turned by `angle` radians about its minimum corner (WorldMap2D `rotatedCorners`, clientKinds
 *  `lookOf`): along its width and its depth, seen from above. */
function local(box: { minimum: V3; angle?: number }, p: V3) {
  const c = Math.cos(box.angle || 0), s = Math.sin(box.angle || 0), dx = p.x - box.minimum.x, dz = p.z - box.minimum.z;
  return { w: dx * c - dz * s, d: dx * s + dz * c };
}

/** Whether `p` is over the box, seen from above. shortcut: the camera flies above the ground the players walk on, so
 *  height is not asked; ask it once the view can stand at a player's height. */
export function over(box: { minimum: V3; maximum: V3; angle?: number }, p: V3): boolean {
  const l = local(box, p), w = box.maximum.x - box.minimum.x, d = box.maximum.z - box.minimum.z;
  return l.w >= 0 && l.w <= w && l.d >= 0 && l.d <= d;
}

/** The music heard at `p`: the file name of the first music zone it is over that names one; null for none. */
export function musicAt(doc: Pick<WorldDoc, "musicZones" | "musicAssets">, p: V3): string | null {
  for (const z of doc.musicZones) {
    const name = z.asset === NO_MUSIC ? undefined : doc.musicAssets[z.asset];
    if (name && over(z, p)) return name;
  }
  return null;
}

/** The sound zone `p` is over (its row), and the names it picks from at random; null for none. */
export function soundZoneAt(doc: Pick<WorldDoc, "soundZones" | "soundAssets">, p: V3): { row: number; names: string[] } | null {
  for (const [row, z] of doc.soundZones.entries()) {
    const names = z.sounds.map((i) => doc.soundAssets[i]).filter((n): n is string => !!n);
    if (names.length && over(z, p)) return { row, names };
  }
  return null;
}

/** How loud ambient sound `s` is at `p`: 1 at its centre to 0 at radius x 20, 0 beyond. */
export function loudness(s: { center: V3; radius: number }, p: V3): number {
  const reach = Math.abs(s.radius * HEARD_TIMES), far = Math.hypot(p.x - s.center.x, p.y - s.center.y, p.z - s.center.z);
  return reach > 0 && Number.isFinite(far) ? Math.max(0, 1 - far / reach) : 0;
}

/** At most this many ambient sounds play at once: the nearest. */
export const MOST_SOUNDS = 8;

/** The ambient sounds heard at `p`, loudest first: their row, file name and loudness. */
export function soundsAt(doc: Pick<WorldDoc, "sounds" | "soundAssets">, p: V3): { row: number; name: string; gain: number }[] {
  return doc.sounds
    .map((s, row) => ({ row, name: doc.soundAssets[s.asset] ?? "", gain: loudness(s, p) }))
    .filter((s) => s.name && s.gain > 0)
    .sort((a, b) => b.gain - a.gain)
    .slice(0, MOST_SOUNDS);
}

/** The client's paths a map's music or sound name may be at, in the order looked in. shortcut: the folders are those the
 *  clients at hand keep them in: every music name of the Episode 6 sample's maps 0, 1, 2, 18 and 45 is a file of
 *  `Sound\Music` (`bgm_frt01.wav`) and every sound name one of `Sound\Back` (`bg_mzone003.wav`), and the Episode 4, 5
 *  and 8 samples have both folders (assets.rs `Category::Music`, `Category::SoundBack`). A name found in none is said
 *  to be missing. Upgrade once the client's own sound loader is read. */
export function pathsOf(name: string, music: boolean): string[] {
  const clean = name.replace(/\//g, "\\");
  const back = `Sound\\Back\\${clean}`, own = `Sound\\${clean}`;
  return music ? [`Sound\\Music\\${clean}`, back, own, clean] : [back, own, clean];
}

/** The camera's place in client space: the scene draws the client's z negated. */
export const clientAt = (camera: V3): V3 => ({ x: camera.x, y: camera.y, z: -camera.z });

/** The number `text` spells, a comma taken as the decimal point; null when it spells none. */
export function numberTyped(text: string): number | null {
  const t = text.trim(), v = Number(t.includes(".") ? t : t.replace(",", "."));
  return t !== "" && Number.isFinite(v) ? v : null;
}
