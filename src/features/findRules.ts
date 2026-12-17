// The rules of Find's files and of a record by its number. Pure: findMore.ts asks the studio.
import type { EntryRow, Identity } from "../lib/api.ts";

/** Names of buttons that take something away, close it or write over it. */
export const TAKES_AWAY = /^(cancel|clean|clear|close|confirm|delete|disconnect|discard|dismiss|drop|empty|leave|put back|remove|replace|reset|restore|revert|set aside|stop|switch off|take|turn off|undo|unpin|use the|wipe|withdraw)\b/i;

/** Whether Find offers the button that says `says`: only one that opens something (it has a popup, or its name ends with an
 *  ellipsis, which no name of work under way does) or that is marked `data-find`: it goes to a page, changes the view or
 *  is the open table's Save. One that sends or writes at once is pressed where one sees what it does. */
export const offers = (says: string, popup: boolean, marked: boolean): boolean => !TAKES_AWAY.test(says) && (popup || marked || (/(…|\.\.\.)$/.test(says) && !/ing ?(…|\.\.\.)$/.test(says)));

/** A file found in an open client. */
export type FileHit = Pick<EntryRow, "name" | "folder" | "formatId" | "index"> & { archiveId: number };

/** The best names first: the whole name (also without its ending), one that starts with `q`, one that holds it, then
 *  files whose folder does. */
export function rankFiles(all: FileHit[], q: string): FileHit[] {
  const text = q.toLowerCase();
  const rank = (f: FileHit) => {
    const name = f.name.toLowerCase().split(/[\\/]/).pop()!;
    if (name === text || name.replace(/\.[^.]*$/, "") === text) return 0;
    const at = name.indexOf(text);
    return at === 0 ? 1 : at > 0 ? 2 : 3;
  };
  return [...all].sort((a, b) => rank(a) - rank(b) || a.name.length - b.name.length || a.name.localeCompare(b.name));
}

/** The filter that finds `q` as it is typed in the rows' texts; null for one letter, which is in most, and for a number. */
export const nameQuery = (q: string): string | null => (q.length < 2 || /^\d+$/.test(q) ? null : `"${q.replaceAll('"', '""')}"`);

/** How a list is asked for the row people know by the number `q`: by its key column, or by its place. An item's ItemID
 *  is its type x 1000 + type id, its key type x 256 + type id. Null: its rows have no number. */
export function numberedRow(identity: Identity, q: string, item: boolean): { field: string; key: string } | { row: number } | null {
  const n = Number(q);
  if (identity.by === "position" || identity.by === "locked") return { row: n };
  const field = "field" in identity && identity.by !== "firstMatchText" ? identity.field : identity.by === "together" && identity.fields.length === 1 ? identity.fields[0]! : null;
  if (field === null) return null;
  if (!item) return { field, key: String(n) };
  return n % 1000 > 255 ? null : { field, key: String(Math.floor(n / 1000) * 256 + (n % 1000)) };
}
