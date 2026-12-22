// "Create new" looked at before it is made (commands/new_row_check.rs): the words of what was found, and the two
// values that make a new item a random box. Pure; loaded with the form.
import type { FieldEdit, NewRowCheck, NewRowFound, NewRowSample } from "../../lib/api";

/** What a new random box starts from: a box of the table (its contents are a list's number already), a kept
 *  template (which may be no box at all, so nothing of it is taken for the contents), or nothing. */
export type BoxStart = "box" | "template" | "empty";

/** The use (`special`) that makes an item a random box, and the column that names the server's list it gives from
 *  (record/item.ts: SPECIALS 0x2a, and its "Box contents"). */
export const BOX_SPECIAL = 0x2a;
export const BOX_CONTENTS = "word24";
/** The column is two bytes wide. */
const MOST_CONTENTS = 65535;
export const BOX_HINT = "The number of the server's list the box gives from. Below 1000: a list that gives one item. From 1000: a list where each item has its own chance.";
/** What the contents field says of leaving it empty. */
export const boxHint = (start: BoxStart): string =>
  `${BOX_HINT}${start === "box" ? " Left empty, it stays as the copied box has it." : start === "template" ? " The template is made a random box, so its contents are asked." : ""}`;

/** What is wrong with the box contents typed, or null. Only a box copied from another box keeps that one's when
 *  none is typed: an empty item has none, and a template's value there may mean something else. */
export function contentsWhy(typed: string, start: BoxStart): string | null {
  const text = typed.trim();
  if (text === "") return start === "box" ? null : `Give the box its contents: the number of the server's list${start === "template" ? ". A template is made a random box, and its own value there may not be a list's number" : ""}`;
  const n = Number(text);
  return /^\d+$/.test(text) && n <= MOST_CONTENTS ? null : `Box contents: a number from 0 to ${MOST_CONTENTS}`;
}

/** The values typed for a new random box: its use always, so a row or a template that is no box becomes one, and its
 *  contents when typed. */
export function boxEdits(contents: string): FieldEdit[] {
  const text = contents.trim();
  return [{ path: ["special"], text: String(BOX_SPECIAL) }, ...(text === "" ? [] : [{ path: [BOX_CONTENTS], text }])];
}

/** The rows a kind made by a use starts from: those that have the use. */
export const samplesWith = (samples: NewRowSample[], special: number | undefined): NewRowSample[] =>
  special === undefined ? samples : samples.filter((s) => s.special === special);

const WORDS: Record<string, string> = { special: "Use" };
/** A column's key in words: `required_level` is "Required level". `box`: the form asks this row's box contents, so
 *  that column goes by the name the form gives it. */
export const columnWords = (key: string, box = false): string =>
  box && key === BOX_CONTENTS ? "Box contents" : (WORDS[key] ?? (key[0] ?? "").toUpperCase() + key.slice(1).replaceAll("_", " "));

const listed = (parts: readonly string[]): string => (parts.length < 2 ? parts.join("") : `${parts.slice(0, -1).join(", ")} and ${parts.at(-1)}`);

const line = (f: NewRowFound, box: boolean): string => `${f.field ? `${columnWords(f.field, box)}: ` : ""}${f.text}${f.severity === "error" ? " The table is not saved with this." : ""}`;

export interface CheckWords {
  /** Nothing was found in what was looked at. */
  clean: boolean;
  summary: string;
  /** What was found, a line each; then how many more. */
  found: string[];
  /** Other rows with this name. */
  named: string | null;
  /** What could not be looked at. */
  notLooked: string[];
}

/** What the form says of a new row that was looked at. Nothing found never says more than was looked at. `box`: the
 *  row is a random box of the form. */
export function checkWords(check: NewRowCheck, box = false): CheckWords {
  const n = check.found.length + check.more;
  const where = listed(check.looked);
  const names = check.sameName.map((s) => s.name ?? "(no name)");
  return {
    clean: n === 0,
    summary: n === 0 ? `Looked at ${where}: nothing found.` : `${n} ${n === 1 ? "thing" : "things"} to look at, now or after it is made. It can be created as it is.`,
    found: [...check.found.map((f) => line(f, box)), ...(check.more ? [`And ${check.more} more.`] : [])],
    named: check.namedSo ? `${check.namedSo === 1 ? "Another row has" : `${check.namedSo} other rows have`} this name${names.length ? `: ${listed(names)}${check.namedSo > names.length ? " and more" : ""}` : ""}.` : null,
    notLooked: check.notLooked,
  };
}

/** A new row as the form holds it looked at: the answer, or why there is none; `stale`: it is of the form as it was
 *  a moment ago, and the form as it is now is being looked at. */
export interface Looked { check: NewRowCheck | null; why: string | null; stale: boolean }

/** What is said under an answer that is of the form as it was. */
export const STALE = "From before your last change. Looking again…";

/** Looks at a form once it has rested for `ms`: until the answer comes the last one stays, a refusal too, marked
 *  stale, so the form does not jump at each letter. Returns what ends it: an answer that comes after is dropped. */
export function lookLater(ms: number, call: () => Promise<NewRowCheck>, show: (next: (was: Looked | null) => Looked) => void, words: (e: unknown) => string): () => void {
  let live = true;
  show((was) => ({ check: was?.check ?? null, why: was?.why ?? null, stale: true }));
  const wait = setTimeout(() => {
    call().then(
      (check) => live && show(() => ({ check, why: null, stale: false })),
      (e: unknown) => live && show(() => ({ check: null, why: words(e), stale: false })),
    );
  }, ms);
  return () => {
    live = false;
    clearTimeout(wait);
  };
}
