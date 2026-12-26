// The row being dragged out of the record view's list, for the three places that show where it can be let go
// (RowDrop.tsx), and what a drop does: the Lineup page on the two rows as a pair or with the rows next to them
// (features/lineup), or the two rows' values beside each other, asked of the table's own compare
// (record/useRecordEditor.tsx), as its row menu's "Compare items…" opens it. A drop writes nothing itself.

import { useEffect } from "react";
import { create } from "zustand";
import { errorMessage, type IconCell, type Step } from "../../lib/api";
import { useApp } from "../../stores/app";
import { openLineup, showLineup } from "../lineup/ask.ts";
import type { Zone } from "./rowDragRules.ts";

/** One of the two rows: its place in the list (a document index), and what is shown of it. */
export interface DragRow { index: number; name: string; icon?: IconCell }
/** `open`: the row the record view shows. `row`: the one dragged. `zone`: the place under the pointer. `at`: where
 *  the pointer is, for what follows it. */
export interface RowDrag { tableId: number; open: DragRow; row: DragRow; zone: Zone | null; at: [number, number] }

export const useRowDrag = create<{ drag: RowDrag | null }>(() => ({ drag: null }));

/** How long an ask waits for its table (as table/modelAsk.ts). */
const WAIT_MS = 8000;
const useValuesAsked = create<{ tableId: number | null; rows: number[]; at: number }>(() => ({ tableId: null, rows: [], at: 0 }));

/** For the table's compare: runs `open` once with the rows of an ask of this table, the open row first. */
export function useValuesAsk(tableId: number, open: (rows: number[]) => void): void {
  const asked = useValuesAsked((s) => s.tableId === tableId);
  useEffect(() => {
    if (!asked) return;
    const { at, rows } = useValuesAsked.getState();
    useValuesAsked.setState({ tableId: null });
    if (Date.now() - at < WAIT_MS) open(rows);
    // `open` changes with every draw of the table: the ask is what the effect follows.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [asked, tableId]);
}

/** Asks the table's compare for the values of two rows of its list: the first is the one a value is given to. */
export const askValuesOf = (tableId: number, rows: [number, number]): void => useValuesAsked.setState({ tableId, rows, at: Date.now() });

/** What a row let go over `zone` does. `list`: the list both rows are of, `count` its rows. */
export function dropRow(drag: Pick<RowDrag, "tableId" | "open" | "row">, zone: Zone | null, list: Step[], count: number): void {
  const rows = [drag.open.index, drag.row.index];
  if (zone === "compare") return showLineup({ tableId: drag.tableId, list, slots: rows, chosen: 2, pair: true });
  if (zone === "lineup") return void openLineup(drag.tableId, list, rows, count).catch((e: unknown) => useApp.getState().toast("warn", errorMessage(e)));
  if (zone === "values") useValuesAsked.setState({ tableId: drag.tableId, rows, at: Date.now() });
}
