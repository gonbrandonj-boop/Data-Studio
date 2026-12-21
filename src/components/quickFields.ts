// The fields Quick edit shows of a record (QuickRecord.tsx): which columns can be typed in one line, in what order, and
// which the box above them finds. Pure: no React, no Tauri.
import type { CellKind, CellView, ColumnView, GridView, RowView, Step } from "../lib/api";

/** The fields shown before "Show all". */
export const FIRST_SHOWN = 12;

export interface QuickField {
  key: string;
  step: Step;
  title: string;
  /** The value as the table has it. */
  text: string;
  /** What its number names, or how it reads. */
  says: string;
  note: string;
}

/** A value one line holds. */
const TYPED: ReadonlySet<CellKind> = new Set<CellKind>(["integer", "float", "bool", "utf8", "codePage", "numbers"]);

/** What people look for first, whatever the kind of record; then the kind's own order (`ColumnView.place`), then the rest. */
const FIRST = ["name", "name_text", "required_level", "level", "minimum_level", "price", "hp", "sp", "mp", "exp"];

const plain = (key: string): string => key.toLowerCase().replaceAll("_", " ");

/** The columns of `row` that Quick edit can change, those people change most first. A column that says who the row is is
 *  left to the table, where its rules are shown. */
export function quickFields(view: GridView, row: RowView): QuickField[] {
  const fixed = new Set([...view.protectedFields, ...(view.identity && "field" in view.identity ? [view.identity.field] : [])]);
  const can = (c: ColumnView, cell: CellView | undefined): cell is CellView =>
    c.step !== null && c.editable && TYPED.has(c.kind) && !fixed.has(c.key) && c.partOf !== "key" && c.partOf !== "#" && !!cell?.editable && !cell.absent;
  const rank = (c: ColumnView): number => {
    const first = Math.max(FIRST.indexOf(c.key.toLowerCase()), FIRST.indexOf(c.title?.toLowerCase() ?? ""));
    return first >= 0 ? first : c.place !== undefined ? FIRST.length + c.place : c.title ? 1_000 : 2_000;
  };
  // An item's two names are typed as one: the second shows only where it says something else.
  const textOf = (key: string) => row.cells[view.columns.findIndex((c) => c.key === key)]?.text;
  const twin = textOf("name") !== undefined && textOf("name") === textOf("name_text");
  return view.columns
    .flatMap((c, i) => {
      const cell = row.cells[i];
      return can(c, cell) && !(twin && c.key === "name_text") ? [{ c, cell, at: rank(c) }] : [];
    })
    .sort((a, b) => a.at - b.at)
    .map(({ c, cell }) => ({ key: c.key, step: c.step!, title: c.title ?? c.key, text: cell.text, says: cell.label ?? "", note: c.note }));
}

/** The fields whose title or column holds every word of `query`. */
export function findFields(fields: readonly QuickField[], query: string): QuickField[] {
  const words = plain(query).split(/\s+/).filter(Boolean);
  return fields.filter((f) => words.every((w) => plain(f.title).includes(w) || plain(f.key).includes(w)));
}

/** The filter that asks for the items of `row`'s own type, which names the columns for that kind of item. */
export function kindFilter(view: GridView, row: RowView): string {
  const at = view.typeName === "Item" ? view.columns.findIndex((c) => c.key === "key") : -1;
  const key = at < 0 ? NaN : Number(row.cells[at]?.text);
  if (!Number.isInteger(key)) return "";
  const from = (key >> 8) * 256;
  return `key@${from}..${from + 255}`;
}

/** The number `row` goes by, as its list keys it; null where the list has no whole number for a key. */
export function rowKey(view: GridView, row: RowView): number | null {
  const field = view.identity && "field" in view.identity ? view.identity.field : null;
  const text = field === null ? undefined : row.cells[view.columns.findIndex((c) => c.key === field)]?.text;
  return text !== undefined && /^\d{1,15}$/.test(text) ? Number(text) : null;
}
