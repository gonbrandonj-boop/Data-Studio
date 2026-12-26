// The icon capture's rules (Direction D v31, `capture27.jsx`): how a model is framed for an icon, what stands behind
// it, and what a key or a drag does. Numbers and decisions only: CaptureRoom.tsx draws, captureDraw.ts paints, and
// the 3D view frames (ModelViewport `setRoll`, `fill`, `picture(.., "framed")`).

import type { StudioLight } from "../../components/stageStudio.ts";

export type V3 = [number, number, number];

/** What stands behind the model in the picture (`capture27.jsx` backdrops): the middle, half way and the edge of a
 *  round glow, and the colour of the model's rim light and of the compass. `clear`: nothing, the picture is
 *  see-through round the model. */
export interface Backdrop { id: string; name: string; centre: string; mid: string; edge: string; accent: string; clear?: true }
export const BACKDROPS: readonly Backdrop[] = [
  { id: "aurora", name: "Aurora", centre: "#4079b1", mid: "#112d56", edge: "#030b1d", accent: "#75d2ff" },
  { id: "ember", name: "Ember", centre: "#b15037", mid: "#552039", edge: "#180d1c", accent: "#ffc776" },
  { id: "tide", name: "Tide", centre: "#348881", mid: "#0f3844", edge: "#041020", accent: "#63ffe4" },
  { id: "eclipse", name: "Eclipse", centre: "#7b55b8", mid: "#352260", edge: "#0f0c27", accent: "#d4a2ff" },
  { id: "clear", name: "Clear", centre: "#00000000", mid: "#00000000", edge: "#00000000", accent: "#00000000", clear: true },
];
export const backdropOf = (id: string): Backdrop => BACKDROPS.find((b) => b.id === id) ?? BACKDROPS[0]!;

/** The side of the picture everything is painted at before it is made the size asked for. */
export const MASTER = 512;
/** The sizes a PNG is saved at (view_png.rs takes up to 512). */
export const OUT_SIDES = [32, 64, 128, 256, 512] as const;
export const OUT_FIRST = 64;
/** The part of the frame's side left clear round the model by "Fit": the model is 87 in 100 of the frame, and stands
 *  just inside the guide's safe square (6.25 in 100 from each edge). */
export const FIT_SCALE = 87;
export const FIT_MARGIN = (1 - FIT_SCALE / 100) / 2;
export const SAFE = 1 / 16;

/** How a model is framed and dressed for its icon: every number a control of the room sets. */
export interface Look {
  /** The model turned round its upright line, degrees. */
  orbit: number;
  /** The camera lifted, degrees. */
  pitch: number;
  /** The picture turned clockwise, degrees. */
  roll: number;
  /** The model's size in the frame, in hundredths of the frame's side as "Fit" measured it. */
  scale: number;
  /** The model moved right and down, in hundredths of the frame's side. */
  x: number;
  y: number;
  light: StudioLight;
  /** The lamps turned round the model, degrees. */
  aim: number;
  /** How bright the picture is, in hundredths. */
  gain: number;
  backdrop: string;
  /** The compass and the sparks of a backdrop. */
  crest: boolean;
  /** Where the camera's last "Fit" left it: what scale, orbit and the move are measured from. Null before the first.
   *  Part of the look, so going back over a fit puts the camera back as well. */
  base: Base | null;
}

export const LIMITS = {
  scale: { least: 42, most: 150, step: 1 },
  orbit: { least: -180, most: 180, step: 1 },
  pitch: { least: -80, most: 80, step: 1 },
  roll: { least: -180, most: 180, step: 1 },
  aim: { least: -180, most: 180, step: 1 },
  gain: { least: 50, most: 175, step: 5 },
  move: { least: -35, most: 35 },
} as const;

/** The room as it opens (`capture27.jsx` `capDefaults27`: orbit 22, pitch 7, scale 87, Aurora, the compass on). The
 *  roll is the caller's: 45 for a long model, which then lies along the frame's diagonal as the game's own weapon
 *  icons do, 0 for any other. The reference has a roll written by hand for each kind of its demo items. */
export const lookFirst = (long: boolean): Look => ({ orbit: 22, pitch: 7, roll: long ? LONG_ROLL : 0, scale: FIT_SCALE, x: 0, y: 0, light: "studio", aim: 0, gain: 100, backdrop: "aurora", crest: true, base: null });
export const LONG_ROLL = 45;
/** A model whose picture is at least this many times as long as it is wide is a long one. */
export const LONG_BY = 2;
export const isLong = (wide: number, high: number): boolean => Math.max(wide, high) >= LONG_BY * Math.max(1, Math.min(wide, high));
/** The turn at which the stage first shows what a hand holds, its broad side to the camera (RecordStage.tsx
 *  `WEAPON`): where the room's caller turns nothing itself, the room tries the model from there too. */
export const SIDE_TURN = Math.PI / 2 - 0.35;
/** How many pixels of an RGBA picture are drawn (not clear). */
export function drawnCount(rgba: ArrayLike<number>): number {
  let n = 0;
  for (let i = 3; i < rgba.length; i += 4) if (rgba[i]! > 24) n++;
  return n;
}
/** A model that shows at least this many times as much of itself from its side as it does as stored is first shown
 *  from its side (a sword stored edge-on to the camera). Both pictures are of the model fitted to the same frame. */
export const BROADER_BY = 1.5;
export const isBroader = (asStored: number, fromSide: number): boolean => fromSide >= BROADER_BY * Math.max(1, asStored);

const within = (v: number, least: number, most: number) => Math.min(most, Math.max(least, v));
/** A turn kept between -180 and 180: past either end it comes round. */
export const roundTurn = (degrees: number): number => {
  const d = ((((degrees + 180) % 360) + 360) % 360) - 180;
  return d === -180 && degrees > 0 ? 180 : d;
};

/** A look with every number where its control can hold it; what is no number is put back to the first look's. */
export function tidyLook(l: Look): Look {
  const n = (v: number, d: number) => (Number.isFinite(v) ? v : d);
  return {
    ...l,
    orbit: roundTurn(Math.round(n(l.orbit, 0))),
    pitch: within(Math.round(n(l.pitch, 0)), LIMITS.pitch.least, LIMITS.pitch.most),
    roll: roundTurn(Math.round(n(l.roll, 0))),
    scale: within(Math.round(n(l.scale, FIT_SCALE)), LIMITS.scale.least, LIMITS.scale.most),
    x: within(Math.round(n(l.x, 0) * 10) / 10, LIMITS.move.least, LIMITS.move.most),
    y: within(Math.round(n(l.y, 0) * 10) / 10, LIMITS.move.least, LIMITS.move.most),
    aim: roundTurn(Math.round(n(l.aim, 0))),
    gain: within(Math.round(n(l.gain, 100) / LIMITS.gain.step) * LIMITS.gain.step, LIMITS.gain.least, LIMITS.gain.most),
    backdrop: backdropOf(l.backdrop).id,
  };
}
/** Whether the compass is painted: asked for, and on a backdrop. The wish is kept through "Clear", so the compass
 *  is there again with the next backdrop. */
export const crestShown = (l: Look): boolean => l.crest && !backdropOf(l.backdrop).clear;
const sameBase = (a: Base | null, b: Base | null): boolean => a === b || (!!a && !!b && a.far === b.far && a.turn === b.turn && a.to.every((v, i) => v === b.to[i]));
/** Two looks that are the same in every number: a fit that moved nothing is no change. */
export const sameLook = (a: Look, b: Look): boolean => (Object.keys(a) as (keyof Look)[]).every((k) => (k === "base" ? sameBase(a.base, b.base) : a[k] === b[k]));

// ---- the camera -------------------------------------------------------------------------------------------------

/** Where "Fit" left the camera for a look: what it looks at, how far it stands, and the model's turn with no orbit. */
export interface Base { to: V3; far: number; turn: number }
const rad = (degrees: number) => (degrees * Math.PI) / 180;

/** The base a fit made: read off the camera it left (`at`, `to`, the model's `turn`) for the look it was made for. */
export function baseOf(camera: { at: V3; to: V3; turn: number }, look: Look): Base {
  const far = Math.hypot(camera.at[0] - camera.to[0], camera.at[1] - camera.to[1], camera.at[2] - camera.to[2]);
  return { to: camera.to, far, turn: camera.turn - rad(look.orbit) };
}

/**
 * The camera of a look, from the base its last fit made: lifted by the pitch on the line through what it looks at,
 * as far as the scale says, and slid across the picture (along the picture's own right and up, which the roll
 * turns) so the model stands `x`, `y` hundredths of the frame from the middle. `fov`: the view's angle, degrees,
 * top to bottom; the frame is square. With the look a fit was made for (scale 87, no move) this is the fit's own camera.
 */
export function cameraOf(look: Look, base: Base, fov: number): { at: V3; to: V3; turn: number; roll: number } {
  const p = rad(look.pitch), r = rad(look.roll);
  const far = (base.far * FIT_SCALE) / look.scale;
  const wide = 2 * Math.tan(rad(fov) / 2) * far;
  // The picture's right and up before the roll, then turned by it (the camera turns one way, the picture the other).
  const right0: V3 = [1, 0, 0], up0: V3 = [0, Math.cos(p), -Math.sin(p)];
  const right: V3 = [0, 1, 2].map((i) => right0[i]! * Math.cos(r) + up0[i]! * Math.sin(r)) as V3;
  const up: V3 = [0, 1, 2].map((i) => -right0[i]! * Math.sin(r) + up0[i]! * Math.cos(r)) as V3;
  const dx = (-look.x / 100) * wide, dy = (look.y / 100) * wide;
  const to = [0, 1, 2].map((i) => base.to[i]! + right[i]! * dx + up[i]! * dy) as V3;
  const at: V3 = [to[0], to[1] + Math.sin(p) * far, to[2] + Math.cos(p) * far];
  return { at, to, turn: base.turn + rad(look.orbit), roll: r };
}

/** Whether a view's camera is no longer the one a look asks for: moved by more than a thousandth of its distance,
 *  or the model turned otherwise (a whole turn more or less is the same turn). */
export function strayed(has: { at: V3; to: V3; turn: number }, want: { at: V3; to: V3; turn: number }): boolean {
  const far = Math.hypot(want.at[0] - want.to[0], want.at[1] - want.to[1], want.at[2] - want.to[2]) || 1;
  const off = (a: V3, b: V3) => Math.hypot(a[0] - b[0], a[1] - b[1], a[2] - b[2]) > far * 1e-3;
  const turn = Math.abs(((((has.turn - want.turn + Math.PI) % (2 * Math.PI)) + 2 * Math.PI) % (2 * Math.PI)) - Math.PI);
  return off(has.at, want.at) || off(has.to, want.to) || turn > 1e-4;
}

// ---- what a drag, the wheel and a key do --------------------------------------------------------------------------

/** A drag over the frame (`capture27.jsx`: 0.6 degrees of orbit and 0.45 of pitch for a pixel); in "Move", or with
 *  Shift, it slides the model by the part of the frame the pointer went. `side`: the frame's side in pixels. */
export function dragLook(from: Look, dx: number, dy: number, move: boolean, side: number): Look {
  if (move) return tidyLook({ ...from, x: from.x + (dx / Math.max(1, side)) * 100, y: from.y + (dy / Math.max(1, side)) * 100 });
  return tidyLook({ ...from, orbit: from.orbit + dx * 0.6, pitch: from.pitch + dy * 0.45 });
}
/** The wheel: three hundredths of scale a notch, nearer when it is turned away from the user. */
export const wheelLook = (from: Look, deltaY: number): Look => tidyLook({ ...from, scale: from.scale + (deltaY < 0 ? 3 : deltaY > 0 ? -3 : 0) });

export type FrameAct =
  | { do: "look"; look: Look; of: string }
  | { do: "fit" | "guides" | "pixels" | "export" | "undo" | "redo" };

interface Key { key: string; ctrlKey: boolean; metaKey: boolean; altKey: boolean; shiftKey: boolean; repeat?: boolean; isComposing?: boolean }
/** A key anywhere in the room: Ctrl+S saves the PNG, Ctrl+Z and Ctrl+Y (or Ctrl+Shift+Z) go back and forth. */
export function roomKey(e: Key): FrameAct | null {
  if (e.isComposing || e.altKey || !(e.ctrlKey || e.metaKey)) return null;
  const k = e.key.toLowerCase();
  if (k === "s" && !e.shiftKey) return e.repeat ? null : { do: "export" };
  if (k === "z") return { do: e.shiftKey ? "redo" : "undo" };
  if (k === "y" && !e.shiftKey) return { do: "redo" };
  return null;
}
/** A key with the frame under the keyboard: the arrows go round the model by 5 degrees (with Shift, or in "Move",
 *  they slide it by one hundredth of the frame); F fits, G shows the guides, P the output's own pixels. */
export function frameKey(e: Key, look: Look, move: boolean): FrameAct | null {
  if (e.isComposing || e.ctrlKey || e.metaKey || e.altKey) return null;
  const arrow = ({ ArrowLeft: [-1, 0], ArrowRight: [1, 0], ArrowUp: [0, -1], ArrowDown: [0, 1] } as Record<string, [number, number]>)[e.key];
  if (arrow) {
    const [ax, ay] = arrow;
    if (move || e.shiftKey) return { do: "look", of: "move", look: tidyLook({ ...look, x: look.x + ax, y: look.y + ay }) };
    return { do: "look", of: "orbit", look: tidyLook({ ...look, orbit: look.orbit + ax * 5, pitch: look.pitch + ay * 5 }) };
  }
  if (e.shiftKey || e.repeat) return null;
  const k = e.key.toLowerCase();
  return k === "f" ? { do: "fit" } : k === "g" ? { do: "guides" } : k === "p" ? { do: "pixels" } : null;
}

// ---- back and forth -----------------------------------------------------------------------------------------------

/** The looks gone through: back and forth, 64 steps at most (`capture27.jsx`). `of` and `at` say what the last change
 *  was of and when, so one drag of a slider or of the pointer is one step. */
export interface Steps { past: Look[]; now: Look; next: Look[]; of: string | null; at: number }
export const STEPS_MOST = 64;
/** Changes of the same thing this close together are one step. */
export const ONE_STEP_MS = 700;
export const stepsOf = (now: Look): Steps => ({ past: [], now, next: [], of: null, at: 0 });

/** A change of `of` at the time `at` (ms). A look that is the one shown changes nothing. */
export function stepLook(s: Steps, look: Look, of: string, at: number): Steps {
  const next = tidyLook(look);
  if (sameLook(next, s.now)) return s;
  const joined = s.of === of && at - s.at < ONE_STEP_MS && s.past.length > 0;
  return { past: joined ? s.past : [...s.past, s.now].slice(-STEPS_MOST), now: next, next: [], of, at };
}
export const undoLook = (s: Steps): Steps => (s.past.length ? { past: s.past.slice(0, -1), now: s.past[s.past.length - 1]!, next: [s.now, ...s.next], of: null, at: 0 } : s);
export const redoLook = (s: Steps): Steps => (s.next.length ? { past: [...s.past, s.now].slice(-STEPS_MOST), now: s.next[0]!, next: s.next.slice(1), of: null, at: 0 } : s);

// ---- the backdrop's compass ---------------------------------------------------------------------------------------

/** The compass round the model, on the 512 picture (`capture27.jsx`): three rings, sixty-four ticks (each eighth
 *  longer) and a diamond outside each eighth. Lines as `[x1, y1, x2, y2]`, diamonds as four corners. */
export const RINGS = [165, 185, 189] as const;
export function compassMarks(): { ticks: [number, number, number, number][]; diamonds: [number, number][][] } {
  const c = MASTER / 2, ticks: [number, number, number, number][] = [], diamonds: [number, number][][] = [];
  for (let i = 0; i < 64; i++) {
    const a = (i * Math.PI) / 32, sin = Math.sin(a), cos = Math.cos(a);
    const [from, to] = i % 8 === 0 ? [169, 180] : [169, 176];
    ticks.push([c + sin * from, c - cos * from, c + sin * to, c - cos * to]);
    if (i % 8 === 0) diamonds.push([[189, 0], [205, 7], [221, 0], [205, -7]].map(([out, side]) => [c + sin * out! + cos * side!, c - cos * out! + sin * side!] as [number, number]));
  }
  return { ticks, diamonds };
}
/** The sparks of a backdrop: ninety-four, the same every time (seed 78213), each a place on the 512 picture, a
 *  radius from 0.25 to 1.7 and, every tenth, a cross. The order of the numbers is ours: the reference's own
 *  generator is not in its source. */
export function sparks(): { x: number; y: number; r: number; cross: boolean }[] {
  let seed = 78213;
  const next = () => ((seed = (Math.imul(seed, 1664525) + 1013904223) >>> 0), seed / 4294967296);
  return Array.from({ length: 94 }, (_, i) => ({ x: next() * MASTER, y: next() * MASTER, r: 0.25 + next() * 1.45, cross: i % 10 === 9 }));
}

// ---- the picture --------------------------------------------------------------------------------------------------

/** Whether a framed picture (`side` wide, RGBA) has the model on its very edge: it is cut there. */
export function crossesFrame(rgba: ArrayLike<number>, side: number): boolean {
  if (side < 2 || rgba.length !== side * side * 4) return false;
  const lit = (x: number, y: number) => rgba[(y * side + x) * 4 + 3]! > 24;
  for (let i = 0; i < side; i++) if (lit(i, 0) || lit(i, side - 1) || lit(0, i) || lit(side - 1, i)) return true;
  return false;
}
/** How many of the sheet's other icons stand beside the 32 px picture. */
export const NEIGHBOURS = 4;
/** The icons after the one at `at` among `cells` of its own sheet, `count` of them; where the list ends, the ones
 *  before it make up the number. */
export function neighboursOf<T extends { cell: { file: string } }>(cells: readonly T[], at: number, count = NEIGHBOURS): T[] {
  const own = cells[at];
  if (!own || count <= 0) return [];
  const same = cells.map((c, i) => ({ c, i })).filter(({ c, i }) => i !== at && c.cell.file === own.cell.file);
  const after = same.filter(({ i }) => i > at).slice(0, count);
  const before = after.length < count ? same.filter(({ i }) => i < at).slice(-(count - after.length)) : [];
  return [...before, ...after].map(({ c }) => c);
}
/** The name offered for the PNG: the row's name where it has one, else the model's file, and the size. */
export function captureFile(name: string, file: string | null, side: number): string {
  const stem = (name.trim() || (file ?? "").split(/[\\/]/).pop()?.replace(/\.[^.]*$/, "") || "icon").replace(/[<>:"/\\|?*\x00-\x1f]/g, "_").replace(/\s+/g, "-").replace(/^[-.]+|[-.]+$/g, "") || "icon";
  return `${stem}-${side}.png`;
}
/** What the status line says of the picture. */
export const outSaid = (side: number, backdrop: string): string => `${side} × ${side} px · ${backdropOf(backdrop).clear ? "Transparent" : backdropOf(backdrop).name}`;
