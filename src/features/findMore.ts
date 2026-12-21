// What Find (Ctrl+K) offers beside the open tabs: the studio's commands (commandRules.ts), files, the records of the
// open clients by name or number whether or not their table is open (legacy/find_records.rs), and the rows of the
// other open tables.
import { api, errorMessage, type ListInfo, type RowView, type TableInfo } from "../lib/api";
import { shownKey } from "../lib/format";
import { byWord } from "../lib/places";
import { keyOf, rowOf } from "../lib/rowKey";
import { openStart, showTable, tableTitle, useApp } from "../stores/app";
import { openClientFile } from "./legacy/openFile";
import { openRecord, type Named } from "../lib/openRecord";
import { commandsFound } from "./commands";
import { KIND_NAME, RECORD_KINDS, WHY, keysAsked, kindsAsked, nameQuery, numberedRow, offers, rankFiles, recordId, type FileHit, type FoundBy, type RecordKind, type Scope } from "./findRules";

export interface Found {
  name: string;
  kind: string;
  id: string;
  open: () => unknown;
  /** Why it was found, in a word (a record: by its number, its whole name, a word of it). */
  why?: string;
  /** Why it cannot be done now (a command): shown beside it, and choosing it only says so. */
  off?: string | null;
  /** Where it is from, in full, for a pointer resting on it: the client, the episodes its format is of, its path. */
  where?: string;
  /** The same record found twice shows once (`sameRecord`). */
  same?: string;
  /** Where a record is, for a page that shows it itself (Quick edit). */
  at?: { archiveId: number; named: Named };
}

/** Files shown at a time, and asked for in each client to choose them from: its best matches. */
export const MOST_FILES = 20;
const LOOKED_AT = 200;

const NO_COMMANDS = "[role=dialog], [role=tab], [role=row], [role=listbox], [role=grid], li, nav[aria-label=Folders], [data-window]";
/** Characters: a card or a row made of a button says more than a command does. */
const LONGEST = 60;

/** What a button says, without its key hint. */
const saidBy = (b: HTMLButtonElement): string => (b.ariaLabel ?? [...b.childNodes].map((n) => (n instanceof Element && n.ariaHidden === "true" ? "" : n.textContent)).join("")).trim();
const wordsOf = (b: HTMLButtonElement): string => saidBy(b).replace(/(…|\.\.\.)$/, "").trim();

/** The page's own commands: only the buttons their page marks for Find (`data-find`), that are on, and that `offers`
 *  lets through. No button is guessed from what it says. A name two of them have is none: it does not say which. */
function onPage(q: string): Found[] {
  const buttons = new Map<string, HTMLButtonElement | null>();
  for (const b of document.querySelectorAll<HTMLButtonElement>("button[data-find]")) {
    const name = wordsOf(b);
    if (!name || name.length > LONGEST || b.closest(NO_COMMANDS) || !b.checkVisibility()) continue;
    buttons.set(name, buttons.has(name) ? null : b);
  }
  return [...buttons].flatMap(([name, b]) => (b && isOn(b) && offers(saidBy(b), false, true) && byWord(name, q) ? [{ name, kind: "On this page", id: "", open: () => press(name, b) }] : []));
}

/** The commands `text` finds: the studio's own (each says why when it cannot run now), then the page's. `all`: the
 *  commands were asked for (`>`), so nothing typed lists every one; else a letter or a number finds none. */
export function commands(text: string, all = false): Found[] {
  if (!all && (text.length < 2 || /^\d+$/.test(text))) return [];
  const own = commandsFound(text).map((c) => ({ name: c.label, kind: c.scope, id: c.off ?? "", open: c.run, off: c.off }));
  return [...own, ...(text ? onPage(text) : [])];
}

const isOn = (b: HTMLButtonElement) => b.isConnected && !b.disabled && b.ariaDisabled !== "true" && b.checkVisibility();

function press(name: string, b: HTMLButtonElement): void {
  if (isOn(b) && wordsOf(b) === name) b.click();
  else useApp.getState().toast("warn", `${name} is not there any more`);
}

/** The files of the open clients whose path holds `q`. `problem`: what was not searched,
 *  and why; the files of the others are there. */
export async function files(q: string): Promise<{ files: Found[]; problem?: string }> {
  if (q.length < 2) return { files: [] };
  const { archives } = useApp.getState();
  const query = { text: q, offset: 0, limit: LOOKED_AT, sort: "match" as const };
  const problems: string[] = [];
  const orNone = async <T>(what: string, hits: Promise<T[]>, isOpen = () => true): Promise<T[]> =>
    hits.catch((e: unknown) => {
      if (isOpen()) problems.push(`${what} was not searched: ${errorMessage(e)}`); // one closed meanwhile has no files
      return [];
    });
  const pages = await Promise.all([
    ...Object.values(archives).map((a) => orNone(a.path, api.archiveEntries(a.id, query).then((page): FileHit[] => page.rows.map((r) => ({ ...r, archiveId: a.id }))), () => a.id in useApp.getState().archives)),
  ]);
  const files = rankFiles(pages.flat(), q)
    .slice(0, MOST_FILES)
    .map((f) => ({ name: f.name.split(/[\\/]/).pop()!, kind: "File", id: f.folder, open: () => openClientFile(f.archiveId, f) }));
  return { files, problem: problems.join("\n") || undefined };
}

/** Records of the open tables shown for a name; each list is asked for that many plus one, which tells there are more
 *  (a word is in other texts too, so a row asked for may not be shown: `more` says so then). */
const MOST_NAMED = 30;
const NAMED_IN = MOST_NAMED + 1;

/** The rows of the open tables the number `q` names, or whose name holds `q`. `more`: some were left out, or some rows
 *  were not looked at. */
export async function records(q: string): Promise<{ records: Found[]; more: boolean }> {
  const ask = /^\d{1,15}$/.test(q) ? numbered : named;
  const asks = Object.values(useApp.getState().tables).flatMap((t) => t.lists.map((l) => ask(t, l, q).catch(() => NONE))); // a table closed meanwhile has no rows
  const all = await Promise.all(asks);
  const found = all.flatMap((a) => a.hits);
  return { records: found.slice(0, MOST_NAMED), more: found.length > MOST_NAMED || all.some((a) => a.more) };
}

type Hits = { hits: Found[]; more: boolean };
const NONE: Hits = { hits: [], more: false };

/** `key`: what finds the row in its list, its place where no one field does. */
function hitOf(info: TableInfo, list: ListInfo, row: RowView, key: number | string): Found {
  const item = info.schemaId === "ITEM" && list.field === "items" && Number.isInteger(Number(key));
  const focus = { path: [list.field], key, row: row.index };
  return { name: row.name || row.label, kind: tableTitle(info), id: shownKey(item ? "item" : "", item ? Number(key) : key), open: () => void showTable(info, openStart(), true, undefined, undefined, focus), same: sameRecord(info.archiveId, row.name || row.label, key) };
}

async function named(info: TableInfo, list: ListInfo, q: string): Promise<Hits> {
  const ask = nameQuery(q);
  if (!ask) return NONE;
  const head = await api.tableView(info.tableId, [list.field], 0, NAMED_IN, ask, []);
  const hits = head.rows.flatMap((r) => {
    if (r.namePlaceholder || !r.name?.toLowerCase().includes(q.toLowerCase())) return [];
    const key = head.identity && "field" in head.identity ? keyOf(head, r)?.key : r.index;
    return key === undefined ? [] : [hitOf(info, list, r, key)]; // a key no filter finds
  });
  return { hits, more: head.matched > head.rows.length };
}

async function numbered(info: TableInfo, list: ListInfo, q: string): Promise<Hits> {
  const ask = numberedRow(list.identity, q, info.schemaId === "ITEM" && list.field === "items");
  if (!ask) return NONE;
  const head = "row" in ask ? await api.tableView(info.tableId, [list.field], ask.row, 1, "", []) : await api.tableView(info.tableId, [list.field], 0, 5, `${ask.field}=${ask.key}`, []);
  const row = "row" in ask ? head.rows.find((r) => r.index === ask.row) : rowOf({ ...ask, name: "" }, head);
  return row ? { hits: [hitOf(info, list, row, "row" in ask ? ask.row : Number(ask.key))], more: false } : NONE;
}

/** What tells that a row of an open table and a record of its client are one: the client, the name and the key. */
const sameRecord = (archiveId: number, name: string, key: number | string): string => `${archiveId}|${name.toLowerCase()}|${Number(key)}`;

/** A client as its tab calls it, else its path. */
const nameOf = (a: { id: number; path: string }): string => useApp.getState().tabs.find((t) => t.kind === "archive" && t.archiveId === a.id)?.title ?? a.path;

const BY_ORDER: readonly FoundBy[] = ["key", "whole", "start", "word", "part"];

/** The records of the open old clients that `text` names by number or by name under `scope`, whether or not their
 *  table is open in a tab. The best reason first, then the clients as they were opened. `late`: some client's names
 *  are not read yet, or changed since: ask again with `read`, which reads them first (a second or two, once).
 *  `problem`: what was not searched, and why; the records of the others are there. `only`: that client alone (Quick
 *  edit, which is of the client in front). */
export async function clientRecords(scope: Scope, text: string, read = false, only?: number): Promise<{ records: Found[]; more: boolean; late: boolean; problem?: string }> {
  const kinds = kindsAsked(scope);
  const keys = keysAsked(scope, text);
  const named = text.length >= 2 ? text : "";
  const clients = Object.values(useApp.getState().archives).filter((a) => a.client && (only === undefined || a.id === only));
  if (!kinds.length || (!keys.length && !named) || !clients.length) return { records: [], more: false, late: false };
  const problems: string[] = [];
  const several = clients.length > 1;
  const asked = await Promise.all(
    clients.map((a) =>
      api.legacyFindRecords(a.id, kinds, keys.map((k) => [k.target, k.key]), named, read).then(
        (found) => ({ a, found }),
        (e: unknown) => {
          if (a.id in useApp.getState().archives) problems.push(`${nameOf(a)} was not searched: ${errorMessage(e)}`); // one closed meanwhile has no records
          return null;
        },
      ),
    ),
  );
  const all = asked.flatMap((r) => (r ? r.found.hits.map((hit) => ({ hit, a: r.a })) : []));
  for (const r of asked) if (r?.found.failed) problems.push(`${nameOf(r.a)}: ${r.found.failed}`);
  const records = all
    .sort((x, y) => BY_ORDER.indexOf(x.hit.by) - BY_ORDER.indexOf(y.hit.by))
    .map(({ hit, a }): Found => {
      const kind = hit.target as RecordKind;
      const id = recordId(kind, hit.key);
      return {
        name: hit.name || `${KIND_NAME[kind]} ${id}`,
        kind: KIND_NAME[kind],
        id: several ? `${id} · ${a.client?.name || nameOf(a)}` : id,
        where: [a.client?.name, a.client?.profile?.name, a.path].filter(Boolean).join(" · "),
        why: WHY[hit.by],
        same: sameRecord(a.id, hit.name, hit.key),
        at: { archiveId: a.id, named: { target: hit.target, key: hit.key } },
        open: () => openRecord(a.id, { target: hit.target, key: hit.key }, `${hit.name || KIND_NAME[kind]} (${id})`).catch((e: unknown) => useApp.getState().toast("error", errorMessage(e))),
      };
    });
  return { records, more: asked.some((r) => r?.found.more), late: asked.some((r) => r?.found.late), problem: problems.join("\n") || undefined };
}

/** `rows` without those `first` already has: a record of a client found in its open table too shows once. */
export function withoutSame(first: Found[], rows: Found[]): Found[] {
  const have = new Set(first.flatMap((f) => (f.same ? [f.same] : [])));
  return rows.filter((r) => !r.same || !have.has(r.same));
}

/** Has the open clients' names read, behind Find as it opens: nothing waits for it, and a failure shows when a search
 *  needs the names. */
export function warm(): void {
  for (const a of Object.values(useApp.getState().archives)) if (a.client) void api.legacyFindRecords(a.id, RECORD_KINDS, [], "", true).catch(() => undefined);
}
