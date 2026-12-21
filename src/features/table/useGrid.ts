import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorMessage, type GridView, type RowView, type SortKey, type Step } from "../../lib/api";
import { PAGE } from "./common";
import { namesShown, pageOutcome, refetchPlan, sameRow, shareRows } from "./pages";
import { readNames, tellNames } from "./ownNames";
import type { OwnNames } from "./ownShown";
import { oldestRead, seenAt, stampRows, type Seen } from "./seen";

/** The forms' names for columns and numbers, loaded with the first table; without them the table shows its own. */
let naming: Promise<(view: GridView, filter: string, own?: OwnNames) => GridView> | null = null;
const loadNames = () => (naming ??= import("../record/names").then((m) => m.nameView, () => (naming = null, (view: GridView) => view)));

const sameJson = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

/**
 * Paged, cached reads of one view of the document. `revision` marks the cached pages stale after edits (they stay on
 * screen; the ones the grid shows are fetched again, the others dropped); `shared` is the app-wide table revision (another table's edit can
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
  const reads = useRef(new Map<number, Seen>()); // page -> the read of the table its rows are of
  const pageReq = useRef(new Map<number, number>()); // page -> number of the request its rows came from
  const reqCount = useRef(0);
  const generation = useRef(0);
  const matched = useRef(-1); // the head's row count
  const labelled = useRef({ columns: new Set<number>(), names: false });
  const shown = useRef("");
  const latest = useRef("");
  // The pages the grid asked for in its last pass (it asks for every page it shows in one synchronous loop).
  const inView = useRef(new Set<number>());
  const passOpen = useRef(false);
  const drop = (p: number) => (pages.current.delete(p), stale.current.delete(p), named.current.delete(p), reads.current.delete(p)); // its request number stays: an older answer still loses
  const key = JSON.stringify([tableId, path, filter, sort, revision, shared]);
  const load = useCallback(
    async (page: number) => {
      if (!passOpen.current) {
        passOpen.current = true;
        inView.current = new Set();
        queueMicrotask(() => void (passOpen.current = false));
      }
      inView.current.add(page);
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
        const shown = shareRows(pages.current.get(page), view.rows, sameRow);
        pages.current.set(page, shown);
        // Each row says which read of the table it is of, also one kept from the read before: an edit of it names that.
        stampRows(shown, raw);
        reads.current.set(page, seenAt(raw));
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
          // Found by other names, so maybe other rows: those shown are read again, the others dropped (a block can reach
          // over them, and must not go by the old names).
          const other = refetchPlan([...pages.current.keys()].filter((p) => named.current.get(p) !== raw.names), inView.current);
          other.drop.forEach(drop);
          for (const p of other.refetch) (stale.current.add(p), void load(p));
          if (matched.current !== -1 && view.matched !== matched.current) {
            // The row count moved: the other stale pages are indexed against the old list.
            for (const p of [...stale.current]) (stale.current.delete(p), pages.current.delete(p), reads.current.delete(p));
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
      // The pages shown stay on screen, marked stale, and are read again; the others are dropped, so nothing is fetched
      // off the screen and a block over them goes by the rows and names as they are now.
      const plan = refetchPlan(pages.current.keys(), inView.current);
      plan.drop.forEach(drop);
      stale.current = new Set(plan.refetch);
      for (const p of plan.refetch) void load(p);
    } else {
      generation.current++;
      pages.current = new Map();
      stale.current = new Set();
      pending.current = new Map();
      pageReq.current = new Map();
      named.current = new Map();
      lastNames.current = undefined;
      reads.current = new Map();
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
  /** The read of the table the rows on screen are of: sent with an act that names rows by their places, which Rust
   *  refuses once other rows may be there (`seen.ts`). The oldest of the pages held: after a change the pages shown
   *  are read again one by one, and a block can reach over one that is not yet. */
  const seen = () => oldestRead(reads.current.values());
  return { head, error, row, load, version, labelled: labelled.current, loaded, names, seen };
}
