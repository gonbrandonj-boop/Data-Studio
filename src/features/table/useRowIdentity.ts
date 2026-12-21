// Remembers which document rows are selected, so the selection can follow them to their new positions after an edit.

import { api, type SortKey, type Step } from "../../lib/api";
import { remap, spansOf, type Bounds, type Selection } from "./selection";

type Followed = { sel: Selection; bounds: Bounds; spans: { top: number; rows: number }[]; rows: number[] };

export function useRowIdentity(a: { tableId: number; path: Step[]; filter: string; sort: SortKey[]; bounds: Bounds; names: () => string | undefined }) {
  const { tableId, path, filter, sort, bounds } = a;
  return {
    /** Null for no selection, "all" or "cols", or when the backend call fails: never blocks the edit. */
    async before(sel: Selection | null): Promise<Followed | null> {
      if (!sel || sel.mode === "all" || sel.mode === "cols") return null;
      const spans = spansOf(sel, bounds);
      try {
        return { sel, bounds, spans, rows: await api.tableRows(tableId, path, filter, sort, spans, undefined, a.names()) };
      } catch {
        return null;
      }
    },
    /** The selection on the same rows after the edit; null when they all left the view or the call failed. */
    async after(f: Followed): Promise<Selection | null> {
      try {
        return remap(f.sel, f.bounds, f.spans, await api.tablePositions(tableId, path, filter, sort, f.rows));
      } catch {
        return null;
      }
    },
  };
}
