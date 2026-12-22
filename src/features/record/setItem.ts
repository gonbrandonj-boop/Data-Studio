// A set of items in its record editor (SetBuilder.tsx): its pieces, slot by slot, and its bonuses, one place for each
// count of pieces worn. The file (`Item\SetItem.SData`, sdata/set_item.rs) has 13 pieces and 13 bonus texts a set; the
// pieces end at the first 0, 0. Place n of the bonuses is taken here as the bonus with n pieces worn: the sets of the
// clients read so far number their own texts so ("[2] ...", "[4] ...", "[5] ..." at places 2, 4 and 5). No game code was
// read for it, so the editor says "place n" beside it. A text of whole numbers with commas between is the form a server
// keeps in its own copy of the file: what each number is, and whether a server gives a place alone or the places up to
// it added up, is that server's code, of which nothing is known here: both are shown, neither is named. Pure.

import type { Step } from "../../lib/api";
import type { Get, Write } from "./form.ts";
import { cutWords, hasItem, isCut, keyOf, PAIR, sameItem, type Slot } from "./goods.ts";

export const PIECES: Step[] = ["members"];
export const BONUSES: Step[] = ["bonuses"];

/** How many pieces the game reads: those before the first empty place. */
export function piecesRead(slots: Slot[]): number {
  const end = slots.findIndex((s) => !hasItem(s));
  return end < 0 ? slots.length : end;
}

/** What is to be said under a piece, or nothing. */
export function pieceNote(s: Slot, at: number, slots: Slot[]): string | undefined {
  if (!hasItem(s)) return undefined;
  if (at >= piecesRead(slots)) return "Not read: the pieces end at the first empty place";
  const first = slots.findIndex((o) => hasItem(o) && keyOf(o) === keyOf(s));
  if (first < at) return `The same item as piece ${first + 1}`;
  return isCut(s) ? cutWords(s) : undefined;
}

/** The pieces moved up over the empty places, in their order: the writes for the draft, or why not. */
export function closeGaps(path: Step[], slots: Slot[]): Write[] | { why: string } {
  const typed = slots.findIndex((s) => s.typed);
  if (typed >= 0) return { why: `Piece ${typed + 1} has text that is not a number yet: finish it first` };
  const held = slots.filter(hasItem);
  return slots.flatMap((s, i): Write[] => {
    const now = held[i] ?? { type: 0, id: 0 };
    if (sameItem(now, s)) return [];
    return Object.entries(PAIR.write(now)).map(([field, text]) => ({ path: [...path, s.step, field], text }));
  });
}

/** A place of the bonuses as the draft has it. */
export type Tier = { step: Step; present: boolean; text: string };
export const presentAt = (path: Step[], step: Step): Step[] => [...path, step, "present"];
export const textAt = (path: Step[], step: Step): Step[] => [...path, step, "text"];
export const tiersOf = (path: Step[], steps: Step[], get: Get): Tier[] =>
  steps.map((step) => ({ step, present: (get(presentAt(path, step)) ?? "").startsWith("true"), text: get(textAt(path, step)) ?? "" }));

/** "2 pieces". */
export const piecesWord = (n: number): string => `${n} ${n === 1 ? "piece" : "pieces"}`;

/** What is to be said of the bonus at place `at` (0 is the first) of a set whose first `read` pieces are read. */
export function tierNote(t: Tier, at: number, read: number): string | undefined {
  const text = t.text.trim();
  if (!t.present) return t.text === "" ? undefined : "Switched off: its text is not saved. Switch it on to keep it";
  if (text === "0" || text === "0.0") return "The game reads 0 as no bonus: the file is not saved with it. Switch it off, or write the bonus";
  if (at + 1 > read) return `Never reached: the set has ${piecesWord(read)}`;
  return text === "" ? "On, but it says nothing" : undefined;
}

/** The places shown without asking: up to the last one that is on or holds text, and at least as many as pieces read.
 *  The editor never shows fewer than it has shown (a place whose last letter is deleted stays under the caret). */
export const tiersShown = (tiers: Tier[], read: number): number =>
  Math.min(tiers.length, Math.max(read, tiers.findLastIndex((t) => t.present || t.text !== "") + 1));

const NUMBERS = /^\s*-?\d+(\s*,\s*-?\d+)+\s*$/;
/** The numbers of a bonus kept as numbers ("100,0,100,0"), or null for a text players read. */
export const numbersOf = (text: string): number[] | null => (NUMBERS.test(text) ? text.split(",").map((n) => Number(n.trim())) : null);

/** The text with its number at `at` changed, the rest as written. */
export function withNumber(text: string, at: number, value: number): string {
  const parts = text.split(",");
  if (at < 0 || at >= parts.length) return text;
  parts[at] = parts[at]!.replace(/-?\d+/, String(Math.trunc(value)));
  return parts.join(",");
}

/** A count of pieces whose bonus is numbers: that place alone, and the places up to it added up. */
export type Given = { pieces: number; alone: number[]; summed: number[] };
/** Each numbered bonus that is on, in order. Places of another length than the first are left out of the sums and named
 *  in `uneven` by their count of pieces. */
export function givenBy(tiers: Tier[]): { rows: Given[]; uneven: number[] } {
  const rows: Given[] = [], uneven: number[] = [];
  let sum: number[] | null = null;
  tiers.forEach((t, i) => {
    const alone = t.present ? numbersOf(t.text) : null;
    if (!alone) return;
    if (sum && sum.length !== alone.length) return void uneven.push(i + 1);
    sum = alone.map((n, k) => n + (sum?.[k] ?? 0));
    rows.push({ pieces: i + 1, alone, summed: sum });
  });
  return { rows, uneven };
}

/** One line about the whole set, for a reader of the screen and for the head of the checks. */
export function setSummary(slots: Slot[], tiers: Tier[]): string {
  const read = piecesRead(slots), on = tiers.filter((t) => t.present).length;
  return `${piecesWord(read)} read, ${on} ${on === 1 ? "bonus" : "bonuses"} on`;
}
