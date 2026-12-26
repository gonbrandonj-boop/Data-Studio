// A texture's base level against one of its lower levels, as one picture under a divider (v31 TEX-003). The rules
// alone, with no React in them, so a test runs them.

export interface Sized {
  width: number;
  height: number;
}
export interface Pixels extends Sized {
  rgba: Uint8ClampedArray;
}

/** The pixel of `to` at the place of pixel (x, y) of `from`. Both are the same picture, so the place is the pixel's
 *  middle as a share of the picture: a pixel of a lower level answers for every base pixel it was made from. */
export function samePlace(from: Sized, x: number, y: number, to: Sized): { x: number; y: number } {
  const at = (v: number, of: number, into: number) => Math.min(into - 1, Math.max(0, Math.floor(((v + 0.5) / of) * into)));
  return { x: at(x, from.width, to.width), y: at(y, from.height, to.height) };
}

/** A pixel's four values, or null off the picture. */
export function valueAt(l: Pixels, x: number, y: number): number[] | null {
  if (x < 0 || y < 0 || x >= l.width || y >= l.height) return null;
  const i = (y * l.width + x) * 4;
  return [l.rgba[i]!, l.rgba[i + 1]!, l.rgba[i + 2]!, l.rgba[i + 3]!];
}

/** The comparison is of a lower level only: the base has nothing to stand against, so choosing it ends it. */
export const baseShown = (asked: boolean, level: number): boolean => asked && level > 0;

/** A step of the divider by an arrow key, and by one with Shift: shares of the view's width. */
export const WIPE_STEP = 0.02;
export const WIPE_LEAP = 0.1;

/** Where a key puts the divider, or null when the key is not the divider's. The keys are a slider's own: left and
 *  down lessen, right and up add, Page Up and Page Down go as far as an arrow with Shift, Home and End to an edge.
 *  All four arrows are its keys while it has the keyboard, so none of them moves the picture's pin from here. */
export function wipeKey(key: string, shift: boolean, at: number): number | null {
  const by = shift ? WIPE_LEAP : WIPE_STEP;
  const steps: Record<string, number> = { ArrowLeft: at - by, ArrowDown: at - by, ArrowRight: at + by, ArrowUp: at + by, PageDown: at - WIPE_LEAP, PageUp: at + WIPE_LEAP, Home: 0, End: 1 };
  const to = Object.hasOwn(steps, key) ? steps[key]! : null;
  return to === null ? null : Math.round(Math.min(1, Math.max(0, to)) * 1000) / 1000;
}

/** How much of each picture is seen, in words. */
export function wipeWords(at: number, left: string, right: string): string {
  const share = Math.round(Math.min(1, Math.max(0, at)) * 100);
  return `${left} ${share} %, ${right} ${100 - share} %`;
}
