import { useRef } from "react";
import { api, type SortKey, type Step } from "../../lib/api";
import { spansOf, type Bounds, type Selection } from "./selection";
import type { Seen } from "./seen";

/**
 * The selected rows as document row indexes, resolved by the backend over spans: no pages are loaded. Positions are only
 * meaningful for the document and view they were picked in: refuse if either moved while resolving.
 */
export function useRowIndexes(a: { tableId: number; path: Step[]; filter: string; sort: SortKey[]; sel: Selection | null; count: number; bounds: Bounds; revision: number; tablesRevision: number; names: () => string | undefined }) {
  const { tableId, path, filter, sort, sel, count, bounds } = a;
  const viewKey = JSON.stringify([a.revision, a.tablesRevision, path, filter, sort]);
  const viewKeyRef = useRef(viewKey);
  viewKeyRef.current = viewKey;
  // `by`: the names the rows were found by (`GridView.names`), refused once they are others. `at`: the read of the
  // table they were chosen on, refused by Rust once other rows may be at their places; the act that follows sends the
  // same one, so nothing comes between the rows named here and the rows it changes.
  return async (by = a.names(), at?: Seen) => {
    if (!sel || count === 0) return [];
    const picked = viewKey;
    const rows = await api.tableRows(tableId, path, filter, sort, spansOf(sel, bounds), at, by);
    if (viewKeyRef.current !== picked) throw new Error("The table changed; select the rows again");
    return rows;
  };
}
