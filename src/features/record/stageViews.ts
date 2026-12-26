// The record stage's saved views (Direction D v31's camera bookmarks): up to four places the camera stood, kept for
// one model until the studio is closed. Nothing here is written anywhere: a view is the camera's place, what it looks
// at and how far the model is turned, with a small picture and a line of words. The light is not part of a view.

import type { CameraView } from "../../components/ModelViewport";

export const VIEW_SLOTS = 4;
/** How many models' views are kept at once: the model left alone longest goes first. */
export const MODELS_KEPT = 200;

export interface KeptView {
  view: CameraView;
  /** How near the camera stood, in the stage's own words. */
  says: string;
  /** A small picture of what was shown; null where none could be made. */
  picture: string | null;
}
export type KeptViews = readonly (KeptView | null)[];

const NONE: KeptViews = Array.from({ length: VIEW_SLOTS }, () => null);
const kept = new Map<string, KeptViews>();

/** The views kept of one model: always `VIEW_SLOTS` places, an empty one null. */
export const viewsOf = (model: string | null): KeptViews => (model === null ? NONE : kept.get(model) ?? NONE);

/** One place filled (or emptied with null). Gives the model's views after it; a place that does not exist changes nothing. */
export function keepView(model: string, slot: number, view: KeptView | null): KeptViews {
  const now = viewsOf(model);
  if (!Number.isInteger(slot) || slot < 0 || slot >= VIEW_SLOTS) return now;
  const next = now.map((v, i) => (i === slot ? view : v));
  kept.delete(model); // last used, last to go
  if (next.some(Boolean)) kept.set(model, next);
  for (const first of kept.keys()) {
    if (kept.size <= MODELS_KEPT) break;
    kept.delete(first);
  }
  return viewsOf(model);
}

export const viewCount = (views: KeptViews): number => views.filter(Boolean).length;

/** The words of a view: how near the camera stood. */
export const viewSaid = (zoom: number | null): string => (zoom === null ? "As it stood" : `${zoom} %`);

/** Shift with 1 to 4 on the stage is a view's place (by the key's place on the keyboard: the sign it types differs by
 *  layout); null for anything else. */
export function viewSlotOf(code: string, shift: boolean): number | null {
  const m = shift ? /^(?:Digit|Numpad)([1-9])$/.exec(code) : null;
  const slot = m ? Number(m[1]) - 1 : -1;
  return slot >= 0 && slot < VIEW_SLOTS ? slot : null;
}

/** A model's name for its views: the client it is of and every file drawn, so a file of the same name in another
 *  client, or the same body in other clothes, has its own. */
export const viewsKey = (archive: number | string, files: readonly string[]): string | null => (files.length ? `${archive}|${files.join("|")}` : null);
