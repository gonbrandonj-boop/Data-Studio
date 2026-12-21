// Batch edit in other open tables of the same kind: which ones, what changes in each, and all of it as one undo
// step. The look at each table is Batch edit's own preview.
import { invoke } from "@tauri-apps/api/core";
import { api, errorMessage, type Step, type TableInfo, type TableState } from "../../lib/api.ts";
import { previewApi, type BatchPreview } from "./batchPreview.ts";

/** The rows of a table a batch is for, as they were at `revision`; `said`: what changes in them, or why nothing can. */
export interface Part {
  tableId: number;
  rows: number[];
  revision: number;
  said: BatchPreview | string;
}

/** The open tables a batch in `own`'s list at `path` can also change: none from a list inside a row, whose number is
 *  another row elsewhere. */
export const alike = (tables: TableInfo[], own: TableInfo, path: Step[]): TableInfo[] =>
  path.some((s) => typeof s === "number") ? [] : tables.filter((t) => t.tableId !== own.tableId && t.schemaId === own.schemaId && t.editable);

/** What the batch changes in table `tableId`, in the rows `filter` finds ("": all). */
export async function partOf(tableId: number, path: Step[], filter: string, column: string, op: string): Promise<Part> {
  let revision = -1;
  try {
    // Read first: a change since then is refused by Apply, and the rows looked at again.
    revision = (await api.tableInfo(tableId)).state.revision;
    const { count, names } = await api.tableView(tableId, path, 0, 1, filter, []);
    const rows = count ? await api.tableRows(tableId, path, filter, [], [{ top: 0, rows: count }], undefined, names) : [];
    return { tableId, rows, revision, said: rows.length ? await previewApi(tableId, path, rows, column, op) : { rows: 0, changes: 0, sample: [] } };
  } catch (e) {
    return { tableId, rows: [], revision, said: errorMessage(e) };
  }
}

/** Whether Apply has something to do: a value changes, and no table refuses. */
export const ready = (parts: Part[]): boolean => parts.every((p) => typeof p.said !== "string") && parts.some((p) => typeof p.said !== "string" && p.said.changes > 0);

/** `now`, the rows to change, when they are still the ones the preview was of: the filter that finds them can have
 *  changed since (a category of the user's holds other items). */
export function sameRows(previewed: number[], now: number[]): number[] {
  if (JSON.stringify(previewed) !== JSON.stringify(now)) throw new Error("The filter finds other rows than the ones shown: look at what changes again");
  return now;
}

/** The batch in every table of `parts` that changes, or in none. */
export const applyMany = (parts: Part[], list: Step[], column: string, op: string) =>
  invoke<{ tableId: number; state: TableState; value: number }[]>("table_batch_many", {
    tables: parts.filter((p) => typeof p.said !== "string" && p.said.changes > 0).map(({ tableId, rows, revision }) => ({ tableId, rows, revision })),
    list,
    column,
    op,
  });

/** Find and replace in text, as an operation of a batch (session/batch.rs `find_and_replace`). */
export const replaceOp = (find: string, put: string) => `/${JSON.stringify([find, put])}`;
/** The words of such an operation, or null. */
export function wordsOf(op: string): [string, string] | null {
  if (!op.startsWith("/")) return null;
  try {
    const v: unknown = JSON.parse(op.slice(1));
    return Array.isArray(v) && v.length === 2 && v.every((x) => typeof x === "string") ? [v[0] as string, v[1] as string] : null;
  } catch {
    return null;
  }
}
