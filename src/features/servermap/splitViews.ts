// The 3D picture's views (View menu): one, or the canvas split in two or four. The first is the perspective view, the
// one that is edited; the others look at what it looks at from above, the front and the side, and are look-only. A
// pointer on the picture is measured here, in the edited view's rectangle, by everything that casts a ray from it.

export type Split = "one" | "two" | "four";
export type ViewKind = "main" | "above" | "front" | "side";
/** A view's place in the picture, counted from its top left. */
export interface ViewRect { kind: ViewKind; x: number; y: number; width: number; height: number }

/** The menu's choices and what each shows, the edited view first. */
export const SPLITS: readonly { split: Split; name: string; kinds: readonly ViewKind[] }[] = [
  { split: "one", name: "One view", kinds: ["main"] },
  { split: "two", name: "Two views", kinds: ["main", "above"] },
  { split: "four", name: "Four views", kinds: ["main", "above", "front", "side"] },
];
/** What a look-only view says in its corner. */
export const VIEW_NAMES: Record<Exclude<ViewKind, "main">, string> = { above: "From above", front: "Front", side: "Side" };

/** Why the menu's choices cannot be made while the game's own picture shows. */
export const ONE_VIEW_ONLY = "The game's own picture has one view only: choose the studio's picture to see more";

const isSplit =(s: unknown): s is Split => SPLITS.some((c) => c.split === s);

/** The views of a picture this large: side by side for two, two rows of two for four. Halves are not rounded, so the
 *  same rectangles serve in pixels and in percent. */
export function viewRects(split: Split, width: number, height: number): ViewRect[] {
  const kinds = SPLITS.find((c) => c.split === split)!.kinds, columns = kinds.length > 1 ? 2 : 1, rows = kinds.length > 2 ? 2 : 1;
  const w = width / columns, h = height / rows;
  return kinds.map((kind, i) => ({ kind, x: (i % columns) * w, y: Math.floor(i / columns) * h, width: w, height: h }));
}

/** Where a pointer at (`x`, `y`), counted like `rects`, is in the edited view, as three.js counts: -1 to 1, y up, and
 *  beyond that outside it (a drag that left the picture goes on). null on a look-only view: nothing is edited there. */
export function pointerNdc(rects: readonly ViewRect[], x: number, y: number): [number, number] | null {
  const [main, ...others] = rects;
  if (!main || others.some((r) => x >= r.x && x < r.x + r.width && y >= r.y && y < r.y + r.height)) return null;
  return [((x - main.x) / main.width) * 2 - 1, 1 - ((y - main.y) / main.height) * 2];
}

/** The split a canvas shows: the stage writes it on the canvas with each picture; any other canvas has one view. */
const splitOf = (canvas: Element): Split => {
  const said = (canvas as HTMLElement).dataset?.split;
  return isSplit(said) ? said : "one";
};
const rectsOf = (canvas: Element, box: { width: number; height: number }) => viewRects(splitOf(canvas), box.width, box.height);

/** The edited view of `canvas` on the screen: where its camera's picture is, for what is laid over it or sized by it. */
export function mainBox(canvas: Element): { left: number; top: number; width: number; height: number } {
  const box = canvas.getBoundingClientRect(), main = rectsOf(canvas, box)[0]!;
  return { left: box.left + main.x, top: box.top + main.y, width: main.width, height: main.height };
}

/** `pointerNdc` of a pointer event on `canvas`. */
export function ndcAt(canvas: Element, at: { clientX: number; clientY: number }): [number, number] | null {
  const box = canvas.getBoundingClientRect();
  return pointerNdc(rectsOf(canvas, box), at.clientX - box.left, at.clientY - box.top);
}

const STORED = "studio.mapViews";
/** The split last chosen, kept when the studio closes; one view when none was, or the store cannot be read. */
export function storedSplit(store?: Pick<Storage, "getItem">): Split {
  try {
    const kept = (store ?? localStorage).getItem(STORED);
    return isSplit(kept) ? kept : "one";
  } catch {
    return "one";
  }
}
export function storeSplit(split: Split) {
  try {
    localStorage.setItem(STORED, split);
  } catch {
    // Not remembered, then.
  }
}
