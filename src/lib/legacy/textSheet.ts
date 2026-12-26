// A table's texts as a translator's sheet (Rust `legacy/translate.rs`): what is typed and not yet in the change list,
// what each text lacks beside the language it is compared with, the rows a filter shows, and the sheet as text for a
// spreadsheet and back. Pure: no React, no Tauri. The bytes a text takes and the letters its code page cannot hold are
// the studio's own answer (a check of what is typed), never worked out here.
import type { ClientChanges } from "./editApi.ts";
import type { PageFrom } from "../api.ts";

export interface SheetName { id: string; record: string; field: string }

/** One language's column; its lists are by the place of `Sheet.cells`. */
export interface SheetLanguage {
  /** As its file's name ends (`USA`); empty for a table of one language. */
  language: string;
  file: string;
  entry: number;
  /** A table's file: its page's label. A message file: how its encoding is named. */
  page: string;
  pageUnsure: boolean;
  /** Where the page came from, for a language that is a table's file: a page can be chosen for that file alone, and
   *  `table` says one was. `null` for a message file, which is no table. */
  pageFrom: PageFrom | null;
  readOnly: string | null;
  /** What it was read from: a change is taken only for the files this names. */
  seen: string;
  /** `null` where this language's table has no such text. */
  texts: (string | null)[];
  bytes: number[];
  locked: Record<number, string>;
  unheld: Record<number, string>;
  marks: Record<number, string[]>;
}

export interface Sheet { table: string; cells: SheetName[]; languages: SheetLanguage[] }
export interface TextEdit { entry: number; id: string; text: string }
export interface TextChange { entry: number; id: string; before: string; after: string; bytesBefore: number; bytesAfter: number; marks: string[] }
export interface Refusal { entry: number; id: string | null; why: string }
export interface Checked { changes: TextChange[]; refused: Refusal[]; notes: string[]; files: string[]; staged: ClientChanges | null }

/** What is typed and not in the change list: a text by its language's entry and its name. */
export type Edits = ReadonlyMap<string, string>;

export const keyOf = (entry: number, id: string): string => `${entry}|${id}`;

export const split = (key: string): { entry: number; id: string } => {
  const at = key.indexOf("|");
  return { entry: Number(key.slice(0, at)), id: key.slice(at + 1) };
};

/** The text of cell `cell` in language `language` as the sheet shows it now: what is typed, else the file's. */
export function textOf(sheet: Sheet, edits: Edits, language: number, cell: number): string | null {
  const l = sheet.languages[language]!;
  return edits.get(keyOf(l.entry, sheet.cells[cell]!.id)) ?? l.texts[cell] ?? null;
}

/** `edits` with `text` typed at `key`; a text typed back to the file's own is no edit. */
export function typed(edits: Edits, key: string, text: string, original: string | null): Edits {
  const next = new Map(edits);
  if (text === (original ?? "")) next.delete(key);
  else next.set(key, text);
  return next;
}

/** The file's own text of every key the sheet has. */
export function originals(sheet: Sheet): Map<string, string> {
  const out = new Map<string, string>();
  for (const l of sheet.languages) sheet.cells.forEach((c, i) => {
    const text = l.texts[i];
    if (text !== null && text !== undefined) out.set(keyOf(l.entry, c.id), text);
  });
  return out;
}

/** What is typed, as the studio is asked to check or keep it: in the sheet's order, then what the sheet no longer has
 *  (a text typed before the files changed is never dropped without a word; the studio refuses it by name). */
export function pending(sheet: Sheet, edits: Edits): TextEdit[] {
  const out: TextEdit[] = [];
  const seen = new Set<string>();
  for (const l of sheet.languages) {
    sheet.cells.forEach((c) => {
      const key = keyOf(l.entry, c.id);
      const text = edits.get(key);
      if (text === undefined) return;
      seen.add(key);
      out.push({ entry: l.entry, id: c.id, text });
    });
  }
  for (const [key, text] of edits) if (!seen.has(key)) out.push({ ...split(key), text });
  return out;
}

/** What the sheet showed of each language, for a change. */
export const seenOf = (sheet: Sheet): Record<number, string> => Object.fromEntries(sheet.languages.map((l) => [l.entry, l.seen]));

/** `edits` over a sheet read again: a text the files now hold as typed is no edit any more; everything else stays. */
export function carried(sheet: Sheet, edits: Edits): Edits {
  const own = originals(sheet);
  return new Map([...edits].filter(([key, text]) => own.get(key) !== text));
}

/** The row in hand (`active`, a place in `was`) in a sheet read again: the place of the same text now, by its name;
 *  the first row when the sheet no longer has it. A place alone would be another text once a row came or went. */
export function placed(was: Sheet | null, now: Sheet, active: number | null): number | null {
  const first = now.cells.length > 0 ? 0 : null;
  const id = active === null ? undefined : was?.cells[active]?.id;
  if (id === undefined) return active !== null && !was && active < now.cells.length ? active : first;
  const at = now.cells.findIndex((c) => c.id === id);
  return at >= 0 ? at : first;
}

/** What unapplied texts are called where the studio asks before it closes. */
export const TYPED_TEXTS = "a sheet of texts has changes that are not in the change list";

// ---- taking back -------------------------------------------------------------------------------------------------

/** One text typed: what it was in the sheet before (`undefined`: the file's own) and after. */
export interface Step { key: string; before: string | undefined; after: string | undefined }
/** What was done, each a group of steps made together (a text typed is a group of one; a paste is one group). */
export interface History { done: readonly (readonly Step[])[]; undone: readonly (readonly Step[])[] }
export const NO_HISTORY: History = { done: [], undone: [] };

/** `history` with `steps` made together; steps that change nothing are none, and what was taken back before is gone. */
export function stepped(history: History, steps: readonly Step[]): History {
  const real = steps.filter((s) => s.before !== s.after);
  if (real.length === 0) return history;
  return { done: [...history.done, real], undone: [] };
}

const put = (edits: Edits, steps: readonly Step[], back: boolean): Edits => {
  const next = new Map(edits);
  for (const step of back ? [...steps].reverse() : steps) {
    const text = back ? step.before : step.after;
    if (text === undefined) next.delete(step.key);
    else next.set(step.key, text);
  }
  return next;
};

/** The last group taken back: the new history and edits, and the key of its first text. `null` with nothing to take
 *  back. */
export function undone(history: History, edits: Edits): { history: History; edits: Edits; key: string } | null {
  const group = history.done[history.done.length - 1];
  if (!group) return null;
  return { history: { done: history.done.slice(0, -1), undone: [...history.undone, group] }, edits: put(edits, group, true), key: group[0]!.key };
}

/** The group last taken back, made again. */
export function redone(history: History, edits: Edits): { history: History; edits: Edits; key: string } | null {
  const group = history.undone[history.undone.length - 1];
  if (!group) return null;
  return { history: { done: [...history.done, group], undone: history.undone.slice(0, -1) }, edits: put(edits, group, false), key: group[0]!.key };
}

// ---- what a text lacks -------------------------------------------------------------------------------------------

/** What the studio said of what is typed, by key; `whole` is what refuses a language as a whole. */
export interface Said { changes: ReadonlyMap<string, TextChange>; refused: ReadonlyMap<string, string>; whole: ReadonlyMap<number, string> }
export const NOTHING_SAID: Said = { changes: new Map(), refused: new Map(), whole: new Map() };

export function saidOf(checked: Checked): Said {
  const refused = new Map<string, string>();
  const whole = new Map<number, string>();
  for (const r of checked.refused) r.id === null ? whole.set(r.entry, r.why) : refused.set(keyOf(r.entry, r.id), r.why);
  return { changes: new Map(checked.changes.map((c) => [keyOf(c.entry, c.id), c])), refused, whole };
}

/** The marks two texts do not share: each with how often it is in the compared text and in this one. */
export function marksApart(base: readonly string[], here: readonly string[]): { mark: string; base: number; here: number }[] {
  const count = new Map<string, [number, number]>();
  for (const m of base) count.set(m, [(count.get(m)?.[0] ?? 0) + 1, count.get(m)?.[1] ?? 0]);
  for (const m of here) count.set(m, [count.get(m)?.[0] ?? 0, (count.get(m)?.[1] ?? 0) + 1]);
  return [...count].filter(([, [a, b]]) => a !== b).map(([mark, [a, b]]) => ({ mark, base: a, here: b }));
}

/** What a text is beside the compared language's, or as typed:
 *  `empty` where the compared language has a text; `same` as the compared one's, letter for letter; `marks` that
 *  differ from it; `unheld` letters its code page has no bytes for, in the file as it is; `refused` as typed;
 *  `changed` here and not yet in the change list; `locked` against typing. */
export type Flag = "empty" | "same" | "marks" | "unheld" | "refused" | "changed" | "locked";

export interface Ctx { sheet: Sheet; edits: Edits; said: Said; /** The language the others are compared with; -1 for none. */ base: number }

/** The marks of a text as the sheet has it now; `null` for a typed text the studio has not answered for yet. */
export function marksOf({ sheet, edits, said }: Ctx, language: number, cell: number): readonly string[] | null {
  const l = sheet.languages[language]!;
  const key = keyOf(l.entry, sheet.cells[cell]!.id);
  if (!edits.has(key)) return l.marks[cell] ?? [];
  return said.changes.get(key)?.marks ?? null;
}

export function flagsOf(ctx: Ctx, language: number, cell: number): Flag[] {
  const { sheet, edits, said, base } = ctx;
  const l = sheet.languages[language]!;
  const key = keyOf(l.entry, sheet.cells[cell]!.id);
  const text = textOf(sheet, edits, language, cell);
  const out: Flag[] = [];
  if (text === null) return ["locked"];
  if (l.readOnly || l.locked[cell]) out.push("locked");
  const changed = edits.has(key);
  if (changed) out.push("changed");
  if (changed ? said.refused.has(key) || said.whole.has(l.entry) : !!l.unheld[cell]) out.push(changed ? "refused" : "unheld");
  if (base < 0 || base === language) {
    // With nothing to compare it with, a typed text is held against the text it had: a mark lost in typing is said.
    const now = changed ? said.changes.get(key)?.marks : undefined;
    if (base < 0 && now && marksApart(l.marks[cell] ?? [], now).length > 0) out.push("marks");
    return out;
  }
  const beside = textOf(sheet, edits, base, cell);
  if (beside === null || beside === "") return out;
  if (text === "") return [...out, "empty"];
  if (text === beside) out.push("same");
  const [theirs, ours] = [marksOf(ctx, base, cell), marksOf(ctx, language, cell)];
  if (theirs && ours && marksApart(theirs, ours).length > 0) out.push("marks");
  return out;
}

/** What the rows can be narrowed to. `problems`: a text that cannot be saved as it stands. */
export type Filter = "all" | "empty" | "same" | "marks" | "problems" | "changed";
export const FILTERS: readonly Filter[] = ["all", "empty", "same", "marks", "problems", "changed"];

const WANTS: Record<Exclude<Filter, "all">, readonly Flag[]> = {
  empty: ["empty"],
  same: ["same"],
  marks: ["marks"],
  problems: ["unheld", "refused"],
  changed: ["changed"],
};

export function filterTitle(filter: Filter, base: string | null): string {
  if (filter === "all") return "All texts";
  if (filter === "empty") return base ? `Empty, not in ${base}` : "Empty";
  if (filter === "same") return `Same as ${base ?? "the compared language"}`;
  if (filter === "marks") return base ? "Marks differ" : "Marks changed";
  if (filter === "problems") return "Cannot be saved";
  return "Changed here";
}

/** The filters a sheet has a use for: one language has nothing to be compared with. */
export const filtersOf = (sheet: Sheet): Filter[] => FILTERS.filter((f) => sheet.languages.length > 1 || f !== "same");

/** For each cell, the flags any of the languages `shown` has there, as one set. A sheet of one language counts an
 *  empty text as `empty`: there is nothing to compare it with. */
export function rowFlags(ctx: Ctx, shown: readonly number[]): Set<Flag>[] {
  const alone = ctx.sheet.languages.length === 1;
  return ctx.sheet.cells.map((_, cell) => {
    const flags = new Set<Flag>();
    for (const language of shown) {
      for (const f of flagsOf(ctx, language, cell)) flags.add(f);
      if (alone && textOf(ctx.sheet, ctx.edits, language, cell) === "") flags.add("empty");
    }
    return flags;
  });
}

/** How many rows each filter shows. */
export function filterCounts(flags: readonly Set<Flag>[]): Record<Filter, number> {
  const out: Record<Filter, number> = { all: flags.length, empty: 0, same: 0, marks: 0, problems: 0, changed: 0 };
  for (const row of flags) for (const f of FILTERS) if (f !== "all" && WANTS[f].some((w) => row.has(w))) out[f] += 1;
  return out;
}

/** The cells a filter and a search show, in the sheet's order. The search looks in a row's record, its field and the
 *  texts of the languages `shown`, without regard to case. */
export function rowsOf(ctx: Ctx, flags: readonly Set<Flag>[], filter: Filter, needle: string, shown: readonly number[]): number[] {
  const find = needle.trim().toLowerCase();
  const out: number[] = [];
  ctx.sheet.cells.forEach((c, cell) => {
    if (filter !== "all" && !WANTS[filter].some((w) => flags[cell]?.has(w))) return;
    if (find) {
      const hit = c.record.toLowerCase().includes(find) || c.field.toLowerCase().includes(find) ||
        shown.some((l) => textOf(ctx.sheet, ctx.edits, l, cell)?.toLowerCase().includes(find));
      if (!hit) return;
    }
    out.push(cell);
  });
  return out;
}

/** A flag in words, for the text it is on. */
export function flagWords(flag: Flag, base: string | null): string {
  if (flag === "empty") return base ? `Empty here, and ${base} has a text` : "Empty";
  if (flag === "same") return `The same as ${base ?? "the compared language"}: most likely not translated`;
  if (flag === "marks") return base ? `Its marks differ from ${base}'s` : "Its marks are not those of the text it had";
  if (flag === "unheld") return "Holds letters its code page has no bytes for";
  if (flag === "refused") return "Cannot be saved as typed";
  if (flag === "changed") return "Changed here, not yet in the change list";
  return "Cannot be typed into";
}

/** The marks that differ, in a sentence: `{name}: 1 in English, none here`. */
export function marksWords(apart: readonly { mark: string; base: number; here: number }[], base: string): string {
  const n = (count: number) => (count === 0 ? "none" : String(count));
  return apart.map((a) => `${a.mark}: ${n(a.base)} in ${base}, ${n(a.here)} here`).join("; ");
}

/** How many texts are typed, in how many languages. */
export function pendingWords(edits: readonly TextEdit[]): string {
  if (edits.length === 0) return "Nothing changed here";
  const languages = new Set(edits.map((e) => e.entry)).size;
  return `${edits.length.toLocaleString("en-US")} ${edits.length === 1 ? "text" : "texts"} changed here${languages > 1 ? `, in ${languages} languages` : ""}`;
}

// ---- as text for a spreadsheet, and back --------------------------------------------------------------------------

const quoted = (text: string): string => (/[\t\r\n"]/.test(text) ? `"${text.replaceAll('"', '""')}"` : text);

/** The heading of a language's column in the text: its tag, or `text` for a table of one language. */
export const columnOf = (l: SheetLanguage): string => l.language || "text";

/** The rows `cells` as tab separated text with a header: each text's name, its record and field, then every language
 *  of `shown`. The first column is what `pasted` finds a text by. */
export function sheetText(sheet: Sheet, edits: Edits, cells: readonly number[], shown: readonly number[]): string {
  const head = ["text", "record", "field", ...shown.map((l) => columnOf(sheet.languages[l]!))];
  const rows = cells.map((cell) => {
    const c = sheet.cells[cell]!;
    return [c.id, c.record, c.field, ...shown.map((l) => textOf(sheet, edits, l, cell) ?? "")].map(quoted).join("\t");
  });
  return [head.join("\t"), ...rows].join("\r\n");
}

const ENDS_FIELD = "\t\r\n";

/** The field in quotes that starts at `at`, as a spreadsheet writes one: it holds a tab, a line break or a doubled
 *  quote (else it had not been put in quotes), and its closing quote ends the field. `null` for anything else, which
 *  is then text as it stands: a text that only begins with a quote keeps it, and a quote never closed swallows
 *  nothing. */
function inQuotes(text: string, at: number): { text: string; end: number } | null {
  let [out, needed, i] = ["", false, at + 1];
  while (i < text.length) {
    const ch = text[i]!;
    if (ch === '"' && text[i + 1] === '"') {
      [out, needed, i] = [out + '"', true, i + 2];
      continue;
    }
    if (ch === '"') {
      const closes = i + 1 >= text.length || ENDS_FIELD.includes(text[i + 1]!);
      return closes && needed ? { text: out, end: i + 1 } : null;
    }
    if (ENDS_FIELD.includes(ch)) needed = true;
    out += ch;
    i += 1;
  }
  return null;
}

/** Tab separated text as rows of fields. A field a spreadsheet put in quotes (`inQuotes`) holds tabs, line breaks and
 *  doubled quotes; every other field is its letters as they are, quotes included. */
export function fields(text: string): string[][] {
  const rows: string[][] = [];
  let row: string[] = [];
  let at = 0;
  while (at < text.length) {
    const quoted = text[at] === '"' ? inQuotes(text, at) : null;
    const from = at;
    if (quoted) at = quoted.end;
    else while (at < text.length && !ENDS_FIELD.includes(text[at]!)) at += 1;
    row.push(quoted ? quoted.text : text.slice(from, at));
    if (at >= text.length) break;
    const ch = text[at]!;
    at += ch === "\r" && text[at + 1] === "\n" ? 2 : 1;
    if (ch !== "\t") (rows.push(row), (row = []));
    else if (at >= text.length) row.push("");
  }
  if (row.length > 0) rows.push(row);
  return rows;
}

export interface Pasted {
  /** The texts that differ from the sheet's, as typed. */
  edits: Edits;
  /** How many texts of the paste the sheet takes. */
  taken: number;
  /** What was left out, each with its reason; nothing of the paste is taken silently otherwise. */
  left: string[];
  /** The steps of it, to be taken back one by one. */
  steps: Step[];
}

/** `text` with its line breaks written as `like` writes its own (CR LF, or LF alone), when `like` has line breaks of
 *  one kind only. A clipboard or a spreadsheet may turn one kind into the other on the way; that is no change of a
 *  text, and it is not typed in as one. */
export function brokenAs(text: string, like: string): string {
  const [crlf, lone] = [like.includes("\r\n"), /(^|[^\r])\n/.test(like)];
  if (crlf === lone) return text;
  return crlf ? text.replace(/\r?\n/g, "\r\n") : text.replaceAll("\r\n", "\n");
}

/** Text copied from a spreadsheet (as `sheetText` wrote it) typed into the sheet: a row is found by its first column,
 *  a column by its heading. A text the sheet does not have, a locked one, a column that is no language and a row that
 *  has not the header's number of fields (a quote in a cell can run two cells together) are left out and said. A
 *  paste without the header is refused whole. */
export function pasted(sheet: Sheet, edits: Edits, text: string): Pasted | string {
  const rows = fields(text);
  const head = rows[0];
  if (!head || head[0] !== "text") return 'This is not a sheet copied from here: its first line has to start with "text", then the languages.';
  const columns = head.map((name, at) => ({ at, language: sheet.languages.findIndex((l) => columnOf(l).toLowerCase() === name.trim().toLowerCase()) }));
  const languages = columns.filter((c) => c.at > 0 && c.language >= 0);
  const left = head.filter((name, at) => at > 0 && !["record", "field"].includes(name) && columns[at]!.language < 0).map((name) => `Column ${name}: not a language of this table`);
  if (languages.length === 0) return "The pasted sheet has no column of a language this table has.";
  const byId = new Map(sheet.cells.map((c, i) => [c.id, i]));
  let next = edits;
  const steps: Step[] = [];
  let [taken, unknown, locked, uneven] = [0, 0, 0, 0];
  for (const row of rows.slice(1)) {
    if (row.length === 1 && row[0] === "") continue;
    if (row.length !== head.length) {
      uneven += 1;
      continue;
    }
    const cell = byId.get(row[0] ?? "");
    if (cell === undefined) {
      unknown += 1;
      continue;
    }
    for (const { at, language } of languages) {
      const l = sheet.languages[language]!;
      const now = textOf(sheet, next, language, cell) ?? "";
      const typedText = row[at] === undefined ? undefined : brokenAs(row[at], now);
      if (typedText === undefined || typedText === now) continue;
      if (l.readOnly || l.locked[cell] || (l.texts[cell] ?? null) === null) {
        locked += 1;
        continue;
      }
      const key = keyOf(l.entry, sheet.cells[cell]!.id);
      const before = next.get(key);
      next = typed(next, key, typedText, l.texts[cell] ?? null);
      steps.push({ key, before, after: next.get(key) });
      taken += 1;
    }
  }
  if (unknown > 0) left.push(`${unknown.toLocaleString("en-US")} ${unknown === 1 ? "row" : "rows"}: no text of that name in this table`);
  if (uneven > 0) left.push(`${uneven.toLocaleString("en-US")} ${uneven === 1 ? "row" : "rows"}: not as many fields as the first line, so nothing of ${uneven === 1 ? "it" : "them"} was taken`);
  if (locked > 0) left.push(`${locked.toLocaleString("en-US")} ${locked === 1 ? "text" : "texts"}: cannot be typed into`);
  return { edits: next, taken, left, steps };
}
