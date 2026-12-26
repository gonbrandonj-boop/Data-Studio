// Cell editing: start (Enter, F2, double-click, a typed key), commit and move, bool toggle, and Delete on a block.

import { useRef, type Dispatch, type RefObject, type SetStateAction } from "react";
import { api, type ColumnView, type RowView, type SortKey, type Step, type TableInfo, type TableState } from "../../lib/api";
import { useNpcAsk } from "./npcAsk";
import { impactAnswer, isImpact } from "../uses/ofRow";
import { afterRefusal, notApplied, rowsMoved } from "./autoSave";
import { afterRun, reopening } from "./pending";
import { DRILL, modalUp, stepsEqual, type Editing } from "./common";
import { eraseColumns, eraseProblem } from "./record";
import { blockOf, oneBlockProblem, move, select, type Bounds, type Selection } from "./selection";
import { VALUE_NOW_OTHER, againText, mustSee, seenAgain, seenAt, seenOfRow, staleText, staleWrite, type Seen } from "./seen";
import type { Run } from "./useChange";
import { useApp } from "../../stores/app";

interface CellEditArgs {
  info: TableInfo;
  path: Step[];
  filter: string;
  sortKeys: SortKey[];
  sel: Selection | null;
  setSel: Dispatch<SetStateAction<Selection | null>>;
  bounds: Bounds;
  /** The list's row count (unfiltered), as the grid shows it; one record: how many fields it has. */
  rows: number | undefined;
  columns: ColumnView[];
  /** The fields that identify the list's rows (the view's `protectedFields`): an erase keeps them. Null until this path's list is loaded: an erase refuses. */
  protectedFields: string[] | null;
  /** Schema index of each displayed column: selection and editing columns are positions in it. */
  display: number[];
  row: (i: number) => RowView | undefined;
  /** The names the rows shown were found by. */
  names: () => string | undefined;
  /** The read of the table the rows shown are of (`useGrid`). */
  seen: () => Seen | undefined;
  cellPath: (r: RowView, c: ColumnView) => Step[];
  navigate: (path: Step[]) => void;
  setEditing: Dispatch<SetStateAction<Editing | null>>;
  scrollRef: RefObject<HTMLDivElement | null>;
  /** The tile view is shown: no cell editor can open. */
  tiles: boolean;
  scrollTo: (row: number, col: number) => void;
  run: Run;
  toast: (kind: "ok" | "warn" | "error", text: string, sticky?: boolean) => void;
  announce: (text: string) => void;
}

/** The lists an undo or redo left because rows above them moved, as the path arrays the editor held: an editor opened there
 *  writes nothing any more. A list opened again has a new array (TableEditor's `navigate`). */
export const leftLists = new WeakSet<Step[]>();

/**
 * The write of a typed commit (the grid's and the record panel's; `run` it with the queue flag). Rows added or removed
 * since the editor opened (it may have waited behind that change) put another row at its index: the commit is not
 * applied, and run toasts the typed text (rowsMoved) in a toast that stays. `seen`: the list's row count read just
 * before writing, or -1 once Rust refused the write as out of date. `write`: what is written instead of `text` at
 * `e.path` (the id-reference picker's pair, a form's draft), with what the page saw.
 *
 * The count is only the first look: as many rows can be there again with another one at that place. What decides is
 * `e.seen`, what the page saw when the editor opened (seen.ts), which Rust checks under the lock it writes under: a place
 * that may hold another row, or a value changed meanwhile, is refused with nothing changed, and the typed text stays
 * in a toast. An editor that noted no read of its row (`e.seen` absent) goes by the table as it is just before the
 * write: no better than the count, and said here so that such a caller is seen.
 *
 * `seen` also hears why Rust refused (`stale`). Answering true to "value" (the row is the same, only its value is
 * another one now) says the caller brings its editor back with the typed text: the message then leaves the text out.
 */
export const typedSet = (tableId: number, e: Pick<Editing, "path" | "rows" | "seen">, text: string, seen?: (count: number, stale?: "rows" | "value") => boolean | void, write?: (at: Seen) => Promise<TableState>) => async () => {
  if (e.rows) {
    const now = leftLists.has(e.rows.list) ? -1 : (await api.tableView(tableId, e.rows.list, 0, 1, "", [])).count;
    seen?.(now);
    const moved = rowsMoved(e.rows.count, now, text);
    if (moved !== null) throw Object.assign(new Error(moved), { sticky: true });
  }
  const at = e.seen ?? seenAt((await api.tableInfo(tableId)).state);
  try {
    return await (write ? write(at) : api.tableSet(tableId, e.path, text, at));
  } catch (refused) {
    // The text would make the row another record, and something names the one it is, or may: asked first. A yes
    // writes it with the answer; anything else changes nothing, and the caller's editor comes back with the text.
    if (!write && isImpact(refused)) {
      const answer = await impactAnswer(tableId, { op: "set", path: e.path, text }, 1);
      if (answer === null) throw Object.assign(new Error("The number was not changed."), { saidByCaller: true });
      return await api.tableSet(tableId, e.path, text, at, answer);
    }
    const why = staleWrite(refused);
    if (!why) throw refused;
    // No editor comes back at that place, unless the caller answers true: it brings its own back with the text
    // (`valueAgain`), which then keeps it, or puts it in a toast that stays.
    const back = seen?.(-1, why) === true;
    // The list is read again, so what is on screen is what is there now; the typed text stays in the message.
    void api.tableInfo(tableId).then((now) => useApp.getState().setTableState(tableId, now.state), () => undefined);
    throw back ? Object.assign(new Error(VALUE_NOW_OTHER), { saidByCaller: true }) : Object.assign(new Error(staleText(why, text)), { sticky: true });
  }
};

/** A text field has focus (another editor, the filter box, a dialog's input) or a modal dialog is up, whose Escape would drop
 *  the text of an editor under it: a refused commit's editor must not come back there. */
export const fieldInUse = () => !!document.activeElement?.matches("input, textarea") || modalUp();

export function useCellEdit(a: CellEditArgs) {
  const { info, columns, display, row, run, toast, announce } = a;
  const latest = useRef(a); // a refused commit reopens in the list shown when it returns
  latest.current = a;
  const focusGrid = () => a.scrollRef.current?.focus({ preventScroll: true });
  const readOnly = (c: ColumnView) =>
    toast("warn", info.editable ? `${c.key} cannot be edited here` : (info.readOnlyReason ?? "This file is read-only"));

  // A warn means a blur dropped invalid text or the cell is gone; focus stays where the user put it.
  const cancelEdit = (e: Editing, warn?: string, typed?: boolean) => {
    a.setEditing((now) => (now === e ? null : now));
    if (warn) toast("warn", warn, typed);
    else if (warn === undefined) focusGrid();
  };

  /** After Rust refused `text` because the value at `e` was changed elsewhere: the editor comes back on that cell with
   *  the text, over the value as it is now, so one Enter applies it. The row is read again first (`seenAgain`); when
   *  it cannot be known to be the same, or the cell is not there to edit, the text stays in a toast instead. */
  const valueAgain = async (e: Editing, text: string, closing: boolean) => {
    const place = e.path[e.path.length - 2];
    const read = typeof place === "number" ? await api.tableView(info.tableId, e.path.slice(0, -2), place, 1, "", []).catch(() => null) : null;
    const fresh = read && seenAgain(e.seen, e.path, read);
    const l = latest.current;
    const r = l.row(e.row);
    const c = l.columns[l.display[e.col] ?? -1];
    const shown = l.scrollRef.current !== null && !l.tiles && !!r && !!c && stepsEqual(l.cellPath(r, c), e.path);
    // Nothing was said yet (`saidByCaller`): one message, with the text when no editor holds it.
    if (!fresh || afterRefusal(shown, fieldInUse(), closing) === "toast") return toast("error", staleText("value", text), true);
    reopening.set(info.tableId, text);
    a.setSel(select({ row: e.row, col: e.col }));
    a.setEditing({ ...e, text, base: fresh.text, seen: fresh.seen, replaceWith: undefined });
    toast("warn", againText(fresh.text));
    announce(againText(fresh.text));
  };

  /** Saves the text, moves the active cell by dRow/dCol and hands focus back to the grid. */
  const commit = async (e: Editing, text: string, dRow: number, dCol: number, blur = false) => {
    a.setEditing(null);
    if (!blur) {
      const next = move(select({ row: e.row, col: e.col }), dRow, dCol, a.bounds, false);
      a.setSel(next);
      a.scrollTo(next.active.row, next.active.col);
      focusGrid();
    }
    if (e.base === text) return;
    const rows = e.rows;
    let now = rows?.count ?? 0;
    let valueChanged = false; // Rust refused: the row is the same, its value is another one than the one typed over
    const set = typedSet(info.tableId, e, text, (n, stale) => ((now = n), (valueChanged = stale === "value")));
    const done = await afterRun(info.tableId, run(set, undefined, undefined, true));
    if (done.kept) return announce(`${columns[display[e.col] ?? -1]?.key ?? "Cell"} changed`);
    if (valueChanged) return valueAgain(e, text, done.closing);
    // Refused (run has toasted and announced why): the editor comes back on the same cell with what was typed, unless
    // another editor or field is in use, or the grid is gone (another tab, the tiles): then a toast that stays keeps the
    // text. Never after rows moved: its row index is another record now, and rowsMoved's toast has the text.
    if (rows && now !== rows.count) return;
    if (useNpcAsk.getState().ask?.tableId === info.tableId) return; // the question has the number that was typed
    const l = latest.current;
    const r = l.row(e.row);
    const c = l.columns[l.display[e.col] ?? -1];
    const open = l.scrollRef.current !== null && !l.tiles;
    const shown = open && !!r && !!c && stepsEqual(l.cellPath(r, c), e.path);
    if (afterRefusal(shown, fieldInUse(), done.closing) === "toast") return toast("error", notApplied(text), true);
    // Marked at once: a close before the editor is on screen would drop the text (useSave unmarks it).
    reopening.set(info.tableId, text);
    a.setSel(select({ row: e.row, col: e.col }));
    // On the row as it is read now (`shown`: the same cell); its value is still the one this editor opened on, or Rust
    // would have refused as out of date, and no editor came back.
    a.setEditing({ ...e, text, seen: seenOfRow(r!, e.base) ?? e.seen, replaceWith: undefined });
  };

  const startEdit = (position: number, col: number, replaceWith?: string) => {
    const r = row(position);
    const c = columns[display[col] ?? -1];
    const cell = r?.cells[display[col] ?? -1];
    if (!r || !c || !cell) return;
    if (DRILL.includes(cell.kind)) {
      if (replaceWith === undefined) a.navigate(a.cellPath(r, c));
      return;
    }
    if (cell.kind === "bool") {
      if (replaceWith !== undefined) return;
      if (!cell.editable || !info.editable) return readOnly(c);
      const flip = cell.text.startsWith("true") ? "false" : "true";
      void run(typedSet(info.tableId, { path: a.cellPath(r, c), seen: seenOfRow(r, cell.text) }, flip)).then((ok) => ok && announce(`${c.key} changed`));
      return;
    }
    if (!cell.editable || !info.editable) return readOnly(c);
    const rows = a.rows === undefined ? undefined : { list: a.path, count: a.rows };
    a.setEditing({ row: position, col, text: cell.text, base: cell.text, path: a.cellPath(r, c), rows, seen: seenOfRow(r, cell.text), replaceWith });
  };

  /** Space: flips a bool cell; anywhere else it does nothing. */
  const toggle = (position: number, col: number) => {
    if (row(position)?.cells[display[col] ?? -1]?.kind === "bool") startEdit(position, col);
  };

  /** Delete / Backspace: clears the selected block to the defaults, one undo step; Rust keeps the key fields. */
  /** `names`, `at`: those of the rows as the act began, when that was before now (a cut copies first). */
  const clear = (names = a.names(), at = a.seen()) => {
    const problem = oneBlockProblem(a.sel, "clear");
    if (!a.sel || problem) return toast("warn", problem ?? "Select a block first");
    if (!info.editable) return toast("warn", info.readOnlyReason ?? "This file is read-only");
    const block = blockOf(a.sel, a.bounds);
    void run(async () => {
      const r = await api.tableClear(info.tableId, a.path, a.filter, a.sortKeys, block, display, mustSee(at), names);
      toast(
        r.cleared ? "ok" : "warn",
        `Cleared ${r.cleared} cell${r.cleared === 1 ? "" : "s"}${r.skipped ? `; ${r.skipped} skipped: key, read-only, list or fixed-length` : ""}`,
      );
      return r.state;
    });
  };

  /** Shift+Delete: clears every displayed column but the key fields on the selected whole rows, one undo step. */
  const erase = () => {
    const problem = oneBlockProblem(a.sel, "clear");
    if (!a.sel || problem) return toast("warn", problem ?? "Select a block first");
    if (!info.editable) return toast("warn", info.readOnlyReason ?? "This file is read-only");
    if (a.sel.mode !== "rows") return toast("warn", "Select whole rows (Shift+Space) to erase them");
    const bad = eraseProblem(columns, a.protectedFields);
    if (bad) return toast("warn", bad);
    const keep = eraseColumns(display, columns, a.protectedFields);
    if (keep.length === 0) return toast("warn", "Nothing to erase: only the key is shown");
    const { top, rows } = blockOf(a.sel, a.bounds);
    const names = a.names(), at = a.seen();
    void run(async () => {
      const r = await api.tableClear(info.tableId, a.path, a.filter, a.sortKeys, { top, left: 0, rows, cols: keep.length }, keep, mustSee(at), names);
      toast(r.cleared ? "ok" : "warn", `Erased ${r.cleared} cell${r.cleared === 1 ? "" : "s"} in ${rows} row${rows === 1 ? "" : "s"}${r.skipped ? `; ${r.skipped} skipped: read-only, list or fixed-length` : ""}`);
      return r.state;
    });
  };

  return { commit, cancelEdit, startEdit, toggle, clear, erase };
}
