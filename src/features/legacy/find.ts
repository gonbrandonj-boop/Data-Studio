// The Client folder's find, type filter and sort: names found in the whole client, each with
// its folder; the archive browser's type filter; the list's columns sorted both ways, folders first as in Windows.
// Pure: no React, no Tauri.
import type { ClientRow, FolderNode } from "../../lib/legacy/openApi";
import type { SortKey } from "../../components/ListControls";
import { pathText, type Item } from "./tree.ts";

/** A column the list sorts by: the archive browser's, and Offset. */
export type Sort = SortKey | "offset";
/** The list's order; no column keeps the index's order. */
export interface Order {
  key: Sort | null;
  descending: boolean;
}

/** A click on column `key`: up first, then the other way at each click. */
export const nextOrder = (order: Order, key: Sort): Order => ({ key, descending: order.key === key && !order.descending });

/** The folder entry `index` is in (each folder's files are the entries `first` to `first + files - 1`); -1 for none. */
export const folderOf = (nodes: FolderNode[], index: number): number => nodes.findIndex((n) => index >= n.first && index < n.first + n.files);

/** The folder an item is in: a file's, or a folder's parent. */
export const whereOf = (nodes: FolderNode[], item: Item): number => (item.kind === "d" ? (nodes[item.node]?.parent ?? 0) : folderOf(nodes, item.row.index));

/** Every folder but Data, then every file (`lists[i]`: folder i's), with the lower-case path a find looks in. */
export function findable(nodes: FolderNode[], lists: ClientRow[][]): { item: Item; path: string }[] {
  const paths = nodes.map((_, i) => pathText(nodes, i).toLowerCase());
  const folders = paths.slice(1).map((path, k) => ({ item: { kind: "d", node: k + 1 } as Item, path }));
  return folders.concat(lists.flatMap((rows, i) => rows.map((row) => ({ item: { kind: "f", row } as Item, path: `${paths[i]}\\${row.name.toLowerCase()}` }))));
}

/** The folders and files whose path holds `text`, in any case, as the archive browser's filter by name or folder. */
export function findIn(all: { item: Item; path: string }[], text: string): Item[] {
  const t = text.trim().toLowerCase();
  return all.filter((f) => f.path.includes(t)).map((f) => f.item);
}

/** Whether file `row` is of the type filter's kind (`typeQuery`'s fields): its extension, or one of its formats. */
export const ofType = (row: ClientRow, type: { extension: string | null; formats: string[] | null }): boolean =>
  (type.extension === null || row.extension === type.extension.toLowerCase()) && (type.formats === null || type.formats.includes(row.formatId));

const cmp = (a: string | number, b: string | number) => (a < b ? -1 : a > b ? 1 : 0);

/** `items` in `order`, folders first both ways, as in Windows. A folder has no type, size or offset, so folders go by
 *  name; ties go by name, then keep the index's order. */
export function sortItems(nodes: FolderNode[], items: Item[], order: Order): Item[] {
  const { key, descending } = order;
  if (key === null) return items;
  const way = descending ? -1 : 1;
  const keyed = items.map((item) => {
    const file = item.kind === "f" ? item.row : null;
    const value = !file || key === "name" ? "" : key === "type" ? file.extension : key === "size" ? file.size : file.offset;
    return { item, folder: !file, value, name: (item.kind === "f" ? item.row.name : (nodes[item.node]?.name ?? "")).toLowerCase() };
  });
  keyed.sort((a, b) => Number(b.folder) - Number(a.folder) || way * (cmp(a.value, b.value) || cmp(a.name, b.name)));
  return keyed.map((k) => k.item);
}
