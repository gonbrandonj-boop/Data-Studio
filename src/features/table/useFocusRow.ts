// Find by name and "open this tile in the grid": the effects that filter the grid to a row, select it by position and
// clear the selection when the view changes (moved from TableEditor, same order).
import { useEffect, useRef, useState } from "react";
import type { GridView, RowView, Step, SortKey } from "../../lib/api";
import { inUse, useApp, type TableFocus } from "../../stores/app";
import { stepsEqual, type Editing } from "./common";
import { fieldColumn, placeIn, waitingRow, type PositionView } from "./findValid";
import { shouldClearOnDisplay } from "./layout";
import { select, type Selection } from "./selection";
import { useNoteRow } from "./useNoteRow";

export function useFocusRow(a: {
  tableId: number;
  /** The row still to be shown. */
  focus: TableFocus | null;
  setFocus: (f: TableFocus | null) => void;
  head: GridView | null;
  /** The row at a position of the view shown, once read. */
  row: (position: number) => RowView | undefined;
  path: Step[];
  navigate: (path: Step[]) => void;
  toast: (tone: "info", text: string) => void;
  isList: boolean;
  viewsReady: boolean;
  focusView: (query: string) => void;
  /** The columns shown, as places in the head's columns, in the order shown. */
  display: number[];
  displayKey: string;
  /** The filter box; `filter` follows it after a pause. */
  text: string;
  filter: string;
  sort: SortKey[];
  revision: number;
  /** The selection, for Go back: the row in front is where it returns to (useNoteRow). */
  sel: Selection | null;
  setSel: (s: Selection | null) => void;
  setEditing: (e: Editing | null) => void;
  scrollToRow: (row: number, align?: "center") => void;
  focusGrid: () => void;
}) {
  const { tableId, focus, setFocus, head, row, path, navigate, toast, isList, viewsReady, focusView, display, displayKey, text, filter, sort, revision, sel, setSel, setEditing, scrollToRow, focusGrid } = a;
  const asked = useApp((s) => s.tableFocus[tableId]);
  useNoteRow({ tableId, isList, sel, head, path, row });
  const view: PositionView = { path, text, filter, sort, revision, count: head?.count ?? 0 };
  const [waiting, setWaiting] = useState<{ row: number; of: PositionView; valid?: () => boolean; asked?: boolean; index?: number; field?: string } | null>(null);
  const notNow = () => toast("info", "The row you chose was not shown: finish what you are editing, then choose it again");

  // Find by name: the row's key in the identity field filters the grid to it, and it is selected among the rows left (two can have one key);
  // a list without a key field has no filter for one row, so its position is selected and scrolled to instead.
  useEffect(() => {
    if (!focus) return;
    if (!stepsEqual(path, focus.path)) return setFocus(null); // the user went on to another list: no jump when they come back
    if (!head || !stepsEqual(head.path, focus.path) || (isList && !viewsReady)) return; // the list's own view comes first
    setFocus(null);
    if (focus.valid?.() === false) return;
    if (inUse()) return notNow();
    const id = head.identity;
    if (!focus.whole && id && "field" in id && head.columns.some((c) => c.key.toLowerCase() === id.field.toLowerCase())) {
      const query = `${id.field}=${focus.key}`;
      focusView(query);
      setWaiting({ row: 0, index: focus.row, field: focus.field, asked: true, of: { ...view, text: query, filter: query, sort: [] } });
    } else {
      focusView("");
      if (focus.row < head.count) setWaiting({ row: focus.row, field: focus.field, valid: focus.valid, asked: true, of: { ...view, text: "", filter: "", sort: [] } }); // selected after the commit that applies the cleared layout (see below)
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [focus, head, path, viewsReady]);
  // Takes the row asked for: when the editor opens, or at once in the table already in front.
  useEffect(() => {
    if (!asked) return;
    setFocus(asked);
    if (!stepsEqual(path, asked.path)) navigate(asked.path);
    useApp.getState().focusTable(tableId, null);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [asked, tableId]);

  // A new view starts unselected; so does a changed set or order of columns of the same view (not the first head).
  useEffect(() => (setSel(null), setEditing(null)), [path, filter, sort]);
  // Must stay after the clear effect above: in the same commit it runs last, so the position survives.
  useEffect(() => {
    const next = waiting && waitingRow(waiting, view, head?.matched ?? 0);
    if (!waiting || next === "wait") return;
    const at = next === "drop" || waiting.index === undefined ? waiting.row : placeIn(row, waiting.index, head?.matched ?? 0);
    if (at === null) return; // the filter's rows are still read
    setWaiting(null);
    if (next === "drop" || waiting.valid?.() === false) return;
    if (inUse()) return notNow(); // an editor opened while the rows loaded
    if (at >= 0) {
      setSel(select({ row: at, col: fieldColumn(head?.columns ?? [], display, waiting.field) }));
      scrollToRow(at, "center");
    }
    if (waiting.asked) focusGrid(); // the keyboard goes where the user was sent
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [waiting, head, path, text, filter, sort, revision]);
  const shown = useRef({ key: null as string | null, path: "" });
  useEffect(() => {
    const next = { key: head ? displayKey : null, path: JSON.stringify(path) };
    if (shouldClearOnDisplay(shown.current, next)) (setSel(null), setEditing(null));
    shown.current = next;
  }, [head, displayKey, path]);

  return { /** Selects the row at a position of the view shown; `asked`: the grid takes the keyboard too (the user was sent there). */ showRow: (row: number, asked?: boolean) => setWaiting({ row, of: view, asked }) };
}
