// A measurement of the 3D picture: it is drawn again and again for a while from where the camera is, and each
// picture's times are kept. What is said of it is what was measured on this computer, with no number from anywhere
// else. Pure.

/** A picture a second that editing should hold, and the milliseconds that leaves each one. */
export const TARGET = 60;
export const BUDGET = 1000 / TARGET;

export interface Measured {
  /** How long it ran, in milliseconds, and the pictures drawn in it. */
  ms: number;
  pictures: number;
  /** Pictures a second. */
  rate: number;
  /** The page's time for a picture, in milliseconds: the middle one, the one 95 of 100 are under, and the longest. */
  cpu: { middle: number; most95: number; most: number } | null;
  /** The graphics card's, of the pictures that were timed (not all are); null where it is not measured. */
  gpu: { middle: number; most95: number; most: number; timed: number } | null;
  /** The last picture's draw calls and triangles, and the instances drawn of those there are. */
  calls: number;
  triangles: number;
  shown: number | null;
  instances: number | null;
}

/** The value `share` of the way through `sorted` (0: the least, 1: the most). */
export function atShare(sorted: readonly number[], share: number): number {
  return sorted[Math.min(sorted.length - 1, Math.max(0, Math.floor(sorted.length * share)))] ?? NaN;
}

export function measuredOf(ms: number, pictures: number, cpu: readonly number[], gpu: readonly number[], last: Pick<Measured, "calls" | "triangles" | "shown" | "instances">): Measured {
  const c = [...cpu].filter(Number.isFinite).sort((a, b) => a - b), g = [...gpu].filter(Number.isFinite).sort((a, b) => a - b);
  return {
    ms, pictures, rate: ms > 0 ? (pictures * 1000) / ms : 0,
    cpu: c.length ? { middle: atShare(c, 0.5), most95: atShare(c, 0.95), most: c[c.length - 1]! } : null,
    gpu: g.length ? { middle: atShare(g, 0.5), most95: atShare(g, 0.95), most: g[g.length - 1]!, timed: g.length } : null,
    ...last,
  };
}

const one = (n: number) => (n >= 100 ? n.toFixed(0) : n.toFixed(1));

/** Whether what was measured leaves room for `TARGET` pictures a second: the time 95 of 100 pictures were under, the
 *  page's and, where it is known, the card's (one long picture in a hundred is not what editing feels like; the longest
 *  is said beside it). Said of what was measured only: the browser draws no faster than the screen shows. */
export function targetWords(m: Measured): string {
  if (!m.cpu) return "No picture was drawn, so nothing is known.";
  const page = m.cpu.most95, card = m.gpu?.most95 ?? null, need = `${TARGET} a second leave ${one(BUDGET)} ms a picture`;
  if (page > BUDGET) return `${need}: the page alone took ${one(page)} ms, so this view does not hold ${TARGET}.`;
  if (card !== null && card > BUDGET) return `${need}: the graphics card took ${one(card)} ms, so this view does not hold ${TARGET}.`;
  if (m.rate < TARGET - 1) return `${need}; the page took ${one(page)} ms${card !== null ? ` and the card ${one(card)} ms` : ""}, yet ${one(m.rate)} a second were drawn: something else held the picture back.`;
  return `${need}: the page took ${one(page)} ms${card !== null ? ` and the card ${one(card)} ms` : " (the card's time is not measured here)"}, and ${one(m.rate)} a second were drawn. This view holds ${TARGET}.`;
}

/** What was measured, as lines of text to copy. */
export function measuredText(m: Measured, where: string): string {
  const n = (v: number) => Math.round(v).toLocaleString("en-US");
  return [
    `${where}: ${n(m.pictures)} pictures in ${(m.ms / 1000).toFixed(1)} s, ${one(m.rate)} a second.`,
    m.cpu ? `The page: ${one(m.cpu.middle)} ms a picture (middle), ${one(m.cpu.most95)} ms (95 of 100 under), ${one(m.cpu.most)} ms (longest).` : "The page: no picture was drawn.",
    m.gpu ? `The graphics card: ${one(m.gpu.middle)} ms (middle), ${one(m.gpu.most95)} ms (95 of 100 under), ${one(m.gpu.most)} ms (longest) of ${n(m.gpu.timed)} pictures timed.` : "The graphics card: not measured here.",
    `${n(m.calls)} draw calls, ${n(m.triangles)} triangles${m.instances !== null && m.shown !== null ? `, ${n(m.shown)} of ${n(m.instances)} placed instances in view` : ""}.`,
    targetWords(m),
  ].join("\n");
}
