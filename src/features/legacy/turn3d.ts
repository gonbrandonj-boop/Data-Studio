// Turning a place of an old client's map about any axis, as pure rules. A placement row keeps its facing as two
// vectors, forward and up; the scene loader makes its basis from them (crates/studio-worldfiles/src/world/scene/world.rs
// `placement_basis`): forward normalised, right = normalize(up x forward), up = forward x right. A turn here is one
// quaternion applied to both stored vectors, so their lengths and the angle between them stay as the file had them: no
// size is made from a turn, and a row that is not turned keeps its bytes. Yaw, pitch and roll are read from that basis.
// All of it in the client's x, y, z (the scene draws z negated).

import type { V3 } from "../world/mapModel.ts";

/** A turn by `angle` radians about `axis` (a direction in client space; any length). About +y it is `move3d.turned`:
 *  clockwise seen from above. */
export interface Spin { axis: V3; angle: number }
/** A place's facing, as its row keeps it. */
export interface Facing { forward: V3; up: V3 }
/** A quaternion: x, y, z, w. */
export type Quat = readonly [number, number, number, number];

export const X: V3 = { x: 1, y: 0, z: 0 }, Y: V3 = { x: 0, y: 1, z: 0 }, Z: V3 = { x: 0, y: 0, z: 1 };
/** Three unit directions, at right angles: the world's, or a place's own (right, up, forward). */
export interface Axes { x: V3; y: V3; z: V3 }
export const WORLD: Axes = { x: X, y: Y, z: Z };

/** The scene loader's limit: a forward, or an up x forward, shorter than this (squared) makes no basis
 *  (`placement_basis`). */
const DEGENERATE = 1e-6 * 1e-6;
const DEGREE = Math.PI / 180;

export const add = (a: V3, b: V3): V3 => ({ x: a.x + b.x, y: a.y + b.y, z: a.z + b.z });
export const sub = (a: V3, b: V3): V3 => ({ x: a.x - b.x, y: a.y - b.y, z: a.z - b.z });
export const times = (a: V3, k: number): V3 => ({ x: a.x * k, y: a.y * k, z: a.z * k });
export const dot = (a: V3, b: V3): number => a.x * b.x + a.y * b.y + a.z * b.z;
export const cross = (a: V3, b: V3): V3 => ({ x: a.y * b.z - a.z * b.y, y: a.z * b.x - a.x * b.z, z: a.x * b.y - a.y * b.x });
export const lengthOf = (a: V3): number => Math.hypot(a.x, a.y, a.z);
/** `a` one long; null when it has no direction (or is not numbers). */
export function unit(a: V3): V3 | null {
  const l = lengthOf(a);
  return l * l >= DEGENERATE && Number.isFinite(l) ? times(a, 1 / l) : null;
}

/** The quaternion of `spin`; the one that turns nothing when its axis has no direction. */
export function quatOf(spin: Spin): Quat {
  const k = unit(spin.axis), h = spin.angle / 2, s = Math.sin(h);
  return k && Number.isFinite(spin.angle) ? [k.x * s, k.y * s, k.z * s, Math.cos(h)] : [0, 0, 0, 1];
}
/** `a` after `b`: the turn `b`, then the turn `a`. */
export const quatTimes = (a: Quat, b: Quat): Quat => [
  a[3] * b[0] + a[0] * b[3] + a[1] * b[2] - a[2] * b[1],
  a[3] * b[1] - a[0] * b[2] + a[1] * b[3] + a[2] * b[0],
  a[3] * b[2] + a[0] * b[1] - a[1] * b[0] + a[2] * b[3],
  a[3] * b[3] - a[0] * b[0] - a[1] * b[1] - a[2] * b[2],
];
/** `v` turned by `q`. */
export function rotated(q: Quat, v: V3): V3 {
  const u = { x: q[0], y: q[1], z: q[2] }, t = times(cross(u, v), 2);
  return add(add(v, times(t, q[3])), cross(u, t));
}
/** The one turn a quaternion is: its axis and its angle, 0 to pi. */
export function spinOf(q: Quat): Spin {
  const s = Math.hypot(q[0], q[1], q[2]), w = q[3] < 0 ? -1 : 1;
  return s < 1e-12 ? { axis: Y, angle: 0 } : { axis: { x: (q[0] / s) * w, y: (q[1] / s) * w, z: (q[2] / s) * w }, angle: 2 * Math.atan2(s, Math.abs(q[3])) };
}

/** A facing turned by `spin`: both stored vectors by the same quaternion. */
export function spun<T extends Partial<Facing>>(p: T, spin: Spin): T {
  if (!spin.angle) return p;
  const q = quatOf(spin);
  return { ...p, ...(p.forward && { forward: rotated(q, p.forward) }), ...(p.up && { up: rotated(q, p.up) }) };
}
/** `point` carried round `about` by `spin`. */
export const carried = (point: V3, about: V3, spin: Spin): V3 => (spin.angle ? add(about, rotated(quatOf(spin), sub(point, about))) : point);

/** The basis the game makes of a facing (right, up, forward), or null when it makes none. */
export function basisOf(p: Facing): Axes | null {
  const f = unit(p.forward), side = cross(p.up, p.forward);
  if (!f || !(dot(side, side) >= DEGENERATE)) return null;
  const r = unit(cross(p.up, f));
  return r && { x: r, y: cross(f, r), z: f };
}
/** Why the game makes no basis of this facing, in words; null when it does. */
export function basisWhy(p: Facing): string | null {
  const all = [p.forward.x, p.forward.y, p.forward.z, p.up.x, p.up.y, p.up.z];
  if (!all.every(Number.isFinite)) return "its forward or up is not a number";
  if (!unit(p.forward)) return "its forward has no length";
  return basisOf(p) ? null : "its up lies along its forward, or has no length";
}
/** A facing the game makes a basis of, for one it makes none of: its forward kept where it has a direction (else +z),
 *  and an up at a right angle to it (+y, or +z for a forward that stands upright). */
export function repaired(p: Facing): Facing {
  const f = [p.forward.x, p.forward.y, p.forward.z].every(Number.isFinite) && unit(p.forward) ? p.forward : Z, dir = unit(f)!;
  const made = { forward: f, up: Math.abs(dir.y) > 1 - 1e-6 ? Z : Y };
  // A forward too short for the game's own test (its length times its side's) is no direction to keep.
  return basisOf(made) ? made : { forward: Z, up: Y };
}

/** A place's own directions, or the world's: `local` needs a facing the game makes a basis of. */
export const axesOf = (p: Partial<Facing>, local: boolean): Axes => (local && p.forward && p.up && basisOf(p as Facing)) || WORLD;

/** Yaw, pitch and roll of a facing, in degrees. Yaw: `atan2(forward.x, forward.z)` (mapModel `yawDegrees`), clockwise
 *  seen from above. Pitch: how far the forward points up. Roll: how far the model leans about its forward, its right
 *  side going up. A forward that stands upright has no yaw of its own: it is read from the up, with no roll. */
export function eulerOf(p: Facing): { yaw: number; pitch: number; roll: number } | null {
  const b = basisOf(p);
  if (!b) return null;
  const f = b.z, pitch = Math.asin(Math.max(-1, Math.min(1, f.y))) / DEGREE;
  if (Math.hypot(f.x, f.z) < 1e-6) return { yaw: Math.atan2(-b.y.x * Math.sign(f.y), -b.y.z * Math.sign(f.y)) / DEGREE, pitch, roll: 0 };
  return { yaw: Math.atan2(f.x, f.z) / DEGREE, pitch, roll: Math.atan2(b.x.y, b.y.y) / DEGREE };
}
export type Angle = "yaw" | "pitch" | "roll";
/** The turn that changes one of a facing's angles by `degrees` and leaves the two others: yaw about the vertical, pitch
 *  about the level line to its right, roll about its forward. null when the game makes no basis of it. */
export function angleSpin(p: Facing, which: Angle, degrees: number): Spin | null {
  const b = basisOf(p);
  if (!b || !Number.isFinite(degrees)) return null;
  if (which === "yaw") return { axis: Y, angle: degrees * DEGREE };
  // The level right of a forward: y x forward. Turning about it by a positive angle lowers the forward.
  if (which === "pitch") return { axis: unit(cross(Y, b.z)) ?? b.x, angle: -degrees * DEGREE };
  return { axis: b.z, angle: degrees * DEGREE };
}

/** The shortest turn that takes direction `from` onto `to`; none when either has no direction. */
export function between(from: V3, to: V3): Spin {
  const a = unit(from), b = unit(to);
  if (!a || !b) return { axis: Y, angle: 0 };
  const k = cross(a, b), s = lengthOf(k), c = dot(a, b);
  // Opposite: half a turn about any line at a right angle to both.
  if (s < 1e-9) return c > 0 ? { axis: Y, angle: 0 } : { axis: unit(cross(a, Math.abs(a.x) < 0.9 ? X : Y))!, angle: Math.PI };
  return { axis: times(k, 1 / s), angle: Math.atan2(s, c) };
}
/** The turn that stands a facing's up on `normal` (a slope's), its heading kept as far as the slope lets. */
export const ontoNormal = (p: Facing, normal: V3): Spin | null => {
  const b = basisOf(p);
  return b && between(b.y, normal);
};

/** A field's upward normal at x and z, from the heights around it (`sample` units apart); null outside it. */
export function slopeNormal(height: (x: number, z: number) => number | null, x: number, z: number, sample: number): V3 | null {
  const h = (dx: number, dz: number) => height(x + dx, z + dz) ?? height(x, z);
  const here = height(x, z), east = h(sample, 0), west = h(-sample, 0), north = h(0, sample), south = h(0, -sample);
  if (here === null || east === null || west === null || north === null || south === null) return null;
  return unit({ x: -(east - west) / (2 * sample), y: 1, z: -(north - south) / (2 * sample) });
}

/** `angle` (radians) to the nearest whole `step`; as it is when `step` is none. */
export const stepped = (angle: number, step: number | undefined): number => (step && step > 0 ? Math.round(angle / step) * step : angle);
