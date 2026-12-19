// Next and Previous in the record editor: the rows beside the one shown were read with it, in the grid's filter and sort,
// so the place of the next one is known without asking again. Pure: Node tests it.
import type { Step } from "../../lib/api";

/** The rows read around the one shown (document index and step, from position `from`), and what they were read under. */
export interface Around {
  from: number;
  rows: { index: number; step: Step }[];
  /** The table's and the app's revisions, the filter and the sort, as one text each. */
  revision: string;
  filter: string;
  sort: string;
}

/** Where row `index` stands and its step, when it is one of the rows read `around` and nothing has changed since: the
 *  same revision, filter and sort. Else null: it is asked for. */
export function knownPlace(around: Around | null, index: number, now: Omit<Around, "from" | "rows">): { position: number; step: Step } | null {
  if (!around || around.revision !== now.revision || around.filter !== now.filter || around.sort !== now.sort) return null;
  const i = around.rows.findIndex((r) => r.index === index);
  const row = around.rows[i];
  return row ? { position: around.from + i, step: row.step } : null;
}
