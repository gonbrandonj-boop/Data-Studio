// A server map's rows read whole for a stamp or a linked copy: every value of the row that can be written, and the
// rows of its points or monsters, through the table's own grid (`table_view`).

import { api, type GridView } from "../../../lib/api";
import type { Kind } from "../shapes";
import type { Rec, ServerRow } from "./stampRows";

/** The most points or monsters of one row read; the game's NPCs walk at most 6 points. */
const MOST_NESTED = 256;
const NUMBERS = new Set(["integer", "float"]);

/** The cells of `view`'s rows that can be written, by their column. */
function recs(view: GridView): Rec[] {
  const keep = view.columns.flatMap((c, i) => (c.editable && NUMBERS.has(c.kind) ? [[c.key, i] as const] : []));
  return view.rows.map((r) => Object.fromEntries(keep.flatMap(([key, i]) => (r.cells[i] && !r.cells[i].absent ? [[key, r.cells[i].text]] : []))));
}

/** Row `row` of `list` as a stamp keeps it, as the table is now; null when the list has no such row. */
export async function serverRow(tableId: number, list: Kind, row: number): Promise<ServerRow | null> {
  const view = await api.tableView(tableId, [list], row, 1, "", []);
  const [fields] = recs(view), found = view.rows[0];
  if (!found || found.index !== row || !fields) return null;
  const nestedAt = view.columns.find((c) => c.kind === "list");
  if (!nestedAt) return { list, fields, nested: null };
  const inner = await api.tableView(tableId, [list, row, nestedAt.key], 0, MOST_NESTED, "", []);
  if (inner.count > MOST_NESTED) throw new Error(`${list} ${row} has more than ${MOST_NESTED} ${nestedAt.key}: it is not kept in a stamp`);
  return { list, fields, nested: { key: nestedAt.key, rows: recs(inner) } };
}

/** Several rows, in order; null for one that is not there. */
export const serverRows = (tableId: number, rows: readonly { list: Kind; row: number }[]) => Promise.all(rows.map((r) => serverRow(tableId, r.list, r.row)));

/** The rows of one read of the table's grid. */
const PAGE = 2000;

/** Every row of `list`, its values only (no points or monsters), by row: read to find a linked copy's row again. */
export async function listRecs(tableId: number, list: Kind): Promise<(Rec | null)[]> {
  const out: (Rec | null)[] = [];
  for (let at = 0; ; at += PAGE) {
    const view = await api.tableView(tableId, [list], at, PAGE, "", []);
    recs(view).forEach((r, i) => (out[view.rows[i]!.index] = r));
    if (view.rows.length < PAGE || at + PAGE >= view.count) return Array.from(out, (r) => r ?? null);
  }
}
