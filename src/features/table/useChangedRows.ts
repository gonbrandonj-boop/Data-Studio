// The rows of the list shown that have unsaved changes, read again a moment after every change and only while the
// table has any (drawer/useRenewed.ts: never while a change of the table runs). It only reads.

import { useMemo, useRef } from "react";
import { api, type Step, type TableChange, type TableInfo } from "../../lib/api";
import { useRenewed } from "../drawer/useRenewed";
import { CHANGES_PAGE, MOST_CHANGES, changedRowsOf } from "./changedRows.ts";
import { RENEW_DELAY } from "./issueList";

const NONE: ReadonlySet<number> = new Set();

async function readChanges(tableId: number): Promise<{ changes: TableChange[]; partial: boolean }> {
  const all: TableChange[] = [];
  let total = Infinity;
  while (all.length < Math.min(total, MOST_CHANGES)) {
    const page = await api.tableChanges(tableId, all.length, CHANGES_PAGE);
    total = page.total;
    if (!page.changes.length) break;
    all.push(...page.changes);
  }
  return { changes: all, partial: total > all.length };
}

/** `rows`: the document indexes of the rows that hold a change; `partial`: the table has more changes than were read,
 *  so a row without a dot may hold one too. `on` false: nothing is read. `shape`: the list's count of rows added and
 *  removed (`GridView.shape`): once it is another than when the changes were read, rows stand at other places, and no
 *  row is marked until they are read again. */
export function useChangedRows(info: TableInfo, list: readonly Step[] | undefined, shape: number | undefined, on: boolean): { rows: ReadonlySet<number>; partial: boolean } {
  const dirty = on && info.state.dirty;
  // A clean table is not asked: its state is one value for every clean moment.
  const { value } = useRenewed(info.tableId, dirty ? info.state : undefined, RENEW_DELAY, () => (dirty ? readChanges(info.tableId) : Promise.resolve(null)));
  const at = JSON.stringify(list ?? null);
  const readAt = useRef<{ value: unknown; shape: number | undefined }>({ value: null, shape: undefined });
  if (readAt.current.value !== value) readAt.current = { value, shape };
  const moved = readAt.current.shape !== shape;
  return useMemo(() => {
    if (!dirty || !value || !list || moved) return { rows: NONE, partial: false };
    return { rows: changedRowsOf(value.changes, list), partial: value.partial };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [dirty, value, at, moved]);
}
