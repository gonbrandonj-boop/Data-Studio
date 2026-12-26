import type { CellKind, ColumnView, GridView, Identity, RowView, Step } from "../../lib/api";
import { headerRoom } from "./layout.ts";
import type { Seen } from "./seen.ts";

export const PAGE = 300;
export const NUMBER_COL = 56;
/** The row-number column when the rows carry names (an item's name, an NPC's name...). */
export const NAMED_NUMBER_COL = 220;
/** Extra width for an id column whose cells show the name they point at. */
export const LABEL_EXTRA = 150;

export const DRILL: CellKind[] = ["list", "record", "struct"];

/** Where an edit of cell `c` of row `r` goes: the row's own step, never its place in a sorted or filtered view. */
export const cellPath = (path: Step[], isList: boolean, r: Pick<RowView, "step">, c: Pick<ColumnView, "step">): Step[] =>
  isList && c.step !== null ? [...path, r.step, c.step] : [...path, r.step];
const NUMBERS: CellKind[] = ["integer", "float", "numbers"];
/** Numbers stand at the right of their column, and its title over them; with a name beside them (`named`), at the left. */
export const atRight = (kind: CellKind, named: boolean): boolean => !named && NUMBERS.includes(kind);
export const TYPED: CellKind[] = ["integer", "float", "bool", "utf8", "codePage", "numbers"];

// Inside `data-tight` (the editor's two rows, which never wrap) the words beside the icons give way when the editor is
// narrow; screen readers keep them. The width is the editor's own (TableEditor's root is the `@container`), not the
// window's: beside a pane, or with the rail folded, the rows have what the editor has.
export const WORD = "in-data-tight:@max-[1199px]:sr-only";
export const TIGHT = "in-data-tight:@max-[1199px]:px-1.5";
/** The same, in a row with much to hold (`data-tight="full"`) already in the window the studio opens with. */
export const WORD_WIDE = `${WORD} in-data-[tight=full]:@max-[1399px]:sr-only`;
export const TIGHT_WIDE = `${TIGHT} in-data-[tight=full]:@max-[1399px]:px-1.5`;
/** In a map of the world's header (`data-tight="world"`), which holds the world's own buttons as well. */
export const WORLD_WORD = `${WORD} in-data-[tight=world]:max-[1679px]:sr-only`;
export const WORLD_TIGHT = `${TIGHT} in-data-[tight=world]:max-[1679px]:px-1.5`;

/** A modal dialog is up, or a dialog is loading. */
export const modalUp = () => !!document.querySelector('[aria-modal], [role="dialog"][aria-busy]');

export interface Editing {
  row: number;
  col: number;
  text: string;
  /** The cell's stored text: committing text equal to it changes nothing (`text` is the typed text after a refusal). */
  base: string;
  /** The cell's path, captured when the edit starts: a reload cannot retarget the commit. */
  path: Step[];
  /** The view's path and row count when the edit started: the commit is not applied if the count moved (rowsMoved). */
  rows?: { list: Step[]; count: number };
  /** What the page saw of the row when the edit started (seen.ts): Rust refuses the commit once another row may sit at
   *  its place, or the value is no longer the one typed over. */
  seen?: Seen;
  /** A typed key started the edit: it replaces the text. */
  replaceWith?: string;
}

/** A column where one line must name it: `Purchasing price (record4c)`. */
export const columnName = (c: ColumnView): string => (c.title && c.title !== c.key ? `${c.title} (${c.key})` : c.key);

export function columnWidth(c: ColumnView): number {
  const header = Math.max(c.key.length * 7, (c.title ?? c.key).length * 7 + headerRoom(c.note)) + 28;
  switch (c.kind) {
    case "bool":
      return 74;
    case "integer":
      return Math.max(84, header);
    case "float":
      return Math.max(96, header);
    case "utf8":
    case "codePage":
      return 220;
    case "numbers":
      return Math.max(150, (c.fixedLen ?? 6) * 26);
    default:
      return Math.max(92, header);
  }
}

export function identityText(identity: Identity | null): string | null {
  if (!identity) return null;
  switch (identity.by) {
    case "uniqueKey":
      return `Rows are identified by ${identity.field}, which must be unique; they are saved in ascending ${identity.field} order.`;
    case "firstMatchId":
      return `Rows are found by ${identity.field}, first match: a later duplicate is never found.`;
    case "lastMatchId":
      return `Rows are found by ${identity.field}, last match: an earlier duplicate is never found.`;
    case "position":
      return "Rows are numbered by position: new rows go at the end and only rows at the end can be removed.";
    case "idIsPosition":
      return `Row n must have ${identity.field} n + 1: the client looks only there. New rows go at the end.`;
    case "firstMatchText":
      return `Rows are found by ${identity.field} (text), first match: a later duplicate or an empty value is never found.`;
    case "together":
      return `Rows are found by ${identity.fields.join(", ")} together.`;
    case "locked":
      return "Rows are referred to by position from outside the file (portal request indices, label files): values can change, but rows are never added, removed or moved.";
    case "free":
      return "Any row can be added or removed.";
    case "shownOnly":
      return `Shown only: ${identity.why}.`;
  }
}

export function stepsEqual(a: Step[], b: Step[]): boolean {
  return a.length === b.length && a.every((s, i) => s === b[i]);
}
/** Whether `path` is inside `list`: a list in one of its rows, or deeper. */
export const isInside = (path: Step[], list: Step[]): boolean => path.length > list.length && stepsEqual(path.slice(0, list.length), list);
/** The row of `list` that `path` goes into, by its index, or undefined when it goes into none. */
export const rowInside = (path: Step[], list: Step[]): number | undefined => {
  const row = isInside(path, list) ? path[list.length] : undefined;
  return typeof row === "number" ? row : undefined;
};

/** The list that holds the value at `p` (drops the trailing field and row steps). */
export function listOf(p: Step[]): Step[] {
  let end = p.length;
  if (typeof p[end - 1] === "string" && end > 1) end--;
  if (typeof p[end - 1] === "number") end--;
  return p.slice(0, Math.max(end, 1));
}

/** Where Back goes from `path`: the list it is in, up to `home`, the list the editor opened on. `lists` are the table's
 *  own lists, which have tabs. Null: nowhere. */
export function backFrom(path: Step[], home: Step[], lists: string[]): Step[] | null {
  if (stepsEqual(path, home)) return null;
  if (path.length === 1 && lists.includes(path[0] as string)) return null;
  const up = listOf(path);
  const above = up.length < home.length && stepsEqual(path.slice(0, home.length), home);
  return path.length === 0 || above || stepsEqual(up, path) ? home : up;
}

/** The lists `path` names a row of by its number, topmost first. */
export const listsAbove = (path: Step[]): Step[][] => path.flatMap((s, i) => (typeof s === "number" ? [path.slice(0, i)] : []));

/** Where the editor goes after an undo or redo, or null: it stays. Rows added to or removed from a list above `path` put
 *  another row at the number `path` has: the topmost such list is shown instead. `before` and `after`: the row counts of
 *  `listsAbove(path)`, then of `path` itself; one that is missing or could not be read counts as changed. */
export function afterStep(path: Step[], before: (number | null)[], after: (number | null)[]): Step[] | null {
  const above = listsAbove(path);
  const moved = above.find((_, i) => after[i] == null || after[i] !== before[i]);
  return moved ?? (after[above.length] == null ? (above.at(-1) ?? null) : null);
}

/** The gap a panel keeps to the window's lower edge. */
const UNDER_A_PANEL = 12;

/** How tall a panel whose top is at `top` may be when it is drawn down to `edge`, so that its last line is above it. */
export const roomBelow = (top: number, edge: number): number => Math.max(0, Math.floor(edge - top - UNDER_A_PANEL));

/** How far down a panel is drawn: to the window's lower edge, or to that of a box around it that cuts what leaves it
 *  (the table's card does). */
function lowerEdge(panel: HTMLElement): number {
  let edge = window.innerHeight;
  for (let box = panel.parentElement; box; box = box.parentElement)
    if (getComputedStyle(box).overflowY !== "visible") edge = Math.min(edge, box.getBoundingClientRect().bottom);
  return edge;
}

/** Moves a panel that hangs from the right edge of its toolbar button back inside the toolbar: when the toolbar wraps,
 *  the button can be at the left, with less room beside it than the panel is wide. And no taller than there is room
 *  for under its top: in a low window the panel's own list scrolls, and its last buttons stay in reach. */
export function keepInside(panel: HTMLElement | null) {
  const bar = panel?.offsetParent?.parentElement;
  if (!panel || !bar) return;
  panel.style.translate = "";
  panel.style.translate = `${Math.max(0, bar.getBoundingClientRect().left + 8 - panel.getBoundingClientRect().left)}px`;
  panel.style.maxHeight = "";
  const room = roomBelow(panel.getBoundingClientRect().top, lowerEdge(panel));
  if (panel.getBoundingClientRect().height > room) panel.style.maxHeight = `${room}px`;
}

/** The key of a row of a table that has one; 0 when it has none. */
export const rowKey = (view: Pick<GridView, "columns">, row: RowView): number => Number(row.cells[view.columns.findIndex((c) => c.key === "key")]?.text) || 0;
