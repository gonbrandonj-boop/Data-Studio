// "Compare models" (Direction D v31 `Pair9`, studio9.jsx): two rows with their models side by side, A and B, their
// cameras linked or each its own, and their numbers in one list with B measured against A. This file is its rules:
// what the two views share, how two models are drawn at one scale, which numbers are listed and what is said of
// them. Pure: no React, no store, no calls.

import type { ColumnView, RowView } from "../../lib/api";
import { numberOf, pagesOf, type Stat } from "./rules.ts";

type V3 = [number, number, number];

/** A stage's view by its own model's measures (components/ModelViewport `StagePose`, without its reach). */
export interface PairView { turn: number; from: V3; zoom: number; slide: V3 }

/** How much of its own fit each model is drawn at: 1 and 1 where each is fitted to its stage ("Fit each"); with
 *  "Same scale" the larger model keeps 1 and the smaller is drawn as much smaller as it is. `reach`: how far a fit
 *  stands from each model (null: none drawn there), which grows with the model. */
export function scalesOf(reach: readonly [number | null, number | null], same: boolean): [number, number] {
  const [a, b] = reach;
  if (!same || a === null || b === null || !(a > 0) || !(b > 0)) return [1, 1];
  const most = Math.max(a, b);
  return [a / most, b / most];
}

/** A stage's own view as the two share it: its zoom without the stage's scale. */
export const shared = (view: PairView, scale: number): PairView => ({ ...view, zoom: view.zoom / (scale > 0 ? scale : 1) });
/** The shared view as one stage draws it. */
export const drawnAt = (view: PairView, scale: number): PairView => ({ ...view, zoom: view.zoom * (scale > 0 ? scale : 1) });

const near = (a: number, b: number, by: number) => Math.abs(a - b) <= by;
/** Whether two views are one to the eye: a view given to a stage and read back differs by rounding alone. */
export function sameView(a: PairView | null, b: PairView | null): boolean {
  if (!a || !b) return a === b;
  const turn = Math.abs(Math.atan2(Math.sin(a.turn - b.turn), Math.cos(a.turn - b.turn)));
  return turn <= 1e-4 && near(a.zoom, b.zoom, Math.max(a.zoom, b.zoom) * 1e-4) && a.from.every((v, i) => near(v, b.from[i]!, 1e-4)) && a.slide.every((v, i) => near(v, b.slide[i]!, 1e-4));
}

/** C alone stands the row beside another (v31's key): never with a modifier, never held down, never while text is
 *  composed. Where it is taken is the caller's: on the model, where a letter is no text. */
export const isPairKey = (e: { key: string; shiftKey: boolean; ctrlKey: boolean; altKey: boolean; metaKey: boolean; repeat?: boolean; isComposing?: boolean }): boolean =>
  e.key.toLowerCase() === "c" && !e.shiftKey && !e.ctrlKey && !e.altKey && !e.metaKey && !e.repeat && !e.isComposing;

/** The nearest and the farthest the keys zoom to, in percent of a fit (the reference's 0.45 to 4). */
export const ZOOM_LEAST = 45, ZOOM_MOST = 400;
/** The zoom one press of minus or plus gives. */
export const zoomStepped = (percent: number, nearer: boolean): number =>
  // A view the wheel took past an end is not pulled back by the key that goes further that way.
  nearer ? Math.max(percent, Math.min(ZOOM_MOST, percent * 1.1)) : Math.min(percent, Math.max(ZOOM_LEAST, percent * 0.9));

const degrees = (radians: number) => Math.round((radians * 180) / Math.PI);
/** What is said of a view while it is turned: how far round, and how far up the camera stands, in whole degrees. */
export function readout(view: PairView): { yaw: number; pitch: number; zoom: number } {
  const y = Math.min(1, Math.max(-1, view.from[1] / (Math.hypot(...view.from) || 1)));
  // The model turned one way is the camera gone round it the other: a drag takes the camera round, the arrows turn
  // the model, and both are one angle to the eye.
  const round = view.turn - Math.atan2(view.from[0], view.from[2]);
  const yaw = degrees(Math.atan2(Math.sin(round), Math.cos(round)));
  return { yaw: yaw === -180 ? 180 : yaw === 0 ? 0 : yaw, pitch: degrees(Math.asin(y)) || 0, zoom: Math.round(view.zoom) };
}

/** One number of the two rows: B's bar and A's by the larger of the two, and B less A. */
export interface PairLine { stat: Stat; a: number; b: number; delta: number }

/** The numbers both rows have, in their list's own order, pages together. One that is 0 in both is left out: an
 *  armour and a shield have no attack to compare. Each row is read by its own table's columns, since the two can be
 *  of two clients. */
export function pairLines(schemaId: string, a: { row: RowView; columns: ColumnView[] } | null, b: { row: RowView; columns: ColumnView[] } | null): PairLine[] {
  if (!a || !b) return [];
  return pagesOf(schemaId).flatMap((page) => page.stats).flatMap((stat) => {
    const va = stat.of((key) => numberOf(a.row, a.columns, key)), vb = stat.of((key) => numberOf(b.row, b.columns, key));
    return va === null || vb === null || (va === 0 && vb === 0) ? [] : [{ stat, a: va, b: vb, delta: vb - va }];
  });
}

/** How many of the numbers differ: the filter button's count. */
export const differing = (lines: readonly PairLine[]): number => lines.filter((l) => l.delta !== 0).length;
/** The filter's own name: "3 different", "1 different", "None different". */
export const differentSaid = (count: number): string => (count === 0 ? "None different" : `${count} different`);

/** How much of its track a value fills, in percent of the larger of the two (the reference's `value / max(1, a, b)`).
 *  A number above 0 is never drawn as nothing. */
export function fillOf(value: number, line: PairLine): number {
  const most = Math.max(1, line.a, line.b);
  return value <= 0 ? 0 : Math.max(2, Math.round((value / most) * 100));
}

/** B less A in words: "+3", "−2", "=". */
export const deltaSaid = (delta: number): string => (delta === 0 ? "=" : `${delta > 0 ? "+" : "−"}${Math.abs(delta).toLocaleString("en-US")}`);

/** The second row of a pair opened on one row `first` of a list of `count` rows: the one compared last (`last`)
 *  where it is another row of the list, else the first of `named` (rows after `first` with a name of their own),
 *  else the row after, else the row before. Null: the list has one row alone. */
export function secondOf(first: number, count: number, last: number | null, named: readonly number[]): number | null {
  if (last !== null && last !== first && last >= 0 && last < count) return last;
  const next = named.find((n) => n !== first && n >= 0 && n < count);
  if (next !== undefined) return next;
  return first + 1 < count ? first + 1 : first > 0 ? first - 1 : null;
}

/** Where a strip's keys take the keyboard among its `count` cards from the one at `at`: one on, one back, the first,
 *  the last; never round. Undefined: not one of the strip's keys. */
export function stripKey(key: string, at: number, count: number): number | undefined {
  if (count <= 0) return undefined;
  const to = key === "ArrowRight" ? at + 1 : key === "ArrowLeft" ? at - 1 : key === "Home" ? 0 : key === "End" ? count - 1 : undefined;
  return to === undefined ? undefined : Math.min(count - 1, Math.max(0, to));
}
