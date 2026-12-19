import type { RowView } from "../../lib/api";

// A refetched page keeps the old object for every row that did not change, so memoised rows skip their render.
export function shareRows<T>(old: T[] | undefined, fresh: T[], same: (a: T, b: T) => boolean): T[] {
  return fresh.map((f, i) => (old?.[i] !== undefined && same(old[i] as T, f) ? (old[i] as T) : f));
}

/** The names every page shown was found by (`GridView.names`); while some are read again, those of a page that is not yet
 *  as the one read `last`, so an act on it is refused. */
export const namesShown = (pages: Iterable<string | undefined>, last: string | undefined) => [...pages].find((n) => n !== last) ?? last;

/**
 * What to do with a page response. `stored` is the request number the cached page came from, `req` this response's own
 * (numbers only grow), `latestKey` whether it was asked under the newest view key. Responses may complete out of order:
 * one older than what is stored is dropped, and an older failure must not show an error.
 */
type PageOutcome = "store" | "stale" | "drop" | "error" | "ignore";
export function pageOutcome(stored: number | undefined, req: number, ok: boolean, latestKey: boolean): PageOutcome {
  const older = stored !== undefined && stored > req;
  if (!ok) return older ? "ignore" : "error";
  return older ? "drop" : latestKey ? "store" : "stale";
}

/** Same own keys holding the same values (`===`); `skip`'s keys are left out on both sides. */
function sameFlat(a: object, b: object, skip: readonly string[] = []): boolean {
  const x = a as Record<string, unknown>, y = b as Record<string, unknown>;
  let n = 0;
  for (const k in x) {
    if (skip.includes(k)) continue;
    n++;
    if (x[k] !== y[k] || !(k in y)) return false;
  }
  for (const k in y) if (!skip.includes(k)) n--;
  return n === 0;
}

const NESTED = ["cells", "icon"];

/** Whether a refetched row reads as the cached one: its fields, icon and cells compared one level deep, without the
 *  strings JSON.stringify would build for every row of every page. */
export function sameRow(a: RowView, b: RowView): boolean {
  if (a.cells.length !== b.cells.length) return false;
  if (!sameFlat(a, b, NESTED) || (a.icon !== b.icon && !(a.icon && b.icon && sameFlat(a.icon, b.icon)))) return false;
  return a.cells.every((c, i) => sameFlat(c, b.cells[i] as object));
}

/** After an edit, or rows found by other names: the cached `pages` the grid shows are read again, the others are
 *  dropped (read when scrolled back to) rather than fetched off the screen. */
export function refetchPlan(pages: Iterable<number>, inView: ReadonlySet<number>): { refetch: number[]; drop: number[] } {
  const refetch: number[] = [], drop: number[] = [];
  for (const p of pages) (inView.has(p) ? refetch : drop).push(p);
  return { refetch, drop };
}
