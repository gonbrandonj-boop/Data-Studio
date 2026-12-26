// Checkpoints (Direction D v31's `checkpoint28`): a page under the title line where the open tables are kept under
// one name, and where a checkpoint is put back. A checkpoint is every snapshot of that name among the open tables
// (features/history, src-tauri table_history.rs): each one is of a whole table, kept in the studio's own folder on
// this PC, outside the client. Putting back first shows, table by table, what would change; the ticked ones are then
// put back one after the other, each as one change of its table that one Undo takes back. Nothing here saves a
// table, and nothing is written to a client.
import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { ArrowLeft, CircleCheck, History, ListChecks, Plus, Search, ShieldCheck, Trash2, Undo2, X } from "lucide-react";
import { errorMessage } from "../../lib/api";
import { formatBytes, formatCount, formatDate } from "../../lib/format";
import { useApp } from "../../stores/app";
import { Badge, Button, cx } from "../../components/ui/primitives";
import { useFocusTrap } from "../../components/ui/focusTrap";
import { runCommand } from "../../components/frame/run";
import { historyApi, type Kept } from "../history/api";
import { askHistory } from "../history/ask";
import { diffSaid, keptSaid, NAME_MOST, nameProblem } from "../history/rules";
import { EVERY, finds, type ClientPick } from "../reviewAll/centre";
import { OUTSIDE, clientNames } from "../reviewAll/rules";
import { useCheckpointsAsk } from "./ask";
import { DECISION_WORD, FILTERS, checkpointSaid, checkpointsOf, confirmSaid, decisionOf, doneSaid, headSaid, holdsSaid, inFilter, keptAtFirst, leftOut, readyTicks, recoveryNote, standing, tickOne, type Decision, type Filter, type Looked, type OpenTable, type Outcome, type Part } from "./rules";

/** A window that is not this page nor a question of this page. */
const ABOVE = "[role=dialog]:not([data-checkpoints]), [role=alertdialog]:not([data-checkpoints] [role=alertdialog])";
/** The most snapshots of one table the user keeps (table_history.rs `MOST`). */
const MOST = 40;
const NAV = "flex w-full shrink-0 flex-col gap-0.5 rounded-sm px-2.5 py-2 text-left";
const FIELD = "flex h-8 items-center gap-2 rounded-sm border border-line bg-bg-1 px-2.5 text-sm focus-within:border-gold/60";
const NEW_COLUMNS = "grid grid-cols-[22px_minmax(0,1.6fr)_minmax(0,1fr)_minmax(0,1fr)] items-center gap-x-3 px-5";
const ONE_COLUMNS = "grid grid-cols-[22px_minmax(0,1.3fr)_minmax(0,1.1fr)_minmax(0,1.5fr)_96px] items-center gap-x-3 px-5";
const TONE: Record<Decision, "neutral" | "ok" | "warn" | "err"> = { reading: "neutral", ready: "ok", same: "neutral", locked: "warn", failed: "err" };

/** One table a checkpoint was put back into, as the page reports it. */
interface Result extends Outcome {
  tableId: number;
  changed: boolean;
  /** The snapshot the studio kept of the table as it was. */
  before: string | null;
  /** The table's revision once it was put back: while it is still that, the table's Undo takes the put-back back. */
  revision: number;
  undone: boolean;
}

/** The open tables, in the order of their tabs. */
function useOpenTables(): OpenTable[] {
  const tabs = useApp((s) => s.tabs);
  const tables = useApp((s) => s.tables);
  const archives = useApp((s) => s.archives);
  return useMemo(
    () =>
      tabs.flatMap((t): OpenTable[] => {
        const info = t.kind === "table" && t.tableId !== undefined ? tables[t.tableId] : undefined;
        if (!info) return [];
        const client = (info.file ? t.archiveId : info.archiveId) ?? null;
        return [{ tableId: t.tableId!, key: t.key, title: t.title, client: client !== null && archives[client] ? client : null, dirty: info.state.dirty, unsaved: info.state.unsaved ?? null, revision: info.state.revision, locked: info.editable ? null : (info.readOnlyReason ?? "This table is read-only.") }];
      }),
    [tabs, tables, archives],
  );
}

/** Up and Down move between the rows of a list; Enter and Space choose the row. */
function rowKeys(e: KeyboardEvent<HTMLElement>, choose: () => void) {
  if (e.target !== e.currentTarget) return; // a key in the row's own tick is the tick's
  if (e.key === "Enter" || e.key === " ") return void (e.preventDefault(), choose());
  if (e.key !== "ArrowDown" && e.key !== "ArrowUp") return;
  e.preventDefault();
  let to = e.key === "ArrowDown" ? e.currentTarget.nextElementSibling : e.currentTarget.previousElementSibling;
  while (to && !(to instanceof HTMLElement && to.tabIndex === 0)) to = e.key === "ArrowDown" ? to.nextElementSibling : to.previousElementSibling;
  if (to instanceof HTMLElement) to.focus();
}

function Window({ close }: { close: () => void }) {
  const box = useRef<HTMLDivElement>(null);
  const open = useOpenTables();
  const archives = useApp((s) => s.archives);
  const tabs = useApp((s) => s.tabs);
  const names = useMemo(() => clientNames(Object.values(archives).map((a) => ({ id: a.id, path: a.path, name: tabs.find((t) => t.kind === "archive" && t.archiveId === a.id)?.title ?? a.client?.name ?? a.path }))), [archives, tabs]);
  const nameOf = (c: number | null): string => (c === null ? OUTSIDE : (names[c] ?? `A client that is not open (${c})`));
  const alive = useRef(true);
  useEffect(() => {
    alive.current = true; // set again: a development build runs every effect twice
    return () => void (alive.current = false);
  }, []);
  // One call of the page at a time. It is kept outside the page: a page closed while a call runs and opened again
  // waits for that call, and starts no second one beside it.
  const busy = useCheckpointsAsk((s) => s.working);
  const run = async (work: () => Promise<void>) => {
    if (useCheckpointsAsk.getState().working) return;
    useCheckpointsAsk.setState({ working: true });
    try {
      await work();
    } finally {
      useCheckpointsAsk.setState({ working: false });
    }
  };
  /** What a call did is said where the user is now, when the page was left while it ran. */
  const sayOutside = (failed: boolean, words: string) => useApp.getState().toast(failed ? "error" : "info", words);

  // Each open table's snapshots, read as the page opens (also while a call of an earlier page still runs: reading
  // changes nothing), when a call of the page ended, and when the open tables changed. Of two reads the later one
  // counts, whichever answers last.
  const [kept, setKept] = useState<Record<number, Kept[]>>({});
  const [unread, setUnread] = useState<Record<number, string>>({});
  const ids = open.map((t) => t.tableId).join(",");
  const idsNow = useRef(ids);
  idsNow.current = ids;
  const reads = useRef(0);
  const readLists = useCallback(async () => {
    const mine = ++reads.current;
    const all = idsNow.current ? idsNow.current.split(",").map(Number) : [];
    const read = await Promise.all(all.map((id) => historyApi.list(id).then((list) => ({ id, list, error: null as string | null }), (e: unknown) => ({ id, list: [] as Kept[], error: errorMessage(e) }))));
    if (!alive.current || mine !== reads.current) return;
    setKept(Object.fromEntries(read.map((r) => [r.id, r.list])));
    setUnread(Object.fromEntries(read.flatMap((r) => (r.error ? [[r.id, r.error]] : []))));
  }, []);
  useEffect(() => void readLists(), [ids, busy, readLists]);
  const checkpoints = useMemo(() => checkpointsOf(open, kept), [open, kept]);
  const out = leftOut(open, kept);

  /** The checkpoint shown, by its name; null: a new one is being named. */
  const [pick, setPick] = useState<string | null>(null);
  const current = pick === null ? undefined : checkpoints.find((c) => c.name === pick);
  const [typed, setTyped] = useState("");
  const [client, setClient] = useState<ClientPick>(EVERY);
  const [said, setSaid] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const inView = (t: OpenTable) => (client === EVERY || t.client === client) && finds([t.title, nameOf(t.client)], typed);

  // A new checkpoint: its name, and the tables it is of (at first the ones that hold unsaved changes).
  const [name, setName] = useState("");
  const [picked, setPicked] = useState<Set<number> | null>(null);
  const toKeep = useMemo(() => picked ?? new Set(keptAtFirst(open)), [picked, open]);
  const keeping = open.filter((t) => toKeep.has(t.tableId));
  const bad = nameProblem(name);
  const keep = () =>
    run(async () => {
      setSaid(null);
      setProblem(null);
      const outcomes: Outcome[] = [];
      let keptAs: string | null = null;
      for (const t of keeping) {
        const done = await historyApi.keep(t.tableId, name).then((k) => ({ name: k.name, error: null as string | null }), (e: unknown) => ({ name: null, error: errorMessage(e) }));
        keptAs ??= done.name;
        outcomes.push({ title: t.title, error: done.error });
      }
      const words = doneSaid("kept", keptAs ?? name.trim(), outcomes);
      const failed = outcomes.some((o) => o.error !== null);
      await readLists();
      if (!alive.current) return void sayOutside(failed, words);
      if (failed) setProblem(words);
      else setSaid(`${words} It stays on this PC until you remove it.`);
      // `show` does nothing while a call runs, and this is one: the new checkpoint is shown as one newly chosen.
      if (keptAs !== null) (setPick(keptAs), setName(""), setPicked(null), setTicked(new Set()), setSide("detail"), setRemoving(false), setChosen(null), setResults([]), setFilter("all"));
    });

  // A checkpoint shown: what putting each of its tables back would change, looked at one after the other, and again
  // whenever one of its tables changed (a put-back, an Undo, a step taken in the table's own windows). Never while a
  // call of the page runs: it is looked at again when that call ended.
  const [looks, setLooks] = useState<Record<string, Looked>>({});
  const [filter, setFilter] = useState<Filter>("all");
  const [ticked, setTicked] = useState<Set<string>>(new Set());
  const [side, setSide] = useState<"detail" | "confirm" | "done">("detail");
  const [removing, setRemoving] = useState(false);
  const [chosen, setChosen] = useState<string | null>(null);
  const [results, setResults] = useState<Result[]>([]);
  const partsNow = useRef<Part[]>([]);
  partsNow.current = current?.parts ?? [];
  const partsKey = partsNow.current.map((p) => `${p.id}@${p.table.revision}`).join(",");
  useEffect(() => {
    if (busy) return;
    let off = false;
    setLooks({});
    void (async () => {
      for (const p of partsNow.current) {
        const looked: Looked = await historyApi.look(p.table.tableId, p.kept.file).then((l) => ({ differs: l.differs, revision: l.revision }), (e: unknown) => ({ error: errorMessage(e) }));
        if (off) return;
        setLooks((m) => ({ ...m, [p.id]: looked }));
      }
    })();
    return () => void (off = true);
  }, [partsKey, busy]);
  const decision = (p: Part): Decision => decisionOf(p, looks[p.id]);
  const parts = current?.parts ?? [];
  const shown = parts.filter((p) => inView(p.table) && inFilter(decision(p), filter));
  const ready = standing(ticked, parts, decision);
  // While a call runs the page stays on what the call is of: what it did is then said under the right name.
  const show = (to: string | null) => {
    if (useCheckpointsAsk.getState().working) return;
    setPick(to);
    setTicked(new Set());
    setSide("detail");
    setRemoving(false);
    setChosen(null);
    setResults([]);
    setFilter("all");
    setSaid(null);
    setProblem(null);
  };
  // Escape answers the question that is asked, and closes the page when none is. While a call runs there is nothing
  // left to cancel: Escape closes the page then, and what the call did is said where the user is.
  const asked = useRef<"remove" | "confirm" | null>(null);
  asked.current = removing ? "remove" : side === "confirm" ? "confirm" : null;
  const escape = useCallback(() => (useCheckpointsAsk.getState().working ? close() : asked.current === "remove" ? setRemoving(false) : asked.current === "confirm" ? setSide("detail") : close()), [close]);
  useFocusTrap(box, escape);
  // A control that had the keyboard and is gone (an answer given, a panel changed) leaves it with the page.
  // Never from a window that stands above the page.
  useEffect(() => void (document.activeElement === document.body && !document.querySelector(ABOVE) && box.current?.focus({ preventScroll: true })));
  const took = (tableId: number, state: Parameters<ReturnType<typeof useApp.getState>["setTableState"]>[1]) => {
    useApp.getState().setTableState(tableId, state);
    useApp.setState((s) => ({ tablesRevision: s.tablesRevision + 1 })); // the table's rows are read again
  };
  const putBack = () =>
    run(async () => {
      if (!current) return;
      setProblem(null);
      const done: Result[] = [];
      for (const p of ready) {
        const looked = looks[p.id];
        if (!looked || "error" in looked) continue;
        // The revision it was looked at goes with it: a table that changed since is refused, and nothing of it changes.
        const one = await historyApi.restore(p.table.tableId, p.kept.file, looked.revision).then(
          (r): Result => (took(p.table.tableId, r.state), { tableId: p.table.tableId, title: p.table.title, error: null, changed: r.changed > 0, before: r.before?.name ?? null, revision: r.state.revision, undone: false }),
          (e: unknown): Result => ({ tableId: p.table.tableId, title: p.table.title, error: errorMessage(e), changed: false, before: null, revision: -1, undone: false }),
        );
        done.push(one);
      }
      // The page was left meanwhile: what the user confirmed was still done, and is said where they are now.
      if (!alive.current) return void sayOutside(done.some((r) => r.error !== null), doneSaid("put back", current.name, done));
      setResults(done);
      setSide("done");
      setTicked(new Set());
      await readLists();
    });
  /** Whether the table's last step is still the put-back: only then is the table's Undo the put-back's. */
  const stillLast = (r: Result): boolean => useApp.getState().tables[r.tableId]?.state.revision === r.revision;
  const undo = (r: Result) =>
    run(async () => {
      setProblem(null);
      if (!stillLast(r)) return void setProblem(`${r.title} changed since it was put back. Its own Undo takes back its newest step first: look at what that is before you use it.`);
      try {
        const { stepGroup } = await import("../table/showGroup");
        const state = await stepGroup("Undo", r.tableId);
        if (!state) return;
        took(r.tableId, state);
        if (!alive.current) return void sayOutside(false, `${r.title}: taken back, it is as it was before the checkpoint was put back.`);
        setResults((all) => all.map((x) => (x === r ? { ...x, undone: true } : x)));
      } catch (e) {
        if (!alive.current) return void sayOutside(true, `${r.title} was not taken back: ${errorMessage(e)}`);
        setProblem(errorMessage(e));
      }
    });
  const remove = () =>
    run(async () => {
      if (!current) return;
      const outcomes: Outcome[] = [];
      for (const p of current.parts) outcomes.push({ title: p.table.title, error: await historyApi.remove(p.table.tableId, p.kept.file).then(() => null, (e: unknown) => errorMessage(e)) });
      const words = doneSaid("removed", current.name, outcomes);
      const failed = outcomes.some((o) => o.error !== null);
      await readLists();
      if (!alive.current) return void sayOutside(failed, words);
      // `show` does nothing while a call runs, and this is one: what it resets is reset here.
      setPick(failed ? current.name : null);
      setTicked(new Set());
      setSide("detail");
      setRemoving(false);
      setChosen(null);
      setResults([]);
      setFilter("all");
      setSaid(failed ? null : words);
      setProblem(failed ? words : null);
    });
  const goTo = (t: OpenTable, history = false) => {
    close();
    useApp.getState().activate(t.key);
    if (history) askHistory(t.tableId);
  };

  // A tab chosen in the title line is where the user went: the page gives way to it. So does a press on the tab in front.
  useEffect(() => useApp.subscribe((s, was) => void (s.activeTab !== was.activeTab && close())), [close]);
  useEffect(() => {
    const onClick = (e: MouseEvent) => void (e.target instanceof Element && e.target.closest(".studio-tabs [role=tab]") && close());
    document.addEventListener("click", onClick, true);
    return () => document.removeEventListener("click", onClick, true);
  }, [close]);

  const clients = [...new Set(open.map((t) => t.client))];
  const part = parts.find((p) => p.id === chosen) ?? shown[0];
  const looked = part ? looks[part.id] : undefined;
  const differsOf = (p: Part): string => {
    const l = looks[p.id];
    if (!l) return "Reading what it would change…";
    if ("error" in l) return l.error;
    return l.differs.length ? l.differs.map(diffSaid).join("; ") : "Nothing: the table holds exactly this.";
  };
  const find = (
    <div className="flex gap-2">
      <label className={cx(FIELD, "min-w-0 flex-1")}>
        <Search size={14} aria-hidden className="shrink-0 text-text-2" />
        <input type="text" role="searchbox" aria-label="Find a table or a client" placeholder="Find a table or a client" value={typed} onChange={(e) => setTyped(e.target.value)} className="min-w-0 flex-1 bg-transparent text-text-0 outline-none placeholder:text-text-3" />
      </label>
      <select aria-label="Of which client" value={client === EVERY ? "every" : client === null ? "outside" : String(client)} onChange={(e) => setClient(e.target.value === "every" ? EVERY : e.target.value === "outside" ? null : Number(e.target.value))} className="h-8 max-w-[220px] rounded-sm border border-line bg-bg-1 px-2 text-sm text-text-0 outline-none focus:border-gold/60">
        <option value="every">All clients</option>
        {clients.map((c) => <option key={c ?? "outside"} value={c ?? "outside"}>{nameOf(c)}</option>)}
      </select>
    </div>
  );
  const notes = (
    <>
      {busy && <p role="status" data-working className="rounded-sm border border-line bg-bg-1 px-2.5 py-1.5 text-xs text-text-1">Working: tables are being kept, put back or removed, one after the other. The page waits until that is done, and what it lists is read again then.</p>}
      {said && <p role="status" className="rounded-sm border border-line bg-bg-1 px-2.5 py-1.5 text-xs text-text-1">{said}</p>}
      {problem && <p role="alert" className="text-sm break-words text-err">{problem}</p>}
      {Object.keys(unread).length > 0 && <p role="alert" className="text-xs break-words text-warn">The snapshots of {formatCount(Object.keys(unread).length)} open table{Object.keys(unread).length === 1 ? "" : "s"} could not be read: {Object.values(unread)[0]}</p>}
    </>
  );

  return (
    <div ref={box} tabIndex={-1} role="dialog" aria-modal="true" aria-label="Checkpoints" data-checkpoints className="fixed inset-x-0 top-12 bottom-0 z-40 flex flex-col bg-bg-0 text-left outline-none">
      <header className="flex h-12 shrink-0 items-center gap-3 border-b border-line bg-[var(--chrome-low)] pr-2.5 pl-3">
        <Button tone="ghost" icon={ArrowLeft} onClick={close} title="Back to the work as you left it (Escape)">Studio</Button>
        <span aria-hidden className="h-5 w-px bg-line" />
        <h1 className="text-base font-semibold text-text-0">Checkpoints</h1>
        <Badge title="Snapshots are kept in the studio's own folder on this PC, outside the client. They are there after the studio was closed, until you remove them. They are not a save.">Kept on this PC</Badge>
        <span className="min-w-0 flex-1" />
        <Button tone="ghost" icon={ListChecks} title="Review all changes, in every table and client" onClick={() => void runCommand("review.all")}>Change centre</Button>
        <button type="button" aria-label="Close" title="Close (Escape)" className="flex h-7 w-7 items-center justify-center rounded-sm text-text-2 hover:bg-bg-3 hover:text-text-0" onClick={close}>
          <X size={15} />
        </button>
      </header>
      <div className="grid min-h-0 flex-1 grid-cols-[230px_minmax(0,1fr)_minmax(260px,27vw)]">
        <nav aria-label="Checkpoints kept" className="flex min-h-0 flex-col gap-0.5 overflow-y-auto border-r border-line bg-[var(--chrome-low)] p-2.5">
          <Button icon={Plus} disabled={busy} aria-current={pick === null ? "true" : undefined} className="w-full justify-center" onClick={() => show(null)}>New checkpoint</Button>
          <h2 className="flex items-baseline px-2.5 pt-4 pb-1.5 text-2xs font-semibold tracking-wider text-text-3 uppercase">
            <span className="flex-1">Of the open tables</span>
            <span className="tabular">{formatCount(checkpoints.length)}</span>
          </h2>
          {checkpoints.length === 0 && <p className="px-2.5 text-xs text-text-2">None yet. Give the tables as they are now a name, and they can be put back later.</p>}
          {checkpoints.map((c) => {
            const on = pick === c.name;
            return (
              <button key={c.name} type="button" disabled={busy} aria-current={on ? "true" : undefined} data-checkpoint={c.name} title={c.name} className={cx(NAV, "disabled:opacity-60", on ? "bg-bg-4 text-text-0" : "text-text-1 hover:bg-bg-2 hover:text-text-0")} onClick={() => show(c.name)}>
                <span className="w-full truncate text-sm font-medium">{c.name}</span>
                <span className="w-full truncate text-xs text-text-2">{checkpointSaid(c)}</span>
                <span className="w-full truncate text-2xs text-text-3">{formatDate(c.at)}</span>
              </button>
            );
          })}
          <div className="mt-auto border-t border-line px-2.5 pt-3 pb-1 text-xs text-text-2">
            <p className="flex items-center gap-1.5 font-medium text-text-0"><ShieldCheck size={14} aria-hidden className="text-ok" />Whole tables only</p>
            <p className="mt-1.5">A checkpoint keeps each ticked table whole, unsaved changes and all. It never holds a client's files, a picture, a sound or a change list, and it is not a save.</p>
            <p className="mt-1.5">Only the tables that are open are listed. A table that is closed keeps its snapshots: open it to see them here.</p>
            {(out.auto > 0 || out.unread > 0) && <p className="mt-1.5">{[out.auto ? `${formatCount(out.auto)} kept by the studio itself` : null, out.unread ? `${formatCount(out.unread)} that ${out.unread === 1 ? "does" : "do"} not read` : null].filter(Boolean).join(" and ")}: each table's own History lists them.</p>}
          </div>
        </nav>
        {current ? (
          <main className="flex min-h-0 min-w-0 flex-col">
            <div className="flex shrink-0 flex-col gap-3 border-b border-line px-5 pt-5 pb-3">
              <div className="flex items-start gap-3">
                <div className="min-w-0 flex-1">
                  <h2 className="text-xl font-semibold tracking-tight break-words text-text-0">{current.name}</h2>
                  <p className="mt-1 text-xs text-text-2">{headSaid(current, formatDate)}</p>
                </div>
                <Button tone="ghost" icon={Trash2} disabled={busy || removing} onClick={() => setRemoving(true)}>Remove the checkpoint…</Button>
              </div>
              {removing && (
                <div role="alertdialog" aria-label="Remove the checkpoint" className="flex flex-wrap items-center gap-x-3 gap-y-2 rounded-sm border border-line-strong bg-bg-1 px-3 py-2 text-xs text-text-1">
                  <p className="min-w-0 flex-1 basis-72">
                    <span className="font-semibold text-text-0">Remove “{current.name}”?</span> Its {formatCount(current.parts.length)} snapshot{current.parts.length === 1 ? "" : "s"} of the open tables {current.parts.length === 1 ? "is" : "are"} removed from this PC for good. The tables themselves stay as they are.
                  </p>
                  <Button tone="ghost" autoFocus onClick={() => setRemoving(false)}>Keep it</Button>
                  <Button tone="danger" disabled={busy} data-remove-checkpoint onClick={() => void remove()}>Remove it for good</Button>
                </div>
              )}
              {notes}
              <div className="flex flex-wrap gap-x-5 gap-y-1 text-sm" role="group" aria-label="Which tables are listed">
                {FILTERS.map((f) => (
                  <button key={f.id} type="button" aria-pressed={filter === f.id} data-filter={f.id} className={cx("flex items-center gap-1.5 border-b-2 pb-1", filter === f.id ? "border-gold font-medium text-text-0" : "border-transparent text-text-1 hover:text-text-0")} onClick={() => setFilter(f.id)}>
                    {f.label}
                    <span className="rounded-sm bg-bg-3 px-1.5 text-xs text-text-1 tabular">{formatCount(parts.filter((p) => inFilter(decision(p), f.id)).length)}</span>
                  </button>
                ))}
              </div>
              {find}
            </div>
            <div role="grid" aria-label="The tables of this checkpoint" className="flex min-h-0 flex-1 flex-col overflow-y-auto text-xs">
              <div role="row" className={cx(ONE_COLUMNS, "h-8 shrink-0 border-b border-line text-2xs font-semibold text-text-2")}>
                <span role="columnheader"><span className="sr-only">Ticked</span></span>
                <span role="columnheader">Table</span>
                <span role="columnheader">Kept</span>
                <span role="columnheader">Putting it back changes</span>
                <span role="columnheader">Decision</span>
              </div>
              {shown.map((p) => {
                const d = decision(p);
                return (
                  <div role="row" key={p.id} tabIndex={0} aria-selected={part?.id === p.id} data-part={p.id} className={cx(ONE_COLUMNS, "min-h-[52px] shrink-0 cursor-pointer border-b border-line/60 py-1.5 outline-none focus-visible:ring-1 focus-visible:ring-gold/70", part?.id === p.id ? "bg-bg-4" : "hover:bg-bg-2")} onClick={() => (setChosen(p.id), side !== "confirm" && setSide("detail"))} onKeyDown={(e) => rowKeys(e, () => (setChosen(p.id), side !== "confirm" && setSide("detail")))}>
                    <span role="gridcell">
                      <input type="checkbox" aria-label={`Put back ${p.table.title}`} disabled={d !== "ready" || busy} title={d === "ready" ? undefined : d === "locked" ? (p.table.locked ?? undefined) : DECISION_WORD[d]} checked={d === "ready" && ticked.has(p.id)} onClick={(e) => e.stopPropagation()} onChange={(e) => setTicked((t) => tickOne(t, parts, p.id, e.target.checked))} />
                    </span>
                    <span role="gridcell" className="min-w-0">
                      <span className="block truncate text-sm font-semibold text-text-0" title={p.table.title}>{p.table.title}</span>
                      <span className="block truncate text-text-2">{nameOf(p.table.client)}</span>
                    </span>
                    <span role="gridcell" className="min-w-0 break-words text-text-1">{keptSaid(p.kept, formatDate, formatBytes)}</span>
                    <span role="gridcell" className={cx("min-w-0 break-words", d === "failed" ? "text-err" : d === "ready" || d === "locked" ? "font-mono text-text-0" : "text-text-2")}>{differsOf(p)}</span>
                    <span role="gridcell"><Badge tone={TONE[d]} title={d === "locked" ? (p.table.locked ?? undefined) : undefined}>{DECISION_WORD[d]}</Badge></span>
                  </div>
                );
              })}
              {shown.length === 0 && <p className="px-5 py-4 text-sm text-text-2">{parts.length ? "None of its tables is left by what you picked or typed." : "None of its tables is open any more."}</p>}
            </div>
            <div className="flex h-14 shrink-0 items-center gap-3 border-t border-line px-5 text-sm">
              <button type="button" className="text-gold hover:underline disabled:text-text-3 disabled:no-underline" disabled={busy || readyTicks(parts, decision).size === 0} onClick={() => setTicked(readyTicks(parts, decision))}>Tick the ready ones</button>
              <button type="button" className="text-gold hover:underline disabled:text-text-3 disabled:no-underline" disabled={busy || ticked.size === 0} onClick={() => setTicked(new Set())}>Clear</button>
              <span className="min-w-0 flex-1 text-xs text-text-2" aria-live="polite">{formatCount(ready.length)} ticked</span>
              <Button tone="primary" icon={ListChecks} disabled={busy || ready.length === 0} title={ready.length ? "Shows what is put back, before anything changes" : "Tick a table that is ready first"} onClick={() => setSide("confirm")}>{ready.length ? `Review ${formatCount(ready.length)}` : "Review"}</Button>
            </div>
          </main>
        ) : (
          <main className="flex min-h-0 min-w-0 flex-col">
            <div className="flex shrink-0 flex-col gap-3 border-b border-line px-5 pt-5 pb-3">
              <div>
                <h2 className="text-xl font-semibold tracking-tight text-text-0">Keep the open tables</h2>
                <p className="mt-1 text-xs text-text-2">{open.length ? `${formatCount(open.length)} open table${open.length === 1 ? "" : "s"} · ${formatCount(open.filter((t) => t.dirty).length)} with unsaved changes` : "No table is open."}</p>
              </div>
              {pick !== null && <p className="text-xs text-warn">“{pick}” has no table open any more: name a new checkpoint, or pick one at the left.</p>}
              {notes}
              <label className="flex items-center gap-3 text-sm text-text-1">
                <span className="shrink-0">Checkpoint name</span>
                <span className={cx(FIELD, "min-w-0 flex-1")}>
                  <input type="text" data-checkpoint-name autoFocus value={name} maxLength={NAME_MOST * 2} onChange={(e) => setName(e.target.value)} onKeyDown={(e) => e.key === "Enter" && !bad && !busy && keeping.length > 0 && void keep()} placeholder="Before the summer event" autoComplete="off" spellCheck={false} className="min-w-0 flex-1 bg-transparent text-text-0 outline-none placeholder:text-text-3" />
                </span>
              </label>
              {name.trim() !== "" && bad && <p className="text-xs text-warn">{bad}</p>}
              {find}
            </div>
            <div role="grid" aria-label="The open tables" className="flex min-h-0 flex-1 flex-col overflow-y-auto text-xs">
              <div role="row" className={cx(NEW_COLUMNS, "h-8 shrink-0 border-b border-line text-2xs font-semibold text-text-2")}>
                <span role="columnheader"><span className="sr-only">Ticked</span></span>
                <span role="columnheader">Table</span>
                <span role="columnheader">Holds now</span>
                <span role="columnheader">Snapshots kept</span>
              </div>
              {open.filter(inView).map((t) => {
                const own = (kept[t.tableId] ?? []).filter((k) => !k.auto && !k.problem).length;
                const full = own >= MOST;
                const on = toKeep.has(t.tableId);
                const flip = () => setPicked(new Set(on ? [...toKeep].filter((id) => id !== t.tableId) : [...toKeep, t.tableId]));
                return (
                  <div role="row" key={t.tableId} tabIndex={0} data-table={t.tableId} className={cx(NEW_COLUMNS, "min-h-[46px] shrink-0 cursor-pointer border-b border-line/60 py-1.5 outline-none focus-visible:ring-1 focus-visible:ring-gold/70", on ? "bg-bg-2" : "hover:bg-bg-2")} onClick={flip} onKeyDown={(e) => rowKeys(e, flip)}>
                    <span role="gridcell"><input type="checkbox" aria-label={`Keep ${t.title}`} disabled={busy} checked={on} onClick={(e) => e.stopPropagation()} onChange={flip} /></span>
                    <span role="gridcell" className="min-w-0">
                      <span className="block truncate text-sm font-semibold text-text-0" title={t.title}>{t.title}</span>
                      <span className="block truncate text-text-2">{nameOf(t.client)}</span>
                    </span>
                    <span role="gridcell" className={cx("min-w-0 truncate", t.dirty ? "font-medium text-gold" : "text-text-2")}>{holdsSaid(t)}</span>
                    <span role="gridcell" className={cx("min-w-0 truncate", full ? "text-warn" : "text-text-2")} title={full ? "The most a table keeps: remove one in its own History first" : undefined}>{unread[t.tableId] ? "could not be read" : `${formatCount(own)} of ${MOST}`}</span>
                  </div>
                );
              })}
              {open.length === 0 && <p className="px-5 py-4 text-sm text-text-2">A checkpoint is of open tables. Open the tables you want to keep, then come back here.</p>}
              {open.length > 0 && open.filter(inView).length === 0 && <p className="px-5 py-4 text-sm text-text-2">No open table is left by what you picked or typed.</p>}
            </div>
            <div className="flex h-14 shrink-0 items-center gap-3 border-t border-line px-5 text-sm">
              <span className="min-w-0 flex-1 text-xs text-text-2" aria-live="polite">{formatCount(keeping.length)} to keep{keeping.some((t) => !inView(t)) ? `, ${formatCount(keeping.filter((t) => !inView(t)).length)} of them not shown here` : ""}</span>
              <Button tone="primary" icon={History} disabled={busy || !!bad || keeping.length === 0} title={bad ?? (keeping.length ? undefined : "Tick a table first")} onClick={() => void keep()}>Keep checkpoint</Button>
            </div>
          </main>
        )}
        <aside aria-label={current ? "The table chosen" : "What a checkpoint is"} className="flex min-h-0 flex-col border-l border-line bg-bg-1">
          {!current ? (
            <div className="flex flex-col gap-2 px-4 py-5 text-sm text-text-2">
              <h2 className="font-semibold text-text-0">A new checkpoint</h2>
              <p>Give the tables as they are now a name. Each ticked table is kept whole under it, with what is unsaved in it.</p>
              <p>Putting it back later first shows what would change, table by table. Each table is then changed as one change that one Undo takes back, and nothing is saved by it.</p>
              <p>A table keeps up to {MOST} snapshots of your own.</p>
            </div>
          ) : side === "confirm" ? (
            <>
              <div className="flex flex-col gap-2 border-b border-line px-4 pt-4 pb-3.5">
                <ListChecks size={22} aria-hidden className="text-gold" />
                <h2 className="text-lg font-semibold text-text-0">Put back {formatCount(ready.length)} table{ready.length === 1 ? "" : "s"}?</h2>
                <p className="text-xs text-text-2">{confirmSaid(ready.length)}</p>
                {recoveryNote(Math.max(0, ...ready.map((p) => p.kept.size))) && <p className="text-xs text-warn">{recoveryNote(Math.max(0, ...ready.map((p) => p.kept.size)))}</p>}
              </div>
              <ul className="flex min-h-0 flex-1 flex-col overflow-y-auto text-xs">
                {ready.map((p) => (
                  <li key={p.id} className="flex flex-col gap-1 border-b border-line/60 px-4 py-2.5">
                    <span className="text-sm font-semibold break-words text-text-0">{p.table.title}</span>
                    <span className="font-mono break-words text-text-1">{differsOf(p)}</span>
                  </li>
                ))}
              </ul>
              {/* Keyed: these are new buttons and not the last panel's, so the way out takes the keyboard as the panel appears. */}
              <div key="confirm" className="flex shrink-0 flex-wrap justify-end gap-2 border-t border-line px-4 py-3">
                <Button tone="ghost" autoFocus disabled={busy} onClick={() => setSide("detail")}>Cancel</Button>
                <Button tone="primary" icon={History} disabled={busy || ready.length === 0} data-put-back onClick={() => void putBack()}>Put back the {formatCount(ready.length)}</Button>
              </div>
            </>
          ) : side === "done" ? (
            <>
              <div className="flex flex-col gap-2 border-b border-line px-4 pt-4 pb-3.5">
                <CircleCheck size={22} aria-hidden className={results.some((r) => r.error !== null) ? "text-warn" : "text-ok"} />
                <h2 className="text-lg font-semibold text-text-0">{results.some((r) => r.error === null) ? "Put back" : "Nothing was put back"}</h2>
                <p role="status" className="text-xs break-words text-text-2">{doneSaid("put back", current.name, results)}{results.some((r) => r.changed) ? " Nothing is saved yet: look at the tables before you save them." : ""}</p>
              </div>
              <ul className="flex min-h-0 flex-1 flex-col overflow-y-auto text-xs">
                {results.map((r) => (
                  <li key={r.tableId} className="flex flex-col gap-1 border-b border-line/60 px-4 py-2.5">
                    <span className="text-sm font-semibold break-words text-text-0">{r.title}</span>
                    {r.error !== null ? (
                      <span className="break-words text-err">Not put back, and nothing of it changed: {r.error}</span>
                    ) : r.undone ? (
                      <span className="text-text-2">Taken back: the table is as it was before.</span>
                    ) : r.changed ? (
                      <span className="flex flex-wrap items-center gap-2 text-text-1">
                        <span className="min-w-0 flex-1 break-words">One change. The table as it was is kept as “{r.before ?? "a snapshot"}”.{open.find((t) => t.tableId === r.tableId)?.revision === r.revision ? "" : " The table changed since. Its own Undo takes back its newest step first: look at what that is before you use it."}</span>
                        {open.find((t) => t.tableId === r.tableId)?.revision === r.revision && <Button tone="ghost" icon={Undo2} disabled={busy} aria-label={`Undo putting back ${r.title}`} onClick={() => void undo(r)}>Undo</Button>}
                      </span>
                    ) : (
                      <span className="text-text-2">It held all of it already: nothing was changed.</span>
                    )}
                  </li>
                ))}
              </ul>
              <div key="done" className="flex shrink-0 flex-wrap justify-end gap-2 border-t border-line px-4 py-3">
                <Button tone="ghost" onClick={() => setSide("detail")}>Done</Button>
                <Button tone="primary" icon={ListChecks} onClick={() => void runCommand("review.all")}>Inspect the changes</Button>
              </div>
            </>
          ) : part ? (
            <>
              <div className="flex flex-col gap-1 border-b border-line px-4 pt-4 pb-3.5">
                <span className="text-2xs font-semibold tracking-wider text-text-3 uppercase">{DECISION_WORD[decision(part)]}</span>
                <h2 className="text-lg font-semibold break-words text-text-0">{part.table.title}</h2>
                <p className="text-xs break-words text-text-2">{nameOf(part.table.client)}</p>
              </div>
              <div className="flex min-h-0 flex-1 flex-col gap-3 overflow-y-auto px-4 py-4 text-sm">
                <div>
                  <p className="text-xs text-text-2">Kept</p>
                  <p className="mt-1 break-words text-text-0">{keptSaid(part.kept, formatDate, formatBytes)}</p>
                </div>
                <div>
                  <p className="text-xs text-text-2">The table now</p>
                  <p className="mt-1 text-text-0">{holdsSaid(part.table)}</p>
                </div>
                <div className="border-t border-line pt-3">
                  <p className="text-xs text-text-2">Putting it back changes</p>
                  {looked && !("error" in looked) && looked.differs.length > 0 ? (
                    <ul className="mt-1 flex flex-col gap-0.5 font-mono text-xs text-text-0">{looked.differs.map((d) => <li key={d.field} className="break-words">{diffSaid(d)}</li>)}</ul>
                  ) : (
                    <p className={cx("mt-1 break-words", looked && "error" in looked ? "text-err" : "text-text-0")}>{differsOf(part)}</p>
                  )}
                </div>
                {part.table.locked && <p className="text-xs break-words text-warn">Nothing can be put back into it: {part.table.locked}</p>}
              </div>
              <div className="flex shrink-0 flex-wrap justify-end gap-2 border-t border-line px-4 py-3">
                <Button tone="ghost" onClick={() => goTo(part.table, true)}>Its own History…</Button>
                <Button onClick={() => goTo(part.table)}>Go to the table</Button>
              </div>
            </>
          ) : (
            <div className="flex flex-col gap-3 px-4 py-5 text-sm text-text-2">
              <h2 className="font-semibold text-text-0">No table listed</h2>
              <p>What you picked or typed leaves none of this checkpoint's tables.</p>
            </div>
          )}
        </aside>
      </div>
    </div>
  );
}

export default function CheckpointsLayer() {
  const open = useCheckpointsAsk((s) => s.open);
  const close = useCallback(() => useCheckpointsAsk.setState({ open: false }), []);
  if (!open) return null;
  return <Window close={close} />;
}
