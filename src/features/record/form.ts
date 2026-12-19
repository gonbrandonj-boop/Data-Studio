// The record editor's rules: where a form field is stored in a row, how it is read from and written to the draft, and
// what is wrong with a typed value. A field may be stored in several places (an item's columns and its 134-byte record):
// the first is read, all are written. Pure: no React.

import type { CellView, ColumnView, GridView, Step } from "../../lib/api";
import { DRILL } from "../table/common.ts";
import { checkNumber, parseInteger, rangeOf } from "../table/numbers.ts";
import type { OwnNames } from "../table/ownShown.ts";

/** A value's text by its path from the row; undefined when the row has no such value (or it is not loaded yet). */
export type Get = ((path: Step[]) => string | undefined) & {
  /** The user's own names for the item types. */
  own?: OwnNames;
  /** The row is an Episode 8 client's (legacyTables.ts `isEpisode8`); unset where the episode is another or not known. */
  episode8?: boolean;
};
/** A path from the row, or the little-endian unsigned number at `byte` of a byte list. */
export type Place = Step[] | { list: string; byte: number; size: 1 | 2 | 4 };
export type Option = readonly [number, string];

export interface Field {
  label: string;
  at: Place[];
  /** What edits it; without one the column's type decides. A flag is on when its number is not 0; a grade names its items. */
  control?: "flag" | "color" | "grade" | "icon" | "list" | "long" | "model" | "rgb";
  /** The lowest and the highest number the game takes, when the type holds more. */
  range?: readonly [number, number];
  /** Flags beside each other with the same `set` are drawn as one row under this name. */
  set?: string;
  /** Names of its numbers. Any other number can be typed too. */
  options?: readonly Option[];
  unit?: string;
  hint?: string;
  /** What its 0 is, shown where the name of what it names goes: one number that holds an item's type and id. */
  zero?: string;
  /** Where an item's enchant material is, whose name this text can end in (AddMaterial.tsx). */
  material?: Step[];
  /** Whether the value is one the game's data never holds here: its name is shown in the warn tone. */
  warn?: (value: string) => boolean;
}
export interface Group {
  name: string;
  fields: Field[];
  /** Starts closed. */
  folded?: boolean;
  /** Said once under its name. */
  note?: string;
}
export interface Write {
  path: Step[];
  text: string;
}

export const keyOf = (path: Step[]): string => JSON.stringify(path);
const isBytes = (p: Place): p is Exclude<Place, Step[]> => !Array.isArray(p);
/** The places (`keyOf`) a field's place writes: each byte of a number in a byte list. */
export const placeKeys = (p: Place): string[] => (isBytes(p) ? Array.from({ length: p.size }, (_, i) => keyOf([p.list, p.byte + i])) : [keyOf(p)]);
const BYTE_TYPE = { 1: "ubyte", 2: "ushort", 4: "uint" } as const;

export function cellAt(columns: ColumnView[], cells: CellView[], views: ReadonlyMap<string, GridView>, path: Step[]): CellView | undefined {
  const inCell = (cell: CellView | undefined, at: number): CellView | undefined => {
    if (!cell || at === path.length) return cell;
    if (cell.kind === "numbers") {
      const text = at === path.length - 1 ? cell.text.split(" ")[path[at] as number] : undefined;
      return text ? { text, kind: "integer", absent: cell.absent, editable: cell.editable } : undefined; // the label is the whole list's
    }
    const view = views.get(keyOf(path.slice(0, at)));
    const there = view?.rows[path[at] as number]; // a list's rows are in order
    const row = there?.step === path[at] ? there : view?.rows.find((r) => r.step === path[at]);
    if (!view || !row) return undefined;
    if (view.kind !== "tables" && view.kind !== "structs") return inCell(row.cells[0], at + 1);
    return at + 1 < path.length ? inCell(row.cells[view.columns.findIndex((c) => c.key === path[at + 1])], at + 2) : undefined;
  };
  return inCell(cells[columns.findIndex((c) => c.key === path[0])], 1);
}

/** The column the value at `path` belongs to, the list that holds its row, and how many steps it is inside the column. */
export function columnAt(head: GridView, views: ReadonlyMap<string, GridView>, path: Step[]): { column: ColumnView; list: GridView; inside: number } | null {
  for (let at = path.length - 1; at >= 1; at--) {
    const list = views.get(keyOf(path.slice(0, at)));
    if (!list) continue;
    const rows = list.kind === "tables" || list.kind === "structs";
    const column = rows ? list.columns.find((c) => c.key === path[at + 1]) : list.columns[0];
    return column ? { column, list, inside: path.length - at - (rows ? 2 : 1) } : null;
  }
  const column = head.columns.find((c) => c.key === path[0]);
  return column ? { column, list: head, inside: path.length - 1 } : null;
}

/** The type of the value at `path` (one number of a `[ubyte:6]` is a `ubyte`). */
export function typeAt(head: GridView, views: ReadonlyMap<string, GridView>, path: Step[]): string | undefined {
  const at = columnAt(head, views, path);
  return at && at.inside > 0 ? at.column.ty.replace(/^\[(\w+)(:\d+)?\]$/, "$1") : at?.column.ty;
}

/** A field of a row inside the row (a skill's level): the same field, its places found from the outer row. */
export const within = (prefix: Step[], f: Field): Field => ({ ...f, at: f.at.map((p) => (isBytes(p) ? p : [...prefix, ...p])) });

/** A typed whole number as it is stored ("0x10" is 16), so typing what is there is no change; other text as it is. */
export const normal = (type: string | undefined, text: string): string => (rangeOf(type ?? "")?.integer ? String(parseInteger(text) ?? text) : text);

/** The draft with `writes` in it; a value put back to what is stored leaves it. */
export function put<W extends Write>(draft: ReadonlyMap<string, W>, stored: Get, writes: W[]): Map<string, W> {
  const next = new Map(draft);
  for (const w of writes) {
    if (w.text === stored(w.path)) next.delete(keyOf(w.path));
    else next.set(keyOf(w.path), w);
  }
  return next;
}

/** The text of one place; undefined when the row does not have it. */
export function readPlace(p: Place, get: Get): string | undefined {
  if (!isBytes(p)) return get(p);
  let n = 0;
  for (let i = p.size - 1; i >= 0; i--) {
    const b = get([p.list, p.byte + i]);
    if (b === undefined) return undefined;
    n = n * 256 + Number(b);
  }
  return String(n);
}

/** What shows under a field's box: the name of what its number names, or what its 0 is. */
export const nameShown = (f: Field, value: string, name: string | undefined): string | undefined => (f.zero !== undefined && value === "0" ? f.zero : name);

/** The places of a field this row has. */
export const placesOf = (f: Field, get: Get): Place[] => f.at.filter((p) => readPlace(p, get) !== undefined);
/** What the field shows: the first place the row has. */
export function readField(f: Field, get: Get): string | undefined {
  const p = placesOf(f, get)[0];
  return p && readPlace(p, get);
}
/** The text another place holds, when it is not the one shown: the game then reads two values for one field. */
export function otherCopy(f: Field, get: Get): string | null {
  const [first, ...rest] = placesOf(f, get).map((p) => readPlace(p, get)!);
  return rest.find((t) => t !== first) ?? null;
}

/** Why `text` cannot be written to every place of the field, or null. `type`: the type of the value at a path. */
export function checkField(f: Field, get: Get, text: string, type: (path: Step[]) => string | undefined): string | null {
  for (const p of placesOf(f, get)) {
    const problem = checkNumber(isBytes(p) ? BYTE_TYPE[p.size] : (type(p) ?? ""), text);
    if (problem) return problem;
    const n = Number(text.trim());
    if (f.range && !(n >= f.range[0] && n <= f.range[1])) return `must be ${f.range[0]} to ${f.range[1]}`;
  }
  return null;
}

/** The writes that put `text` (checked) in every place of the field. */
export function writeField(f: Field, get: Get, text: string): Write[] {
  return placesOf(f, get).flatMap((p): Write[] => {
    if (!isBytes(p)) return [{ path: p, text }];
    const n = parseInteger(text) ?? 0;
    return Array.from({ length: p.size }, (_, i) => ({ path: [p.list, p.byte + i], text: String(Math.floor(n / 256 ** i) % 256) }));
  });
}

/** The columns no field of the form is stored in, as fields of their own. */
export function otherFields(groups: Group[], columns: ColumnView[]): Field[] {
  const used = new Set(groups.flatMap((g) => g.fields.flatMap((f) => f.at.map((p) => (isBytes(p) ? p.list : p[0])))));
  return columns.filter((c) => !used.has(c.key) && !isId(c) && !(c.partOf && used.has(c.partOf))).map((c) => plainField(c));
}

/** A column worked out from a row's key or its place in the table. */
export const isId = (c: ColumnView): boolean => c.partOf === "key" || c.partOf === "#";

/** A column's own name as words: `item_type` is "Item type". */
export const words = (key: string): string => key.charAt(0).toUpperCase() + key.slice(1).replaceAll("_", " ");

/** A column as a form field: its own name, its own type. */
export function plainField(c: ColumnView): Field {
  const list = c.kind === "list" || c.kind === "record" || c.kind === "struct";
  return { label: words(c.key), at: [[c.key]], ...(list && { control: "list" as const }), ...(c.note && { hint: c.note }) };
}

/** Whether a field answers the search: every word is in its label, its column names, its hint or the names of its numbers. */
export function fieldMatches(f: Field, query: string): boolean {
  const hay = [f.label, f.set, f.hint, ...f.at.flatMap((p) => (isBytes(p) ? [] : p)), ...(f.options ?? []).map((o) => o[1])].join(" ").toLowerCase();
  return query.toLowerCase().split(/\s+/).every((w) => hay.includes(w));
}

const FEW_COLUMNS = 4;
/** Lists shown as one table however many columns they have: a gate keeper's destinations, as shStudio shows them. */
const TABLES = ["Gate"];
/** Whether a list inside a row is shown whole, as small values or one table (FormFields' SmallTable), rather than one row
 *  at a time with a form each: values, a list of few plain columns, or a list named in `TABLES`. */
export const smallList = (view: GridView): boolean =>
  !(view.kind === "tables" || view.kind === "structs") || TABLES.includes(view.typeName) || (view.columns.length <= FEW_COLUMNS && !view.columns.some((c) => DRILL.includes(c.kind)));

/** Whether a list inside a record is added to and removed from in the form: rows or plain values, of a list that may grow. */
export const listGrows = (view: Pick<GridView, "kind" | "growable">): boolean =>
  view.growable && ["tables", "structs", "scalars", "strings"].includes(view.kind);
/** A list whose length the game fixes by the row's kind: an NPC's gates, 3 for a gate keeper and none for the others
 *  (Create new NPC sets them). */
export const fixedLength = (schemaId: string, at: Step[]): boolean => schemaId === "NPCQ" && at.length === 1 && at[0] === "gates";
/** Whether row `step` may go: in a list whose rows are known by their place, only the last (the others would move;
 *  `remove_rows` refuses them, session.rs). */
export const removable = (view: Pick<GridView, "identity" | "count">, step: Step): boolean =>
  !(view.identity?.by === "position" || view.identity?.by === "idIsPosition") || step === view.count - 1;

/** Whether two readings of a field (or two of its definitions) are the same: each key's value the same, a list or a
 *  record of values the same by its JSON; functions are left out (a field's `warn` is compared by its answer). */
export function sameShown(a: object, b: object): boolean {
  const x = a as Record<string, unknown>, y = b as Record<string, unknown>;
  const same = (k: string) => {
    const u = x[k], v = y[k];
    if (u === v || (typeof u === "function" && typeof v === "function")) return true;
    return typeof u === "object" && typeof v === "object" && u !== null && v !== null && JSON.stringify(u) === JSON.stringify(v);
  };
  for (const k in x) if (!same(k)) return false;
  for (const k in y) if (!(k in x) && !same(k)) return false;
  return true;
}
