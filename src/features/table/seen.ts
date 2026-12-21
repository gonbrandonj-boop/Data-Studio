// What the page saw of a table when an edit of a row by its place was made. It goes with the edit, and Rust checks it
// under the lock the edit is written under (commands/tables.rs `still`): a place that may hold another row by then, or a
// value that is no longer the one typed over, is refused with nothing changed. Pure: no React, no store.

/** `revision` and `shape`: the table's change count and its rows' when the view was read (`GridView.tableRevision`,
 *  `GridView.shape`). `old`: the text the value showed when its editor opened. */
export interface Seen {
  revision: number;
  shape: number;
  old?: string;
}

/** A view's or a table state's counts. */
type Counts = { tableRevision: number; shape: number } | { revision: number; shape: number };

/** What a page that read `at` saw; `old`: the text of the value an editor opens on. */
export function seenAt(at: Counts, old?: string): Seen {
  const revision = "tableRevision" in at ? at.tableRevision : at.revision;
  return old === undefined ? { revision, shape: at.shape } : { revision, shape: at.shape, old };
}

/** The codes of Rust's refusals (commands/tables.rs `ROWS_MOVED`, `VALUE_CHANGED`). */
export const ROWS_MOVED = "rows_moved";
export const VALUE_CHANGED = "value_changed";

/** Why a write was refused as out of date, or null for any other error: `rows`, another row may sit at the place now;
 *  `value`, the value typed over is no longer the one that was shown. */
export function staleWrite(e: unknown): "rows" | "value" | null {
  const code = typeof e === "object" && e !== null && "code" in e ? (e as { code: unknown }).code : null;
  return code === ROWS_MOVED ? "rows" : code === VALUE_CHANGED ? "value" : null;
}

/** The toast of such a refusal. It carries the typed text, in full: no editor comes back for it, since the place it was
 *  typed at is not known to be the same row, or shows another value than the one typed over. */
export function staleText(why: "rows" | "value", text: string): string {
  const what = why === "rows" ? "rows were added, removed or put back while you typed, so another row may be at that place" : "the value was changed elsewhere while you typed";
  return `Not applied: ${what}. Nothing was changed. Your text: «${text}»`;
}

/** The error of a `value` refusal whose writer brings its editor back with the typed text (`seenAgain`). It is not
 *  shown: that writer says what happened itself, with the value as it is now (`againText`), or keeps the text in a
 *  toast when no editor can come back (`staleText`). */
export const VALUE_NOW_OTHER = "Not applied: the value was changed elsewhere while you typed. Nothing was changed.";

/** What the editor that comes back says: the value as it is now, and the one press that puts the typed text over it. */
export function againText(now: string): string {
  return `Not applied yet: the value was changed elsewhere while you typed and is now «${now}». Your text is back in the cell: Enter puts it over «${now}», Escape leaves «${now}».`;
}

/** A read of one row of a list, unfiltered and unsorted, asked for at its place (`api.tableView(id, list, place, 1, "", [])`). */
interface RowRead {
  tableRevision: number;
  shape: number;
  columns: readonly { step: string | number | null }[];
  rows: readonly { index: number; cells: readonly { text: string }[] }[];
}

/**
 * After a `value` refusal: what an editor at `path` comes back on, from a read of its row made after the refusal.
 * `text` is the value as it is now and `seen` what that read saw, so the next commit is checked against it.
 *
 * Null when the row read cannot be known to be the one the editor opened on: `opened` (what the page saw then) is
 * absent, the rows' shape is another one than then (Rust refused for the value alone, so it was the same at the
 * refusal: a row added or removed since can have put another row at that place), the place is not a row number, or
 * the read holds no such row or column. Then no editor comes back and the typed text stays in a toast.
 */
export function seenAgain(opened: Seen | undefined, path: readonly (string | number)[], read: RowRead): { seen: Seen; text: string } | null {
  const place = path[path.length - 2];
  const field = path[path.length - 1];
  if (!opened || typeof place !== "number" || field === undefined || read.shape !== opened.shape) return null;
  const row = read.rows[0];
  const column = read.columns.findIndex((c) => c.step === field);
  const text = row?.index === place ? row.cells[column]?.text : undefined;
  return text === undefined ? null : { seen: seenAt(read, text), text };
}

/** The counts of the view each row shown was read with. A row kept from an older read (its values the same) gets the
 *  newer read's: it was seen again. */
const readAt = new WeakMap<object, { revision: number; shape: number }>();

/** Notes that `rows` were read with the view `at`. */
export function stampRows(rows: readonly object[], at: Counts): void {
  const counts = seenAt(at);
  for (const row of rows) readAt.set(row, counts);
}

/** What the page saw of `row` when it was read; `old`: the text of its value an editor opens on. Undefined for a row
 *  no view was noted for: its writer says so (`typedSet` then goes by the table as it is when it writes). */
export function seenOfRow(row: object, old?: string): Seen | undefined {
  const at = readAt.get(row);
  return at && seenAt(at, old);
}

/** The read an act on many rows names its rows on, or a refusal while the list has not been read yet: Rust takes no
 *  such act without it. */
export function mustSee(seen: Seen | undefined): Seen {
  if (!seen) throw new Error("The list is still being read: nothing was changed. Do it once more.");
  return seen;
}

/** The oldest of the reads given, by the table's revision; none: nothing was read yet. */
export function oldestRead(reads: Iterable<Seen>): Seen | undefined {
  let oldest: Seen | undefined;
  for (const read of reads) if (!oldest || read.revision < oldest.revision) oldest = read;
  return oldest;
}
