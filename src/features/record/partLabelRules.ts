// The labels of a model's parts on the stage (Direction D v31's "Label model parts", `studio18.jsx:1-112`): which
// of the parts the picture shows get a label, and where each label and its line stand. Pure.

/** A part the picture shows, at a place of the stage (pixels from its left and top). */
export interface PartAnchor { part: number; x: number; y: number }
/** A part's label: its box's left and top, its side of the stage, and where its line starts on the model. */
export interface PartLabel { part: number; side: "left" | "right"; left: number; top: number; x: number; y: number }

/** A small stage has smaller labels, fewer of them and nearer to each other. */
export const isSmall = (w: number, h: number): boolean => w < 560 || h < 390;
/** A label's width is ours where the stage has the room: a part is named by its file, and the reference's widths
 *  (129, and 89 on a small stage, made for "Blade" and "Grip") cut a character's parts to "humf_h" (seen in the real
 *  window, 2026-12-25). These hold a name of thirteen letters whole. */
const ROOMY = 420;
const WIDE = { small: 132, large: 150, narrow: 89 };
/** The measures of a label and of its column, for a stage of that size (the reference's, `studio18.jsx:31-60`, but
 *  the width and a small label's distance from the right edge, which clears the tool column). */
export function labelMeasures(w: number, h: number) {
  const small = isSmall(w, h);
  return small
    ? { small, wide: w >= ROOMY ? WIDE.small : WIDE.narrow, high: 30, most: 4, apart: 31, gap: 38, top: 73, bottom: h - 101, left: 16, right: 52 }
    : { small, wide: WIDE.large, high: 48, most: 6, apart: 46, gap: 62, top: 92, bottom: h - 104, left: 16, right: 60 };
}

/** A part's name on its label: its file without the folders and without the ending, which says the least. */
export const labelName = (file: string, part: number): string => (file.split(/[\\/]/).pop() ?? "").replace(/\.[A-Za-z0-9]{1,5}$/, "") || `Part ${part + 1}`;

/** The labels for the parts seen on a stage `w` by `h`. The parts furthest from the stage's middle height come
 *  first when there are more than the stage has labels for, and a part whose place is too near one already taken
 *  has none. Each stands in the column of its side, at its place's height where there is room, in the order of the
 *  places from top to bottom, so no two lines cross; a column that is full gives to the other, and a part with no
 *  room in either has no label. */
export function layLabels(anchors: readonly PartAnchor[], w: number, h: number, first: number | null = null): PartLabel[] {
  const m = labelMeasures(w, h);
  const rows = m.bottom >= m.top ? Math.floor((m.bottom - m.top) / m.gap) + 1 : 0;
  if (rows <= 0 || w < m.wide * 2 + m.left + m.right) return [];
  const kept: PartAnchor[] = [];
  // `first`: a part that has its label before any other, where the picture shows it at all.
  for (const a of [...anchors].sort((p, q) => Number(q.part === first) - Number(p.part === first) || Math.abs(q.y - h / 2) - Math.abs(p.y - h / 2) || p.part - q.part)) {
    if (kept.length >= m.most) break;
    if (kept.every((k) => Math.hypot(k.x - a.x, k.y - a.y) >= m.apart)) kept.push(a);
  }
  const sides: Record<"left" | "right", PartAnchor[]> = { left: [], right: [] };
  for (const a of kept) {
    const own = a.x < w / 2 ? "left" : "right", other = own === "left" ? "right" : "left";
    if (sides[own].length < rows) sides[own].push(a);
    else if (sides[other].length < rows) sides[other].push(a);
  }
  const out: PartLabel[] = [];
  for (const side of ["left", "right"] as const) {
    const column = sides[side].sort((p, q) => p.y - q.y || p.part - q.part);
    const at = column.map((a) => Math.min(m.bottom, Math.max(m.top, a.y)));
    for (let i = 1; i < at.length; i++) at[i] = Math.max(at[i]!, at[i - 1]! + m.gap); // each under the one before
    if (at.length && at[at.length - 1]! > m.bottom) {
      at[at.length - 1] = m.bottom;
      for (let i = at.length - 2; i >= 0; i--) at[i] = Math.min(at[i]!, at[i + 1]! - m.gap); // and none under the last row
    }
    column.forEach((a, i) => out.push({ part: a.part, side, left: side === "left" ? m.left : w - m.right - m.wide, top: Math.round(at[i]! - m.high / 2), x: a.x, y: a.y }));
  }
  return out;
}

/** A label's line: from the place on the model to a bend level with the label, then to the label's inner edge. */
export function labelLine(l: PartLabel, wide: number, high: number): [number, number][] {
  const edge = l.side === "left" ? l.left + wide : l.left, level = l.top + high / 2;
  const reach = Math.abs(l.x - edge);
  const bend = edge + (l.side === "left" ? 1 : -1) * Math.min(reach, Math.max(14, reach - Math.abs(l.y - level)));
  return [[l.x, l.y], [bend, level], [edge, level]];
}

/** The label the keyboard goes to from label `at` of `count`, in the order they are drawn (the left column from the
 *  top, then the right): the arrows go round, Home and End to the ends. */
export function labelStep(at: number, count: number, key: string): number | null {
  if (count <= 0 || at < 0) return null;
  if (key === "ArrowDown" || key === "ArrowRight") return (at + 1) % count;
  if (key === "ArrowUp" || key === "ArrowLeft") return (at - 1 + count) % count;
  if (key === "Home") return 0;
  if (key === "End") return count - 1;
  return null;
}

/** I alone, not held down: the key that names the parts on the stage, and takes the names away. */
export const isLabelKey = (e: { key: string; shiftKey: boolean; repeat?: boolean }): boolean => e.key.toLowerCase() === "i" && !e.shiftKey && !e.repeat;

/** What is said of the labels drawn. */
export const labelsSay = (shown: number, parts: number): string =>
  shown === 0 ? "No part of the model is in the picture to be labelled" : shown === parts ? `${shown === 1 ? "The model's one part is" : `All ${parts} parts are`} labelled` : `${shown} of ${parts} parts are labelled: the others are hidden or behind them`;

/** How long the picture rests before the labels are laid again, and the longest they keep an old place while it
 *  does not rest (a motion plays), in milliseconds. */
export const RELAY = { rest: 85, most: 600 } as const;
