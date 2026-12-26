// Review all: the open documents with unsaved work in the clients they are of, where each one's save goes, and what
// is said of the ticks. Pure: types only.

/** One open document with unsaved work. `client`: the open client it is of, by its number; null: a file of its own. */
export interface Doc {
  key: string;
  title: string;
  kind: "table" | "other";
  tableId: number | null;
  client: number | null;
  /** A table opened from a file on the disk: its path. */
  file: string | null;
  /** How many changes a table holds since its last save; null: not counted (another kind of document). */
  unsaved: number | null;
  /** Why it cannot be saved from here, or null. */
  locked: string | null;
}

export interface Group {
  client: number | null;
  name: string;
  docs: Doc[];
}

export const OUTSIDE = "Files that are not in an open client";

/** The documents in the order of their tabs, under their clients in the order the clients first appear. Two clients
 *  named alike stay two groups: `names` says what tells them apart. */
export function groupsOf(docs: readonly Doc[], names: Readonly<Record<number, string>>): Group[] {
  const groups: Group[] = [];
  for (const d of docs) {
    const client = d.client !== null && d.client in names ? d.client : null;
    let g = groups.find((x) => x.client === client);
    if (!g) groups.push((g = { client, name: client === null ? OUTSIDE : names[client]!, docs: [] }));
    g.docs.push(d);
  }
  // Files of no client are listed last.
  return [...groups.filter((g) => g.client !== null), ...groups.filter((g) => g.client === null)];
}

/** What each open client is called here. Two that are named alike are told apart by where they are on the disk. */
export function clientNames(clients: readonly { id: number; name: string; path: string }[]): Record<number, string> {
  return Object.fromEntries(clients.map((c) => [c.id, clients.filter((o) => o.name === c.name).length > 1 ? `${c.name} (${c.path})` : c.name]));
}

/** Whether a client's path is that of its archive (data.sah, data.saf, data.spk); otherwise it is an extracted folder. */
export const isArchivePath = (path: string): boolean => /\.(sah|saf|spk)$/i.test(path);

/** Where a document's save writes, in words. A save here is the document's own save: it writes nowhere else.
 *  `folder`: the client is an extracted folder, which has no data.sah. */
export function goesTo(d: Pick<Doc, "kind" | "file">, clientName: string | null, folder = false): string {
  if (d.kind !== "table") return "Saved by its own editor, as its Save button does.";
  if (d.file) return `Its file on the disk: ${d.file}`;
  return `The change list of ${clientName ?? "its client"}. ${folder ? "The folder's files get" : "data.sah and data.saf get"} it when you save that list.`;
}

/** The open clients with values typed for their server's database that wait for their own review, as Review all and
 *  Save all's summary name them: by client, how many monsters. `drafts`: by client, then by monster. A client that
 *  is no longer open is named by its number, so that nothing that waits is left out. */
export function serverWaiting(drafts: Readonly<Record<number, Readonly<Record<number, unknown>>>>, names: Readonly<Record<number, string>>): { id: number; client: string; monsters: number }[] {
  return Object.entries(drafts)
    .map(([id, of]) => ({ id: Number(id), client: names[Number(id)] ?? `A client that is not open (${id})`, monsters: Object.keys(of).length }))
    .filter((w) => w.monsters > 0);
}

export const SERVER_NOT_HERE = "Not saved from here, and never sent with Save all: it is sent only from Review changes of this client's Monster table, after its own review.";

/** The documents ticked at first: every one that can be saved from here. */
export const tickedAtFirst = (docs: readonly Doc[]): string[] => docs.filter((d) => !d.locked).map((d) => d.key);

const n = (count: number, one: string): string => `${count.toLocaleString("en-US")} ${one}${count === 1 ? "" : "s"}`;

/** The ticks in a sentence. */
export function ticksSaid(docs: readonly Doc[], ticked: ReadonlySet<string>): string {
  const on = docs.filter((d) => !d.locked && ticked.has(d.key));
  const changes = on.reduce((sum, d) => sum + (d.unsaved ?? 0), 0);
  const left = docs.length - on.length;
  const clients = new Set(on.map((d) => d.client)).size;
  const first = on.length ? `${n(on.length, "document")}${clients > 1 ? ` of ${clients} clients` : ""} would be saved${changes ? `, with ${n(changes, "change")} in tables` : ""}` : "Nothing is ticked";
  return `${first}${left ? `; ${n(left, "document")} ${left === 1 ? "stays" : "stay"} unsaved` : ""}.`;
}

export const UNTICKED = "You left it unticked: it is still unsaved.";

/** A table's listed changes under the record each is in, in the order they come: the record's line once, then its
 *  fields. Changes of one record that do not follow each other stay apart, so the list keeps the table's own order. */
export function byRecord<C>(changes: readonly C[], record: (c: C) => string): { record: string; changes: C[] }[] {
  const out: { record: string; changes: C[] }[] = [];
  for (const c of changes) {
    const name = record(c);
    const last = out.at(-1);
    if (last && last.record === name) last.changes.push(c);
    else out.push({ record: name, changes: [c] });
  }
  return out;
}
