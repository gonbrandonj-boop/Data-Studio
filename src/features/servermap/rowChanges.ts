// Which values of a row of the server's map are not the ones its file holds: read from the table's own list of
// unsaved changes (api.tableChanges), so the Details panel can put one value back to what is saved (api.tableRevert:
// one undo step, as taking a change back from the list of changes is). Only a changed value of a row the file has: a
// row added since the save has no saved values, and is not offered one. The rules; useRowChanges.ts reads them.

import type { Step, TableChange } from "../../lib/api";

/** How many changes are read at a time, and the most that are read for one row's fields. */
export const PAGE = 500;
export const MOST_READ = 5_000;

export const pathKey = (path: readonly Step[]) => JSON.stringify(path);

/** The changed values of row `row` of `list` (and of the rows inside it), by the path of each. */
export function changesOf(all: readonly TableChange[], list: string, row: number): Map<string, TableChange> {
  const by = new Map<string, TableChange>();
  for (const c of all) if (c.kind === "cell" && c.path[0] === list && c.path[1] === row) by.set(pathKey(c.path), c);
  return by;
}

export interface RowChanges {
  /** The table's revision the changes were read on: a value is put back only while it is the newest. */
  seen: number;
  by: Map<string, TableChange>;
  /** The table has more changes than are read here, so a changed value may be missing its way back. */
  partial: boolean;
}
