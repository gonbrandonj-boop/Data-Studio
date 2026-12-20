// What the handles of a server map's 3D page are set to (their directions, the grid, the angle step, moving over the
// ground, the pivot), and what one change does to each of many things chosen: carried round a shared pivot, or each
// about its own place; lined up or spread evenly along an axis. Pure.

import type { V3 } from "../../world/mapModel.ts";
import { moveBy, type Change } from "../../legacy/move3d.ts";
import { Y, dot, unit } from "../../legacy/turn3d.ts";

/** The pivot of many things turned together: one for all (their middle, or a point set by hand), or each its own place. */
export type PivotMode = "shared" | "each";
export interface TransformSettings {
  /** The handles lie along the chosen place's own directions, not the world's. */
  local: boolean;
  /** What a snapped move ends on, in steps. */
  grid: number;
  /** What a snapped turn is a whole number of, in degrees. */
  angle: number;
  /** A drag of the middle follows the ground under the pointer. */
  surface: boolean;
  pivot: PivotMode;
}
export const TRANSFORM_DEFAULTS: TransformSettings = { local: false, grid: 1, angle: 15, surface: false, pivot: "shared" };
export const ANGLE_PRESETS = [1, 5, 15, 30, 45, 90] as const;
export const GRID_PRESETS = [0.1, 0.25, 0.5, 1, 2, 5, 10] as const;
/** The smallest and largest grid and angle step that can be typed. */
export const GRID_RANGE = [0.001, 1000] as const, ANGLE_RANGE = [0.01, 180] as const;

const within = (v: unknown, [low, high]: readonly [number, number], or: number) => (typeof v === "number" && Number.isFinite(v) && v >= low && v <= high ? v : or);
/** Kept settings as they are used: a value that is none of these is the default's. */
export function cleanSettings(kept: unknown): TransformSettings {
  const k = (kept && typeof kept === "object" ? kept : {}) as Partial<Record<keyof TransformSettings, unknown>>, d = TRANSFORM_DEFAULTS;
  return { local: k.local === true, grid: within(k.grid, GRID_RANGE, d.grid), angle: within(k.angle, ANGLE_RANGE, d.angle), surface: k.surface === true, pivot: k.pivot === "each" ? "each" : "shared" };
}
/** A typed grid or angle step: the number, or null when it is none in its range. */
export const typedStep = (text: string, range: readonly [number, number]): number | null => {
  const v = text.trim() === "" ? NaN : Number(text);
  return Number.isFinite(v) && v >= range[0] && v <= range[1] ? v : null;
};

/** The change of the handles as one thing of many takes it: carried round the shared pivot, or turned where it stands. */
export const changeFor = (change: Change, pivot: V3, mode: PivotMode): Change => (mode === "shared" && (change.turn || change.spin?.angle) ? { ...change, about: pivot } : change);

/** What `change` does to a row of the server's map standing at `spot`: its step over the ground, and how far it turns
 *  about the vertical (radians, as an NPC's angle counts: clockwise seen from above). The server keeps no other turn and
 *  no height of its own choosing (a row stands on the floor): `flat` is false when the change asks for one of them,
 *  `tilted` when it turns about another axis than the vertical (its step is then no step over the ground). */
export function serverStep(spot: V3, change: Change): { dx: number; dz: number; turn: number; flat: boolean; tilted: boolean } {
  const to = moveBy({ position: spot }, { ...change, snap: false }).position, axis = change.spin && unit(change.spin.axis);
  // A turn about any axis counts by its part about the vertical when the axis is the vertical itself.
  const upright = axis ? Math.abs(dot(axis, Y)) > 1 - 1e-9 : true;
  const turn = change.turn + (axis && upright ? change.spin!.angle * Math.sign(dot(axis, Y)) : 0);
  return { dx: to.x - spot.x, dz: to.z - spot.z, turn, flat: upright && Math.abs(to.y - spot.y) < 1e-9, tilted: !upright };
}

export type AxisKey = "x" | "y" | "z";
export type AlignTo = "min" | "middle" | "max";
const NONE = { dx: 0, dy: 0, dz: 0, turn: 0 };
const along = (axis: AxisKey, by: number): Change => ({ ...NONE, [`d${axis}`]: by });

/** The move of each spot that lines them up along `axis`: at the least, the middle or the greatest of their places. */
export function aligned(spots: readonly V3[], axis: AxisKey, to: AlignTo): Change[] {
  const all = spots.map((s) => s[axis]), low = Math.min(...all), high = Math.max(...all);
  const at = to === "min" ? low : to === "max" ? high : (low + high) / 2;
  return spots.map((s) => along(axis, at - s[axis]));
}
/** The move of each spot that spreads them evenly along `axis` between the first and the last, in their order along it.
 *  Fewer than three stay. */
export function distributed(spots: readonly V3[], axis: AxisKey): Change[] {
  const order = spots.map((s, i) => [s[axis], i] as const).sort((a, b) => a[0] - b[0] || a[1] - b[1]);
  const out = spots.map(() => ({ ...NONE }) as Change), first = order[0]?.[0] ?? 0, last = order.at(-1)?.[0] ?? 0;
  if (order.length < 3) return out;
  order.forEach(([was, i], k) => (out[i] = along(axis, first + ((last - first) * k) / (order.length - 1) - was)));
  return out;
}
/** Whether a change does anything. */
export const changes = (c: Change): boolean => !!(c.dx || c.dy || c.dz || c.turn || c.spin?.angle || c.facing);

/** The middle of the spots' box: the pivot of many. null without any. */
export function middleOf(spots: readonly V3[]): V3 | null {
  if (!spots.length) return null;
  const mid = (k: AxisKey) => (Math.min(...spots.map((s) => s[k])) + Math.max(...spots.map((s) => s[k]))) / 2;
  return { x: mid("x"), y: mid("y"), z: mid("z") };
}
