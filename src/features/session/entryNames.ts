// A tab of a client's file names its file by its place in the client's list, which is another place the next time the
// client is opened. What is kept for the next run (features/workspace/lastSession.ts) names the file by its whole name
// in the client instead: this asks the client for it, once per tab and place, and remembers the answer while the tab
// is open.
import { api } from "../../lib/api";

type Known = { archiveId: number; entry: number; name?: string; unread?: true };
const known = new Map<string, Known>();

/** The whole name of tab `key`'s file in its client, once it is known; null when the client could not say it (the
 *  tab then cannot be named for the next start, and what is kept says so). */
export const entryName = (key: string): string | undefined | null => (known.get(key)?.unread ? null : known.get(key)?.name);

/** Asks for the names that are not known yet (`ask`: the tabs that name a file by its place, each with the place it
 *  has now: Refresh can move a file) and forgets the tabs that are no longer among `open`. `changed`: called once a
 *  name arrives or could not be read. One that could not be read is asked for again only at another place. */
export function learnNames(ask: readonly { key: string; archiveId: number; entry: number }[], open: readonly { key: string }[], changed: () => void): void {
  const keys = new Set(open.map((t) => t.key));
  for (const key of known.keys()) if (!keys.has(key)) known.delete(key);
  for (const { key, archiveId, entry } of ask) {
    const was = known.get(key);
    if (was && was.archiveId === archiveId && was.entry === entry) continue;
    const now: Known = { archiveId, entry };
    known.set(key, now);
    void api.archiveEntryDetail(archiveId, entry).then(
      (d) => {
        // The tab closed, or its file moved meanwhile: this answer is of another place.
        if (known.get(key) !== now) return;
        now.name = d.name;
        changed();
      },
      () => {
        if (known.get(key) !== now) return;
        now.unread = true;
        changed();
      },
    );
  }
}
