// Review all, as the change centre (Direction D v31's `center27`): a page under the title line with every open
// document that holds unsaved work, every client's change list that holds something and what waits for a server's
// database. At the left it is narrowed by kind of work and by client; in the middle each table shows what changed,
// before and after, and where its save writes, and each document has a tick; at the right stands the change chosen,
// with the way to its row. "Save the ticked" runs Save all over the ticked ones only, which saves each with its own
// save and reports each one separately: a document that is not saved stops none of the others and is named with its
// reason. Nothing here writes to a client or to a server's database.
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ArrowLeft, ChevronDown, CircleAlert, Database, FileBox, History, Layers, ListChecks, Search, Table2, X, type LucideIcon } from "lucide-react";
import { api, type TableChange, type TableChanges } from "../../lib/api";
import { useChanges } from "../../lib/legacy/changeLists";
import { useApp } from "../../stores/app";
import { Badge, Button, cx } from "../../components/ui/primitives";
import { useFocusTrap } from "../../components/ui/focusTrap";
import { goClientPage } from "../../components/frame/railGo";
import { askShell } from "../../components/shellAsk";
import { runCommand } from "../../components/frame/run";
import { formatBytes, formatCount } from "../../lib/format";
import { useRenewed } from "../drawer/useRenewed";
import { askReview } from "../review/ask";
import { useServerDrafts } from "../review/serverDrafts";
import { unsavedTabs } from "../saveAll/documents";
import { waitingLists } from "../saveAll/waiting";
import { changeFocus, changeName, fieldText, isCurrent, rowText } from "../table/changed";
import { RENEW_DELAY } from "../table/issueList";
import { runningChange } from "../table/pending";
import { useReviewAllAsk } from "./ask";
import { EVERY, WORKS, clientCounts, finds, foundChanges, headSaid, listNeedsLook, nothingSaid, shownItems, tableStays, workCounts, type ClientPick, type Item, type Work } from "./centre";
import { OUTSIDE, SERVER_NOT_HERE, byRecord, clientNames, goesTo, isArchivePath, serverWaiting, tickedAtFirst, ticksSaid, type Doc } from "./rules";

/** How many of a table's changes are listed here; its own Review lists all of them. */
const SHOWN = 100;
const KIND = { cell: ["gold", "Changed"], added: ["ok", "Added"], removed: ["err", "Removed"] } as const;
/** Field, before, the arrow, after, state. */
const COLUMNS = "grid grid-cols-[minmax(0,1.25fr)_minmax(0,1fr)_14px_minmax(0,1fr)_78px] gap-x-3 px-3";
const WORK_ICON: Record<Work, LucideIcon> = { all: Layers, attention: CircleAlert, tables: Table2, documents: FileBox, lists: ListChecks, server: Database };

/** What the page has of one table's changes: read when the page opens and again a moment after the table changed. */
interface Listed {
  list: TableChanges | null;
  stale: boolean;
  error: string | null;
}
/** A change chosen: its document, its place in the list, and the revision the list was read on. */
interface Chosen {
  key: string;
  at: number;
  revision: number;
}

/** Reads one table's changes for the page, by the drawer's own rule: never at every key, never while a change of the
 *  table runs. It draws nothing. */
function ListOf({ tableId, onList }: { tableId: number; onList: (tableId: number, listed: Listed) => void }) {
  const state = useApp((s) => s.tables[tableId]?.state);
  const { value, stale, error } = useRenewed(tableId, state, RENEW_DELAY, () => api.tableChanges(tableId, 0, SHOWN));
  useEffect(() => onList(tableId, { list: value, stale, error }), [tableId, value, stale, error, onList]);
  return null;
}

const changeTexts = (c: TableChange): (string | null)[] => [rowText(c), fieldText(c), c.kind === "cell" ? c.was : null, c.kind === "cell" ? c.now : null];

function Changes({ listed, found, chosen, choose }: { listed: Listed | undefined; found: { change: TableChange; at: number }[]; chosen: number | null; choose: (at: number) => void }) {
  if (listed?.error) return <p className="px-3 py-2 text-xs text-err">{listed.error}</p>;
  if (!listed?.list) return <p className="px-3 py-2 text-xs text-text-2">Reading the changes…</p>;
  const list = listed.list;
  return (
    <>
      {list.gone && <p className="px-3 py-1.5 text-xs text-warn">The saved copy of this table is gone, so it counts as unsaved whatever is listed.</p>}
      {/* Direction D v31's review: the record's line, then each of its fields with what it was and what it is. */}
      <div role="grid" aria-label="What changed" aria-busy={listed.stale} className={cx("text-xs", listed.stale && "opacity-60")}>
        <div role="row" className={cx(COLUMNS, "h-[31px] items-center border-b border-line text-2xs font-semibold text-text-2")}>
          <span role="columnheader">Field</span>
          <span role="columnheader">Before</span>
          <span aria-hidden />
          <span role="columnheader">After</span>
          <span role="columnheader">State</span>
        </div>
        {byRecord(found, (f) => rowText(f.change)).map((g, i) => (
          <div role="rowgroup" key={i}>
            <div role="row" className="flex h-[31px] items-center border-b border-line/60 bg-[var(--chrome-low)] px-3">
              <span role="gridcell" className="min-w-0 truncate font-semibold text-gold">{g.record}</span>
            </div>
            {g.changes.map(({ change: c, at }) => {
              const [tone, word] = KIND[c.kind];
              const on = chosen === at;
              return (
                // A change is chosen by a press or by Enter: it then stands at the right, with the way to its row.
                <div
                  role="row"
                  key={at}
                  tabIndex={0}
                  aria-selected={on}
                  data-change={at}
                  className={cx(COLUMNS, "min-h-[33px] cursor-pointer items-center border-b border-line/60 py-1 outline-none focus-visible:ring-1 focus-visible:ring-gold/70", on ? "bg-bg-4" : "hover:bg-bg-2")}
                  onClick={() => choose(at)}
                  onKeyDown={(e) => (e.key === "Enter" || e.key === " ") && (e.preventDefault(), choose(at))}
                >
                  <span role="gridcell" className="min-w-0 truncate text-text-0" title={changeName(c)}>{fieldText(c) || (c.kind === "cell" ? c.field : "The whole row")}</span>
                  <span role="gridcell" className="min-w-0 truncate font-mono text-text-2" title={c.kind === "cell" ? c.was : undefined}>{c.kind === "cell" ? c.was || "empty" : ""}</span>
                  <span aria-hidden className="text-text-3">{c.kind === "cell" ? "→" : ""}</span>
                  <span role="gridcell" className="min-w-0 truncate font-mono font-semibold text-text-0" title={c.kind === "cell" ? c.now : undefined}>{c.kind === "cell" ? c.now || "empty" : ""}</span>
                  <span role="gridcell"><Badge tone={tone}>{word}</Badge></span>
                </div>
              );
            })}
          </div>
        ))}
      </div>
      {found.length === 0 && list.changes.length > 0 && <p className="px-3 py-2 text-xs text-text-2">None of its {formatCount(list.changes.length)} listed changes holds what you typed.</p>}
      {list.total > list.changes.length && <p className="px-3 py-1.5 text-2xs text-text-3">{formatCount(list.total - list.changes.length)} more: its own Review lists them all.</p>}
    </>
  );
}

/** The open documents with unsaved work, as this page lists them. */
function useDocs(): Doc[] {
  const tabs = useApp((s) => s.tabs);
  const tables = useApp((s) => s.tables);
  const pending = useApp((s) => s.pending);
  const archives = useApp((s) => s.archives);
  return useMemo(
    () =>
      unsavedTabs({ tabs, tables, pending }).map((t): Doc => {
        const table = t.kind === "table" && t.tableId !== undefined ? tables[t.tableId] : undefined;
        const client = (table && !table.file ? table.archiveId : t.archiveId) ?? null;
        return {
          key: t.key,
          title: t.title,
          kind: table ? "table" : "other",
          tableId: table ? t.tableId! : null,
          client: client !== null && archives[client] ? client : null,
          file: table?.file ?? null,
          unsaved: table ? (table.state.unsaved ?? null) : null,
          locked: table && !table.editable ? (table.readOnlyReason ?? "It is read-only.") : null,
        };
      }),
    [tabs, tables, pending, archives],
  );
}

/** What the page lists: a document, a client's change list, or a client's values for its server's database. */
type Entry =
  | (Item & { is: "doc"; doc: Doc })
  | (Item & { is: "list"; title: string; rows: number; bytes: number })
  | (Item & { is: "server"; name: string; monsters: number });

const NAV = "flex h-8 w-full shrink-0 items-center gap-2.5 rounded-sm px-2.5 text-left text-sm";

function Window({ close }: { close: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  useFocusTrap(box, close);
  const docs = useDocs();
  const archives = useApp((s) => s.archives);
  const tabs = useApp((s) => s.tabs);
  const [unticked, setUnticked] = useState<Set<string>>(new Set());
  const ticked = useMemo(() => new Set(tickedAtFirst(docs).filter((k) => !unticked.has(k))), [docs, unticked]);
  // Two clients named alike are told apart by their place among the open clients.
  const names = useMemo(() => clientNames(Object.values(archives).map((a) => ({ id: a.id, path: a.path, name: tabs.find((t) => t.kind === "archive" && t.archiveId === a.id)?.title ?? a.client?.name ?? a.path }))), [archives, tabs]);
  // What waits for a server's database is shown with its client and is never saved from here.
  const drafts = useServerDrafts((s) => s.drafts);
  const waiting = serverWaiting(drafts, names);
  // What is saved and still not in a client: its change list, which only Save on the client's own page writes.
  const kept = useChanges();
  const lists = waitingLists({ tabs }, kept);

  const [read, setRead] = useState<Record<number, Listed>>({});
  const onList = useCallback((tableId: number, listed: Listed) => setRead((m) => ({ ...m, [tableId]: listed })), []);
  const [work, setWork] = useState<Work>("all");
  const [client, setClient] = useState<ClientPick>(EVERY);
  const [typed, setTyped] = useState("");
  const [chosen, setChosen] = useState<Chosen | null>(null);

  const entries = useMemo(
    (): Entry[] => [
      ...docs.map((d): Entry => ({ is: "doc", doc: d, id: `doc:${d.key}`, work: d.kind === "table" ? "tables" : "documents", client: d.client, attention: !!d.locked || (d.tableId !== null && !!read[d.tableId]?.list?.gone) })),
      ...lists.map((l): Entry => ({ is: "list", id: `list:${l.id}`, title: l.title, rows: l.rows, bytes: l.bytes, work: "lists", client: l.id, attention: !!kept[l.id] && listNeedsLook(kept[l.id]!) })),
      ...waiting.map((w): Entry => ({ is: "server", id: `server:${w.id}`, name: w.client, monsters: w.monsters, work: "server", client: archives[w.id] ? w.id : null, attention: false })),
    ],
    [docs, lists, waiting, read, kept, archives],
  );
  const foundIn = (d: Doc) => foundChanges(d.tableId !== null ? (read[d.tableId]?.list?.changes ?? []) : [], changeTexts, d.title, typed);
  /** The lines of a client's change list that the find box leaves. */
  const linesOf = (e: Entry & { is: "list" }) => foundChanges(kept[e.client!]?.rows ?? [], (r) => [r.text], e.title, typed);
  // The find box leaves a table one of whose listed changes holds what was typed (its name finds them all); one
  // still being read, or with more changes than are listed, stays: what was typed may be in what is not listed.
  const finding = (e: Entry): boolean => {
    if (!typed.trim()) return true;
    if (e.is === "server") return finds([e.name], typed);
    if (e.is === "list") return linesOf(e).length > 0;
    if (e.doc.tableId === null) return finds([e.doc.title], typed);
    const list = read[e.doc.tableId]?.list;
    return tableStays({ read: !!list, found: foundIn(e.doc).length, more: !!list && list.total > list.changes.length }, typed);
  };
  const narrowed = shownItems(entries, work, client);
  const shown = narrowed.filter(finding);
  const counts = workCounts(entries, client);
  const clients = clientCounts(entries, work);
  const nameOf = (c: number | null): string => (c === null ? OUTSIDE : (names[c] ?? `A client that is not open (${c})`));

  const tick = (keys: string[], on: boolean) => setUnticked((u) => new Set(on ? [...u].filter((k) => !keys.includes(k)) : [...u, ...keys]));
  const save = () => {
    useReviewAllAsk.setState({ open: false, only: [...ticked] });
    askShell("saveAll");
  };
  const review = (d: Doc) => {
    close();
    useApp.getState().activate(d.key);
    if (d.tableId !== null && !d.file) askReview(d.tableId);
  };
  // A tab chosen in the title line is where the user went: the page gives way to it.
  useEffect(() => useApp.subscribe((s, was) => void (s.activeTab !== was.activeTab && close())), [close]);
  // So is a press on the tab that is in front already, which changes no tab.
  useEffect(() => {
    const onClick = (e: MouseEvent) => void (e.target instanceof Element && e.target.closest(".studio-tabs [role=tab]") && close());
    document.addEventListener("click", onClick, true);
    return () => document.removeEventListener("click", onClick, true);
  }, [close]);

  // The change chosen, while the list it was chosen in is still the one read.
  const chosenDoc = chosen ? docs.find((d) => d.key === chosen.key) : undefined;
  const chosenList = chosenDoc?.tableId != null ? read[chosenDoc.tableId]?.list : undefined;
  const change = chosen && chosenList && chosenList.revision === chosen.revision ? chosenList.changes[chosen.at] : undefined;
  const nowhere = !change || change.kind === "removed" || change.row === null;
  // While its table has moved on and the list is on its way again, or could not be read, the row is not known.
  const chosenRead = chosenDoc?.tableId != null ? read[chosenDoc.tableId] : undefined;
  const unsure = !!chosenRead && (chosenRead.stale || !!chosenRead.error);
  const show = () => {
    if (!change || !chosenDoc || chosenDoc.tableId === null || !chosenList) return;
    const tableId = chosenDoc.tableId;
    // Its row number is of the table as the list was read: once the table moved on, it may be another row's.
    const valid = () => isCurrent(chosenList.revision, useApp.getState().tables[tableId]?.state) && runningChange(tableId) === null;
    const { focus } = changeFocus(change, valid);
    // A page that closed and showed no row would say nothing: it stays, and says why.
    if (!valid()) return void useApp.getState().toast("info", "The table changed since this list was read: its changes are being read again.");
    close();
    useApp.getState().activate(chosenDoc.key);
    if (focus && valid()) useApp.getState().focusTable(tableId, focus);
  };

  const hiddenTicked = docs.filter((d) => ticked.has(d.key) && !shown.some((e) => e.is === "doc" && e.doc.key === d.key)).length;
  const groups = clients.map((c) => ({ client: c.client, name: nameOf(c.client), entries: shown.filter((e) => e.client === c.client) })).filter((g) => g.entries.length > 0);

  return (
    <div ref={box} tabIndex={-1} role="dialog" aria-modal="true" aria-label="Change centre" data-change-centre className="fixed inset-x-0 top-12 bottom-0 z-40 flex flex-col bg-bg-0 text-left outline-none">
      {docs.filter((d) => d.tableId !== null).map((d) => <ListOf key={d.tableId} tableId={d.tableId!} onList={onList} />)}
      <header className="flex h-12 shrink-0 items-center gap-3 border-b border-line bg-[var(--chrome-low)] pr-2.5 pl-3">
        <Button tone="ghost" icon={ArrowLeft} onClick={close} title="Back to the work as you left it (Escape)">Studio</Button>
        <span aria-hidden className="h-5 w-px bg-line" />
        <h1 className="text-base font-semibold text-text-0">Change centre</h1>
        <Badge title="Nothing listed here is in a client's files yet. The page keeps nothing of its own: it shows what the open documents and the change lists hold now.">Not in a client yet</Badge>
        <span className="min-w-0 flex-1 truncate text-right text-xs text-text-2">{docs.length && !hiddenTicked ? "Nothing has been saved yet. Each document is saved by its own save and reported on its own." : ""}</span>
        {/* Never cut short: a ticked document that what was picked or typed hides is saved all the same. */}
        {hiddenTicked > 0 && (
          <span role="status" data-hidden-ticked className="shrink-0 text-xs font-medium text-warn">
            {formatCount(hiddenTicked)} ticked {hiddenTicked === 1 ? "document is" : "documents are"} not shown here and {hiddenTicked === 1 ? "is" : "are"} saved too.
          </span>
        )}
        <Button tone="ghost" icon={History} title="Keep the open tables under a name, or put a checkpoint back" onClick={() => void runCommand("review.checkpoints")}>Checkpoints</Button>
        <Button tone="primary" disabled={ticked.size === 0} onClick={save}>{ticked.size ? `Save the ${ticked.size} ticked` : "Nothing to save"}</Button>
        <button type="button" aria-label="Close" title="Close (Escape)" className="flex h-7 w-7 items-center justify-center rounded-sm text-text-2 hover:bg-bg-3 hover:text-text-0" onClick={close}>
          <X size={15} />
        </button>
      </header>
      <div className="grid min-h-0 flex-1 grid-cols-[230px_minmax(0,1fr)_minmax(260px,27vw)]">
        <nav aria-label="Narrow the work" className="flex min-h-0 flex-col gap-0.5 overflow-y-auto border-r border-line bg-[var(--chrome-low)] p-2.5">
          <h2 className="px-2.5 pt-2 pb-1.5 text-2xs font-semibold tracking-wider text-text-3 uppercase">Work</h2>
          {WORKS.map((w) => {
            const Icon = WORK_ICON[w.id];
            const on = work === w.id;
            return (
              <button key={w.id} type="button" title={w.hint} aria-current={on ? "true" : undefined} data-work={w.id} className={cx(NAV, on ? "bg-bg-4 font-medium text-text-0" : "text-text-1 hover:bg-bg-2 hover:text-text-0")} onClick={() => setWork(w.id)}>
                <Icon size={15} aria-hidden className={cx("shrink-0", w.id === "attention" && counts.attention > 0 ? "text-warn" : on ? "text-gold" : "text-text-2")} />
                <span className="min-w-0 flex-1 truncate">{w.label}</span>
                <span className="shrink-0 text-xs text-text-2 tabular">{formatCount(counts[w.id])}</span>
              </button>
            );
          })}
          <h2 className="mt-3 border-t border-line px-2.5 pt-4 pb-1.5 text-2xs font-semibold tracking-wider text-text-3 uppercase">Clients</h2>
          <button type="button" aria-current={client === EVERY ? "true" : undefined} className={cx(NAV, client === EVERY ? "bg-bg-4 font-medium text-text-0" : "text-text-1 hover:bg-bg-2 hover:text-text-0")} onClick={() => setClient(EVERY)}>
            <span className="min-w-0 flex-1 truncate">All clients</span>
            <span className="shrink-0 text-xs text-text-2 tabular">{formatCount(clients.length)}</span>
          </button>
          {clients.map((c) => {
            const on = client === c.client;
            return (
              <button key={c.client ?? "outside"} type="button" title={nameOf(c.client)} aria-current={on ? "true" : undefined} className={cx(NAV, on ? "bg-bg-4 font-medium text-text-0" : "text-text-1 hover:bg-bg-2 hover:text-text-0")} onClick={() => setClient(c.client)}>
                <span className="min-w-0 flex-1 truncate">{nameOf(c.client)}</span>
                <span className="shrink-0 text-xs text-text-2 tabular">{formatCount(c.count)}</span>
              </button>
            );
          })}
          <div className="mt-auto border-t border-line px-2.5 pt-3 pb-1 text-xs text-text-2">
            <p className="font-medium text-text-0" aria-live="polite">{docs.length ? ticksSaid(docs, ticked) : "Every open document is saved."}</p>
            <p className="mt-1.5">A tick puts a document in the save. Nothing is saved until you press Save the ticked.</p>
          </div>
        </nav>
        <main className="flex min-h-0 min-w-0 flex-col">
          <div className="flex shrink-0 flex-col gap-3 border-b border-line px-5 pt-5 pb-4">
            <div>
              <h2 className="text-xl font-semibold tracking-tight text-text-0">{WORKS.find((w) => w.id === work)!.label}</h2>
              <p className="mt-1 text-xs text-text-2">{headSaid(shown.length, entries.length, client === EVERY ? null : nameOf(client))}</p>
            </div>
            <label className="flex h-8 items-center gap-2 rounded-sm border border-line bg-bg-1 px-2.5 text-sm focus-within:border-gold/60">
              <Search size={14} aria-hidden className="shrink-0 text-text-2" />
              <input type="text" role="searchbox" aria-label="Find by name, field or value" placeholder="Find by name, field or value" value={typed} onChange={(e) => setTyped(e.target.value)} className="min-w-0 flex-1 bg-transparent text-text-0 outline-none placeholder:text-text-3" />
            </label>
          </div>
          <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto px-5 py-4">
            {shown.length === 0 && <p className={cx("text-sm", entries.length === 0 ? "text-ok" : "text-text-2")}>{entries.length === 0 ? "Every open document is saved, and no change list holds anything." : nothingSaid(work, typed)}</p>}
            {groups.map((g) => {
              const can = g.entries.flatMap((e) => (e.is === "doc" && !e.doc.locked ? [e.doc.key] : []));
              const on = can.filter((k) => ticked.has(k)).length;
              return (
                <section key={g.client ?? "outside"} aria-label={g.name} className="flex flex-col gap-1.5">
                  <h3 className="flex items-baseline gap-3 text-xs font-semibold text-text-1">
                    <span className="min-w-0 flex-1 truncate" title={g.name}>{g.name}</span>
                    {can.length > 0 && <button type="button" className="font-normal text-gold hover:underline disabled:text-text-3" disabled={on === can.length} onClick={() => tick(can, true)}>Tick all</button>}
                    {can.length > 0 && <button type="button" className="font-normal text-gold hover:underline disabled:text-text-3" disabled={on === 0} onClick={() => tick(can, false)}>Tick none</button>}
                  </h3>
                  {g.entries.map((e) => {
                    if (e.is === "list") {
                      const list = kept[e.client!];
                      const lines = linesOf(e);
                      return (
                        // Saved, and not in the client yet: Save all does not write a change list, so it has no tick.
                        <details key={e.id} className={cx("review-doc overflow-hidden rounded-sm border border-l-2 border-line bg-bg-0", e.attention ? "border-l-warn" : "border-l-line-strong")}>
                          <summary className="flex min-h-[38px] cursor-pointer items-center gap-2.5 bg-[var(--grid-head)] px-3 text-sm">
                            <ListChecks aria-hidden size={14} className="shrink-0 text-text-2" />
                            <ChevronDown aria-hidden size={14} className="review-chevron shrink-0 text-text-2" />
                            <span className="min-w-0 flex-1 truncate font-semibold text-text-0" title={e.title}>The change list of {g.name}</span>
                            <span className={cx("shrink-0 text-xs tabular", e.attention ? "text-warn" : "text-text-2")}>{formatCount(e.rows)} waiting, {formatBytes(e.bytes)}</span>
                          </summary>
                          <div className="flex flex-col border-t border-line">
                            <p className="px-3 py-1.5 text-xs text-text-2">A change list is written into its client only by Save on the client's Files page. Save all does not write it.</p>
                            {list?.refused && <p className="px-3 pb-1.5 text-xs text-warn">Its last save was refused: {list.refused}</p>}
                            {list && list.leftovers.length > 0 && <p className="px-3 pb-1.5 text-xs text-warn">A save that ended early left {formatCount(list.leftovers.length)} file{list.leftovers.length === 1 ? "" : "s"} beside the client.</p>}
                            <ul className="border-t border-line text-xs">
                              {lines.slice(0, SHOWN).map(({ change: r }) => (
                                <li key={r.id} className="flex min-h-[31px] items-center gap-3 border-b border-line/60 px-3 py-1">
                                  <span className="min-w-0 flex-1 break-words text-text-0">{r.text}</span>
                                  {r.lost ? <Badge tone="warn" title={r.lost}>Lost its file</Badge> : <Badge>Waiting</Badge>}
                                </li>
                              ))}
                            </ul>
                            {lines.length > SHOWN && <p className="px-3 py-1.5 text-2xs text-text-3">{formatCount(lines.length - SHOWN)} more: the client's Files page lists them all.</p>}
                            <p className="px-2 py-1.5">
                              <Button tone="ghost" onClick={() => (close(), goClientPage(e.client!, null))}>Open the client's page, where its list is saved</Button>
                            </p>
                          </div>
                        </details>
                      );
                    }
                    if (e.is === "server")
                      return (
                        <div key={e.id} aria-label="Waiting for a server's database" className="rounded-sm border border-l-2 border-line border-l-line-strong bg-bg-0 px-3 py-2 text-xs">
                          <span className="font-semibold text-text-0">{e.name}: values typed for {formatCount(e.monsters)} monster{e.monsters === 1 ? "" : "s"}.</span> <span className="text-text-2">{SERVER_NOT_HERE}</span>
                        </div>
                      );
                    const d = e.doc;
                    const found = foundIn(d);
                    return (
                      // One document, open: its tick and name on a head, where its save goes, then what changed. The mark at
                      // its left says whether it is in the save (lit), left out (plain) or cannot be saved from here (amber).
                      <details key={d.key} open className={cx("review-doc overflow-hidden rounded-sm border border-line bg-bg-0 border-l-2", d.locked ? "border-l-warn" : ticked.has(d.key) ? "border-l-gold" : "border-l-line-strong")}>
                        <summary className="flex min-h-[38px] cursor-pointer items-center gap-2.5 bg-[var(--grid-head)] px-3 text-sm">
                          <input type="checkbox" aria-label={`Save ${d.title}`} disabled={!!d.locked} checked={!d.locked && ticked.has(d.key)} onClick={(ev) => ev.stopPropagation()} onChange={(ev) => tick([d.key], ev.target.checked)} />
                          <ChevronDown aria-hidden size={14} className="review-chevron shrink-0 text-text-2" />
                          <span className="min-w-0 flex-1 truncate font-semibold text-text-0" title={d.title}>{d.title}</span>
                          <span className={cx("shrink-0 text-xs tabular", d.locked ? "text-warn" : "text-text-2")}>{d.locked ? "cannot be saved here" : d.unsaved ? `${formatCount(d.unsaved)} change${d.unsaved === 1 ? "" : "s"}` : "unsaved"}</span>
                        </summary>
                        <div className="flex flex-col">
                          <p className="border-t border-line px-3 py-1.5 text-xs break-words text-text-2">Goes to: {goesTo(d, g.client === null ? null : g.name, g.client !== null && !isArchivePath(archives[g.client]?.path ?? "data.sah"))}</p>
                          {d.locked && <p className="px-3 pb-1.5 text-xs text-warn">It cannot be saved from here: {d.locked}</p>}
                          <div className="border-t border-line">
                            {d.tableId !== null ? (
                              <Changes listed={read[d.tableId]} found={found} chosen={chosen?.key === d.key && change ? chosen.at : null} choose={(at) => setChosen({ key: d.key, at, revision: read[d.tableId!]?.list?.revision ?? -1 })} />
                            ) : (
                              <p className="px-3 py-2 text-xs text-text-2">What changed in it is shown in its own tab.</p>
                            )}
                          </div>
                          <p className="px-2 py-1.5">
                            <Button tone="ghost" onClick={() => review(d)}>{d.tableId !== null && !d.file ? "Open its own Review, with the server's side…" : "Go to it"}</Button>
                          </p>
                        </div>
                      </details>
                    );
                  })}
                </section>
              );
            })}
          </div>
        </main>
        <aside aria-label="The change chosen" className="flex min-h-0 flex-col border-l border-line bg-bg-1">
          {change && chosenDoc ? (
            <>
              <div className="flex flex-col gap-1 border-b border-line px-4 pt-4 pb-3.5">
                <span className="text-2xs font-semibold tracking-wider text-text-3 uppercase">{KIND[change.kind][1]}</span>
                <h2 className="text-lg font-semibold break-words text-text-0">{rowText(change)}</h2>
                <p className="text-xs break-words text-text-2">{chosenDoc.title}</p>
              </div>
              <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto px-4 py-4 text-sm">
                <div>
                  <p className="text-xs text-text-2">{fieldText(change) || (change.kind === "cell" ? change.field : "The whole row")}</p>
                  {change.kind === "cell" ? (
                    <p className="mt-1.5 flex flex-wrap items-baseline gap-x-2.5 gap-y-1 font-mono text-base">
                      <span className="break-all text-text-2">{change.was || "empty"}</span>
                      <span aria-label="became" className="text-text-3">→</span>
                      <span className="font-semibold break-all text-gold">{change.now || "empty"}</span>
                    </p>
                  ) : (
                    <p className="mt-1.5 text-text-0">{change.kind === "added" ? "This row is new since the last save." : "This row was removed since the last save."}</p>
                  )}
                </div>
                <p className="border-t border-line pt-3 text-xs break-words text-text-2">Goes to: {goesTo(chosenDoc, chosenDoc.client === null ? null : nameOf(chosenDoc.client), chosenDoc.client !== null && !isArchivePath(archives[chosenDoc.client]?.path ?? "data.sah"))}</p>
                <p className="text-xs text-text-2">{chosenDoc.locked ? `It cannot be saved from here: ${chosenDoc.locked}` : ticked.has(chosenDoc.key) ? "Its document is ticked: Save the ticked saves it, with every other change of that document." : UNTICKED_HERE}</p>
              </div>
              <div className="flex shrink-0 flex-wrap justify-end gap-2 border-t border-line px-4 py-3">
                {!chosenDoc.file && <Button tone="ghost" onClick={() => review(chosenDoc)}>Its own Review…</Button>}
                <Button tone="primary" disabled={nowhere || unsure} title={nowhere ? "A removed row has no place in the table to show" : unsure ? "The table changed: its changes are being read again" : "Closes this page and shows the row in its table"} onClick={show}>Show in the table</Button>
              </div>
            </>
          ) : (
            <div className="flex flex-col gap-2 px-4 py-5 text-sm text-text-2">
              <h2 className="font-semibold text-text-0">No change chosen</h2>
              <p>Press a change in the middle to see it here: what it was, what it is, where its save goes, and the way to its row.</p>
            </div>
          )}
        </aside>
      </div>
    </div>
  );
}

const UNTICKED_HERE = "Its document is not ticked: Save the ticked leaves it unsaved.";

export default function ReviewAllLayer() {
  const open = useReviewAllAsk((s) => s.open);
  const close = useCallback(() => useReviewAllAsk.setState({ open: false }), []);
  if (!open) return null;
  return <Window close={close} />;
}
