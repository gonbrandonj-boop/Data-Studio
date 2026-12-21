// The languages of one Episode 8 table compared (Rust `legacy/translations.rs`): what each lacks beside the language
// they are compared with, in words, and the rows of a gap as text for a translator. Pure: no React, no Tauri.
import { languageOf } from "./quick.ts";

/** What a language lacks of a record: no row for it, a text empty that the compared language has, or the compared
 *  language's own texts byte for byte. */
export type Gap = "missing" | "empty" | "same";
export const GAPS: readonly Gap[] = ["missing", "empty", "same"];

export interface LanguageReport {
  /** As its file's name ends (`USA`, `GER`); empty for a file without one. */
  language: string;
  file: string;
  rows: number;
  missing: number;
  empty: number;
  same: number;
  /** Texts of its own, or nothing to translate. */
  fine: number;
  /** Rows whose key no record of the table has. */
  unused: number;
  /** Rows whose key an earlier row has already. */
  doubled: number;
}
export interface Report { records: number; columns: string[]; base: LanguageReport; others: LanguageReport[] }
export interface GapRow { key: number[]; base: string[]; here: string[] }
export interface RowsPage { total: number; rows: GapRow[] }

/** How many rows of a gap one page shows. */
export const PAGE = 200;

/** A language by its name, with the ending of its file where that says more: `German (GER)`, `KOR`, `no language`. */
export function languageName(tag: string): string {
  const known = languageOf(tag);
  return known ? `${known.name} (${tag.toUpperCase()})` : tag || "no language";
}

/** A gap as a column heading, beside the compared language. */
export const gapTitle = (gap: Gap, base: string): string =>
  gap === "missing" ? "No row" : gap === "empty" ? "Empty text" : `Same as ${base}`;

/** What a gap means, for a tooltip and above its rows. */
export function gapMeaning(gap: Gap, language: string, base: string): string {
  if (gap === "missing") return `Records of the table that ${language}'s text file has no row for: the game shows no text for them in ${language}.`;
  if (gap === "empty") return `Records with a text that is empty in ${language} and not in ${base}.`;
  return `Records whose texts in ${language} are exactly ${base}'s: most likely never translated. Names that are the same in both languages are here too.`;
}

/** The compared language's own state in a sentence: it is the measure, so only what its file lacks or holds too much of. */
export function baseSummary(r: Report): string {
  const { base } = r;
  const said = [
    base.missing > 0 && `${count(base.missing, "record")} without a row`,
    base.unused > 0 && `${count(base.unused, "row")} no record uses`,
    base.doubled > 0 && `${count(base.doubled, "row")} that repeat a key`,
  ].filter((s): s is string => !!s);
  return `${count(r.records, "record")}. ${languageName(base.language)}: ${said.length ? said.join(", ") : "a row for every record"}.`;
}

const count = (n: number, word: string): string => `${n.toLocaleString("en-US")} ${word}${n === 1 ? "" : "s"}`;

/** A spreadsheet's way to keep a tab, a line break or a leading quote inside one cell. */
const cell = (text: string): string => (/[\t\r\n]/.test(text) || text.startsWith('"') ? `"${text.replaceAll('"', '""')}"` : text);

/** The rows of a gap as tab-separated text, a header first: the key, then each text column in the compared language and
 *  in this one. A row without texts here (no row in the file) has empty cells. */
export function rowsText(columns: string[], base: string, language: string, rows: GapRow[]): string {
  const head = ["key", ...columns.map((c) => `${c} (${base})`), ...columns.map((c) => `${c} (${language})`)];
  const lines = rows.map((r) => [r.key.join(":"), ...columns.map((_, i) => r.base[i] ?? ""), ...columns.map((_, i) => r.here[i] ?? "")]);
  return [head, ...lines].map((l) => l.map(cell).join("\t")).join("\r\n");
}

/** The pages of a gap: which rows the page from `offset` shows, in words ("201 to 400 of 1,234"). */
export function pageWords(offset: number, shown: number, total: number): string {
  if (total === 0) return "None";
  const n = (x: number) => x.toLocaleString("en-US");
  return shown === total ? count(total, "record") : `${n(offset + 1)} to ${n(offset + shown)} of ${n(total)}`;
}
