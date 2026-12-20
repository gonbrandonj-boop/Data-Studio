// The measured heat of a map (Build > Performance, "Measure the whole map"): the picture is looked at from the same
// distance over each of a grid of places and timed there, so what a place costs is what this computer took to draw it,
// ground, water, effects, monsters and all. Nothing is counted from the files and no number comes from anywhere else.
// Pure: the window does the looking and the timing.
import { ramp } from "../proof/heat.ts";
import { atShare, BUDGET } from "./measure.ts";

/** Places a side of the map. */
export const HEAT_SIDE = 8;
/** Pictures drawn at each place. The first ones send the graphics card what was not seen before, so their times are
 *  of that and not of the place: the page's time counts from picture `PAGE_FROM`, the card's (which comes a picture or
 *  more late) from `CARD_FROM`. */
export const HEAT_PICTURES = 16, PAGE_FROM = 3, CARD_FROM = 5;
/** How far down every place is looked at, in radians, facing north: the same for each, so they compare. Steep, so the
 *  picture is of the place and its neighbours and not of the whole map behind it (measured on a real map at 0.6: every
 *  place of the southern rows drew the same 4 million triangles to the north of it). */
export const LOOK_DOWN = 1;
/** How many of the slowest places are listed. */
export const SLOWEST = 8;

/** A place looked at: its middle, in the game's steps. */
export interface Spot { x: number; z: number }
/** What its pictures took, in milliseconds (`card` null: not measured here), and the last one's draw calls and triangles. */
export interface Timed extends Spot { page: number; card: number | null; calls: number; triangles: number }

/** The middles of `side` x `side` places of a map `size` steps wide, row by row from the south-west. */
export function spotsOf(size: number, side = HEAT_SIDE): Spot[] {
  const step = size / side, out: Spot[] = [];
  if (!(size > 0) || !(side >= 1)) return out;
  for (let r = 0; r < side; r++) for (let c = 0; c < side; c++) out.push({ x: (c + 0.5) * step, z: (r + 0.5) * step });
  return out;
}

/** The middle one of the times that count: those of picture `from` on. null when none does. */
export function middleFrom(times: readonly (number | null)[], from: number): number | null {
  const kept = times.slice(from).filter((t): t is number => t !== null && Number.isFinite(t)).sort((a, b) => a - b);
  return kept.length ? atShare(kept, 0.5) : null;
}

/** What limits a place's pictures a second: the longer of the page's time and the card's. */
export const slower = (t: Timed): number => Math.max(t.page, t.card ?? 0);

export interface MapHeat {
  /** Places a side, and one's width in steps. */
  side: number;
  step: number;
  /** Every place timed, in the order of `spotsOf`; fewer than side x side when the measuring was stopped. */
  timed: Timed[];
  /** The slowest, slowest first. */
  slowest: Timed[];
  /** How many take longer than a picture has at 60 a second. */
  over: number;
}

export function heatOf(size: number, timed: readonly Timed[], side = HEAT_SIDE): MapHeat {
  const slowest = [...timed].sort((a, b) => slower(b) - slower(a)).slice(0, SLOWEST);
  return { side, step: size / side, timed: [...timed], slowest, over: timed.filter((t) => slower(t) > BUDGET).length };
}

/** The heat as RGBA texels, a place each: red where a picture takes longer than it has at 60 a second, else from blue
 *  to yellow by how much of that time it takes; a place not timed is clear. */
export function heatPixels(heat: MapHeat): Uint8Array {
  const out = new Uint8Array(heat.side * heat.side * 4);
  heat.timed.forEach((t, i) => {
    const ms = slower(t);
    if (i >= heat.side * heat.side || !Number.isFinite(ms)) return;
    if (ms > BUDGET) out.set([235, 40, 40, 190], i * 4);
    else out.set([...ramp((ms / BUDGET) * 0.66), 110], i * 4);
  });
  return out;
}

const one = (n: number) => (n >= 100 ? n.toFixed(0) : n.toFixed(1));
const whole = (n: number) => Math.round(n).toLocaleString("en-US");

/** One place, as a line. */
export function spotWords(t: Timed): string {
  return `${one(slower(t))} ms at ${whole(t.x)}, ${whole(t.z)}: the page ${one(t.page)} ms, the card ${t.card === null ? "not measured" : `${one(t.card)} ms`}, ${whole(t.calls)} draw calls, ${whole(t.triangles)} triangles`;
}

/** What was measured, as lines of text to copy. `away`: how far the camera stood from each place, in steps. */
export function heatText(heat: MapHeat, where: string, away: number): string {
  const all = heat.side * heat.side, n = heat.timed.length;
  if (!n) return `${where}: no place was timed.`;
  const times = heat.timed.map(slower).sort((a, b) => a - b);
  return [
    `${where}: ${n === all ? `${whole(all)} places` : `${whole(n)} of ${whole(all)} places (stopped)`} of ${whole(heat.step)} x ${whole(heat.step)} steps, each looked at from ${whole(away)} steps away, ${HEAT_PICTURES} pictures each.`,
    `A picture took ${one(times[0]!)} ms at the quickest place, ${one(atShare(times, 0.5))} ms at the middle one and ${one(times[times.length - 1]!)} ms at the slowest (the longer of the page's time and the card's).`,
    heat.over ? `${whole(heat.over)} ${heat.over === 1 ? "place takes" : "places take"} longer than the ${one(BUDGET)} ms a picture has at 60 a second.` : `No place takes longer than the ${one(BUDGET)} ms a picture has at 60 a second.`,
    "The slowest:",
    ...heat.slowest.map(spotWords),
  ].join("\n");
}
