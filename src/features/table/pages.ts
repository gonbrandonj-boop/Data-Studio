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
