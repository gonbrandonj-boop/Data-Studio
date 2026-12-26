// Go back: the places the user jumped from, newest last. Pure: lib/back.ts reads the app and goes there.
import type { Step } from "./api.ts";

/** A place to go back to: a tab, and the row that was in front in its table when there was one. */
export interface Place {
  tab: string;
  /** The tab's title then, for the message when it is closed since. */
  title: string;
  tableId?: number;
  focus?: { path: Step[]; key: number | string; row: number; field?: string };
}

/** The places kept: an older one is dropped. */
export const MOST_PLACES = 50;

const pathOf = (p: Place): string => (p.focus ? `${p.focus.path.join("/")}#${p.focus.key}#${p.focus.row}` : "");

/** Whether two places are one: the same tab, and the same row in it. */
export const samePlace = (a: Place, b: Place): boolean => a.tab === b.tab && pathOf(a) === pathOf(b);

/** `past` with `from` on top; a place that is on top already is not added twice. */
export function remembered(past: readonly Place[], from: Place): Place[] {
  const top = past[past.length - 1];
  if (top && samePlace(top, from)) return [...past];
  return [...past, from].slice(-MOST_PLACES);
}

/** A step back: the newest place whose tab is still open, what is left below it, and the titles of the closed tabs
 *  that were passed over. `to` null: there is nowhere to go. */
export function stepBack(past: readonly Place[], isOpen: (tab: string) => boolean): { to: Place | null; past: Place[]; gone: string[] } {
  const left = [...past];
  const gone: string[] = [];
  for (let to = left.pop(); to; to = left.pop()) {
    if (isOpen(to.tab)) return { to, past: left, gone };
    gone.push(to.title);
  }
  return { to: null, past: [], gone };
}
