// What the Details panel says of many things chosen at once, as pure rules: a value all of them share, or that they
// differ (mixed); and the change that brings one of them to a number typed for all, or back to what its file holds.
// A typed x, y or z is each thing's own place set to it; a typed yaw, pitch or roll turns each thing that the client
// turns, where it stands. Pure: the tests run it.

import { typedChange, type Change, type Place } from "../../legacy/move3d.ts";
import { angleSpin, basisOf, eulerOf, type Facing } from "../../legacy/turn3d.ts";
import { yawDegrees, type V3 } from "../../world/mapModel.ts";

export const MANY_FIELDS = ["x", "y", "z", "yaw", "pitch", "roll"] as const;
export type ManyField = (typeof MANY_FIELDS)[number];
/** Something chosen: where it stands, its place as the client's file holds it when it moves there (null for a server
 *  row and for a row that does not move on the page), its name or file and its kind. */
export interface ManyThing { spot: V3 | null; place: Place | null; name: string; kind: string }

/** A value of many: the one all of them have, `mixed` when they differ, `none` when none of them has such a value. */
export type Shared<T> = { is: "same"; value: T } | { is: "mixed" } | { is: "none" };

/** Two numbers the files hold alike. */
const same = (a: number, b: number) => Math.fround(a) === Math.fround(b);
/** Two angles shown alike (to the hundredth the fields show), so 180 and -180 of one facing are not two. */
const sameAngle = (a: number, b: number) => Math.abs(((a - b + 540) % 360) - 180) < 0.005;

function shared<T>(values: readonly (T | null)[], alike: (a: T, b: T) => boolean): Shared<T> {
  const have = values.filter((v): v is T => v !== null);
  if (!have.length) return { is: "none" };
  return have.every((v) => alike(v, have[0]!)) ? { is: "same", value: have[0]! } : { is: "mixed" };
}

/** A thing's facing when the client can make a rotation of it; null for one that does not turn or cannot be read. */
export const facingOf = (t: ManyThing): Facing | null => (t.place?.forward && t.place.up && basisOf(t.place as Facing) ? (t.place as Facing) : null);

/** The value of `field` of one thing; null when it has none. */
export function valueOf(t: ManyThing, field: ManyField): number | null {
  if (field === "x" || field === "y" || field === "z") return t.spot ? t.spot[field] : null;
  if (field === "yaw") return t.place?.forward ? yawDegrees(t.place.forward) : null;
  const f = facingOf(t);
  return (f && eulerOf(f)?.[field]) ?? null;
}

export interface ManyValues {
  count: number;
  /** Each kind with how many of it, the most first. */
  kinds: [name: string, count: number][];
  /** The one name or file all have, or how many different ones. */
  name: Shared<string> & { different?: number };
  fields: Record<ManyField, Shared<number>>;
}

export function manyValues(things: readonly ManyThing[]): ManyValues {
  const kinds = new Map<string, number>(), names = new Set<string>();
  for (const t of things) (kinds.set(t.kind, (kinds.get(t.kind) ?? 0) + 1), names.add(t.name.toLowerCase()));
  const name = shared(things.map((t) => t.name), (a, b) => a.toLowerCase() === b.toLowerCase());
  return {
    count: things.length,
    kinds: [...kinds].sort((a, b) => b[1] - a[1]),
    name: name.is === "mixed" ? { ...name, different: names.size } : name,
    fields: Object.fromEntries(MANY_FIELDS.map((f) => [f, shared(things.map((t) => valueOf(t, f)), f === "x" || f === "y" || f === "z" ? same : sameAngle)])) as Record<ManyField, Shared<number>>,
  };
}

const STILL: Change = { dx: 0, dy: 0, dz: 0, turn: 0 };

/** The change that brings one thing's `field` to `to`; a change of nothing when it is there, or has no such value. */
export function changeTo(t: ManyThing, field: ManyField, to: number): Change {
  if (!Number.isFinite(Math.fround(to))) return STILL;
  if (field === "x" || field === "y" || field === "z") {
    const by = t.spot ? to - t.spot[field] : 0;
    return Number.isFinite(by) ? { ...STILL, dx: field === "x" ? by : 0, dy: field === "y" ? by : 0, dz: field === "z" ? by : 0 } : STILL;
  }
  if (field === "yaw") return (t.place && typedChange(t.place, "yaw", String(to))) ?? STILL;
  const f = facingOf(t), now = f && eulerOf(f), spin = f && now && angleSpin(f, field, to - now[field]);
  return spin?.angle ? { ...STILL, spin } : STILL;
}

/** The change that puts one thing's `field` back to what `saved`, its place in the file as it was read, holds: its
 *  position's x, y or z, or (any of yaw, pitch and roll) its forward and up as stored. */
export function changeBack(t: ManyThing, field: ManyField, saved: Place | null): Change {
  if (!saved || !t.place) return STILL;
  if (field === "x" || field === "y" || field === "z") {
    const by = saved.position[field] - t.place.position[field];
    return Number.isFinite(by) ? { ...STILL, dx: field === "x" ? by : 0, dy: field === "y" ? by : 0, dz: field === "z" ? by : 0 } : STILL;
  }
  const { forward, up } = saved, now = t.place;
  if (!forward || !up || !now.forward || !now.up) return STILL;
  const kept = (["x", "y", "z"] as const).every((k) => same(forward[k], now.forward![k]) && same(up[k], now.up![k]));
  return kept ? STILL : { ...STILL, facing: { forward, up } };
}

/** Whether `field` of the place `now` differs from what the file holds (`saved`): what a reset would change. */
export const differs = (now: Place | null, field: ManyField, saved: Place | null): boolean => {
  const c = changeBack({ spot: now?.position ?? null, place: now, name: "", kind: "" }, field, saved);
  return !!(c.dx || c.dy || c.dz || c.facing);
};

/** The edits of a client's map that add or take out a row (a rule's scatter puts its places in a list and takes its
 *  earlier ones out): after one, a row's number is not the number it has in the file as it was read, so what the file
 *  holds for it is not known by it. */
const MOVES_ROWS = new Set(["add", "delete", "appendRow", "removeRow", "addBox", "scatter"]);
export const rowsKept = (ops: readonly { op: string }[]): boolean => !ops.some((o) => MOVES_ROWS.has(o.op));
