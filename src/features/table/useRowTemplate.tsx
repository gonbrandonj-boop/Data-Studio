// The row menu's Clone and Keep as a template, in a list with a "Create new" form (items, skills, monsters; create.ts).
// Clone opens the Clone window on the row (CloneRow.tsx): the copy is shown before it is made. Keep as a template
// keeps the row's values under a name (KeepTemplate.tsx). Put a template here writes a kept row over an item, which
// keeps its number (PutTemplate.tsx). Each shows what it would do before anything is written.
import { lazy, Suspense, useEffect, useState, type ReactNode } from "react";
import { api, type ColumnView, type RowView, type Step, type TableInfo } from "../../lib/api";
import { rowKey } from "../../components/quickFields";
import { useApp } from "../../stores/app";
import { useCloneAsk } from "./cloneAsk";
import { createWords, formOf } from "./create.ts";

const KeepTemplate = lazy(() => import("./KeepTemplate"));
const CloneRow = lazy(() => import("./CloneRow"));
const PutTemplate = lazy(() => import("./PutTemplate"));

/** The columns a row's name is in: an item's, a skill's, a monster's, and a monster's on the server. */
const ROW_NAMES = ["name_text", "name", "display_name", "mobname"];

/** A row in words, for a dialog about it: its name where the list has one, else its number. */
export function rowWords(columns: readonly Pick<ColumnView, "key">[], row: Pick<RowView, "label" | "cells"> | undefined, index: number): string {
  const named = ROW_NAMES.map((key) => columns.findIndex((c) => c.key === key)).find((at) => at >= 0 && row?.cells[at]?.text);
  return (named !== undefined && row?.cells[named]?.text) || `row ${row?.label ?? index}`;
}

/** `clone` and `keep`, of the row at a position of the grid, are null where the list has no such form. */
export function useRowTemplate(a: {
  info: TableInfo;
  path: Step[];
  isList: boolean;
  columns: ColumnView[];
  /** The row at a position of the grid, when it is loaded. */
  row: (position: number) => RowView | undefined;
  toast: (tone: "ok" | "info" | "warn" | "error", text: string) => void;
}): { clone: ((position: number) => void) | null; keep: ((position: number) => void) | null; put: ((position: number) => void) | null; layer: ReactNode } {
  const [keeping, setKeeping] = useState<{ row: number; what: string } | null>(null);
  const [cloning, setCloning] = useState<number | null>(null); // the row's document index
  const [putting, setPutting] = useState<number | null>(null); // the document index of the row written over
  const tableId = a.info.tableId;
  const list = a.path.length === 1 && typeof a.path[0] === "string" ? a.path[0] : null;
  const thing = a.isList && list !== null ? formOf(a.info.schemaId, a.path) : null;
  const client = useApp((s) => !!s.archives[a.info.archiveId]?.client);
  // The record form's Clone button, once the form has closed.
  const asked = useCloneAsk((s) => (s.asked?.tableId === tableId ? s.asked : null));
  useEffect(() => {
    if (!asked) return;
    useCloneAsk.setState({ asked: null });
    if (thing !== null) setCloning(asked.row);
  }, [asked, thing]);
  if (thing === null || list === null) return { clone: null, keep: null, put: null, layer: null };
  const words = createWords(a.info.schemaId, a.path).replace(/^Create new /, "");
  // The copy is the row shown next, as a record found by name is (useFocusRow.ts). The window has said where it is:
  // a copy whose number cannot be read is left where it is.
  const made = (row: number) => {
    setCloning(null);
    setPutting(null);
    void api.tableView(tableId, a.path, row, 1, "", []).then(
      (read) => {
        const key = read.rows[0] && rowKey(read, read.rows[0]);
        if (key !== null && key !== undefined) useApp.getState().focusTable(tableId, { path: a.path, key: String(key), row });
      },
      () => undefined,
    );
  };
  return {
    clone: (position) => {
      const row = a.row(position);
      if (row) setCloning(row.index);
    },
    keep: (position) => {
      const row = a.row(position);
      if (row) setKeeping({ row: row.index, what: rowWords(a.columns, row, row.index) });
    },
    // Only an item keeps its number when its other values are replaced (session/template_over.rs).
    put:
      thing === "item"
        ? (position) => {
            const row = a.row(position);
            if (row) setPutting(row.index);
          }
        : null,
    layer: (keeping || cloning !== null || putting !== null) && (
      <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading the dialog" />}>
        {keeping && (
          <KeepTemplate
            tableId={tableId}
            path={a.path}
            row={keeping.row}
            what={keeping.what}
            thing={words}
            onKept={(name) => (setKeeping(null), a.toast("ok", `Kept as the template ${name}. Create new ${words} offers it under Templates`))}
            onClose={() => setKeeping(null)}
          />
        )}
        {putting !== null && <PutTemplate tableId={tableId} list={list} index={putting} onDone={made} onClose={() => setPutting(null)} />}
        {cloning !== null && <CloneRow tableId={tableId} archiveId={client ? a.info.archiveId : undefined} list={list} thing={thing} index={cloning} onDone={made} onClose={() => setCloning(null)} />}
      </Suspense>
    ),
  };
}
