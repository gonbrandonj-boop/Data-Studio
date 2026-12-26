// The exploded view's rules (Direction D v31, `viewport11.jsx`): where each part of a model stands when the parts
// are drawn apart, how far apart a number from 0 to 100 means, and what the keys and a drag do. Nothing here draws.
//
// The reference moves each part by a table of offsets written by hand for the five part names of its own demo
// model (`viewport11.jsx:28-33`), which no real file has. The rule here is ours: the parts are drawn apart along the
// model's longest side, in the order they stand along it, until none reaches into the next and a gap stands
// between each two; nothing moves across that line. It needs nothing but the parts' own points, gives the same
// result every time, and leaves a model read from its files as it is (only the drawing moves).

export type V3 = [number, number, number];
/** The box round a part's points. */
export interface PartBox { min: V3; max: V3 }

/** The box round points given as x, y, z after each other; null: no point, or one that is no number. */
export function boxOf(positions: ArrayLike<number>): PartBox | null {
  if (positions.length < 3) return null;
  const min: V3 = [Infinity, Infinity, Infinity], max: V3 = [-Infinity, -Infinity, -Infinity];
  for (let i = 0; i + 2 < positions.length; i += 3)
    for (let k = 0; k < 3; k++) {
      const v = positions[i + k]!;
      if (!Number.isFinite(v)) return null;
      if (v < min[k]!) min[k] = v;
      if (v > max[k]!) max[k] = v;
    }
  return { min, max };
}

/** The gap between two parts at full separation, as a part of the model's own length along that side. */
export const GAP = 0.16;

/** How far each part stands from its own place at full separation (100), in the parts' order; a part without a
 *  box does not move. Along the longest side of the box round them all: sorted by their middles there (the file's
 *  order where two are level), each is moved just far enough to clear every part before it by the gap, never nearer
 *  to the one before than it was, and the whole is then put back round the model's middle. */
export function partOffsets(boxes: readonly (PartBox | null)[]): V3[] {
  const out: V3[] = boxes.map(() => [0, 0, 0]);
  const real = boxes.map((b, i) => ({ b, i })).filter((p): p is { b: PartBox; i: number } => p.b !== null);
  if (real.length < 2) return out;
  const size = [0, 1, 2].map((k) => Math.max(...real.map((p) => p.b.max[k]!)) - Math.min(...real.map((p) => p.b.min[k]!)));
  const axis = size[1]! >= size[0]! && size[1]! >= size[2]! ? 1 : size[0]! >= size[2]! ? 0 : 2; // level: the height first
  const long = size[axis]!;
  if (!(long > 0)) return out;
  const gap = long * GAP;
  const order = [...real].sort((a, b) => a.b.min[axis]! + a.b.max[axis]! - (b.b.min[axis]! + b.b.max[axis]!) || a.i - b.i);
  let shift = 0, reach = -Infinity;
  const shifts: number[] = [];
  for (const p of order) {
    shift = Math.max(shift, reach + gap - p.b.min[axis]!);
    shifts.push(shift);
    reach = Math.max(reach, p.b.max[axis]! + shift);
  }
  // Round the middle: the first part goes back by half of what the last went forward.
  const half = shifts[shifts.length - 1]! / 2;
  order.forEach((p, n) => (out[p.i]![axis] = shifts[n]! - half));
  return out;
}

/** The offsets at a separation from 0 to 100, as the view takes them: x, y, z after each other. */
export function apartAt(offsets: readonly V3[], spread: number): Float32Array {
  const k = clampSpread(spread) / 100;
  const out = new Float32Array(offsets.length * 3);
  offsets.forEach((o, i) => out.set([o[0] * k, o[1] * k, o[2] * k], i * 3));
  return out;
}

/** The separation the view opens at, and the one "Separate" goes to (`viewport11.jsx:127, 133`). */
export const SPREAD_FIRST = 84;
export const clampSpread = (v: number): number => Math.min(100, Math.max(0, Math.round(Number.isFinite(v) ? v : 0)));
/** A drag on a part: 0.42 of a separation for each pixel to the right; with Shift, in tens (`viewport11.jsx:186-188`). */
export const dragSpread = (from: number, dx: number, tens: boolean): number => {
  const to = clampSpread(from + dx * 0.42);
  return tens ? Math.round(to / 10) * 10 : to;
};
/** A press that moved less than this is a press on the part, not a drag (`viewport11.jsx:195`). */
export const SLID = 3;

/** "Assemble" and "Separate" (X) take this long, eased in and out (`viewport11.jsx:133-139`). */
export const TWEEN_MS = 330;
/** Where a separation going from `from` to `to` stands after `ms`: a whole number, `to` at the end. */
export function tweenAt(from: number, to: number, ms: number): number {
  const k = Math.min(1, Math.max(0, ms / TWEEN_MS));
  return k >= 1 ? to : Math.round(from + (to - from) * k * k * (3 - 2 * k));
}
/** Where X takes the separation: together when it is apart at all, else apart as the view opens. */
export const toggleSpread = (spread: number): number => (spread > 0 ? 0 : SPREAD_FIRST);

/** How the parts are drawn (`viewport11.jsx:199`). */
export const STYLES = ["Material", "Clay", "Wireframe"] as const;
export type RoomStyle = (typeof STYLES)[number];

/** What a part chosen means: the one chosen again is let go; another one is chosen, and stays alone if one was
 *  (`viewport11.jsx:149`). */
export function choosePart(now: { part: number | null; alone: boolean }, part: number): { part: number | null; alone: boolean } {
  return now.part === part ? { part: null, alone: false } : { part, alone: now.alone };
}

/** What a key does in the view; null: nothing here (`viewport11.jsx:152-168`). `onStage`: the keyboard is on the
 *  picture, where the arrows, the digits and the zoom keys act. A held Ctrl, Alt or the Windows key leaves every
 *  key but Escape alone. */
export type RoomKey =
  | { do: "escape" | "frame" | "isolate" | "labels" | "toggle" }
  | { do: "turn"; yaw: number; pitch: number }
  | { do: "zoom"; by: number }
  | { do: "part"; part: number };
export function roomKey(e: { key: string; ctrlKey: boolean; metaKey: boolean; altKey: boolean; shiftKey: boolean; repeat?: boolean }, onStage: boolean, parts: number): RoomKey | null {
  if (e.key === "Escape") return { do: "escape" };
  if (e.ctrlKey || e.metaKey || e.altKey) return null;
  const k = e.key.toLowerCase();
  if (k === "f") return { do: "frame" };
  if (k === "i") return { do: "isolate" };
  if (k === "l") return { do: "labels" };
  if (k === "x") return e.repeat ? null : { do: "toggle" };
  if (!onStage) return null;
  const step = ((e.shiftKey ? 15 : 5) * Math.PI) / 180;
  if (e.key === "ArrowRight") return { do: "turn", yaw: step, pitch: 0 };
  if (e.key === "ArrowLeft") return { do: "turn", yaw: -step, pitch: 0 };
  if (e.key === "ArrowDown") return { do: "turn", yaw: 0, pitch: step };
  if (e.key === "ArrowUp") return { do: "turn", yaw: 0, pitch: -step };
  if (e.key === "+" || e.key === "=") return { do: "zoom", by: 1.1 };
  if (e.key === "-") return { do: "zoom", by: 0.9 };
  const digit = /^[1-9]$/.test(e.key) ? Number(e.key) : 0;
  return digit >= 1 && digit <= parts ? { do: "part", part: digit - 1 } : null;
}

/** The camera's nearness the zoom keys and the wheel may reach, in percent of where a frame puts it
 *  (`viewport11.jsx:150`: 0.55 to 3). */
export const ZOOM = { least: 55, most: 300 };
export const zoomBy = (percent: number, by: number): number => Math.min(ZOOM.most, Math.max(ZOOM.least, Math.round(percent * by)));

/** Why the view is not offered; null: it is. */
export const explodeOff = (parts: number, drawn: boolean): string | null =>
  !drawn ? "No model is drawn" : parts < 2 ? "This model is one part: there is nothing to draw apart" : null;
/** X on the stage, without Ctrl, Alt or the Windows key, not held down (`view.jsx:518, 533`). */
export const isExplodeKey = (e: { key: string; ctrlKey: boolean; metaKey: boolean; altKey: boolean; repeat?: boolean }): boolean =>
  e.key.toLowerCase() === "x" && !e.ctrlKey && !e.metaKey && !e.altKey && !e.repeat;
