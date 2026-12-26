// The right drawer's rules: its tabs, what it is about, when it is shown, and what it reads out of a row. Pure: no
// React, no store. The drawer itself is Drawer.tsx; the store keeps `DrawerState` (stores/app.ts).
import { isLetter, type ShortcutKey } from "../../components/railRules.ts";
import type { CellView, ColumnView, LabelTarget, Step } from "../../lib/api";
import type { TableFocus } from "../../stores/app";
import { MIN_AREA } from "../../components/panes.ts";
import { columnName, listOf } from "../table/common.ts";

export const DRAWER_TABS = ["properties", "references", "changes", "problems"] as const;
export type DrawerTab = (typeof DRAWER_TABS)[number];
export const DRAWER_LABEL: Record<DrawerTab, string> = { properties: "Properties", references: "References", changes: "Changes", problems: "Problems" };

/** `open`: what the user chose, or null while they have not (`isOpen` then goes by what is in front). */
export interface DrawerState {
  open: boolean | null;
  tab: DrawerTab;
  /** What the user chose beside each kind of document (`chosen`); a kind without a choice of its own goes by `open`.
   *  Left out while no kind has one. */
  by?: Partial<Record<DetailsKind, boolean>>;
}

/** The kinds of document Details stands beside, each with its own "shown or hidden". */
export const DETAILS_KINDS = ["client", "table"] as const;
export type DetailsKind = (typeof DETAILS_KINDS)[number];

/** The kind of the tab in front, for Details; null for a tab it says nothing of. */
export const detailsKindOf = (tab: { kind: string; tableId?: number } | undefined): DetailsKind | null =>
  tab?.kind === "archive" ? "client" : tab?.kind === "table" && tab.tableId !== undefined ? "table" : null;

/** What the user chose for Details beside a document of `kind`; null while they have not chosen. */
export const choiceOf = (state: DrawerState, kind: DetailsKind | null): boolean | null => (kind ? (state.by?.[kind] ?? state.open) : state.open);

/** `state` after the user showed or hid Details with a document of `kind` in front: the choice is that kind's, and
 *  the other kind stays as it is shown now. With no such document in front it is the choice of the kinds that have
 *  none of their own, and no kind's own choice is lost. */
export function chosen(state: DrawerState, kind: DetailsKind | null, open: boolean): DrawerState {
  if (kind === null) return { ...state, open };
  return { ...state, by: { ...state.by, [kind]: open } };
}

/** What the drawer is about: a client's page (its file details), a table (its rows), or nothing it can say more of. */
export type Subject = "client" | "table" | "none";

/** By the tab in front. `clientFiles`: a client's tab stands on its Client root and not on its effects (App.tsx
 *  `showInspector`): its Server, Databases and Effects pages have panels of their own. */
export function subjectOf(tab: { kind: string; tableId?: number; archiveId?: number } | undefined, clientFiles: boolean): Subject {
  if (tab?.kind === "archive") return clientFiles ? "client" : "none";
  return tab?.kind === "table" && tab.tableId !== undefined ? "table" : "none";
}

/** Ctrl+Alt+B shows or hides the drawer, once a press. The caller leaves AltGr out, which is Ctrl+Alt on Windows and
 *  types a character with B on some keyboards. */
export const isDrawerKey = (e: ShortcutKey): boolean => e.ctrlKey && e.altKey && !e.shiftKey && !e.metaKey && !e.isComposing && !e.repeat && isLetter(e, "b");

/** Whether the drawer is open for `subject`. Until the user chooses: beside a client's files, as the inspector stood
 *  there, and not beside a table, which starts with the whole width. */
export const isOpen = (state: DrawerState, subject: Subject): boolean => subject !== "none" && (state.by?.[subject] ?? state.open ?? subject === "client");

/** The drawer's widest, in CSS pixels (Drawer.tsx clamps it between 340 and this). */
export const DRAWER_WIDTH = 370;
/** Whether a workspace this wide holds the drawer beside its areas. Beside one area always, as the inspector did;
 *  beside two only when each keeps its least width (panes.ts `MIN_AREA`). */
export const fitsDrawer = (width: number, areas: 1 | 2): boolean => areas === 1 || width >= 2 * MIN_AREA + DRAWER_WIDTH;

/** The tab an arrow, Home or End goes to from `tab`; null for any other key. */
export function tabByKey(tab: DrawerTab, key: string): DrawerTab | null {
  const at = DRAWER_TABS.indexOf(tab), n = DRAWER_TABS.length;
  const to = key === "ArrowRight" ? (at + 1) % n : key === "ArrowLeft" ? (at + n - 1) % n : key === "Home" ? 0 : key === "End" ? n - 1 : -1;
  return DRAWER_TABS[to] ?? null;
}

const KEPT_VERSION = 1;
const PLAIN: DrawerState = { open: null, tab: "properties" };

/** What is kept between runs: whether the user opened or closed it, and the tab. */
export const drawerToKeep = (s: DrawerState): string => JSON.stringify({ v: KEPT_VERSION, open: s.open, tab: s.tab, ...(s.by && { by: s.by }) });

/** The state kept by `drawerToKeep`; anything else (nothing kept, another version, a value it never wrote): the plain one. */
export function drawerFromKept(text: string | null): DrawerState {
  try {
    const kept: unknown = JSON.parse(text ?? "null");
    if (typeof kept !== "object" || kept === null) return { ...PLAIN };
    const { v, open, tab, by } = kept as { v?: unknown; open?: unknown; tab?: unknown; by?: unknown };
    const known = DRAWER_TABS.find((t) => t === tab);
    if (v !== KEPT_VERSION || !known || !(open === null || typeof open === "boolean")) return { ...PLAIN };
    // Each kind's own choice, read one by one: an older run kept none, and a value it never wrote is no choice.
    const each: Partial<Record<DetailsKind, boolean>> = {};
    if (typeof by === "object" && by !== null) {
      for (const kind of DETAILS_KINDS) {
        const was = (by as Record<string, unknown>)[kind];
        if (typeof was === "boolean") each[kind] = was;
      }
    }
    return { open, tab: known, ...(Object.keys(each).length > 0 && { by: each }) };
  } catch {
    return { ...PLAIN };
  }
}

/** A column of a row that names another record: the raw number, and the name the table read for it, if any. */
export interface RefOut {
  key: string;
  name: string;
  target: LabelTarget;
  value: string;
  label: string | null;
}

/** The references of a row, in the order of its columns. `cells` of another read than `columns` (their counts differ)
 *  give none: a value is never shown under another column's name. */
export function refsOut(columns: readonly ColumnView[], cells: readonly Pick<CellView, "text" | "label">[]): RefOut[] {
  if (columns.length !== cells.length) return [];
  return columns.flatMap((c, i) => (c.refers ? [{ key: c.key, name: columnName(c), target: c.refers, value: cells[i]!.text, label: cells[i]!.label ?? null }] : []));
}

/** Kinds Properties does not show as a value: a list or a record opens in the table, raw bytes under Advanced there. */
const NOT_A_VALUE: readonly ColumnView["kind"][] = ["list", "record", "struct", "fixed"];

/** The columns Properties shows first, as places in `columns`: the identity field, then those that matter for this
 *  kind of row by their place (record/kindColumns.ts), then the rest as they stand; at most `limit`. */
export function firstFields(columns: readonly ColumnView[], identityField: string | null, limit: number): number[] {
  const values = columns.map((c, i) => ({ c, i })).filter(({ c }) => !NOT_A_VALUE.includes(c.kind));
  const identity = values.filter(({ c }) => c.key === identityField);
  const rest = values.filter(({ c }) => c.key !== identityField);
  const placed = rest.filter(({ c }) => c.place !== undefined).sort((a, b) => a.c.place! - b.c.place!);
  const others = rest.filter(({ c }) => c.place === undefined);
  return [...identity, ...placed, ...others].slice(0, limit).map(({ i }) => i);
}

/** The values of a row that a typed `query` asks for, as places in `columns`: every word is in the column's title,
 *  its key, the value, or the name the table read for the value. Letters' case is nothing. In the columns' order,
 *  over every value of the row and not only the first ones shown; an empty query asks for none. */
export function fieldsFound(columns: readonly ColumnView[], cells: readonly (Pick<CellView, "text" | "label"> | undefined)[], query: string): number[] {
  const words = query.toLowerCase().split(/\s+/).filter(Boolean);
  if (words.length === 0) return [];
  return columns
    .map((c, i) => ({ c, i, cell: cells[i] }))
    .filter(({ c, cell }) => !NOT_A_VALUE.includes(c.kind) && cell !== undefined)
    .filter(({ c, cell }) => {
      const hay = `${c.title ?? ""}\n${c.key}\n${cell!.text}\n${cell!.label ?? ""}`.toLowerCase();
      return words.every((w) => hay.includes(w));
    })
    .map(({ i }) => i);
}

/** How many of the other open tables Problems checks: each check reads its whole table. */
export const MOST_OTHERS = 12;

/** The open tables other than the one in front, for Problems: each once (a table shown in two tabs is one table), in
 *  the tabs' order. `rest`: how many more are open past `MOST_OTHERS` and are not checked. */
export function otherTables<T extends { kind: string; tableId?: number }>(tabs: readonly T[], front: number | null): { tables: (T & { tableId: number })[]; rest: number } {
  const seen = new Set<number>(front === null ? [] : [front]);
  const all: (T & { tableId: number })[] = [];
  for (const t of tabs) {
    if (t.kind !== "table" || t.tableId === undefined || seen.has(t.tableId)) continue;
    seen.add(t.tableId);
    all.push(t as T & { tableId: number });
  }
  return { tables: all.slice(0, MOST_OTHERS), rest: Math.max(0, all.length - MOST_OTHERS) };
}

/** What a table's check found, in words: "No problems", "2 errors, 1 warning". */
export function checkWords(errors: number, warnings: number): string {
  if (errors === 0 && warnings === 0) return "No problems";
  const n = (count: number, one: string) => `${count} ${one}${count === 1 ? "" : "s"}`;
  return [errors > 0 ? n(errors, "error") : "", warnings > 0 ? n(warnings, "warning") : ""].filter(Boolean).join(", ");
}

/** The row a change or a problem at `path` is about, and its field in that row, for the table to select (stores/app.ts
 *  `focusTable`); null when it names no row. `valid` is asked before the row is selected: false once the number can be another row's. */
export function goTo(path: readonly Step[], valid: () => boolean): TableFocus | null {
  if (path.length === 0) return null;
  const list = listOf([...path]);
  const row = path[list.length], field = path[list.length + 1];
  return typeof row === "number" ? { path: list, key: row, row, valid, ...(typeof field === "string" ? { field } : {}) } : null;
}
