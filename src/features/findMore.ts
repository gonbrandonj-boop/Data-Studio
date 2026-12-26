// What Find (Ctrl+K) offers beside the open tabs: the studio's commands (commandRules.ts), files, the records of the
// open clients by name or number whether or not their table is open (legacy/find_records.rs), and the rows of the
// other open tables.
import { api, errorMessage, type ListInfo, type RowView, type TableInfo } from "../lib/api";
import { shownKey } from "../lib/format";
import { byWord } from "../lib/places";
import { keyOf, rowOf } from "../lib/rowKey";
import { openStart, showTable, tableTitle, useApp } from "../stores/app";
import { openClientFile } from "./legacy/openFile";
import { frontClient } from "./legacy/shownRoots";
import { openRecord, type Named } from "../lib/openRecord";
import { ensureIndexed, graphApi, isCurrent, type TextHit } from "../lib/legacy/graph";
import { openLine } from "./checks/store";
import { commandsFound } from "./commands";
import { clientsAsked, type Ask, type Fresh } from "./findAsk";
import { KIND_NAME, RECORD_KINDS, WHY, fileStands, fileWhy, frontFirst, keysAsked, kindsAsked, nameQuery, numberedRow, offers, rankFiles, recordId, toldApart, type FileHit, type FoundBy, type Listed, type RecordKind, type Scope } from "./findRules";
import { invoke } from "@tauri-apps/api/core";
import { unsavedTabs } from "./saveAll/documents";
import { askFileUses, askUses } from "./uses/ask";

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
  /** How what the row shows stands, when it is not the client's saved file: an open table's unsaved edits, or the
   *  change list's copy. */
  fresh?: Exclude<Fresh, "saved">;
  /** How it stands is not known (a file whose client's change list could not be read whole): it is neither saved
   *  nor not, and no `is:` finds it. */
  notKnown?: true;
  /** What else can be done with a record: what uses it (Alt+Enter), and the same record in the other open clients
   *  (Ctrl+Enter). */
  uses?: () => unknown;
  compare?: () => unknown;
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
 *  and why; the files of the others are there. `fresh`: only the files that stand so (and those whose standing is not
 *  known, which the list counts apart): they are chosen before the list is cut to its first ones, so that a file is
 *  never left out because twenty others had a better name. */
export async function files(q: string, only?: readonly number[], fresh: Fresh | null = null): Promise<{ files: Found[]; problem?: string }> {
  if (q.length < 2) return { files: [] };
  const archives = frontFirst(Object.values(useApp.getState().archives).filter((a) => !only || only.includes(a.id)), frontClient(useApp.getState()));
  const query = { text: q, offset: 0, limit: LOOKED_AT, sort: "match" as const };
  const problems: string[] = [];
  const orNone = async <T>(what: string, hits: Promise<T[]>, isOpen = () => true): Promise<T[]> =>
    hits.catch((e: unknown) => {
      if (isOpen()) problems.push(`${what} was not searched: ${errorMessage(e)}`); // one closed meanwhile has no files
      return [];
    });
  const pages = await Promise.all([
    ...archives.map((a) => orNone(a.path, api.archiveEntries(a.id, query).then((page): FileHit[] => page.rows.map((r) => ({ ...r, archiveId: a.id }))), () => a.id in useApp.getState().archives)),
  ]);
  const ranked = rankFiles(pages.flat(), q);
  const shown = fresh ? ranked : ranked.slice(0, MOST_FILES);
  // How each file stands: what its client's change list names, and the editors that hold unsaved work. A list that
  // cannot be read leaves its files not known, which is said and never shown as saved.
  const from = [...new Set(shown.map((f) => f.archiveId))];
  const lists = new Map(await Promise.all(from.map(async (id) => [id, await invoke<Listed>("legacy_listed_entries", { id }).catch(() => null)] as const)));
  const s = useApp.getState();
  const dirty = new Set(unsavedTabs(s).flatMap((t) => {
    const table = t.kind === "table" && t.tableId !== undefined ? s.tables[t.tableId] : undefined;
    if (table) return table.file ? [] : [`${table.archiveId}:${table.entry}`];
    const entry = t.entry ?? t.asset?.entry;
    return t.archiveId !== undefined && entry !== undefined ? [`${t.archiveId}:${entry}`] : [];
  }));
  const names = shownClients();
  const several = Object.keys(s.archives).length > 1;
  const files = shown.map((f): Found => {
    const a = s.archives[f.archiveId];
    const client = names[f.archiveId] ?? a?.path ?? "";
    const stands = fileStands(f.index, lists.get(f.archiveId) ?? null, dirty.has(`${f.archiveId}:${f.index}`));
    return {
      name: f.name.split(/[\\/]/).pop()!,
      kind: "File",
      id: several ? `${f.folder} · ${client}` : f.folder,
      why: fileWhy(f, q),
      where: [client, a?.client?.profile?.name, a?.path, f.name].filter(Boolean).join(" · "),
      fresh: stands === "unsaved" || stands === "listed" ? stands : undefined,
      notKnown: stands === "unknown" ? true : undefined,
      open: () => openClientFile(f.archiveId, f),
      uses: () => askFileUses(f.archiveId, f.index, f.name),
    };
  });
  return { files, problem: problems.join("\n") || undefined };
}

/** The open clients and folders as Find names them: two named alike are told apart by the folders they are in. */
export function shownClients(): Record<number, string> {
  return toldApart(Object.values(useApp.getState().archives).map((a) => ({ id: a.id, path: a.path, name: a.client?.name || nameOf(a) })));
}

/** Records of the open tables shown for a name; each list is asked for that many plus one, which tells there are more
 *  (a word is in other texts too, so a row asked for may not be shown: `more` says so then). */
const MOST_NAMED = 30;
const NAMED_IN = MOST_NAMED + 1;

/** The rows of the open tables the number `q` names, or whose name holds `q`. `more`: some were left out, or some rows
 *  were not looked at. */
export async function records(q: string): Promise<{ records: Found[]; more: boolean; problem?: string }> {
  const ask = /^\d{1,15}$/.test(q) ? numbered : named;
  const problems: string[] = [];
  const asks = Object.values(useApp.getState().tables).flatMap((t) =>
    t.lists.map((l) =>
      ask(t, l, q).catch((e: unknown) => {
        // A table closed meanwhile has no rows; one still open that could not be searched is said, never passed over.
        if (t.tableId in useApp.getState().tables) problems.push(`${tableTitle(t)} was not searched: ${errorMessage(e)}`);
        return NONE;
      }),
    ),
  );
  const all = await Promise.all(asks);
  const found = all.flatMap((a) => a.hits);
  return { records: found.slice(0, MOST_NAMED), more: found.length > MOST_NAMED || all.some((a) => a.more), ...(problems.length && { problem: [...new Set(problems)].join("\n") }) };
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

const BY_ORDER: readonly FoundBy[] = ["key", "whole", "start", "word", "part", "near"];

/** The open old clients an ask is of, by id: undefined when it names none, which is all of them. */
export function clientsOf(ask: Pick<Ask, "clients">): number[] | undefined {
  if (!ask.clients.length) return undefined;
  const all = Object.values(useApp.getState().archives).map((a) => ({ id: a.id, path: a.path, name: a.client?.name || nameOf(a) }));
  return clientsAsked(ask, all).map((a) => a.id);
}

/** The open old clients, as Find's chips name them. */
export const clientNames = (): { id: number; name: string }[] => Object.values(useApp.getState().archives).flatMap((a) => (a.client ? [{ id: a.id, name: a.client.name || nameOf(a) }] : []));

/** The records of the open old clients that `text` names by number or by name under `scope`, whether or not their
 *  table is open in a tab. The best reason first, then the clients as they were opened. `late`: some client's names
 *  are not read yet, or changed since: ask again with `read`, which reads them first (a second or two, once).
 *  `problem`: what was not searched, and why; the records of the others are there. `only`: that client alone (Quick
 *  edit, which is of the client in front). `how.exact`: only the number or the whole name; `how.clients`: those clients
 *  alone. Each record says how what it shows stands (`fresh`) when that is not the client's saved file. */
export async function clientRecords(scope: Scope, text: string, read = false, only?: number, how: { exact?: boolean; clients?: readonly number[] } = {}): Promise<{ records: Found[]; more: boolean; late: boolean; problem?: string }> {
  const kinds = kindsAsked(scope);
  const keys = keysAsked(scope, text);
  const named = text.length >= 2 ? text : "";
  const clients = frontFirst(
    Object.values(useApp.getState().archives)
      .filter((a) => a.client && (only === undefined || a.id === only))
      .filter((a) => !how.clients || how.clients.includes(a.id)),
    frontClient(useApp.getState()),
  );
  if (!kinds.length || (!keys.length && !named) || !clients.length) return { records: [], more: false, late: false };
  const problems: string[] = [];
  const several = clients.length > 1;
  const shown = shownClients();
  // Compared with every other open client, whichever of them this search is of.
  const others = Object.values(useApp.getState().archives).filter((c) => c.client).length > 1;
  const asked = await Promise.all(
    clients.map((a) =>
      api.legacyFindRecords(a.id, kinds, keys.map((k) => [k.target, k.key]), named, read, how.exact).then(
        (found) => ({ a, found }),
        (e: unknown) => {
          if (a.id in useApp.getState().archives) problems.push(`${nameOf(a)} was not searched: ${errorMessage(e)}`); // one closed meanwhile has no records
          return null;
        },
      ),
    ),
  );
  const all = asked.flatMap((r) => (r ? r.found.hits.map((hit) => ({ hit, a: r.a, stands: r.found.standing.find(([target]) => target === hit.target)?.[1] })) : []));
  for (const r of asked) if (r?.found.failed) problems.push(`${nameOf(r.a)}: ${r.found.failed}`);
  const records = all
    .sort((x, y) => BY_ORDER.indexOf(x.hit.by) - BY_ORDER.indexOf(y.hit.by))
    .map(({ hit, a, stands }): Found => {
      const kind = hit.target as RecordKind;
      const id = recordId(kind, hit.key);
      const what = `${hit.name || KIND_NAME[kind]} (${id})`;
      const ask = (mode: "uses" | "compare") => () => askUses({ archiveId: a.id, target: hit.target, key: hit.key, name: what, mode });
      return {
        fresh: stands === "unsaved" || stands === "listed" ? stands : undefined,
        uses: ask("uses"),
        compare: others ? ask("compare") : undefined,
        name: hit.name || `${KIND_NAME[kind]} ${id}`,
        kind: KIND_NAME[kind],
        id: several ? `${id} · ${shown[a.id] ?? nameOf(a)}` : id,
        where: [shown[a.id] ?? a.client?.name, a.client?.profile?.name, a.path].filter(Boolean).join(" · "),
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

/** Letters typed before the clients' texts are searched: two are in most of them. */
export const TEXT_FROM = 3;

/** What a text hit says beside its line: the field, the language of its file, the row, and whose it is. */
function textId(hit: TextHit, client: string | null): string {
  const row = hit.name ?? hit.holder?.name ?? (hit.key === null ? "" : `#${hit.key}`);
  return [hit.field, hit.language, row, client].filter(Boolean).join(" · ");
}

/** The texts of the open old clients that hold `text`: names, descriptions, greetings and quest texts, in every
 *  language a table has a file for. `language`: that one alone. A client is searched once its tables were read
 *  (checks/graph.rs); one that was not, or whose tables changed since, is `reading`, and nothing of it is shown until
 *  it is read again: ask with `read`, which reads those first (a job, once). */
export async function texts(text: string, language: string | null, read = false, only?: readonly number[]): Promise<{ texts: Found[]; more: boolean; reading: boolean; problem?: string }> {
  const clients = Object.values(useApp.getState().archives).filter((a) => a.client && (!only || only.includes(a.id)));
  if (text.length < TEXT_FROM || !clients.length) return { texts: [], more: false, reading: false };
  const problems: string[] = [];
  const said = (a: { id: number; path: string }, e: unknown) => void (a.id in useApp.getState().archives && problems.push(`${nameOf(a)} was not searched: ${errorMessage(e)}`));
  if (read) await Promise.all(clients.map((a) => ensureIndexed([a.id]).catch((e: unknown) => said(a, e))));
  const several = clients.length > 1;
  const shown = shownClients();
  const asked = await Promise.all(clients.map((a) => graphApi.findText(a.id, text, language).then((answer) => ({ a, answer }), (e: unknown) => (said(a, e), null))));
  const out: Found[] = [];
  let more = false, reading = false;
  for (const r of asked) {
    if (!r) continue;
    // An answer of the tables as they were is no answer: it is read again first.
    if (!r.answer.found || !isCurrent(r.answer.indexed)) {
      reading = true;
      continue;
    }
    const { a, answer } = r;
    const found = answer.found!;
    more ||= found.more;
    for (const u of found.unread) problems.push(`${nameOf(a)}: the texts of ${u.title} were not searched (${u.why})`);
    for (const hit of found.hits) {
      const table = found.tables[hit.table];
      if (!table) continue;
      out.push({
        name: hit.snippet,
        kind: "Text",
        id: textId(hit, several ? (shown[a.id] ?? nameOf(a)) : null),
        why: hit.whole ? "text" : "words",
        where: [shown[a.id] ?? a.client?.name, a.path, table.title, hit.path.join(" / ")].filter(Boolean).join(" · "),
        open: () => openLine(table, hit).catch((e: unknown) => useApp.getState().toast("error", errorMessage(e))),
      });
    }
  }
  return { texts: out, more, reading, problem: problems.join("\n") || undefined };
}

/** The work under way and the work done since the studio started (Jobs), by what it is called. */
export function tasks(text: string): Found[] {
  const s = useApp.getState();
  const words = text.toLowerCase().split(/\s+/).filter(Boolean);
  return Object.values(s.jobs)
    .filter((job) => words.every((w) => job.label.toLowerCase().includes(w)))
    .sort((a, b) => b.startedMs - a.startedMs)
    .map((job) => {
      const done = job.finished;
      const state = !done ? (job.total > 0 ? `${job.done} of ${job.total}` : "under way") : done.cancelled ? "cancelled" : done.ok ? done.message || "done" : `failed: ${done.message}`;
      return { name: job.label, kind: "Task", id: state, open: () => s.setBottom(true, "jobs") };
    });
}
