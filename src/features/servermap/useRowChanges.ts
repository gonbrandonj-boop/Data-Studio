// The changed values of a server row, read from the table's list of unsaved changes whenever the table changes
// (rowChanges.ts has the rules).

import { useEffect, useState } from "react";
import { api, type TableChange } from "../../lib/api";
import { changesOf, MOST_READ, PAGE, type RowChanges } from "./rowChanges";

const NONE: RowChanges = { seen: -1, by: new Map(), partial: false };

/** The changed values of the row, read again whenever the table changes. */
export function useRowChanges(tableId: number, list: string, row: number, revision: number): RowChanges {
  const [read, setRead] = useState<RowChanges>(NONE);
  useEffect(() => {
    let live = true; // the newest read wins
    (async () => {
      const all: TableChange[] = [];
      let total = Infinity, seen = -1;
      while (all.length < Math.min(total, MOST_READ)) {
        const page = await api.tableChanges(tableId, all.length, PAGE);
        (total = page.total), (seen = page.revision);
        if (!page.changes.length) break;
        all.push(...page.changes);
      }
      return { seen, by: changesOf(all, list, row), partial: total > all.length };
    })().then(
      (r) => live && setRead(r),
      () => live && setRead(NONE), // no list of changes: no way back is offered, nothing else is lost
    );
    return () => void (live = false);
  }, [tableId, list, row, revision]);
  return read;
}
