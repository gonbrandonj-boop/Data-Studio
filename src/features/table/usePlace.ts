// Where the user was in a table. A tab that is not shown is unmounted, and a list starts afresh when its path is opened
// again: each list's view (useViews), scroll position and active cell are kept here until the studio closes. Table ids
// are never used twice, so a table opened again starts fresh.
import { useEffect, useLayoutEffect, useRef, type RefObject } from "react";
import { api, type ColumnView, type GridView, type RowView, type SortKey, type Step } from "../../lib/api";
import { useApp, type TableFocus } from "../../stores/app";
import { stepsEqual } from "./common";
import { select, type Selection } from "./selection";
import type { ViewLayout } from "./views";

/** The list each table last showed. */
export const lastPath = new Map<number, Step[]>();
/** Each list's working view and the columns it had, by `listKey`. */
export const lastView = new Map<string, { work: ViewLayout; activeId: string; columns: ColumnView[] }>();
export const listKey = (tableId: number, pathId: string) => `${tableId}|${pathId}`;

/** The list and the selected row (its index in the document) of each table on the page, for Quick edit's pins. */
export const inFront = new Map<number, () => { list: Step[]; index: number | null }>();

/** The active cell is kept by its row's index in the document, so a row that sorts elsewhere meanwhile is still the one selected. */
type Spot = { top: number; left: number; count: number; index: number | null; col: number };
const spots = new Map<string, Spot>();

/** The table's lists open again without their selected cell: a record that is gone must not leave another one selected. */
export function forgetCells(tableId: number) {
  for (const [id, spot] of spots) if (id.startsWith(`${tableId}|`)) spots.set(id, { ...spot, index: null });
}

/** Shows the list Quick edit asked for, in an editor just opened or already there; a link's filter replaces the list's
 *  own once its view is applied. */
export function useAskedList(tableId: number, path: Step[], navigate: (path: Step[]) => void, viewsReady: boolean, focusView: (query: string) => void) {
  const asked = useApp((s) => s.askedList[tableId]);
  useEffect(() => {
    if (!asked) return;
    const there = stepsEqual(path, [asked.list]);
    if (!there) navigate([asked.list]);
    if (asked.query !== undefined) {
      if (!there || !viewsReady) return;
      focusView(asked.query);
    }
    useApp.setState((s) => {
      const { [tableId]: _, ...rest } = s.askedList;
      return { askedList: rest };
    });
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [asked, path, viewsReady]);
}

export function usePlace(a: {
  tableId: number;
  path: Step[];
  head: GridView | null;
  filter: string;
  sort: SortKey[];
  row: (i: number) => RowView | undefined;
  /** Find by name is about to show a row: the place it was opened over is not put back. */
  focus: TableFocus | null;
  scrollRef: RefObject<HTMLDivElement | null>;
  selRef: RefObject<Selection | null>;
  setSel: (s: Selection | null) => void;
  toast: (tone: "info", text: string) => void;
  /** The page shown instead of the grid: the selected row is its own then. */
  stage: { on: boolean; rowOf: (list: Step[]) => number | null; restore: (list: string, row: number) => void };
}) {
  const { tableId, path, head, scrollRef, selRef, setSel } = a;
  const id = listKey(tableId, JSON.stringify(path));
  const ready = head && stepsEqual(head.path, path);
  const latest = useRef(a);
  latest.current = a;
  const back = useRef<Spot | undefined>(undefined);

  const indexNow = (list: Step[]): number | null => {
    const { stage, row } = latest.current;
    const active = selRef.current?.active;
    return stage.on ? stage.rowOf(list) : active ? (row(active.row)?.index ?? null) : null;
  };

  useEffect(() => {
    lastPath.set(tableId, path);
  }, [tableId, path, false]);
  useEffect(() => {
    inFront.set(tableId, () => ({ list: latest.current.path, index: indexNow(latest.current.path) }));
    return () => void inFront.delete(tableId);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tableId, false]);

  useLayoutEffect(() => {
    if (!ready) return;
    back.current = a.focus ? undefined : spots.get(id);
    scrollRef.current?.scrollTo(back.current?.left ?? 0, back.current?.top ?? 0);
    return () => {
      // Another list or tab is about to be shown: the grid and the selection are still this list's.
      const el = scrollRef.current;
      const active = selRef.current?.active;
      spots.set(id, {
        top: el?.scrollTop ?? 0,
        left: el?.scrollLeft ?? 0,
        count: latest.current.head?.count ?? 0,
        index: indexNow(path),
        col: active?.col ?? 0,
      });
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id, ready]);

  // After useFocusRow's effects, which clear the selection for a new list. Rows added or removed meanwhile: no cell.
  useEffect(() => {
    const spot = back.current;
    back.current = undefined;
    if (!ready || !spot || spot.index === null || spot.count !== head?.count) return;
    if (a.stage.on) return a.stage.restore(String(path[0]), spot.index);
    let live = true;
    api.tablePositions(tableId, path, a.filter, a.sort, [spot.index]).then(
      ([p]) => {
        // A position under another filter or sort is another row.
        const same = latest.current.filter === a.filter && latest.current.sort === a.sort;
        if (!live || !same) return;
        // Same rows, same filter: an edit made meanwhile (in its levels, say) took the row out of this filter or tab.
        if (p == null) latest.current.toast("info", `Row ${spot.index} is no longer shown: the filter hides it`);
        else if (!selRef.current) setSel(select({ row: p, col: spot.col }));
      },
      () => undefined, // the place is a convenience: the list itself reports a table that cannot be read
    );
    return () => {
      live = false;
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [id, ready]);
}
