// The record panel's rules: how a row's fields are grouped, which text edits in the expanded editor, and how a value
// reads (absent, empty text, an empty list and zero look different). Pure: imports types only.

import type { CellKind, CellView, ColumnView, Step } from "../../lib/api";
import type { Selection } from "./selection";

type FieldGroup = { name: string; cols: number[] };

/** Groups by kind, in this order; "fixed" (a value the studio cannot edit) sits with lists and records. */
const KINDS: [string, CellKind[]][] = [
  ["Text", ["utf8", "codePage"]],
  ["Numbers", ["integer", "float"]],
  ["Flags", ["bool"]],
  ["Number lists", ["numbers"]],
  ["Lists and records", ["list", "record", "struct", "fixed"]],
];
const UNNAMED = /^(record|word)_?[0-9a-f]{2}$/;

/** Schema column indexes by group: the identity field first, unnamed record values last; empty groups left out. */
export function recordGroups(columns: ColumnView[], identityField: string | null): FieldGroup[] {
  const groups: FieldGroup[] = [{ name: "Identity", cols: [] }, ...KINDS.map(([name]) => ({ name, cols: [] })), { name: "Unnamed record values", cols: [] }];
  const id = identityField?.toLowerCase();
  columns.forEach((c, i) => {
    const at = c.key.toLowerCase() === id || c.partOf === "key" || c.partOf === "#" ? 0 : !c.title && UNNAMED.test(c.key) ? groups.length - 1 : 1 + KINDS.findIndex(([, kinds]) => kinds.includes(c.kind));
    groups[at]?.cols.push(i);
  });
  return groups.filter((g) => g.cols.length > 0);
}

/** More than 40 characters or a line break: the one rule for the expanded editor (the panel and the grid). */
export function isLongText(text: string): boolean {
  return text.includes("\n") || [...text].length > 40;
}

export type Tone = "absent" | "empty" | "emptyText" | "value";

/** What a cell shows: an absent value its default (italic, muted), empty text `""`, an empty list `—` (muted). */
export function cellDisplay(cell: Pick<CellView, "text" | "kind" | "absent">): { text: string; tone: Tone } {
  if (cell.absent) return { text: cell.text, tone: "absent" };
  if (cell.text === "" && (cell.kind === "utf8" || cell.kind === "codePage")) return { text: '""', tone: "emptyText" };
  if (cell.text === "" && ["numbers", "list", "record", "struct"].includes(cell.kind)) return { text: "—", tone: "empty" };
  return { text: cell.text, tone: "value" };
}

/** The muted tones' classes; a value keeps the caller's own. */
export const TONE_CLASS: Record<Exclude<Tone, "value">, string> = { absent: "text-text-3 italic", empty: "text-text-3", emptyText: "text-text-3" };

/** Why an erase must not run: the view's key fields are not known (`null`: loading, or not a list), or the list names a key column the schema lacks. */
export function eraseProblem(columns: ColumnView[], protectedFields: string[] | null): string | null {
  if (protectedFields === null) return "Nothing erased: this is not a loaded list (it may still be loading)";
  const missing = protectedFields.find((f) => !columns.some((c) => c.key.toLowerCase() === f.toLowerCase()));
  return missing === undefined ? null : `Cannot erase: this list's key column (${missing}) is not in the schema`;
}

/** Shift+Delete: the displayed schema columns an erase clears, in order: every one but the fields that identify the rows (case aside). */
export function eraseColumns(display: number[], columns: ColumnView[], protectedFields: string[] | null): number[] {
  if (protectedFields === null || eraseProblem(columns, protectedFields)) return [];
  const kept = protectedFields.map((f) => f.toLowerCase());
  return display.filter((i) => !kept.includes(columns[i]?.key.toLowerCase() ?? ""));
}

/** The names of JSON records (a list of objects, or one object: "Copy records as JSON"), or null for any other text. Only
 *  the names of the first one: the paste itself reads and checks them all. */
export function jsonRecordNames(text: string): string[] | null {
  if (!/^\s*[[{]/.test(text)) return null;
  try {
    const all: unknown = JSON.parse(text);
    const first: unknown = Array.isArray(all) ? all[0] : all;
    return first !== null && typeof first === "object" && !Array.isArray(first) ? Object.keys(first) : null;
  } catch {
    return null;
  }
}

/** Clipboard text is records when its first line, split at tabs, holds only this list's column keys (case aside): two or more cells, one for a one-column list.
 *  JSON records are records when one of their names is a column key: a name the list does not have is then refused by
 *  the paste with its name, not pasted into cells as text. */
export function isRecordText(text: string, keys: string[]): boolean {
  const names = jsonRecordNames(text);
  if (names) return names.some((n) => keys.some((k) => k.toLowerCase() === n.trim().toLowerCase()));
  const cells = (text.split(/\r?\n/, 1)[0] ?? "").split("\t").map((c) => c.trim().toLowerCase());
  const known = keys.map((k) => k.toLowerCase());
  return cells.length >= Math.min(2, keys.length) && cells.every((c) => known.includes(c));
}

/** What a paste is: record text goes new rows (`asNew`) or over whole rows (`rows`: not Ctrl+A's `all`), else needs rows; any other text is a block, or refused when new rows were asked for. */
export function pasteKind(text: string, keys: string[], mode: Selection["mode"] | null, asNew: boolean): "block" | "over" | "new" | "needRows" | "notRecords" {
  if (!isRecordText(text, keys)) return asNew ? "notRecords" : "block";
  return asNew ? "new" : mode === "rows" ? "over" : "needRows";
}

/**
 * An open record-panel editor belongs to the row it opened on (`edit`: its cell path, the row's index in it): `here`
 * while the selected row's cell (`selected`) is that one. With another row or none (`close`) the panel shows the edited
 * row: a focused editor stays open there (the user may still be typing), an unfocused one commits its text and
 * closes, so the editor is never shown under, or written from, another row.
 */
export function panelEdit(selected: Step[] | null, edit: Step[] | null): "none" | "here" | "close" {
  if (!edit) return "none";
  return selected?.length === edit.length && selected.every((s, i) => s === edit[i]) ? "here" : "close";
}
