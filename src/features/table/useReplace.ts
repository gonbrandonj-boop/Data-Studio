// "Find and replace" of a list (Ctrl+H): Batch edit, opened on a text column's find and replace, for the selected rows
// when more than one is selected, else for every row the list shows. What it changes is Batch edit's own preview and
// its one undo step (BatchDialog.tsx); the rules of where it starts are batchMany.ts.
import type { ColumnView, GridView, TableInfo } from "../../lib/api";
import { formatCount } from "../../lib/format";
import { replaceIn, replaceStart } from "./batchMany";
import { TYPED } from "./common";
import type { Selection } from "./selection";
import type { Seen } from "./seen";

/** How Batch edit is open: for the selected rows, for the enchant material names, or on a find and replace. */
export type BatchOpen = boolean | "materials" | { column: string; op: string; all: boolean };
type Rows = (names?: string, at?: Seen) => Promise<number[]>;

export function useReplace(a: {
  info: TableInfo;
  head: GridView | null;
  /** The list is a list of rows, shown as a grid of its own rows (not a staged look at another file). */
  usable: boolean;
  columns: ColumnView[];
  display: number[];
  sel: Selection | null;
  /** The rows the list shows, and how many of them are selected. */
  total: number;
  selected: number;
  filter: string;
  /** The selected rows, and every row shown. */
  rowIndexes: Rows & { shown: Rows };
  opened: BatchOpen;
  open: (how: BatchOpen) => void;
  toast: (kind: "ok" | "info" | "warn" | "error", text: string) => void;
}) {
  const { head, opened } = a;
  /** The columns a batch may change: never one that identifies the rows. */
  const columns = head ? a.columns.filter((c) => c.editable && (!head.protectedFields.includes(c.key) || head.oneNumber?.includes(c.key)) && TYPED.includes(c.kind)) : [];
  const open = () => {
    if (!head || !a.usable) return;
    if (!a.info.editable) return a.toast("info", `This table is read only${a.info.readOnlyReason ? `: ${a.info.readOnlyReason}` : ""}`);
    const active = a.sel ? a.columns[a.display[a.sel.active.col] ?? -1]?.key : undefined;
    const start = replaceStart(columns, active, head.search);
    if (!start) return a.toast("info", "This list has no text column to find and replace in");
    if (a.total === 0) return a.toast("info", "The list shows no rows to find and replace in");
    a.open({ ...start, all: replaceIn(a.selected, a.total) === "shown" });
  };
  const start = typeof opened === "object" ? opened : undefined;
  const count = start?.all ? a.total : a.selected;
  const rows = start?.all ? (a.filter.trim() ? "rows the filter finds" : "rows") : "selected rows";
  return {
    open,
    /** Batch edit's own rows and columns, and where it starts when it was opened as a find and replace. */
    dialog: { columns, count, rowIndexes: start?.all ? a.rowIndexes.shown : a.rowIndexes, start, title: start && `Find and replace in ${formatCount(count)} ${rows}` },
  };
}
