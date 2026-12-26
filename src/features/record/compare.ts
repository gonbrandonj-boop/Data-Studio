// "How strong is it?": an item's attack or defense beside the other items of its kind. Pure: no React.

import type { GridView, Step } from "../../lib/api";
import type { Field, Get, Group, Place } from "./form.ts";
import { formatCount } from "../../lib/format.ts";
import { parseInteger, rangeOf } from "../table/numbers.ts";
import { placesOf, readField, storedField } from "./form.ts";
import { itemCategory, itemKind, WEAPONS } from "./item.ts";

export type Peer = { index: number; name: string; level: number; value: number };
type Stat = "attack" | "defense";
export type Verdict = { lead: string; rest: string; near: number };

/** Where the record holds it (item_record.rs `STATS`). */
const BYTE: Partial<Record<Stat, number>> = { attack: 42, defense: 46 };
const ARMOR = ["Helmet", "Upper armor", "Lower armor", "Shield", "Gloves", "Boots"];
/** The highest number the dot writes. */
const MOST = 65535;
/** Levels above and below that still count as near. */
const NEAR = 3;

export function measure(type: number): Stat | null {
  const kind = itemKind(type);
  return kind === "Weapon" ? "attack" : ARMOR.includes(kind) ? "defense" : null;
}

/** What a type's kind is called inside a sentence. */
export const kindName = (type: number): string => (WEAPONS[itemCategory(type) - 1] ?? itemKind(type)).toLowerCase();

const nearby = (peers: Peer[], level: number): number[] => peers.filter((p) => p.value > 0 && Math.abs(p.level - level) <= NEAR).map((p) => p.value).sort((a, b) => a - b);

export function verdict(value: number, level: number, peers: Peer[], kind: string): Verdict {
  const near = nearby(peers, level);
  const middle = near[near.length >> 1];
  if (middle === undefined) return { lead: "Nothing to compare with", rest: `near level ${level}`, near: 0 };
  const by = Math.round((value / middle - 1) * 100);
  const other = `the middle ${kind} near level ${level}`;
  if (by === 0) return { lead: "As strong", rest: `as ${other}`, near: near.length };
  return { lead: `${formatCount(Math.abs(by))}% ${by > 0 ? "stronger" : "weaker"}`, rest: `than ${other}`, near: near.length };
}

/** The rows of the list that have the value. */
export function peersOf(view: GridView, stat: Stat): Peer[] {
  const level = view.columns.findIndex((c) => c.key === "required_level"), value = view.columns.findIndex((c) => c.key === stat);
  return view.rows
    .map((r) => ({ index: r.index, name: r.name || r.label, level: Number(r.cells[level]?.text ?? 0), value: Number(r.cells[value]?.text ?? 0) }))
    .filter((p) => p.value > 0);
}

/** The form's field that holds the value: by its place in the record, or by its column when the row has no record.
 *  As the row stores it (`storedField`): the dot moves the item's attack and leaves its spread, so the highest attack
 *  goes with it, as the chart's line says. */
export function statField(groups: Group[], get: Get, stat: Stat): Field | undefined {
  const at = (is: (p: Place) => boolean) => groups.flatMap((g) => g.fields).find((f) => f.at.some(is) && readField(f, get) !== undefined);
  const f = at((p) => !Array.isArray(p) && p.list === "fixed_record" && p.byte === BYTE[stat]) ?? at((p) => Array.isArray(p) && p.length === 1 && p[0] === stat);
  return f && storedField(f);
}

/** The lowest and the highest number the dot writes: what every place of the field takes. `type`: as in `checkField`. */
export function limitsOf(f: Field, get: Get, type: (path: Step[]) => string | undefined): [number, number] {
  const [from, to] = f.range ?? [0, MOST];
  const places = placesOf(f, get).map((p) => (Array.isArray(p) ? rangeOf(type(p) ?? "") : { min: 0, max: 256 ** p.size - 1 }));
  return [Math.max(0, from, ...places.map((r) => r?.min ?? 0)), Math.min(MOST, to, ...places.map((r) => r?.max ?? MOST))];
}

/** What the field says: the draft's number, or the text typed in it that is not that number. A held drag ends when it is no longer what the drag left there. */
export const fieldSays = (value: number, typed: string | undefined): string => (typed === undefined || parseInteger(typed) === value ? String(value) : typed);

/** The ends of the chart: its highest value and its last level. */
export const endsOf = (values: number[], levels: number[]): { top: number; last: number } => ({ top: Math.max(1, ...values) * 1.15, last: Math.max(10, ...levels) });

/** The numbers beside the chart's height. */
export const ticksOf = (top: number): number[] => {
  const step = top < 100 ? 1 : 10;
  return [...new Set([0.25, 0.5, 0.75].map((part) => Math.round((top * part) / step) * step))].filter((n) => n > 0);
};

/** The value once the pointer is `down` pixels under where it took the dot, on a chart `height` pixels high. */
export const dragged = (from: number, down: number, height: number, top: number, [lo, hi]: [number, number]): number =>
  Math.round(Math.max(lo, Math.min(hi, Math.floor(top), from - (down / (height || 1)) * top)));

/** Pixels a click may slip. */
const SLIP = 4;
/** `dragged` without the slip: its pixels change nothing and do not count, so the value does not jump when the drag starts. */
export function pulled(from: number, down: number, height: number, top: number, limits: [number, number]): number {
  const far = Math.abs(down) - SLIP;
  return far > 0 ? dragged(from, Math.sign(down) * far, height, top, limits) : from;
}
