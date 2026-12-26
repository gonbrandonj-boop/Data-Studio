// A row's model in its editor, asked for from outside the table (the rail's Assets), and the selected rows side by
// side (the rail's Lineup). The table in front opens what its active row draws, as F6 and the row's menu do, and says
// the same things where it cannot. An ask that nothing took within a few seconds is dropped: it never opens anything
// later, behind the user's back.

import { useEffect } from "react";
import { create } from "zustand";

/** How long an ask waits for its table to be on screen. */
const WAIT_MS = 8000;

type What = "model" | "lineup" | "pair" | "values";
const useModelAsked = create<{ tableId: number | null; at: number; what: What }>(() => ({ tableId: null, at: 0, what: "model" }));

/** Asks the table to open the model of its active row. */
export function askModel(tableId: number): void {
  useModelAsked.setState({ tableId, at: Date.now(), what: "model" });
}

/** Asks the table to stand its selected rows side by side (features/lineup). */
export function askLineup(tableId: number): void {
  useModelAsked.setState({ tableId, at: Date.now(), what: "lineup" });
}

/** Asks the table to stand its active row beside another as "Compare models" (features/lineup/PairPage). */
export function askPair(tableId: number): void {
  useModelAsked.setState({ tableId, at: Date.now(), what: "pair" });
}

/** Asks the table to stand its active row beside another as "Compare values" (features/record/ValuesPage). */
export function askValues(tableId: number): void {
  useModelAsked.setState({ tableId, at: Date.now(), what: "values" });
}

function useAsk(what: What, tableId: number, open: () => void): void {
  const asked = useModelAsked((s) => s.tableId === tableId && s.what === what);
  useEffect(() => {
    if (!asked) return;
    const fresh = Date.now() - useModelAsked.getState().at < WAIT_MS;
    useModelAsked.setState({ tableId: null });
    if (fresh) open();
    // `open` changes with every draw of the table: the ask is what the effect follows.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [asked, tableId]);
}

/** For the table's own way to a row's model (usePick `openModel`): runs it once for an ask of this table. */
export const useModelAsk = (tableId: number, open: () => void): void => useAsk("model", tableId, open);
/** For the table's way to the Lineup of its selected rows (usePick). */
export const useLineupAsk = (tableId: number, open: () => void): void => useAsk("lineup", tableId, open);
/** For the table's way to "Compare models" of its active row (usePick). */
export const usePairAsk = (tableId: number, open: () => void): void => useAsk("pair", tableId, open);
/** For the table's way to "Compare values" of its active row (usePick). */
export const useValuesRowAsk = (tableId: number, open: () => void): void => useAsk("values", tableId, open);
