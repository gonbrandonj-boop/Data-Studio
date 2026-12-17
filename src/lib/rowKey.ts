// What finds a row of a list again: its key, or its place with its name. Pure.
import type { GridView, RowView } from "./api.ts";

/** `field` is the list's key column; without one, as for monsters, `key` is the row's index. */
type RowKey = { field: string | null; key: string };

/** What finds the row again: its text in the list's key column, or in a list whose rows keep their place its index. */
export function keyOf(head: GridView, row: RowView): RowKey | null {
  const id = head.identity;
  if (id && "field" in id) {
    const key = row.cells[head.columns.findIndex((c) => c.key.toLowerCase() === id.field.toLowerCase())]?.text;
    return key && !/[",]|^\s|\s$/.test(key) ? { field: id.field, key } : null; // the others mean something else in a filter
  }
  return (id?.by === "position" || id?.by === "locked") && row.name && !row.namePlaceholder ? { field: null, key: String(row.index) } : null;
}

/** The row `r` names. Its key proves it, also under another name; its place only with its name. */
export function rowOf(r: RowKey & { name: string }, head: GridView): RowView | null {
  const found = head.rows.filter((row) => {
    const at = keyOf(head, row);
    return at?.field === r.field && at.key.toLowerCase() === r.key.toLowerCase();
  });
  return found.find((row) => row.name === r.name) ?? (r.field === null ? null : (found[0] ?? null));
}
