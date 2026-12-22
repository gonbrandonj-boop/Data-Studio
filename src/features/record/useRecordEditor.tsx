// Opens the record editor on a row of the grid or the tiles: a double click, or the menu's "Open editor". Also the menu's
// "Compare items…" (any other list's "Compare monsters…", "Compare rows…"), the selected rows beside each other, and
// "Add to category…".

import { lazy, Suspense, useEffect, useState, type ReactNode } from "react";
import { api, errorMessage, type GridView, type RowView, type SortKey, type Step, type TableInfo } from "../../lib/api";
import { isInside, rowInside, rowKey, stepsEqual } from "../table/common";
import { namesChanged } from "../table/ownNames";
import type { Run } from "../table/useChange";
import { kindOf, type Kind } from "./compareKinds.ts";

const RecordEditor = lazy(() => import("./RecordEditor"));
const CompareItems = lazy(() => import("./CompareItems"));
const AddToCategory = lazy(() => import("../table/AddToCategory"));
/** While the editor's chunk loads: a dialog, so the grid's keys and auto-save wait. */
const LOADING = <div role="dialog" aria-busy="true" aria-label="Loading the editor" />;

export function useRecordEditor(a: {
  info: TableInfo;
  head: GridView | null;
  path: Step[];
  filter: string;
  sort: SortKey[];
  models: boolean;
  /** The window on a row's drops in the old server's database, or null (usePick). */
  drops: ((index: number) => void) | null;
  /** Schema index of each displayed column. */
  display: number[];
  row: (position: number) => RowView | undefined;
  /** The selected rows' document indexes. */
  rowIndexes: () => Promise<number[]>;
  run: Run;
  onShow: (position: number) => void;
  navigate: (path: Step[]) => void;
  focusGrid: () => void;
  toast: (tone: "ok" | "info" | "warn" | "error", text: string, sticky?: boolean) => void;
  announce: (text: string) => void;
}): { open: ((position: number, col?: number) => void) | null; openAt: ((index: number) => void) | null; compare: (category?: boolean) => void; layer: ReactNode } {
  const [at, setAt] = useState<{ list: Step[]; index: number; column: string | undefined; scrollTop?: number } | null>(null);
  // A list inside the record opened in the table ("Open in the table"): Back to the record's list opens the editor again.
  const [back, setBack] = useState<{ list: Step[]; index: number; scrollTop?: number } | null>(null);
  useEffect(() => {
    if (!back) return;
    if (stepsEqual(a.path, back.list)) return void (setBack(null), setAt({ ...back, column: undefined }));
    // Gone somewhere else than into that record: Back no longer comes from the editor.
    if (!isInside(a.path, back.list)) setBack(null);
  }, [a.path, back]);
  const into = (next: Step[], scrollTop?: number) => {
    // The row the editor shows now (Prev and Next move it): the step after the list in the path opened.
    const row = at ? rowInside(next, at.list) : undefined;
    setBack(at && row !== undefined ? { list: at.list, index: row, scrollTop } : null);
    a.navigate(next);
  };
  // A plain list of values has no records.
  const records = a.head?.kind === "tables" || a.head?.kind === "structs";
  const open = (position: number, col?: number) => {
    const r = a.row(position);
    if (r) setAt({ list: a.path, index: r.index, column: col === undefined ? undefined : a.head?.columns[a.display[col] ?? -1]?.key });
  };
  const [comparing, setComparing] = useState<{ list: Step[]; keys: number[]; category: boolean; kind: Kind } | null>(null);
  /** The selected items, by their keys: their places change with an edit. A row without a key is left out. Any other
   *  list's rows by their places (compareKinds.ts). `category`: to put the items in one. */
  const compare = (category = false) => {
    const list = a.path; // the answer may come after a move to another list
    const kind = kindOf(a.head?.typeName ?? "");
    void a.rowIndexes()
      .then((rows) => (kind.by === "index" ? rows : Promise.all(rows.map((index) => api.tableView(a.info.tableId, list, index, 1, "", []))).then((views) => views.flatMap((v) => v.rows.map((r) => rowKey(v, r))).filter(Boolean))))
      .then((keys) => setComparing({ list, category, kind, keys: [...new Set(keys)] }))
      .catch((e: unknown) => (namesChanged(e), a.toast("warn", errorMessage(e))));
  };
  const layer = at ? (
    <Suspense fallback={LOADING}>
      <RecordEditor
        info={a.info} list={at.list} filter={a.filter} sort={a.sort} index={at.index} column={at.column} scrollTop={at.scrollTop} models={a.models} drops={a.drops} run={a.run} onShow={a.onShow}
        onClose={() => (setAt(null), a.focusGrid())} navigate={into} toast={a.toast} announce={a.announce}
      />
    </Suspense>
  ) : comparing && (
    <Suspense fallback={LOADING}>
      {comparing.category ? (
        <AddToCategory archiveId={a.info.archiveId} keys={comparing.keys} onClose={() => (setComparing(null), a.focusGrid())} />
      ) : (
        <CompareItems
          table={a.info} list={comparing.list} keys={comparing.keys} kind={comparing.kind} take={a.info.editable ? a.run : undefined} onClose={() => (setComparing(null), a.focusGrid())}
          onOpen={records ? (index) => (setComparing(null), openAt(index, comparing.list)) : undefined}
        />
      )}
    </Suspense>
  );
  /** By the row's index in its list: a row just made, which the page may not hold yet. */
  const openAt = (index: number, list = a.path) => setAt({ list, index, column: undefined });
  return { open: records ? open : null, openAt: records ? openAt : null, compare, layer };
}
