// Where Details stands (docs/REDESIGN.md C2): docked at the right, at the left or under the areas, or floating over
// them, and whether it is folded to a strip of its tabs' names. Pure: no React, no store. The panel is Drawer.tsx; the
// store keeps `Placing` between runs (stores/app.ts). What Details is about and whether it is shown stay in rules.ts.

export const PLACES = ["right", "left", "below", "float"] as const;
export type Place = (typeof PLACES)[number];

/** A floating panel's place and size in the workspace, in CSS pixels from its top left corner. */
export interface Box {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface Placing {
  place: Place;
  folded: boolean;
  /** Kept while docked too, so floating again finds the panel where it was left. */
  box: Box;
}

/** A floating panel is never smaller: its four tabs, with the count Changes shows, and its two buttons need the width
 *  (measured in the window: 381 with a count of one figure). */
export const LEAST = { w: 392, h: 200 } as const;
/** One press of an arrow key moves or sizes a floating panel by this. */
export const STEP = 16;
/** The height of the panel's head: what is left of a floating panel that is folded. */
export const HEAD = 41;
/** The height of a floating panel that is folded: the handle it is moved by (16), its head, and its line above and
 *  below (measured in the window: 59). */
export const FOLDED = 16 + HEAD + 2;

export const FIRST: Placing = { place: "right", folded: false, box: { x: 24, y: 24, w: 400, h: 460 } };

/** Whether Details takes its width from the areas: docked at a side and not folded. Under them, floating or folded
 *  to a strip it leaves them their width, so two areas keep it at any window size (rules.ts `fitsDrawer`). */
export const takesWidth = (p: Pick<Placing, "place" | "folded">): boolean => (p.place === "right" || p.place === "left") && !p.folded;

const whole = (n: number, least: number, most: number): number => Math.round(Math.min(Math.max(n, least), Math.max(least, most)));

/** `box` inside a workspace of `width` by `height`: no smaller than `LEAST`, no larger than the workspace, and wholly
 *  inside it. A panel left on a screen that is gone, or in a window that has since been made small, comes back into
 *  view; a workspace smaller than `LEAST` gets the panel at its corner. */
export function boxIn(box: Box, width: number, height: number, folded = false): Box {
  const w = whole(box.w, LEAST.w, width), h = whole(box.h, LEAST.h, height);
  // Folded, only its handle and head are drawn: it goes down to the workspace's lower edge by those, and keeps the
  // height it opens to again.
  const drawn = folded ? Math.min(FOLDED, h) : h;
  return { x: whole(box.x, 0, width - w), y: whole(box.y, 0, height - drawn), w, h };
}

/** `box` moved by `dx`, `dy`, kept inside the workspace. */
export const movedBox = (box: Box, dx: number, dy: number, width: number, height: number, folded = false): Box => boxIn({ ...box, x: box.x + dx, y: box.y + dy }, width, height, folded);

/** `box` made larger by `dw`, `dh` at its right and lower edges: its corner stays, so it stops at the workspace's edge. */
export function sizedBox(box: Box, dw: number, dh: number, width: number, height: number): Box {
  const at = boxIn(box, width, height);
  return { ...at, w: whole(at.w + dw, LEAST.w, width - at.x), h: whole(at.h + dh, LEAST.h, height - at.y) };
}

/** What an arrow key does to a floating panel: moves it, or with Shift sizes it; null for any other key. */
export function boxByKey(box: Box, key: string, shift: boolean, width: number, height: number, folded = false): Box | null {
  const by: Record<string, [number, number]> = { ArrowLeft: [-STEP, 0], ArrowRight: [STEP, 0], ArrowUp: [0, -STEP], ArrowDown: [0, STEP] };
  const d = by[key];
  if (!d) return null;
  // Folded it has no size to see: only its width is changed, which is seen.
  if (shift) return folded ? (d[0] ? { ...sizedBox(box, d[0], 0, width, height), y: boxIn(box, width, height, true).y } : null) : sizedBox(box, d[0], d[1], width, height);
  return movedBox(box, d[0], d[1], width, height, folded);
}

const KEPT_VERSION = 1;
const finite = (n: unknown): n is number => typeof n === "number" && Number.isFinite(n);

export const placingToKeep = (p: Placing): string => JSON.stringify({ v: KEPT_VERSION, place: p.place, folded: p.folded, box: p.box });

/** What `placingToKeep` kept, read part by part: a place it never wrote, a fold that is no yes or no, or a box with a
 *  number missing each fall back to the first run's by themselves, so one bad part loses only itself. Nothing kept,
 *  or another version: the first run's. */
export function placingFromKept(text: string | null): Placing {
  const first = (): Placing => ({ ...FIRST, box: { ...FIRST.box } });
  try {
    const kept: unknown = JSON.parse(text ?? "null");
    if (typeof kept !== "object" || kept === null || (kept as { v?: unknown }).v !== KEPT_VERSION) return first();
    const { place, folded, box } = kept as { place?: unknown; folded?: unknown; box?: unknown };
    const b = (typeof box === "object" && box !== null ? box : {}) as Partial<Record<keyof Box, unknown>>;
    const sound = finite(b.x) && finite(b.y) && finite(b.w) && finite(b.h) && b.w > 0 && b.h > 0;
    return {
      place: PLACES.find((p) => p === place) ?? FIRST.place,
      folded: typeof folded === "boolean" ? folded : FIRST.folded,
      box: sound ? { x: b.x as number, y: b.y as number, w: b.w as number, h: b.h as number } : { ...FIRST.box },
    };
  } catch {
    return first();
  }
}
