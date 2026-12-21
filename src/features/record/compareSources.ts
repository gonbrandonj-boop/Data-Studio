// What Compare items lays beside each other: items of the table it was opened from, and the same item as another open
// client holds it (CompareItems.tsx). Pure: no React, no Tauri.

/** The table an item is read from: an open table document. */
export interface FromTable { tableId: number; archiveId: number; entry: number; file: string | null }
/** A column: an item by its key. `from`: the item table of another open client and that client's name; none: the table
 *  the window was opened from. */
export interface Col { key: number; from?: { table: FromTable; client: string } }

/** A column's own name here: the same key may stand once for each table. */
export const colId = (c: Col): string => `${c.from?.table.tableId ?? "own"}:${c.key}`;

/** The folder a client is in, as its tab names it (`EP5` of `D:\Clients\EP5\data.sah`). */
export function folderName(path: string): string {
  const parts = path.split(/[\\/]/).filter(Boolean);
  return parts.length > 1 ? parts[parts.length - 2]! : path;
}

/** The open clients an item can also be read from: every open one but `own`, by its folder's name. A folder named as
 *  another open client's (`own` too) is told by its whole path. */
export function otherClients(archives: Record<number, { id: number; path: string; client?: unknown } | undefined>, own: number): { archiveId: number; name: string }[] {
  const clients = Object.values(archives).flatMap((a) => (a && a.client ? [a] : []));
  const times = (name: string) => clients.filter((a) => folderName(a.path) === name).length;
  const open = clients.filter((a) => a.id !== own);
  return open.map((a) => ({ archiveId: a.id, name: times(folderName(a.path)) > 1 ? a.path : folderName(a.path) })).sort((a, b) => a.archiveId - b.archiveId);
}

const ITEMS = "item\\item.sdata";
/** A client's own item table among the entries a search for its name found: `Item\Item.SData` at the top, or the only
 *  one there is. Else why none is taken: another copy deeper in is not taken by chance. */
export function itemEntry(rows: { name: string; index: number }[]): { entry: number } | { why: string } {
  const spelled = (name: string) => name.replaceAll("/", "\\").toLowerCase();
  const all = rows.filter((r) => spelled(r.name) === ITEMS || spelled(r.name).endsWith(`\\${ITEMS}`));
  const found = all.find((r) => spelled(r.name) === ITEMS) ?? (all.length === 1 ? all[0] : undefined);
  if (found) return { entry: found.index };
  return { why: all.length ? `it has ${all.length} Item.SData files and none at Item\\Item.SData` : "it has no Item\\Item.SData (Episode 8 keeps its items in other files, which are not compared here)" };
}

/** The columns by the table each is read from, in the order the tables first come: `own` stands for the columns with no
 *  `from`. */
export function byTable<T extends FromTable>(cols: Col[], own: T): { table: FromTable; own: boolean; cols: Col[] }[] {
  const out: { table: FromTable; own: boolean; cols: Col[] }[] = [];
  for (const c of cols) {
    const table = c.from?.table ?? own;
    const at = out.find((g) => g.table.tableId === table.tableId && g.own === !c.from);
    if (at) at.cols.push(c);
    else out.push({ table, own: !c.from, cols: [c] });
  }
  return out;
}

/** A column's heading for a copy as text: the item's name, and the client it is of when that is another. */
export const colName = (c: Col, name: string): string => (c.from ? `${name} (${c.from.client})` : name);
