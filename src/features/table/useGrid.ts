import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorMessage, type GridView, type RowView, type SortKey, type Step } from "../../lib/api";
import { PAGE } from "./common";
import { namesShown, pageOutcome, shareRows } from "./pages";
import { readNames, tellNames } from "./ownNames";
import type { OwnNames } from "./ownShown";

/** The forms' names for columns and numbers, loaded with the first table; without them the table shows its own. */
let naming: Promise<(view: GridView, filter: string, own?: OwnNames) => GridView> | null = null;
const loadNames = () => (naming ??= import("../record/names").then((m) => m.nameView, () => (naming = null, (view: GridView) => view)));

const sameJson = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

/**
 * Paged, cached reads of one view of the document. `revision` marks the cached pages stale after edits (they stay on
 * screen; `load` refetches the ones the grid shows); `shared` is the app-wide table revision (another table's edit can
 * change this table's labels). `own`: an item table's archive, whose
 * own type names are shown. A new view (path, filter, sort) starts empty.
 */
export function useGrid(tableId: number, path: Step[], filter: string, sort: SortKey[], revision: number, shared: number, own?: number) {
  const [head, setHead] = useState<GridView | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [version, setVersion] = useState(0);
  const pages = useRef(new Map<number, RowView[]>());
  const stale = useRef(new Set<number>());
  const pending = useRef(new Map<number, string>()); // page -> the key it was requested under
  const named = useRef(new Map<number, string | undefined>()); // page -> the names its rows were found by
  const lastNames = useRef<string | undefined>(undefined);
  const pageReq = useRef(new Map<number, number>()); // page -> number of the request its rows came from
  const reqCount = useRef(0);
  const generation = useRef(0);
  const matched = useRef(-1); // the head's row count
  const labelled = useRef({ columns: new Set<number>(), names: false });
  const shown = useRef("");
  const latest = useRef("");
  const key = JSON.stringify([tableId, path, filter, sort, revision, shared]);
  const load = useCallback(
    async (page: number) => {
      if ((pages.current.has(page) && !stale.current.has(page)) || pending.current.get(page) === key) return;
      pending.current.set(page, key);
      const gen = generation.current;
      const req = ++reqCount.current;
      try {
        const [raw, name, names] = await Promise.all([api.tableView(tableId, path, page * PAGE, PAGE, filter, sort), loadNames(), own === undefined ? undefined : import("./ownTypes").then((m) => m.readOwn(own), () => undefined)]);
        const view = name(raw, filter, names);
        if (gen !== generation.current) return;
        const outcome = pageOutcome(pageReq.current.get(page), req, true, key === latest.current);
        // Asked before the rows were read again by other names: that newer answer stands.
        if (outcome === "drop" || (outcome === "stale" && lastNames.current !== undefined && raw.names !== lastNames.current)) return;
        if (raw.namesLate) void readNames(tableId);
        tellNames(tableId, raw.namesFailed);
        pageReq.current.set(page, req);
        named.current.set(page, raw.names);
        pages.current.set(page, shareRows(pages.current.get(page), view.rows, sameJson));
        for (const r of raw.rows) {
          if (r.name !== undefined) labelled.current.names = true;
          r.cells.forEach((c, i) => {
            if (c.label !== undefined && c.labelState !== undefined) labelled.current.columns.add(i);
          });
        }
        if (outcome === "stale") {
          stale.current.add(page); // fetched before a newer edit: shown, but fetched again
        } else {
          stale.current.delete(page);
          lastNames.current = raw.names;
          // Found by other names, so maybe other rows: read again, also off the screen (a block can reach over them).
          for (const p of pages.current.keys()) if (named.current.get(p) !== raw.names) (stale.current.add(p), void load(p));
          if (matched.current !== -1 && view.matched !== matched.current) {
            // The row count moved: the other stale pages are indexed against the old list.
            for (const p of [...stale.current]) (stale.current.delete(p), pages.current.delete(p));
          }
          matched.current = view.matched;
          // Keep the columns object when unchanged: memoised rows compare it by identity.
          setHead((h) => ({ ...view, columns: h && sameJson(h.columns, view.columns) ? h.columns : view.columns, search: h && sameJson(h.search, view.search) ? h.search : view.search }));
          setError(null);
        }
        setVersion((v) => v + 1);
      } catch (e) {
        if (gen !== generation.current || pageOutcome(pageReq.current.get(page), req, false, true) !== "error") return;
        setError(errorMessage(e));
      } finally {
        if (pending.current.get(page) === key) pending.current.delete(page);
      }
    },
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [key],
  );

  useEffect(() => {
    latest.current = key;
    // After an edit (same view, new revision) the cached pages stay on screen, marked stale, and the editor refetches
    // the ones it shows; a new view starts empty at page 0.
    const view = JSON.stringify([tableId, path, filter, sort]);
    const sameView = shown.current === view;
    shown.current = view;
    if (sameView) {
      stale.current = new Set(pages.current.keys());
      // Those found by names are read again also off the screen, so a block over them goes by the names as they are now.
      for (const p of pages.current.keys()) if (named.current.get(p) !== undefined) void load(p);
    } else {
      generation.current++;
      pages.current = new Map();
      stale.current = new Set();
      pending.current = new Map();
      pageReq.current = new Map();
      named.current = new Map();
      lastNames.current = undefined;
      matched.current = -1;
      labelled.current = { columns: new Set(), names: false };
    }
    setVersion((v) => v + 1);
    if (!sameView) void load(0);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [load]);

  const row = (i: number): RowView | undefined => pages.current.get(Math.floor(i / PAGE))?.[i % PAGE];
  /** Every cached row, for measuring column widths. */
  const loaded = (): RowView[] => [...pages.current.values()].flat();
  const names = () => namesShown([...pages.current.keys()].map((p) => named.current.get(p)), lastNames.current);
  return { head, error, row, load, version, labelled: labelled.current, loaded, names };
}
