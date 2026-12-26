// The Properties panel's form of the selected row (recordForm.ts): the row's own values and, for a type whose form reads
// a byte list inside the row (an item's 134-byte record), that list read beside the row and again after every change.

import { useEffect, useMemo, useState } from "react";
import { api, type ColumnView, type GridView, type RowView, type Step, type TableInfo } from "../../lib/api";
import { seenAt, type Seen } from "./seen";
import { isEpisode8 } from "../../lib/legacyTables";
import { useApp } from "../../stores/app";
import { cellAt, keyOf, typeAt, type Field, type Get } from "../record/form.ts";
import { useOwnNames } from "./ownTypes";
import { byteLists, formGroups, readKey, rowKeyOf, usedBy, type ShownGroup, type Views } from "./recordForm.ts";

const BYTES = 200; // an item's record is 134 bytes
const NO_VIEWS: Views = new Map();

export interface RecordForm {
  groups: ShownGroup[];
  fields: Field[];
  get: Get;
  typeOf: (path: Step[]) => string | undefined;
  views: Views;
  /** The lists beside the row are read at the table's revision: false between a change and their next read. What is
   *  drawn then may be a moment old; a write never uses it (it reads the row anew, `readRowNow`). */
  fresh: boolean;
  used: (c: Pick<ColumnView, "key" | "partOf">) => boolean;
}

/** A row as the table holds it now, with the byte lists its form reads: what a write is made from (FormGroups.tsx). */
export interface RowNow { path: Step[]; count: number; seen: Seen; get: Get; typeOf: (path: Step[]) => string | undefined }

/** Reads the row at `index` of `list` anew. Null when another row stands there now (its `step` is another), or when the
 *  table changed between the row's read and its lists' (the caller then writes nothing). A list that cannot be read rejects. */
export async function readRowNow(tableId: number, list: Step[], at: { index: number; step: Step }, like: Get): Promise<RowNow | null> {
  const head = await api.tableView(tableId, list, at.index, 1, "", []);
  const row = head.rows[0];
  if (!row || row.index !== at.index || row.step !== at.step) return null;
  const lists = await Promise.all(byteLists(head.typeName).map(async (name) => [keyOf([name]), await api.tableView(tableId, [...list, row.step, name], 0, BYTES, "", [])] as const));
  if (lists.some(([, v]) => v.tableRevision !== head.tableRevision)) return null;
  const views: Views = new Map(lists);
  const get: Get = Object.assign((path: Step[]) => cellAt(head.columns, row.cells, views, path)?.text, { own: like.own, episode8: like.episode8 });
  return { path: [...list, row.step], count: head.count, seen: seenAt(head), get, typeOf: (path) => typeAt(head, views, path) };
}

/** The form; `"reading"` while a row's lists are on their way; `"unread"` when one of them could not be read (a form
 *  without it would hide the fields stored there, and write the others alone); or null: off, no row, or a type without a form. */
export function useRecordForm(info: TableInfo, head: GridView | null, columns: ColumnView[], list: Step[], row: RowView | undefined, on: boolean): RecordForm | "reading" | "unread" | null {
  const typeName = head?.typeName ?? "";
  const lists = useMemo(() => (on ? byteLists(typeName) : []), [on, typeName]);
  const own = useOwnNames(info.archiveId);
  const episode8 = useApp((s) => isEpisode8(s, info));
  const [read, setRead] = useState<{ key: string; row: string; views: Views; failed: boolean } | null>(null);
  const key = row ? readKey(info.tableId, list, row, info.state.revision) : "";
  const rowKey = row ? rowKeyOf(info.tableId, list, row) : "";
  useEffect(() => {
    if (!row || lists.length === 0) return;
    let live = true;
    void Promise.all(lists.map((name) => api.tableView(info.tableId, [...list, row.step, name], 0, BYTES, "", []).then((v) => [keyOf([name]), v] as const, () => null))).then(
      (all) => live && setRead({ key, row: rowKey, views: new Map(all.flatMap((l) => (l ? [l] : []))), failed: all.includes(null) }),
    );
    return () => void (live = false);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [key, lists]);
  const mine = lists.length > 0 && read?.row === rowKey ? read : null;
  const views = lists.length === 0 ? NO_VIEWS : (mine?.views ?? null);
  const failed = !!mine?.failed;
  const fresh = lists.length === 0 || read?.key === key;
  return useMemo(() => {
    if (!on || !head || !row) return null;
    if (!views) return "reading";
    if (failed) return "unread";
    const get: Get = Object.assign((path: Step[]) => cellAt(columns, row.cells, views, path)?.text, { own, episode8 });
    const { groups, fields } = formGroups(typeName, get);
    return groups.length === 0 ? null : { groups, fields, get, typeOf: (path: Step[]) => typeAt(head, views, path), views, fresh, used: usedBy(fields, get) };
  }, [on, head, columns, row, views, failed, fresh, own, episode8, typeName]);
}
