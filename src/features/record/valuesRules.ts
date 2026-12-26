// "Compare values" (Direction D v31 `Borrow12`, studio12.jsx:4-26, with `Curtain13` and `Difference13`,
// compare13.jsx:2-13): the row in front (Current) beside another row of its list (Reference), their models side by
// side or one wiped over the other, and each value of the two in one list to be ticked and given to the current row.
// This file is its rules: the lines of that list and why one cannot be ticked, the value shown at the models' foot,
// the divider's places, the two steps, and the words. What a line writes is `takeValue`'s (compareRows.ts), so every
// refusal of the old window holds here. Pure: no React, no store, no calls.

import { cellWords, compareRows, differsFromFirst, FORM_ENDS, MONSTER_NAMES_A_THING, NAMES_A_THING, takeValue, type Compared, type CompareRow } from "./compareRows.ts";
import type { Write } from "./form.ts";

/** Why a value is not ticked: the word under its name, and the whole reason. */
export interface Hold { word: string; why: string }

/** One value of the two rows. `now`, `then`: what the current row holds and what the reference holds, as words.
 *  `a`, `b`: the two as numbers, where the value is a count (null: a name, a choice, a text). `hold`: why it cannot be
 *  given; null where it can. `writes`: what giving it writes, every place of the field. */
export interface ValueLine {
  id: string;
  group: string;
  label: string;
  unit?: string;
  now: string;
  then: string;
  a: number | null;
  b: number | null;
  differs: boolean;
  hold: Hold | null;
  writes: Write[];
}

const WHOLE = /^-?\d+$/;
/** Whether a row's numbers are counts, which a bar can show: not a choice, a flag or a colour, not a number that
 *  names a thing, and not a column no form names. */
const counted = (r: CompareRow): boolean =>
  !r.control && !NAMES_A_THING.includes(r.label) && !MONSTER_NAMES_A_THING.includes(r.label) && !FORM_ENDS.includes(r.group) && r.cells.every((c) => c !== null && !c.name && WHOLE.test(c.raw));

/** The word for a refusal of `takeValue`, by what it says. */
export function holdWord(why: string): string {
  if (/says which/.test(why)) return "Identity";
  if (/cannot be changed in this table/.test(why)) return "Read only";
  if (/already holds/.test(why)) return "Equal";
  if (/has no |no such value/.test(why)) return "No value";
  return "Invalid";
}

export const READ_ONLY: Hold = { word: "Read only", why: "This table is read only" };
export const EQUAL: Hold = { word: "Equal", why: "Both rows hold the same value" };

/** Every value the two rows have, in the order of their form. `editable`: the table can be changed; where it cannot,
 *  every line is held, as the reference's order of reasons has it (read only before all others). */
export function valueLines(current: Compared, reference: Compared, editable: boolean, noun = "item"): ValueLine[] {
  const items = [current, reference];
  return compareRows(items).map((r): ValueLine => {
    const differs = differsFromFirst(r, 1);
    const got = !editable || !differs ? null : takeValue(items, r.id, 1, noun);
    const hold: Hold | null = !editable ? READ_ONLY : !differs ? EQUAL : got && "why" in got ? { word: holdWord(got.why), why: got.why } : null;
    const counts = counted(r);
    return {
      id: r.id, group: r.group, label: r.label, ...(r.unit && { unit: r.unit }), now: cellWords(r.cells[0] ?? null), then: cellWords(r.cells[1] ?? null),
      a: counts ? Number(r.cells[0]!.raw) : null, b: counts ? Number(r.cells[1]!.raw) : null, differs, hold, writes: got && "writes" in got ? got.writes : [],
    };
  });
}

/** The lines that are shown: those that differ, or all of them. */
export const shownLines = (lines: readonly ValueLine[], onlyDiffers: boolean): ValueLine[] => (onlyDiffers ? lines.filter((l) => l.differs) : [...lines]);

/** The ticked lines that can be given, in the order of the form: what Review shows and Apply writes. */
export const planned = (lines: readonly ValueLine[], ticked: ReadonlySet<string>): ValueLine[] => lines.filter((l) => !l.hold && ticked.has(l.id));

/** A line as it was when it was reviewed. */
export interface Reviewed { id: string; now: string; then: string }
export const reviewOf = (given: readonly ValueLine[]): Reviewed[] => given.map(({ id, now, then }) => ({ id, now, then }));
/** Whether what was reviewed is no longer what would be written: a line is gone, is held now, or holds another value
 *  on either side (the table was changed under the page); or `given`, what the apply would write now, holds a line
 *  the review never showed (one ticked earlier, held at the review, that can be given again since). */
export function reviewStale(reviewed: readonly Reviewed[], lines: readonly ValueLine[], given: readonly ValueLine[]): boolean {
  if (given.some((g) => !reviewed.some((r) => r.id === g.id))) return true;
  return reviewed.some((r) => {
    const l = lines.find((x) => x.id === r.id);
    return !l || l.hold !== null || l.now !== r.now || l.then !== r.then;
  });
}

/** The line shown at the models' foot: the one under the pointer or the keyboard, else the one ticked last, else the
 *  first number that can be given (the foot draws two bars, which a name has none of), else the first value that
 *  can, else the first. */
export function spotOf(shown: readonly ValueLine[], over: string | null, last: string | null): ValueLine | null {
  return shown.find((l) => l.id === over) ?? shown.find((l) => l.id === last) ?? shown.find((l) => !l.hold && l.a !== null) ?? shown.find((l) => !l.hold) ?? shown[0] ?? null;
}

/** The word before a line's difference at the models' foot. */
export const spotWord = (l: ValueLine, ticked: boolean, review: boolean): string => (review ? "Proposed" : l.hold ? l.hold.word : ticked ? "Selected" : "Difference");
/** The reference's number less the current row's: "+19", "−2"; null where the value is no count or both are one. */
export function spotDelta(l: ValueLine): string | null {
  if (l.a === null || l.b === null || l.a === l.b) return null;
  const by = l.b - l.a;
  return `${by > 0 ? "+" : "−"}${Math.abs(by).toLocaleString("en-US")}`;
}

/** How much of its track a number fills, in percent of the larger of the two (the reference's `value / max(1, a, b)`).
 *  A number above 0 is never drawn as nothing. */
export function shareOf(value: number, l: Pick<ValueLine, "a" | "b">): number {
  const most = Math.max(1, l.a ?? 0, l.b ?? 0);
  return value <= 0 ? 0 : Math.min(100, Math.max(2, Math.round((value / most) * 100)));
}

/** The divider of "Wipe", in percent of the picture that is the current row's model. */
export const SPLIT_LEAST = 4, SPLIT_MOST = 96, SPLIT_START = 50;
const inSplit = (n: number): number => Math.min(SPLIT_MOST, Math.max(SPLIT_LEAST, Math.round(n)));
/** Where the divider stands for a pointer at `x` over a picture from `left`, `width` wide. */
export const splitAt = (x: number, left: number, width: number): number => (width > 0 ? inSplit(((x - left) / width) * 100) : SPLIT_START);
/** Where a key takes the divider from `now`: an arrow one percent (ten with Shift), Home and End its ends, Enter the
 *  middle. Undefined: not one of its keys. */
export function splitKey(key: string, shift: boolean, now: number): number | undefined {
  const by = shift ? 10 : 1;
  if (key === "ArrowLeft" || key === "ArrowDown") return inSplit(now - by);
  if (key === "ArrowRight" || key === "ArrowUp") return inSplit(now + by);
  if (key === "Home") return SPLIT_LEAST;
  if (key === "End") return SPLIT_MOST;
  if (key === "Enter") return SPLIT_START;
  return undefined;
}
export const splitSaid = (percent: number): string => `${percent} percent current model`;

type Key = { key: string; shiftKey: boolean; ctrlKey: boolean; altKey: boolean; metaKey: boolean; repeat?: boolean; isComposing?: boolean };
/** Shift+V alone opens the page (v31's key): never with another modifier, never held down, never while text is
 *  composed. Where it is taken is the caller's: on the model, where a letter is no text. */
export const isValuesKey = (e: Key): boolean => e.key.toLowerCase() === "v" && e.shiftKey && !e.ctrlKey && !e.altKey && !e.metaKey && !e.repeat && !e.isComposing;
/** W alone goes between the two models side by side and one wiped over the other. */
export const isWipeKey = (e: Key): boolean => e.key.toLowerCase() === "w" && !e.shiftKey && !e.ctrlKey && !e.altKey && !e.metaKey && !e.repeat && !e.isComposing;

/** The reference `by` places on from the one at `at` among `count`, round and round. */
export const stepped = (count: number, at: number, by: 1 | -1): number => (count <= 0 ? -1 : ((at < 0 ? (by > 0 ? -1 : 0) : at) + by + count) % count);

/** The words (the page's name is table/rowDragRules.ts `VALUES_TITLE`). */
export const valuesSaid = (n: number): string => `${n} ${n === 1 ? "value" : "values"}`;
/** What is said once the ticked values are written: one unsaved change of the table. */
export const appliedSaid = (n: number, current: string, reference: string): string =>
  `${valuesSaid(n)} of ${current}: now as ${reference} has ${n === 1 ? "it" : "them"}. Undo takes ${n === 1 ? "it" : "them all"} back.`;
/** The line over the buttons. `stale`: what was reviewed is not what the table holds now. */
export function noteOf(a: { editable: boolean; stale: boolean; dirty: boolean; problem: string | null }): { tone: "ok" | "bad"; text: string } {
  if (a.problem) return { tone: "bad", text: a.problem };
  if (a.stale) return { tone: "bad", text: "The rows changed. Go back and check the values." };
  if (!a.editable) return { tone: "ok", text: "This table is read only: nothing is changed here." };
  return { tone: "ok", text: a.dirty ? "The table's other unsaved edits stay as they are." : "The file stays unchanged until you save." };
}
