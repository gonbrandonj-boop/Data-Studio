// The part of a sound chosen on its timeline: the same two times Trim and level's boxes hold, so a drag and a typed
// time are one thing. Counted as the backend cuts (`studio-media/src/sound/shape.rs`): whole milliseconds, the start
// kept and the end not, a time's sample the one at or before it. Pure, so a UI test loads it.

import { msOf, secondsText } from "../legacy/shapeRules.ts";

/** A part of a sound: from `fromMs` (kept) up to `toMs` (not kept), in the sound before any trim. */
export interface Part {
  fromMs: number;
  toMs: number;
}

/** The pointer moves this far before a press is a drag and not a click, in CSS pixels. */
export const SLOP = 4;
/** The shortest part a drag makes. */
export const SHORTEST_MS = 1;
/** How near an edge a press takes hold of it, in CSS pixels. */
export const EDGE = 6;

const bound = (ms: number, length: number): number => Math.max(0, Math.min(length, Math.round(ms)));

/** The time under a point `x` of a timeline `width` wide that shows `length` milliseconds. */
export const msAt = (x: number, width: number, length: number): number => (width > 0 ? bound((x / width) * length, length) : 0);

/** The sample a time falls on, as the backend counts it (`frame_at`). */
export const frameAt = (ms: number, rate: number): number => Math.floor((ms * rate) / 1000);

/**
 * How many samples of each channel a part holds, in a sound of `frames` samples at `rate` that is `length` whole
 * milliseconds long. A part that ends at the sound's end is sent with no end and keeps every sample left, also the
 * few past the last whole millisecond.
 */
export const framesOf = (part: Part, rate: number, frames: number, length: number): number =>
  Math.max(0, (part.toMs >= length ? frames : Math.min(frames, frameAt(part.toMs, rate))) - Math.min(frames, frameAt(part.fromMs, rate)));

/** Whether the pointer has left the press: before that an edge held or a part being moved stays where it is. */
export const left = (x0: number, x: number): boolean => Math.abs(x - x0) >= SLOP;

/**
 * Whether the play head reached the part's end since the frame before (`before`: the part then and where the play head
 * was, in milliseconds). A play head put outside the part, or a part changed under it, has reached no end.
 */
export const crossed = (part: Part, before: { part: Part; at: number } | null, ms: number): boolean =>
  !!before && before.part.fromMs === part.fromMs && before.part.toMs === part.toMs && before.at < part.toMs && ms >= part.toMs;

/** A part with its ends in order, inside the sound and never empty; null when the sound has no length. */
export function partBetween(a: number, b: number, length: number): Part | null {
  if (!(length >= SHORTEST_MS)) return null;
  let [fromMs, toMs] = [bound(Math.min(a, b), length), bound(Math.max(a, b), length)];
  if (toMs - fromMs < SHORTEST_MS) {
    if (fromMs + SHORTEST_MS <= length) toMs = fromMs + SHORTEST_MS;
    else fromMs = toMs - SHORTEST_MS;
  }
  return { fromMs, toMs };
}

/** The part a drag from `x0` to `x1` chooses; null while the pointer has not left the press (a click). */
export const dragged = (x0: number, x1: number, width: number, length: number): Part | null =>
  Math.abs(x1 - x0) < SLOP ? null : partBetween(msAt(x0, width, length), msAt(x1, width, length), length);

/** A part with one edge taken to `ms`: the other edge stays, and the edge stops one step short of it. */
export function resized(part: Part, edge: "from" | "to", ms: number, length: number): Part {
  const at = bound(ms, length);
  return edge === "from" ? { fromMs: Math.min(at, part.toMs - SHORTEST_MS), toMs: part.toMs } : { fromMs: part.fromMs, toMs: Math.max(at, part.fromMs + SHORTEST_MS) };
}

/** A part moved by `byMs`, as long as it was: it stops at the sound's ends. */
export function moved(part: Part, byMs: number, length: number): Part {
  const size = part.toMs - part.fromMs;
  const fromMs = Math.max(0, Math.min(length - size, Math.round(part.fromMs + byMs)));
  return { fromMs, toMs: fromMs + size };
}

/** Which of a part's edges a press at `x` takes hold of, the nearer one when both are near; null when neither. */
export function edgeAt(part: Part, x: number, width: number, length: number): "from" | "to" | null {
  if (!(length > 0)) return null;
  const [a, b] = [Math.abs(x - (part.fromMs / length) * width), Math.abs(x - (part.toMs / length) * width)];
  if (Math.min(a, b) > EDGE) return null;
  return a <= b ? "from" : "to";
}

/** The part the two boxes name, in a sound `length` milliseconds long; null when they name the whole sound or no part. */
export function partOf(typed: { from: string; to: string }, length: number): Part | null {
  const [from, to] = [msOf(typed.from), msOf(typed.to)];
  if (Number.isNaN(from) || Number.isNaN(to)) return null;
  const fromMs = from ?? 0;
  const toMs = to !== null && to < length ? to : length;
  if (fromMs >= length || toMs <= fromMs) return null;
  return fromMs === 0 && toMs === length ? null : { fromMs, toMs };
}

/** A part as the two boxes hold it: an end at the sound's own start or end is left empty, as the boxes read it. */
export const typedOf = (part: Part | null, length: number): { from: string; to: string } => ({
  from: part && part.fromMs > 0 ? secondsText(part.fromMs) : "",
  to: part && part.toMs < length ? secondsText(part.toMs) : "",
});

const fixed = (ms: number): string => (ms / 1000).toFixed(3);

/** A part in words: `0.100 – 0.600 s · 0.500 s · 11,025 samples`. */
export const partText = (part: Part, rate: number, frames: number, length: number): string => {
  const n = framesOf(part, rate, frames, length);
  return `${fixed(part.fromMs)} – ${fixed(part.toMs)} s · ${fixed(part.toMs - part.fromMs)} s · ${n.toLocaleString("en-US")} ${n === 1 ? "sample" : "samples"}`;
};

/** Where a part's ends are on its timeline, as shares of its width. */
export const spanOf = (part: Part, length: number): { left: number; width: number } =>
  length > 0 ? { left: part.fromMs / length, width: (part.toMs - part.fromMs) / length } : { left: 0, width: 0 };
