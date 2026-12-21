// The tabs that were open when the studio last ran: the clients, their tables and the table files, by their places on
// the disk, kept in the browser's store. Home offers to open them again; nothing opens by itself (an open client holds
// its files), and what is no longer there is left out with its reason. Pure.

export type KeptTab =
  | { kind: "client"; path: string; folder: boolean }
  | { kind: "table"; client: string; folder: boolean; name: string }
  | { kind: "file"; path: string };

export const SESSION_KEPT = "studio.session";
/** The most tabs kept: a run with more keeps its first ones. */
export const SESSION_MOST = 12;
const MOST_LENGTH = 1024;
const VERSION = 1;

interface OpenTab {
  kind: string;
  archiveId?: number;
  tableId?: number;
}
interface Open {
  tabs: readonly OpenTab[];
  archives: Record<number, { path: string; client?: { folder: boolean } | null } | undefined>;
  tables: Record<number, { archiveId: number; title: string; file: string | null } | undefined>;
}

const same = (a: KeptTab, b: KeptTab): boolean => JSON.stringify(a).toLowerCase() === JSON.stringify(b).toLowerCase();

/** What of the open tabs can be opened again: a client, a table of one (after its client), a table file. In the order
 *  of the tabs, each once. */
export function sessionOf(s: Open): KeptTab[] {
  const out: KeptTab[] = [];
  const add = (t: KeptTab) => void (out.some((o) => same(o, t)) || out.push(t));
  for (const tab of s.tabs) {
    if (tab.kind === "archive" && tab.archiveId !== undefined) {
      const a = s.archives[tab.archiveId];
      if (a?.client) add({ kind: "client", path: a.path, folder: a.client.folder });
    } else if (tab.kind === "table" && tab.tableId !== undefined) {
      const t = s.tables[tab.tableId];
      if (!t) continue;
      if (t.file) add({ kind: "file", path: t.file });
      else {
        const a = s.archives[t.archiveId];
        if (!a?.client) continue;
        add({ kind: "client", path: a.path, folder: a.client.folder });
        add({ kind: "table", client: a.path, folder: a.client.folder, name: t.title });
      }
    }
  }
  return out.slice(0, SESSION_MOST);
}

export const sessionToKeep = (tabs: readonly KeptTab[]): string => JSON.stringify({ v: VERSION, tabs });

const text = (v: unknown): v is string => typeof v === "string" && v.length > 0 && v.length <= MOST_LENGTH;

function keptTab(v: unknown): KeptTab | null {
  if (typeof v !== "object" || v === null) return null;
  const t = v as Record<string, unknown>;
  if (t.kind === "client" && text(t.path)) return { kind: "client", path: t.path, folder: t.folder === true };
  if (t.kind === "table" && text(t.client) && text(t.name)) return { kind: "table", client: t.client, folder: t.folder === true, name: t.name };
  if (t.kind === "file" && text(t.path)) return { kind: "file", path: t.path };
  return null;
}

/** The tabs in `kept`, which may hold anything: what `sessionToKeep` wrote, each once, no more than are kept; a table
 *  whose client is not among them is left out. Anything else is none. */
export function sessionFromKept(kept: string | null): KeptTab[] {
  let value: unknown = null;
  try {
    value = kept === null ? null : JSON.parse(kept);
  } catch {
    // Not what was written: none, then.
  }
  if (typeof value !== "object" || value === null) return [];
  const { v, tabs } = value as { v?: unknown; tabs?: unknown };
  if (v !== VERSION || !Array.isArray(tabs)) return [];
  const out: KeptTab[] = [];
  for (const raw of tabs.slice(0, SESSION_MOST * 4)) {
    const t = keptTab(raw);
    if (!t || out.some((o) => same(o, t))) continue;
    if (t.kind === "table" && !out.some((o) => o.kind === "client" && o.path.toLowerCase() === t.client.toLowerCase())) continue;
    out.push(t);
  }
  return out.slice(0, SESSION_MOST);
}

const count = (n: number, one: string) => `${n} ${one}${n === 1 ? "" : "s"}`;
/** "1 client, 2 tables", for the offer. */
export function sessionWords(tabs: readonly KeptTab[]): string {
  const clients = tabs.filter((t) => t.kind === "client").length;
  const tables = tabs.length - clients;
  return [clients && count(clients, "client"), tables && count(tables, "table")].filter(Boolean).join(", ");
}

const lastName = (path: string): string => path.replace(/[\\/]+$/, "").split(/[\\/]/).pop() ?? path;
/** A kept tab, as the offer lists it: a client by its folder, a table by its file. */
export function sessionName(t: KeptTab): string {
  if (t.kind === "table") return lastName(t.name);
  const name = lastName(t.path);
  // A client is its data.sah: its folder says which client.
  return t.kind === "client" && !t.folder ? lastName(t.path.slice(0, t.path.length - name.length)) || name : name;
}

const norm = (path: string): string => path.replace(/\//g, "\\").replace(/^\\+/, "").toLowerCase();
/** Whether a client's file is the one a kept table names. `name` is the file's whole place inside the client, as the
 *  client lists it (`EntryRow.name`: "Item\\Item.SData"). */
export const isEntry = (row: { name: string }, wanted: string): boolean => norm(row.name) === norm(wanted);

/** What the store keeps as the run goes: nothing while the run has opened nothing (the tabs of the run before stay on
 *  offer), then the open tabs as they are, down to none when the last is closed. */
export function keepNow(open: readonly KeptTab[], everOpened: boolean): readonly KeptTab[] | null {
  return open.length > 0 || everOpened ? open : null;
}
