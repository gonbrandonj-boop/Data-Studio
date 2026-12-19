// What Find (Ctrl+K) offers beside the open tabs: commands, files, and the records of the open tables by name or number.
import { api, errorMessage, type ListInfo, type RowView, type TableInfo } from "../lib/api";
import { shownKey } from "../lib/format";
import { byWord } from "../lib/places";
import { keyOf, rowOf } from "../lib/rowKey";
import { openStart, showTable, tableTitle, useApp } from "../stores/app";
import { openClient, openExtractedFolder, openPicture } from "./legacy/actions";
import { openClientFile } from "./legacy/openFile";
import { nameQuery, numberedRow, offers, rankFiles, type FileHit } from "./findRules";

export interface Found {
  name: string;
  kind: string;
  id: string;
  open: () => unknown;
}

/** Files shown at a time, and asked for in each client to choose them from: its best matches. */
export const MOST_FILES = 20;
const LOOKED_AT = 200;

const STARTS: [string, () => unknown][] = [
  ["Open a table file", () => useApp.getState().openTableFile()],
  ["Open a picture", () => openPicture()],
  ["Open a client archive", () => openClient()],
  ["Open an extracted folder", () => openExtractedFolder()],
];

const NO_COMMANDS = "[role=dialog], [role=tab], [role=row], [role=listbox], [role=grid], li, nav[aria-label=Folders], [data-window]";
/** Characters: a card or a row made of a button says more than a command does. */
const LONGEST = 60;

/** What a button says, without its key hint. */
const saidBy = (b: HTMLButtonElement): string => (b.ariaLabel ?? [...b.childNodes].map((n) => (n instanceof Element && n.ariaHidden === "true" ? "" : n.textContent)).join("")).trim();
const wordsOf = (b: HTMLButtonElement): string => saidBy(b).replace(/(…|\.\.\.)$/, "").trim();

/** The commands a word of which starts with `q`: the ways to open something, then the page's own buttons that are on
 *  and that `offers` lets through. Rows of lists, tabs and the window's buttons are no commands, nor is a name two buttons
 *  have: it does not say which. */
export function commands(q: string): Found[] {
  if (q.length < 2 || /^\d+$/.test(q)) return [];
  const buttons = new Map<string, HTMLButtonElement | null>();
  for (const b of document.querySelectorAll<HTMLButtonElement>("button")) {
    const name = wordsOf(b);
    if (!name || name.length > LONGEST || b.closest(NO_COMMANDS) || !b.checkVisibility()) continue;
    buttons.set(name, buttons.has(name) ? null : b);
  }
  for (const name of ["Find", ...STARTS.map(([n]) => n)]) buttons.delete(name);
  const onPage = [...buttons].flatMap(([name, b]) => (b && isOn(b) && offers(saidBy(b), b.hasAttribute("aria-haspopup"), b.hasAttribute("data-find")) ? [{ name, kind: "On this page", id: "", open: () => press(name, b) }] : []));
  return [...STARTS.map(([name, open]) => ({ name, kind: "Command", id: "", open })), ...onPage].filter((c) => byWord(c.name, q));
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
  return { name: row.name || row.label, kind: tableTitle(info), id: shownKey(item ? "item" : "", item ? Number(key) : key), open: () => void showTable(info, openStart(), true, undefined, undefined, focus) };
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
