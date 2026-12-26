// The change centre (Direction D v31's `center27`): Review all as a page under the title line. What it lists (the
// open documents with unsaved work, each client's change list that holds something, the values that wait for a
// server's database), by which kind of work and which client it can be narrowed, and what its find box finds. Pure.

/** A kind of work the page can be narrowed to. */
export type Work = "all" | "attention" | "tables" | "documents" | "lists" | "server";

/** One thing the page lists. `attention`: it cannot go on as it is (a document that cannot be saved from here, a
 *  change list that was refused or lost a file). `client`: the open client it is of; null: a file of no client. */
export interface Item {
  id: string;
  work: Exclude<Work, "all" | "attention">;
  client: number | null;
  attention: boolean;
}

export const WORKS: readonly { id: Work; label: string; hint: string }[] = [
  { id: "all", label: "All work", hint: "Everything that is not in a client's files yet" },
  { id: "attention", label: "Needs attention", hint: "What cannot be saved as it is: a read-only document, a change list that was refused or lost a file" },
  { id: "tables", label: "Tables", hint: "Open tables with changes since their last save" },
  { id: "documents", label: "Other documents", hint: "Open models, textures, sounds and other documents with unsaved work" },
  { id: "lists", label: "Change lists", hint: "Saved, and waiting in a client's change list until that list is saved into the client" },
  { id: "server", label: "Server values", hint: "Values typed for a server's database, which wait for their own review" },
];

/** Every client: the page is not narrowed to one. */
export const EVERY = "every";
export type ClientPick = number | null | typeof EVERY;

export const inWork = (i: Item, work: Work): boolean => work === "all" || (work === "attention" ? i.attention : i.work === work);
export const inClient = (i: Item, client: ClientPick): boolean => client === EVERY || i.client === client;
export const shownItems = <T extends Item>(items: readonly T[], work: Work, client: ClientPick): T[] => items.filter((i) => inWork(i, work) && inClient(i, client));

/** How many items each kind of work holds, of the client picked. */
export function workCounts(items: readonly Item[], client: ClientPick): Record<Work, number> {
  const of = items.filter((i) => inClient(i, client));
  return Object.fromEntries(WORKS.map((w) => [w.id, of.filter((i) => inWork(i, w.id)).length])) as Record<Work, number>;
}

/** The clients that hold something, in the order they first appear, with how many items of the work picked; files
 *  of no client last. */
export function clientCounts(items: readonly Item[], work: Work): { client: number | null; count: number }[] {
  const out: { client: number | null; count: number }[] = [];
  for (const i of items) {
    let c = out.find((o) => o.client === i.client);
    if (!c) out.push((c = { client: i.client, count: 0 }));
    if (inWork(i, work)) c.count += 1;
  }
  return [...out.filter((o) => o.client !== null), ...out.filter((o) => o.client === null)];
}

/** Whether a client's change list needs a look before it can be saved: its last save was refused, a change no
 *  longer finds its file, or a save that ended early left files beside the client. */
export const listNeedsLook = (l: { refused: string | null; leftovers: readonly string[]; rows: readonly { lost: string | null }[] }): boolean =>
  l.refused !== null || l.leftovers.length > 0 || l.rows.some((r) => r.lost !== null);

/** Whether every word typed in the find box is in one of the texts, whatever the case. Nothing typed finds all. */
export function finds(texts: readonly (string | null | undefined)[], typed: string): boolean {
  const hay = texts.map((t) => (t ?? "").toLowerCase());
  return typed.toLowerCase().split(/\s+/).filter(Boolean).every((w) => hay.some((h) => h.includes(w)));
}

/** What the find box leaves of a list (a table's listed changes, the lines of a change list), each with its place in
 *  the list. A word may be in the name of what holds the list and another in the line: the name alone finds all. */
export function foundChanges<C>(changes: readonly C[], texts: (c: C) => (string | null)[], title: string, typed: string): { change: C; at: number }[] {
  return changes.map((change, at) => ({ change, at })).filter(({ change }) => finds([title, ...texts(change)], typed));
}

/** Whether the find box leaves a table on the page: one of its listed changes was found (its name finds them all).
 *  A table whose list is not read yet stays, and so does one that holds more changes than are listed: what was
 *  typed may be in a change that is not listed here, and the page must not say that nothing holds it. */
export const tableStays = (t: { read: boolean; found: number; more: boolean }, typed: string): boolean => !typed.trim() || !t.read || t.more || t.found > 0;

const entries = (count: number): string => `${count.toLocaleString("en-US")} ${count === 1 ? "entry" : "entries"}`;

/** Under the page's heading: how much of all the work is shown, and of whom. */
export function headSaid(shown: number, all: number, client: string | null): string {
  if (all === 0) return "Nothing waits: every open document is saved and no change list holds anything.";
  return `${shown === all ? entries(all) : `${shown.toLocaleString("en-US")} of ${entries(all)}`} · ${client ?? "All clients"}`;
}

/** What the page says where the work and client picked, or the find box, leave nothing. */
export function nothingSaid(work: Work, typed: string): string {
  if (typed.trim()) return `Nothing here holds "${typed.trim()}". The find box looks in names, fields and values, before and after.`;
  const what: Record<Work, string> = {
    all: "Nothing waits here.",
    attention: "Nothing needs attention: everything listed can be saved as it is.",
    tables: "No open table has changes since its last save.",
    documents: "No other open document has unsaved work.",
    lists: "No change list holds anything: what was saved is in its client's files.",
    server: "No value waits for a server's database.",
  };
  return what[work];
}
