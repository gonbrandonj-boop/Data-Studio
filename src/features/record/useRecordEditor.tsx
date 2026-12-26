// Opens the record editor on a row of the grid or the tiles: a double click, or the menu's "Open editor". Also the menu's
// "Compare items…" (any other list's "Compare monsters…", "Compare rows…"), the selected rows beside each other, and
// "Add to category…". Two rows with models asked for as a pair (a row dropped on Properties, Shift+V on the model, the
// row's "Compare values", the command) open the page "Compare values", from which the window is one press away.

import { lazy, Suspense, useEffect, useState, type ReactNode } from "react";
import { api, errorMessage, type GridView, type RowView, type SortKey, type Step, type TableInfo } from "../../lib/api";
import { isInside, rowInside, rowKey, stepsEqual } from "../table/common";
import { namesChanged } from "../table/ownNames";
import { useValuesAsk } from "../table/rowDrag.ts";
import type { Run } from "../table/useChange";
import { kindOf, type Kind } from "./compareKinds.ts";

const RecordEditor = lazy(() => import("./RecordEditor"));
const CompareItems = lazy(() => import("./CompareItems"));
const ValuesPage = lazy(() => import("./ValuesPage"));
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
  // "Compare values" (ValuesPage.tsx): the row in front and one other, by their keys as the window holds them.
  const [values, setValues] = useState<{ list: Step[]; keys: [number, number]; places: [number, number]; kind: Kind } | null>(null);
  /** The selected items, by their keys: their places change with an edit. A row without a key is left out. Any other
   *  list's rows by their places (compareKinds.ts). `category`: to put the items in one. */
  const compare = (category = false, given?: number[]) => {
    const list = a.path; // the answer may come after a move to another list
    const kind = kindOf(a.head?.typeName ?? "");
    void (given ? Promise.resolve(given) : a.rowIndexes())
      .then((rows) => (kind.by === "index" ? rows : Promise.all(rows.map((index) => api.tableView(a.info.tableId, list, index, 1, "", []))).then((views) => views.flatMap((v) => v.rows.map((r) => rowKey(v, r))).filter(Boolean))))
      .then((keys) => {
        const each = [...new Set(keys)];
        // Rows given by their places are those rows and no others: where one has no key, or both have the same, the
        // first column would be another row than the one named, and a value given there would go to it.
        if (given && each.length !== given.length) return void a.toast("warn", "These rows cannot be compared here: one of them has no number of its own, or both have the same");
        // Two rows with models the stage draws (usePick `stagedList`), asked for as a pair: the page, the open row
        // the one a value is given to. A skill's values are those of a level: the window has the level to choose.
        if (given && each.length === 2 && a.models && a.info.schemaId !== "ALT_" && !kind.levels) return setValues({ list, kind, keys: [each[0]!, each[1]!], places: [given[0]!, given[1]!] });
        setComparing({ list, category, kind, keys: each });
      })
      .catch((e: unknown) => (namesChanged(e), a.toast("warn", errorMessage(e))));
  };
  // A row of the record view's list let go over Properties (table/rowDrag.ts): the open row first, which is the one a
  // value can be given to, and the dragged row beside it.
  useValuesAsk(a.info.tableId, (rows) => compare(false, rows));
  const layer = at ? (
    <Suspense fallback={LOADING}>
      <RecordEditor
        info={a.info} list={at.list} filter={a.filter} sort={a.sort} index={at.index} column={at.column} scrollTop={at.scrollTop} models={a.models} drops={a.drops} run={a.run} onShow={a.onShow}
        onClose={() => (setAt(null), a.focusGrid())} navigate={into} toast={a.toast} announce={a.announce} reopen={(index) => setAt({ list: at.list, index, column: undefined })}
      />
    </Suspense>
  ) : values ? (
    <Suspense fallback={LOADING}>
      <ValuesPage
        key={values.keys.join()} table={a.info} list={values.list} keys={values.keys} places={values.places} kind={values.kind} take={a.info.editable ? a.run : undefined} onClose={() => (setValues(null), a.focusGrid())}
        onMore={(keys) => (setValues(null), setComparing({ list: values.list, keys, category: false, kind: values.kind }))}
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
