// "Your first edit" (Direction D v31's Home in its first state, `FirstEdit13` of home13.jsx): what the card offers
// and what it says. The reference tries its level on a sample item of a sample client. The studio ships no game data,
// so the item is one of the client in front, read from that client's own item table, and nothing is written from Home.
// Pure: Welcome.tsx and FirstEditCard.tsx draw it, guidedStart.ts carries it to the item's page.

/** The levels the card's box takes (the reference's 0 to 255); the item's own field is asked again by the trial. */
export const LEVEL_MOST = 255;
/** The level the card first offers, and the trial suggests: the reference's 25, or 30 for an item already at 25. */
export const suggestedLevel = (old: number): number => (old === 25 ? 30 : 25);
export const nudged = (level: number, by: number): number => Math.max(0, Math.min(LEVEL_MOST, level + by));

export interface CardSays {
  /** The level typed, where it is one. */
  value: number | null;
  invalid: boolean;
  unchanged: boolean;
  hint: string;
}

/** What the card says of the level typed against the one the item holds. A character's level starts at 1, so
 *  between a requirement of 0 and of 1 nobody gains or loses the item (trialRules.ts `effectSaid`). */
export function cardSays(text: string, old: number): CardSays {
  const value = /^\s*\d{1,4}\s*$/.test(text) ? Number(text) : null;
  if (value === null || value > LEVEL_MOST) return { value: null, invalid: true, unchanged: false, hint: `Enter a whole level from 0 to ${LEVEL_MOST}.` };
  if (value === old) return { value, invalid: false, unchanged: true, hint: "Choose a different level to see its effect." };
  const span = (low: number, high: number) => (high > low ? `Level ${low}–${high}` : `Level ${low}`);
  if (Math.max(1, value) === Math.max(1, old)) return { value, invalid: false, unchanged: false, hint: "Every character meets either requirement." };
  return { value, invalid: false, unchanged: false, hint: value > old ? `${span(Math.max(1, old), value - 1)} players would lose access.` : `${span(Math.max(1, value), old - 1)} players would gain access.` };
}

/**
 * Whether Home is in its first state. The reference switches it by hand; here it holds for a studio that has
 * opened one place at most (`places`: the clients, folders and projects it remembers) and has not seen an edit:
 * `done` once a guided edit was made, or Home saw unsaved work or a change list waiting. It needs a client in
 * front, since the item is that client's. A studio that has been worked in never shows it. The card has no way
 * to be put away of its own: "Continue working" stands beside it in Home's strip.
 */
export function isFirst(a: { done: boolean; client: boolean; unsaved: number; waiting: number; places: number }): boolean {
  return !a.done && a.client && a.unsaved === 0 && a.waiting === 0 && a.places <= 1;
}
/** Whether what Home sees means an edit was made already: the first state never comes back after it. */
export const editSeen = (a: { unsaved: number; waiting: number }): boolean => a.unsaved > 0 || a.waiting > 0;

/** The row the card offers: the first of the list that has a name of its own and a whole level from 0 to 255. */
export function offered<R extends { name?: string; namePlaceholder?: boolean }>(rows: readonly R[], levelOf: (r: R) => string | null): { row: R; level: number } | null {
  for (const row of rows) {
    const text = levelOf(row);
    if (row.namePlaceholder || !row.name?.trim() || text === null || !/^\d{1,3}$/.test(text.trim())) continue;
    const level = Number(text);
    if (level <= LEVEL_MOST) return { row, level };
  }
  return null;
}
