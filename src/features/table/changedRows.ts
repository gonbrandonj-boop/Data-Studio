// Which rows of a list have unsaved changes (Direction D v31's draft dot on a row), from the table's own list of
// changes since the last save (session/changes.rs). Pure.

import type { Step, TableChange } from "../../lib/api.ts";

/** The most changes read for the dots: past them a list says only what it knows. */
export const MOST_CHANGES = 4000;
export const CHANGES_PAGE = 1000;

/** The rows of `list` that hold a change: a value of the row or of anything inside it, or the row itself when it was
 *  added. A removed row is in no list; a row removed from a list inside a row is a change of that row. The same rows
 *  as the filter's `:edited` part leaves (session/changes.rs `changed_rows`). */
export function changedRowsOf(changes: readonly Pick<TableChange, "kind" | "path">[], list: readonly Step[]): Set<number> {
  const rows = new Set<number>();
  for (const c of changes) {
    if (c.path.length <= list.length + (c.kind === "removed" ? 1 : 0)) continue;
    const row = c.path[list.length];
    if (typeof row === "number" && list.every((s, i) => c.path[i] === s)) rows.add(row);
  }
  return rows;
}
