// Review changes: every unsaved change of a client's table, beside what the client's file, the server's own file and the
// old server's database hold for it. The changes to save and where they go are chosen here; the statements a database
// save would send are shown and made again with every choice. Nothing is written until the one button is pressed; the
// changes not taken stay in the table, unsaved. Works with no database: its values are then said to be unknown.
// A monster's values only the server has (serverDrafts.ts) are listed too, and go in the same database save.
// A table the server keeps its own file of (NpcQuest, KillStatus) is saved into that file and the client in one step.
// Loads in its own chunk.
import { Suspense, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { ArrowRight, Columns2, Database, Download, Save } from "lucide-react";
import { api, errorMessage, type Issue, type TableChanges, type TableInfo } from "../../lib/api";
import { dbApi, type Beside, type Edit, type Plan, type Saved } from "../../lib/legacy/dbApi";
import { markWaiting } from "../../components/QuickServer";
import { afterSent, draftEdits, editId, editWords, extraOf, overNow, useServerDrafts, withDraft, type ServerDraft } from "./serverDrafts";
import { pickConnection, useDbChoice } from "../../lib/legacy/dbChoice";
import { setupApi, useSetups } from "../../lib/legacy/setupApi";
import { Badge, Button, WithReason, cx } from "../../components/ui/primitives";
import { FooterNote, Modal } from "../../components/Modal";
import { afterStage, tableTitle, useApp } from "../../stores/app";
import { changeName } from "../table/changed";
import { connectionText, STATE_LABEL } from "../legacy/setup";
import { chosenConnection, databaseName, openConnections, scriptName } from "../legacy/dbPairs";
import { keptWords } from "../legacy/dbEdits";
import { openPair } from "../legacy/openFile";
import { pairsApi } from "../legacy/pairFlow";
import type { FileBeside } from "../legacy/pairs";
import { useLiveGuard } from "../../lib/liveGuard";
import { PAIRED } from "../legacy/pairedTables";
import { DbConnect } from "../legacy/route";
import { refreshSetup, WritingSwitch } from "../legacy/useDbWindow";
import { closeReview, useReviewAsk } from "./ask";
import { AddRows } from "./AddRows";
import { addsOf, always, applyOf, applyWhy, applyWords, changeId, clientSide, dbSide, fileSide, issuesOf, missingRows, MOST, pairOf, restWords, rowsOf, serverWords, tick, type DbSide, type FileSide } from "./rules";

const SELECT = "h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0";
/** The checks listed; the table's Problems has the rest. */
const MOST_ISSUES = 20;

/** What an apply did, shown until the review is closed. */
interface Done {
  /** What a save into the server's own file said. */
  file?: string;
  staged: number;
  saved: Saved | null;
  /** The rows the save added to the database. */
  added?: number;
  database: string;
  warnings: string[];
}

export default function ReviewLayer() {
  const tableId = useReviewAsk((s) => s.tableId);
  const info = useApp((s) => (tableId === null ? undefined : s.tables[tableId]));
  const lost = tableId !== null && !info;
  useEffect(() => void (lost && closeReview(true)), [lost]);
  return info ? <ReviewChanges key={info.tableId} info={info} /> : null;
}

function DbCell({ side }: { side: DbSide | undefined }) {
  if (side?.kind === "write") {
    return (
      <>
        <span className="font-mono text-text-2">{side.value || "empty"}</span> <span className="text-text-3">in {side.column}</span>
      </>
    );
  }
  if (side?.kind === "same") return <span className="text-ok">Has the new value already</span>;
  if (side?.kind === "unknown") return <span className="text-warn">Not verified: {side.why}</span>;
  return <span className="text-text-3">{side?.why}</span>;
}

function FileCell({ side }: { side: FileSide | undefined }) {
  if (side?.kind === "write") return <span className="font-mono text-text-2">{side.value || "empty"}</span>;
  if (side?.kind === "same") return <span className="text-ok">Has the new value already</span>;
  if (side?.kind === "unknown") return <span className="text-warn">Not verified: {side.why}</span>;
  return <span className="text-text-3">{side?.why}</span>;
}

function DoneNote({ done }: { done: Done }) {
  const one = done.staged === 1;
  return (
    <div role="status" className="flex flex-col gap-1 rounded-sm border border-ok/40 bg-ok/5 px-3 py-2 text-sm text-text-0" data-selectable>
      {done.file && <p>{done.file}</p>}
      {done.staged > 0 && !done.file && (
        <p>
          {done.staged} change{one ? "" : "s"} staged in the client's change list. Save on the client writes {one ? "it" : "them"} into data.sah and data.saf; Undo there takes {one ? "it" : "them"} back.
        </p>
      )}
      {done.saved && (
        <p>
          {done.saved.rows} row{done.saved.rows === 1 ? "" : "s"} of {done.database} {done.added ? `written (${done.added} new)` : "changed"} and read back. {keptWords(done.saved)}.
        </p>
      )}
      {done.warnings.map((w) => <p key={w} className="text-warn">{w}</p>)}
    </div>
  );
}

function ReviewChanges({ info }: { info: TableInfo }) {
  const { tableId, archiveId, schemaId, state } = info;
  const setup = useSetups((s) => s[archiveId]);
  const open = openConnections(setup);
  const [index, setIndex] = useState(() => chosenConnection(setup, useDbChoice.getState().pick[archiveId])?.index ?? -1);
  const own = setup?.connections[index];
  const online = !!own && own.state !== "offline";
  const paired = schemaId in PAIRED;
  const [list, setList] = useState<TableChanges | null>(null);
  const [issues, setIssues] = useState<Issue[]>([]);
  const [picked, setPicked] = useState<ReadonlySet<string> | null>(null); // null: every change, until one is unticked
  // A monster's values only the server has, typed in Quick edit: they can only go to the database.
  const drafts = useServerDrafts((s) => (schemaId === "MONS" ? s.drafts[archiveId] : undefined));
  const waiting = useMemo(() => Object.values(drafts ?? {}).flatMap((d) => draftEdits(d).map((e) => ({ d, e, id: editId(d.mob, e) }))), [drafts]);
  const [off, setOff] = useState<ReadonlySet<string>>(new Set());
  // The records a save gives the database a row for, each asked for by its own tick, and the model rows typed for them.
  const [addOn, setAddOn] = useState<ReadonlySet<number>>(new Set());
  const [models, setModels] = useState<Readonly<Record<number, string>>>({});
  const [to, setTo] = useState(() => ({ client: true, database: schemaId === "MONS" && !!useServerDrafts.getState().drafts[archiveId], file: false }));
  const [file, setFile] = useState<{ of: TableChanges; read: FileBeside } | { of: TableChanges; why: string } | null>(null);
  const live = useLiveGuard((s) => s.live);
  const [beside, setBeside] = useState<{ of: TableChanges; index: number; read: Beside } | null>(null);
  const [plan, setPlan] = useState<{ of: string; plan: Plan } | null>(null);
  const [busy, setBusy] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [done, setDone] = useState<Done | null>(null);
  const [connecting, setConnecting] = useState(false);
  const [again, setAgain] = useState(0);
  const name = tableTitle(info);
  const client = useApp((s) => s.archives[archiveId]?.client);

  useEffect(() => {
    if (setup) return;
    setupApi.get(archiveId).then((s) => useSetups.setState({ [archiveId]: s }), () => undefined);
  }, [archiveId, setup]);
  // The first connection that is open, once the setup is read or one is made here.
  const first = chosenConnection(setup, useDbChoice((s) => s.pick[archiveId]))?.index ?? -1;
  useEffect(() => void (!online && first >= 0 && setIndex(first)), [online, first]);

  useEffect(() => {
    let live = true;
    void Promise.all([api.tableChanges(tableId, 0, MOST), api.tableValidate(tableId).catch(() => [])]).then(
      ([l, i]) => live && (setList(l), setIssues(i)),
      (e: unknown) => live && setProblem(errorMessage(e)),
    );
    return () => void (live = false);
  }, [tableId, state.revision, state.dirty, again]);
  const changes = useMemo(() => list?.changes ?? [], [list]);
  const stale = !list || list.revision !== state.revision;

  // The changed rows beside the database, read once for each state of the table and each connection.
  useEffect(() => {
    const rows = rowsOf(changes);
    if (!list || !paired || !online || stale || !rows.length) return;
    let live = true;
    dbApi.beside(tableId, index, rows).then(
      (read) => live && setBeside({ of: list, index, read }),
      (e: unknown) => live && (setBeside(null), setProblem(`The database was not read: ${errorMessage(e)}`), void refreshSetup(archiveId)),
    );
    return () => void (live = false);
  }, [list, changes, paired, online, stale, index, tableId, archiveId]);
  const read = beside && online && beside.index === index && beside.of === list ? beside.read : null;
  const unread = online ? "reading it" : "no database is connected";
  const sides = useMemo(() => new Map(changes.map((c) => [changeId(c), dbSide(c, schemaId, read, unread)])), [changes, schemaId, read, unread]);

  // The server's own file beside the changes, read once for each state of the table.
  const pair = pairOf(schemaId, info.title);
  const linked = !!pair && !!setup?.server;
  useEffect(() => {
    if (!list || !linked || stale || !changes.length) return;
    let alive = true;
    pairsApi.review(tableId).then(
      (read) => alive && setFile({ of: list, read }),
      (e: unknown) => alive && setFile({ of: list, why: errorMessage(e) }),
    );
    return () => void (alive = false);
  }, [list, changes, linked, stale, tableId, again]);
  const fileNow = file && file.of === list ? file : null;
  const fileRead = fileNow && "read" in fileNow ? fileNow.read : null;
  const fileWhy = !linked ? null : live ? "This PC is set as the one that runs the live game, so nothing is written into the server's folder from here" : fileNow && "why" in fileNow ? fileNow.why : (fileRead?.refused ?? null);
  const files = useMemo(() => new Map(changes.map((c) => [changeId(c), fileSide(c, fileRead, "reading it")])), [changes, fileRead]);

  const chosen = useMemo(() => new Set(changes.filter((c) => !picked || always(c) || picked.has(changeId(c))).map(changeId)), [changes, picked]);
  const target = useMemo(() => ({ client: to.client, database: to.database && online && paired, file: to.file && linked && !fileWhy }), [to, online, paired, linked, fileWhy]);
  const extra = useMemo(() => (target.database ? extraOf(drafts, off) : []), [target.database, drafts, off]);
  const more = extra.reduce((n, e) => n + e.edits.length, 0);
  const missing = useMemo(() => missingRows(changes, read), [changes, read]);
  const adds = useMemo(() => (target.database ? addsOf(missing, addOn, models, schemaId) : []), [target.database, missing, addOn, models, schemaId]);
  const apply = useMemo(() => ({ ...applyOf(changes, chosen, sides, target, files), more, adds }), [changes, chosen, sides, target, files, more, adds]);
  const { picks } = apply;
  const sends = picks.length > 0 || extra.length > 0 || adds.length > 0;
  // The monsters as the database holds them now, under what was typed: a draft can be older than its database.
  useEffect(() => {
    if (schemaId !== "MONS" || !online) return;
    let alive = true;
    for (const d of Object.values(useServerDrafts.getState().drafts[archiveId] ?? {})) {
      dbApi.monster(archiveId, index, d.mob).then((m) => {
        if (!alive) return;
        useServerDrafts.setState((s) => {
          const kept = s.drafts[archiveId]?.[d.mob];
          return kept ? { drafts: withDraft(s.drafts, archiveId, overNow(kept, m)) } : s;
        });
        markWaiting(archiveId);
      }, (e: unknown) => alive && setProblem(`Monster ${d.mob} was not read from the database: ${errorMessage(e)}`));
    }
    return () => void (alive = false);
  }, [schemaId, online, index, archiveId, again]);
  // The statements are of one selection of one state of the table: another selection has none until they are made again.
  const of = JSON.stringify([list?.revision, index, again, picks, extra, adds]);
  const now = plan?.of === of ? plan.plan : null;
  const asked = useRef("");
  useEffect(() => {
    asked.current = of;
    if (!sends || stale) return;
    dbApi.plan(tableId, index, picks, null, null, extra, adds).then(
      (p) => asked.current === of && setPlan({ of, plan: p }),
      (e: unknown) => asked.current === of && setProblem(errorMessage(e)),
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `of` names the picks, the connection and the table's state
  }, [of, stale]);

  const database = own ? databaseName(own.database) : "";
  const onlyThere = !changes.length && waiting.length > 0 && !target.database;
  const why = busy ?? (onlyThere ? (online ? "Tick the server's database: these values are only there" : "Connect the server's database: these values are only there") : null) ?? applyWhy(apply, target, { ticked: chosen.size + more, stale, reading: !read && rowsOf(changes).length > 0, plan: !!now, writing: own?.state === "writing", database, readingFile: !fileRead });
  const close = useCallback(() => void (!busy && !connecting && closeReview()), [busy, connecting]);
  const choose = (next: ReadonlySet<string> | null) => (setProblem(null), setPicked(next));

  const run = async () => {
    if (why || !list) return;
    setBusy(apply.file.length ? "Saving: the server's file, then the client's change list…" : sends ? "Saving: the client's file first, then one transaction, read back…" : "Staging in the client's change list…");
    setProblem(null);
    setDone(null);
    try {
      if (apply.file.length && fileRead) {
        const saved = await pairsApi.reviewSave(tableId, { seen: list.revision, keep: apply.file }, apply.keep.length > 0, fileRead.seen);
        useApp.getState().setTableState(tableId, saved.state);
        setDone({ file: saved.message, staged: apply.keep.length, saved: null, database, warnings: [] });
      } else if (sends) {
        const saved = await dbApi.save(tableId, index, picks, now!.token, null, clientSide(list.revision, apply), extra, adds);
        // What was sent is in the database now, and typed no more; what was left out still waits.
        useServerDrafts.setState((s) => ({
          drafts: extra.reduce((all, x) => {
            const kept = all[archiveId]?.[x.mob];
            return kept ? withDraft(all, archiveId, afterSent(kept, x.edits)) : all;
          }, s.drafts),
        }));
        markWaiting(archiveId);
        setDone({ staged: saved.staged ? apply.keep.length : 0, saved, added: adds.length, database, warnings: [] });
        setAddOn(new Set());
      } else {
        const result = await api.tableStageOnly(tableId, { seen: list.revision, keep: apply.keep });
        afterStage(tableId, result);
        setDone({ staged: apply.keep.length, saved: null, database, warnings: result.warnings.map((w) => w.message) });
      }
      setPicked(new Set()); // what was left out stays left out
    } catch (e) {
      setProblem(`Not applied, and your edits are still in the table. ${errorMessage(e)}`);
    }
    // The table and the connections as they are now: a refused save can have closed one, and the list is read again.
    setBeside(null);
    setFile(null);
    await api.tableInfo(tableId).then(useApp.getState().setTableInfo).catch(() => undefined);
    useApp.getState().archiveChanged(archiveId);
    if (sends) await refreshSetup(archiveId);
    setBusy(null);
    setAgain((a) => a + 1);
  };
  const exportSql = async () => {
    if (!now || !own) return;
    try {
      const path = await api.saveFile("Export the SQL", scriptName(read?.table ?? name, own.engine), ["sql"], "SQL script");
      if (!path) return;
      await dbApi.planScript(tableId, index, picks, own.engine, path, extra, adds);
      useApp.getState().toast("ok", `The SQL is in ${path}: nothing was sent to the database`);
    } catch (e) {
      setProblem(errorMessage(e));
    }
  };

  const about = issuesOf(issues, changes);
  const nothing = !stale && changes.length === 0 && !waiting.length;
  const discard = (d: ServerDraft, e: Edit) => {
    const [typed, drops] = [{ ...d.typed }, { ...d.drops }];
    if (e.kind === "value") delete typed[e.column];
    else delete drops[e.place];
    useServerDrafts.setState((s) => ({ drafts: withDraft(s.drafts, archiveId, { ...d, typed, drops }) }));
    markWaiting(archiveId);
  };
  const footnote = busy ?? (nothing ? "" : [why, restWords(list?.total ?? 0, apply)].filter(Boolean).join(". "));
  return (
    <>
      <div className={connecting ? "hidden" : "contents"}>
        <Modal
          title={`Review changes: ${name}`}
          width={980}
          onClose={close}
          footer={
            <>
              {problem ? <FooterNote alert tone="text-err">{problem}</FooterNote> : <FooterNote tone="text-text-2">{footnote}</FooterNote>}
              <Button tone="ghost" onClick={close} disabled={!!busy}>{done || nothing ? "Close" : "Cancel"}</Button>
              {!nothing && target.database && <Button icon={Download} onClick={() => void exportSql()} disabled={!!busy || !now}>Export SQL…</Button>}
              {!nothing && (
                <WithReason reason={why}>
                  <Button tone="primary" icon={Save} onClick={() => void run()} disabled={!!why}>{applyWords(apply)}</Button>
                </WithReason>
              )}
            </>
          }
        >
          <div className="flex flex-col gap-4 text-xs">
            <p className="text-text-2" data-selectable>{[client?.name, client?.profile?.name, info.title, info.codePage].filter(Boolean).join(" · ")}</p>
            {done && <DoneNote done={done} />}
            <fieldset className="flex flex-col gap-2 rounded-sm border border-line p-3" disabled={!!busy}>
              <legend className="px-1 text-sm font-medium text-text-0">Where the ticked changes go</legend>
              <label className="flex items-center gap-2 text-sm text-text-0">
                <input type="checkbox" className="accent-gold" checked={to.client} onChange={(e) => setTo({ ...to, client: e.target.checked })} />
                The client: its change list
              </label>
              {paired && (
                <div className="flex flex-wrap items-center gap-2">
                  <label className={cx("flex items-center gap-2 text-sm", online ? "text-text-0" : "text-text-3")}>
                    <input type="checkbox" className="accent-gold" checked={target.database} disabled={!online} onChange={(e) => setTo({ ...to, database: e.target.checked })} />
                    The server's database: {PAIRED[schemaId]}
                  </label>
                  {online ? (
                    <>
                      <select
                        aria-label="Database"
                        className={cx(SELECT, "min-w-0 flex-1")}
                        value={index}
                        onChange={(e) => {
                          const at = Number(e.target.value), c = setup?.connections[at];
                          if (c) pickConnection(archiveId, c);
                          setIndex(at);
                        }}
                      >
                        {open.map((c) => <option key={c.index} value={c.index}>{connectionText(c.connection)} · {STATE_LABEL[c.connection.state]}</option>)}
                      </select>
                      {target.database && <WritingSwitch archiveId={archiveId} index={index} connection={own} disabled={!!busy} />}
                    </>
                  ) : (
                    <>
                      <span className="text-text-2">Not connected. The client can be saved without it.</span>
                      <Button icon={Database} onClick={() => setConnecting(true)}>Connect…</Button>
                    </>
                  )}
                </div>
              )}
              {linked && (
                <label className={cx("flex items-center gap-2 text-sm", fileWhy ? "text-text-3" : "text-text-0")}>
                  <input type="checkbox" className="accent-gold" checked={!!target.file} disabled={!!fileWhy} onChange={(e) => setTo({ ...to, file: e.target.checked })} />
                  The server's own file: {pair}.SData, in its Data folder
                </label>
              )}
              {fileWhy && <p className="text-warn" data-selectable>{fileWhy}</p>}
              <div className="flex items-center gap-2 text-text-2">
                <span className="min-w-0 flex-1">{serverWords(schemaId, pair, !!setup?.server)}</span>
                {pair && setup?.server && <Button icon={Columns2} onClick={() => (closeReview(true), openPair(archiveId, pair))}>Client and server side by side</Button>}
              </div>
            </fieldset>

            {nothing ? (
              <p className="text-sm text-text-1">{done ? "Nothing in this table is unsaved." : "This table has no unsaved changes."}</p>
            ) : changes.length > 0 && (
              <div className="max-h-[42vh] overflow-auto rounded-sm border border-line">
                <table className="w-full border-collapse">
                  <thead className="sticky top-0 z-10 bg-bg-1 text-left text-text-1">
                    <tr>
                      <th className="w-8 px-2 py-2">
                        <input type="checkbox" aria-label="Every change" className="accent-gold" disabled={!!busy} checked={changes.length > 0 && chosen.size === changes.length} onChange={(e) => choose(e.target.checked ? null : new Set())} />
                      </th>
                      <th className="px-2 font-medium">Change</th>
                      <th className="px-2 font-medium">Client</th>
                      {linked && <th className="px-2 font-medium">Server's file</th>}
                      {(paired || !linked) && <th className="px-2 font-medium">Database{online ? "" : " (not connected)"}</th>}
                    </tr>
                  </thead>
                  <tbody>
                    {changes.map((c) => {
                      const id = changeId(c), on = chosen.has(id), what = changeName(c);
                      return (
                        <tr key={id} className={cx("border-t border-line align-top text-text-0", on && "bg-[var(--tint)]")}>
                          <td className="px-2 py-2">
                            <input
                              type="checkbox"
                              aria-label={what}
                              title={always(c) ? "A row added or removed goes with every save of the client: the rows after it stand on it" : undefined}
                              className="accent-gold"
                              checked={on}
                              disabled={!!busy || always(c)}
                              onChange={(e) => choose(tick(changes, chosen, c, e.target.checked))}
                            />
                          </td>
                          <td className="max-w-[280px] px-2 py-2 break-words">{what}</td>
                          <td className="max-w-[260px] border-l border-line px-2 py-2 break-words">
                            {c.kind === "cell" ? (
                              <span className="font-mono" data-selectable>
                                <span className="text-text-2">{c.was || "empty"}</span> <ArrowRight aria-label="becomes" size={11} className="inline" /> {c.now || "empty"}
                              </span>
                            ) : (
                              <Badge tone={c.kind === "added" ? "ok" : "err"}>{c.kind === "added" ? "Row added" : "Row removed"}</Badge>
                            )}
                          </td>
                          {linked && <td className="max-w-[260px] border-l border-line px-2 py-2 break-words" data-selectable><FileCell side={fileWhy ? { kind: "none", why: "Not written" } : files.get(id)} /></td>}
                          {(paired || !linked) && <td className="max-w-[320px] border-l border-line px-2 py-2 break-words"><DbCell side={sides.get(id)} /></td>}
                        </tr>
                      );
                    })}
                  </tbody>
                </table>
              </div>
            )}
            {read && (
              <AddRows
                rows={missing}
                table={read.table}
                unpaired={read.unpaired}
                target={target.database}
                on={addOn}
                models={models}
                schemaId={schemaId}
                disabled={!!busy}
                onToggle={(row, to) => (setProblem(null), setAddOn((s) => new Set(to ? [...s, row] : [...s].filter((x) => x !== row))))}
                onModel={(row, typed) => (setProblem(null), setModels((m) => ({ ...m, [row]: typed })))}
              />
            )}
            {waiting.length > 0 && (
              <section>
                <h3 className="mb-1 text-sm font-medium text-text-0">Only on the server{online ? `: ${database}` : ""}</h3>
                <p className="mb-1 text-text-2">{online ? "The client's file has no place for these: they go to the database alone, in the same save." : "Not connected. These wait here until the server's database is connected."}</p>
                <ul className="rounded-sm border border-line">
                  {waiting.map(({ d, e, id }) => {
                    const w = editWords(d, e);
                    return (
                      <li key={id} className="flex items-center gap-2 border-t border-line px-2 py-1.5 text-text-0 first:border-t-0">
                        <input type="checkbox" aria-label={`${d.name}, ${w.what}`} className="accent-gold" disabled={!!busy || !target.database} checked={target.database && !off.has(id)} onChange={(ev) => setOff((o) => new Set(ev.target.checked ? [...o].filter((x) => x !== id) : [...o, id]))} />
                        <span className="w-72 shrink-0 truncate">{d.mob} · {d.name}, {w.what}</span>
                        <span className="min-w-0 flex-1 font-mono break-words" data-selectable>
                          <span className="text-text-2">{w.was || "empty"}</span> <ArrowRight aria-label="becomes" size={11} className="inline" /> {w.now || "empty"}
                        </span>
                        <Button tone="ghost" disabled={!!busy} onClick={() => discard(d, e)} title="Forget this typed value: the database keeps what it has">Discard</Button>
                      </li>
                    );
                  })}
                </ul>
              </section>
            )}
            {(list?.total ?? 0) > changes.length && <p className="text-warn">The first {changes.length} of {list!.total.toLocaleString("en-US")} changes are listed. The others stay unsaved in the table.</p>}
            {about.length > 0 && !nothing && (
              <section>
                <h3 className="mb-1 text-sm font-medium text-text-0">Checks on these records</h3>
                <ul className="flex flex-col gap-1">{about.slice(0, MOST_ISSUES).map((i, k) => <li key={k} className={i.severity === "error" ? "text-err" : "text-warn"}>{i.message}</li>)}</ul>
                {about.length > MOST_ISSUES && <p className="text-text-2">{about.length - MOST_ISSUES} more, in the table's Problems.</p>}
              </section>
            )}
            {sends && (
              <section>
                <h3 className="mb-1 text-sm font-medium text-text-0">What {database} would be sent{now ? `: ${now.rows} row${now.rows === 1 ? "" : "s"}` : ""}</h3>
                <pre className="max-h-[24vh] overflow-auto rounded-sm border border-line bg-bg-1 p-3 font-mono leading-relaxed whitespace-pre-wrap text-text-0" data-selectable>{now ? now.statements.join("\n") : "Making the statements…"}</pre>
                <p className="mt-1 text-text-2">One transaction. Each row is read back; any difference, or another number of rows, takes everything back, the client's file too.</p>
              </section>
            )}
          </div>
        </Modal>
      </div>
      {connecting && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading the connection" />}>
          <DbConnect archiveId={archiveId} saved onClose={() => setConnecting(false)} />
        </Suspense>
      )}
    </>
  );
}
