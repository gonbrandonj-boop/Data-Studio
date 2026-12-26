// What is saved and still not in a client: the changes kept in an open client's change list, which only Save on the
// client's Files page writes into its own files (legacy/ClientChanges.tsx). Save all does not write them, so the
// frame says they wait. Pure.

/** One open client whose change list holds something. */
export interface WaitingList {
  /** The client's archive id. */
  id: number;
  /** Its own tab. */
  key: string;
  title: string;
  /** How many changes its list holds. */
  rows: number;
  /** Their size as kept, in bytes. */
  bytes: number;
}

interface Open {
  tabs: readonly { key: string; kind: string; title: string; archiveId?: number }[];
}
type Lists = Record<number, { rows: readonly unknown[]; bytes: number } | undefined>;

/** The open clients with changes waiting, in the order of their tabs. A client without a tab is not open. */
export const waitingLists = (s: Open, lists: Lists): WaitingList[] =>
  s.tabs.flatMap((t) => {
    const list = t.kind === "archive" && t.archiveId !== undefined ? lists[t.archiveId] : undefined;
    return list && list.rows.length > 0 ? [{ id: t.archiveId!, key: t.key, title: t.title, rows: list.rows.length, bytes: list.bytes }] : [];
  });

/** All of them counted. */
export const waitingCount = (s: Open, lists: Lists): number => waitingLists(s, lists).reduce((n, w) => n + w.rows, 0);
