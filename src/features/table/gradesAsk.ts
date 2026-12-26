// The item table's Grades tool, asked for from outside the table (the Records list's "Drop grades"). The bar that has
// the Grades button takes the ask and opens the tool as a press on the button would; where the table cannot be
// edited, it says so. An ask that nothing took within a few seconds is dropped: it never opens a window later,
// behind the user's back.

import { useEffect } from "react";
import { create } from "zustand";
import { useApp } from "../../stores/app";

/** How long an ask waits for its table to come on screen. */
const WAIT_MS = 8000;

const useGradesAsked = create<{ tableId: number | null; at: number }>(() => ({ tableId: null, at: 0 }));

/** Asks the table to open its Grades tool, once its item list is on screen. */
export function askGrades(tableId: number): void {
  useGradesAsked.setState({ tableId, at: Date.now() });
}

/** For the item list's bar: runs `open` once for an ask of this table. `open` is null where the table is read only. */
export function useGradesAsk(tableId: number, open: (() => void) | null): void {
  const asked = useGradesAsked((s) => s.tableId === tableId);
  useEffect(() => {
    if (!asked) return;
    const fresh = Date.now() - useGradesAsked.getState().at < WAIT_MS;
    useGradesAsked.setState({ tableId: null });
    if (!fresh) return;
    if (open) return open();
    const s = useApp.getState();
    const why = s.tables[tableId]?.readOnlyReason;
    s.toast("info", `Drop grades are not set here: this item table is read only${why ? ` (${why})` : ""}`);
    // `open` changes with every draw of the table: the ask is what the effect follows.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [asked, tableId]);
}
