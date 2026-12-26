// What of the selected row is not as its table was last saved (Direction D v31's "Edits" count in the Properties
// head): the form's fields and the columns outside the form, each with the saved value. Read only while the table has
// unsaved edits, from the table's own account of the saved row (session/changes.rs `saved_views`), and again after
// every edit; while it reads again, what it knew of the same row stands, so nothing drawn from it goes and comes back
// under the keyboard. It only reads.

import { useEffect, useMemo, useRef, useState } from "react";
import { api, errorMessage, type ColumnView, type RowView, type SavedRow, type Step, type TableInfo } from "../../lib/api";
import { cellAt, keyOf, type Get } from "../record/form.ts";
import { byteLists, rowKeyOf, savedColumns, savedDiffers } from "./recordForm.ts";
import type { RecordForm } from "./useRecordForm";

const BYTES = 200; // an item's record is 134 bytes
/** The saved row is asked for once the selection rests: walking down the list with the arrows asks for none on the way. */
const REST = 180;
const NONE: ReadonlyMap<string, string> = new Map();

/** `same`: the table has no unsaved edits; `reading`: on its way; `new`: the row has no saved values (added or put back
 *  since the save); `unread`: it could not be read (`why`); `known`: `fields` (recordForm.ts `fieldId`) and `columns`
 *  (by key) hold what differs, each with the saved text, and `count` is how many. */
export interface SavedFields { state: "same" | "reading" | "new" | "unread" | "known"; fields: ReadonlyMap<string, string>; columns: ReadonlyMap<string, string>; count: number; why?: string; /** As `fields`, of the row's own form whether Properties shows it or every column (the numbers in Game preview read it). */ formFields: ReadonlyMap<string, string> }

const of = (state: SavedFields["state"], why?: string): SavedFields => ({ state, fields: NONE, formFields: NONE, columns: NONE, count: 0, ...(why !== undefined && { why }) });
const SAME = of("same"), READING = of("reading"), NEW = of("new");

/** `form`: the row's own form when Properties shows it, else null (every column under its own name). `own`: the
 *  row's form as read, whichever of the two Properties shows. */
export function useSavedFields(info: TableInfo, typeName: string, columns: ColumnView[], list: Step[], row: RowView | undefined, form: RecordForm | null, own: RecordForm | null = form): SavedFields {
  const at = row && info.state.dirty ? JSON.stringify([info.tableId, list, row.index, row.step, info.state.revision]) : "";
  const [got, setGot] = useState<{ at: string; row: SavedRow | null } | { at: string; failed: string } | null>(null);
  useEffect(() => {
    if (!at || !row) return;
    let live = true;
    const timer = setTimeout(() => {
      api.tableSavedRow(info.tableId, list, row.index, byteLists(typeName), BYTES).then(
        (saved) => live && setGot({ at, row: saved }),
        (e: unknown) => live && setGot({ at, failed: errorMessage(e) }),
      );
    }, REST);
    return () => ((live = false), clearTimeout(timer));
  }, [at]); // eslint-disable-line react-hooks/exhaustive-deps
  const now = useMemo((): SavedFields => {
    if (!at || !row) return SAME;
    if (!got || got.at !== at || (form && !form.fresh) || (own && !own.fresh)) return READING; // never the row before's, never against lists a moment old
    if ("failed" in got) return of("unread", got.failed);
    const saved = got.row?.head.rows[0];
    if (!got.row || !saved) return NEW;
    const views = new Map(got.row.views.map(([name, v]) => [keyOf([name]), v] as const));
    const head = got.row.head;
    const differs = (f: RecordForm | null): ReadonlyMap<string, string> => {
      if (!f) return NONE;
      const savedGet: Get = Object.assign((path: Step[]) => cellAt(head.columns, saved.cells, views, path)?.text, { own: f.get.own, episode8: f.get.episode8 });
      return savedDiffers(f.fields, f.get, savedGet);
    };
    const fields = differs(form);
    const outside = savedColumns(columns, row.cells, head.columns, saved.cells, (c) => !!form?.used(c));
    return { state: "known", fields, formFields: own === form ? fields : differs(own), columns: outside, count: fields.size + outside.size };
  }, [at, got, form, own, columns, row]);
  // The answer before stands for the same row until the next one is here.
  const rowKey = row ? rowKeyOf(info.tableId, list, row) : "";
  const last = useRef<{ row: string; value: SavedFields } | null>(null);
  useEffect(() => {
    if (now.state === "known" || now.state === "new") last.current = { row: rowKey, value: now };
    else if (now.state !== "reading") last.current = null;
  }, [now, rowKey]);
  return now.state === "reading" && last.current?.row === rowKey ? last.current.value : now;
}

/** The words on the head's button, and what it says when pointed at. */
export function editsSaid(s: SavedFields): { text: string; title: string } {
  switch (s.state) {
    case "same": return { text: "Edits 0", title: "The table has no unsaved edits: this row is as it was saved" };
    case "reading": return { text: "Edits …", title: "Reading what was saved of this row" };
    case "new": return { text: "New row", title: "This row has no saved values: it was added or put back since the table was last saved" };
    case "unread": return { text: "Edits ?", title: `What was saved of this row could not be read: ${s.why ?? "no reason given"}` };
    case "known": return s.count === 0
      ? { text: "Edits 0", title: "This row is as it was saved; the table's unsaved edits are on other rows" }
      : { text: `Edits ${s.count}`, title: `${s.count} ${s.count === 1 ? "field of this row is" : "fields of this row are"} not as last saved. Press to see only ${s.count === 1 ? "it" : "them"}, each with its saved value` };
  }
}
