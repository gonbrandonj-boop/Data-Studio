// The Shelf (Direction D v31's dock tab of that name): the items of the client in front as pictures, under the page.
// Its rules: which open table it shows, and what it says where there is none. Pure.

import { railTableOf } from "../../components/frame/rail.ts";

/** An open table, as far as the Shelf tells one from another. `file`: opened from the disk, not from a client. */
export interface OpenTable { key: string; tableId: number; archiveId: number; title: string; file: boolean }

/** The item table of `client` among the open ones: the one opened from that client itself, in the tabs' order. A
 *  table file of the disk is no client's, and another client's items are never shown in this one's place. */
export function itemTableOf(open: readonly OpenTable[], client: number | null): OpenTable | null {
  if (client === null) return null;
  return open.find((t) => !t.file && t.archiveId === client && railTableOf(t.title) === "Items") ?? null;
}

/** What the Shelf says where it has no table to show. `name`: the client in front, as the Clients list names it. */
export function emptySaid(client: number | null, name: string | null): string {
  if (client === null) return "The Shelf shows the items of a client as pictures: open a client first (Home, or File in the menu).";
  return `The Shelf shows the items of ${name ?? "the client in front"} as pictures. Its item table is not open.`;
}

/** As many rows as are read at a time, and the most the Shelf holds before it asks for narrower words. */
export const PAGE = 240, MOST = 1200;

/** Said beside the search: how many pictures are shown; `of`: the rows the words and the kind find (the table's rows
 *  with neither), said while some of them are not read yet (`more`). */
export function countSaid(shown: number, of: number, more: boolean): string {
  const n = (v: number) => v.toLocaleString("en-US");
  return more ? `${n(shown)} shown of ${n(of)} rows` : `${n(shown)} ${shown === 1 ? "item" : "items"}`;
}
