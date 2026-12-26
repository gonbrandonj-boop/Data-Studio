// The levels of a skill beside each other (SkillLevels.tsx): one row per value of the level's form, one column per
// level. Pure: no React.

import type { GridView } from "../../lib/api";
import { fieldMatches, type Field, type Group } from "./form.ts";

/** A value of a level: its field, found from the level. */
interface LevelRow {
  group: string;
  /** What its group says of all its values. */
  note?: string;
  field: Field;
}

/** The rows of the level's form `groups` that the list has a column for and the search finds. */
export function levelRows(groups: Group[], view: GridView, query: string): LevelRow[] {
  const has = new Set(view.columns.map((c) => c.key));
  const here = (f: Field) => f.control !== "list" && f.at.some((p) => Array.isArray(p) && has.has(String(p[0])));
  return groups.flatMap((g) => g.fields.filter((f) => here(f) && (!query || fieldMatches(f, query))).map((field) => ({ group: g.name, note: g.note, field })));
}

/** A cell as a spreadsheet writes one that holds a tab, a line break or a quote: in quotes, each quote in it twice. */
const QUOTED = /"((?:[^"]|"")*)"(?=\t|\r?\n|$)/y;

/** The cells of copied text, by line. */
function cellsOf(text: string): string[][] {
  const lines: string[][] = [[]];
  for (let at = 0; ; ) {
    QUOTED.lastIndex = at;
    const quoted = QUOTED.exec(text);
    // Words someone put in quotes are the words, quotes and all.
    const own = quoted && /[\t\n]|""/.test(quoted[1]!) ? quoted : null;
    const end = own ? at + own[0].length : at + text.slice(at).search(/\t|\r?\n|$/);
    lines.at(-1)!.push(own ? own[1]!.replaceAll('""', '"') : text.slice(at, end));
    if (end === text.length) return lines;
    if (text[end] !== "\t") lines.push([]);
    at = end + (text[end] === "\r" ? 2 : 1);
  }
}

/** `text` with the line breaks that `stored` has: a text area and a spreadsheet give \n alone. */
export const withBreaks = (stored: string, text: string): string => (stored.includes("\r\n") ? text.replace(/\r?\n/g, "\r\n") : text);

/** What cells copied from a spreadsheet put where, from the cell `at` right over the levels and down over the rows, and
 *  how many are `left` past the last; null for what the box takes itself: a single value, or in a box of `lines` some lines. */
export function pasted(text: string, at: { row: number; level: number }, size: { rows: number; levels: number }, lines = false): { cells: { row: number; level: number; text: string }[]; left: number } | null {
  const whole = text.replace(/\r?\n$/, "");
  const copied = cellsOf(whole);
  if (copied.length === 1 && copied[0]!.length === 1 && copied[0]![0] === whole) return null;
  if (lines && copied.length > 1 && copied.every((line) => line.length === 1)) return null;
  const all = copied.flatMap((line, down) => line.map((text, right) => ({ row: at.row + down, level: at.level + right, text })));
  const cells = all.filter((c) => c.row < size.rows && c.level < size.levels);
  return { cells, left: all.length - cells.length };
}

// The progression of one value over the levels (LevelProgression.tsx, Direction D v31's "Level progression").

const NUMBER = /^-?\d+(\.\d+)?$/;

/** A value's numbers over the levels: null where a level has no such value. Null for the whole row where a level's
 *  value is not a number, or every one is 0: there is nothing to draw. */
export function numbersOf(texts: readonly (string | undefined)[]): (number | null)[] | null {
  if (texts.some((t) => t !== undefined && !NUMBER.test(t.trim()))) return null;
  const numbers = texts.map((t) => (t === undefined ? null : Number(t)));
  return numbers.some((n) => n !== null && n !== 0) ? numbers : null;
}

/** Which of the rows is drawn first: the one asked for by its `name` if it can be drawn, else the first whose numbers
 *  change over the levels and are not the levels' own count (1, 2, 3…), else the first that can be drawn; -1 with none. */
export function firstDrawn(rows: readonly { name: string; numbers: readonly (number | null)[] | null }[], name: string | null): number {
  const asked = rows.findIndex((r) => r.numbers && r.name === name);
  if (asked >= 0) return asked;
  const counts = (n: readonly (number | null)[]) => n.every((v, i) => v === null || v === 0 || v === i + 1);
  const moves = (n: readonly (number | null)[]) => new Set(n.filter((v) => v !== null)).size > 1;
  const moving = rows.findIndex((r) => r.numbers && moves(r.numbers) && !counts(r.numbers));
  return moving >= 0 ? moving : rows.findIndex((r) => r.numbers);
}

/** How tall each level's bar is, of 100: its size beside the largest size, 3 at least for a number that is not 0. */
export function barsOf(numbers: readonly (number | null)[]): number[] {
  const most = Math.max(0, ...numbers.map((n) => Math.abs(n ?? 0)));
  return numbers.map((n) => (n === null || n === 0 || most === 0 ? 0 : Math.max(3, Math.round((Math.abs(n) / most) * 100))));
}

/** What the header says of the drawn value: where it starts and ends over the levels that exist. */
export function spanSaid(numbers: readonly (number | null)[], exists: readonly boolean[]): string {
  const held = numbers.filter((n, i): n is number => n !== null && exists[i] !== false);
  if (held.length === 0) return "No level that exists has this value";
  const n = (v: number) => v.toLocaleString("en-US");
  if (held.length === 1) return `${n(held[0]!)} at its one level`;
  return new Set(held).size === 1 ? `${n(held[0]!)} at each of ${held.length} levels` : `${n(held[0]!)} to ${n(held.at(-1)!)} over ${held.length} levels`;
}
