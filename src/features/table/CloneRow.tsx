// "Clone…" of a table's row menu and of the record form: the Clone window of Quick edit (components/QuickClone.tsx)
// on the row chosen, in a dialog. The copy is shown before it is made, with every value that would differ; an item
// whose type is full goes over a row of its type the user chooses; one Undo takes all of it back. Loaded when asked for.
import { useCallback, useEffect, useRef, useState } from "react";
import { api, errorMessage, type GridView, type RowView } from "../../lib/api";
import { Modal } from "../../components/Modal";
import QuickClone from "../../components/QuickClone";
import { kindFilter } from "../../components/quickFields";
import { useApp } from "../../stores/app";
import { nameView } from "../record/names";
import type { Thing } from "./newRowWords";

type Read = { view: GridView; row: RowView };

/** The row as Quick edit reads it: alone, with its columns named for its own kind. */
async function readRow(tableId: number, list: string, index: number): Promise<Read> {
  const read = await api.tableView(tableId, [list], index, 1, "", []);
  const row = read.rows[0];
  if (!row) throw new Error("that row is no longer in the table");
  const view = nameView(read, kindFilter(read, row));
  return { view, row: view.rows[0]! };
}

/** `archiveId`: the client the table is of, when it is of one; `index`: the row's document index in `list`. */
export default function CloneRow({ tableId, archiveId, list, thing, index, onDone, onClose }: {
  tableId: number;
  archiveId?: number;
  list: string;
  thing: Thing;
  index: number;
  /** The copy's place in the list, once it is made. */
  onDone: (row: number) => void;
  onClose: () => void;
}) {
  const [read, setRead] = useState<Read | null>(null);
  const [error, setError] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    readRow(tableId, list, index).then(
      (r) => live && setRead(r),
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
  }, [tableId, list, index]);
  const name = read?.row.name || `row ${read?.row.label ?? index}`;
  // A name or a value typed for the copy is not dropped by a click beside the window: closing asks first.
  const touched = useRef(false);
  const onTouched = useCallback((t: boolean) => void (touched.current = t), []);
  const close = () => {
    if (!touched.current) return onClose();
    useApp.getState().askConfirm({ title: "Close without making the copy?", text: "What you typed for the copy is not kept, and no copy is made.", yes: "Discard and close", onYes: onClose });
  };
  return (
    <Modal title={read ? `Clone ${name}` : "Clone"} onClose={close} width={640}>
      {error && <p role="alert" className="text-xs break-words text-err">{error}</p>}
      {!read && !error && <p className="text-xs text-text-1">Reading the row…</p>}
      {read && <QuickClone archiveId={archiveId} tableId={tableId} list={list} thing={thing} view={read.view} row={read.row} name={read.row.name ?? ""} onDone={onDone} onClose={close} onTouched={onTouched} />}
    </Modal>
  );
}
