// The text typed into a field of a server map's panel, until it is in the table. Pure.

/** Why a text was not saved. `kept`: a toast that stays has the text already (rows were added or removed). */
export type Refusal = { why: string; kept: boolean };
export type Save = (text: string) => Promise<Refusal | null>;

export interface Draft {
  text: string;
  problem: string | null;
  /** What the field said before the first key, and how that row is saved: its number may be another row's by now. */
  base: string;
  save: Save;
  /** In the table; shown until the table is read again. */
  saved?: boolean;
}

/** After a key. `cell` and `save` are the field's own as it is now. */
export const typed = (d: Draft | null, text: string, problem: string | null, cell: string, save: Save): Draft =>
  d && !d.saved ? { ...d, text, problem } : { text, problem, base: d ? d.text : cell, save };

/** The text that is neither in the table nor on its way there, or null. `fresh`: `cell` is what the table has now; `sent`:
 *  the last text on its way. */
export function unsent(d: Draft | null, now: { cell: string; fresh: boolean; sent: string | null }): string | null {
  if (!d || d.saved || d.text === now.sent) return null;
  const untouched = now.sent === null && now.fresh && d.text === d.base && d.text === now.cell;
  return untouched ? null : d.text;
}

/** Once `sent` is answered. `last`: no other text was sent after it. */
export function answered(d: Draft | null, sent: string, refused: Refusal | null, last: boolean): Draft | null {
  if (!d || d.saved) return d;
  if (!last || d.text !== sent) return refused ? d : { ...d, base: sent };
  if (!refused) return { ...d, saved: true };
  return refused.kept ? null : { ...d, problem: refused.why };
}

/** Nothing is in the field but what the table has, so Enter may leave it. */
export const done = (d: Draft | null): boolean => !d || d.saved === true;
