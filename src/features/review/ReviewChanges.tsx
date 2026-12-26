// Review changes: every unsaved change of a client's table, beside what the client's file, the server's own file and the
// old server's database hold for it. The changes to save and where they go are chosen here; the statements a database
// save would send are shown and made again with every choice. Nothing is written until the one button is pressed; the
// changes not taken stay in the table, unsaved. Works with no database: its values are then said to be unknown.
// A monster's values only the server has (serverDrafts.ts) are listed too, and go in the same database save.
// A table the server keeps its own file of (NpcQuest, KillStatus) is saved into that file and the client in one step.
// Loads in its own chunk.
import { Suspense, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { ArrowRight, Columns2, Database, Download, Save } from "lucide-react";
import { api, errorMessage, isCommandError, type Issue, type TableChanges, type TableInfo } from "../../lib/api";
import { dbApi, type Beside, type Edit } from "../../lib/legacy/dbApi";
import { reviewApi, type Applied, type Check, type ReviewPlan } from "../../lib/legacy/reviewApi";
import { markWaiting } from "../../components/QuickServer";
import { afterSent, draftEdits, editId, editWords, extraOf, overNow, useServerDrafts, withDraft, type ServerDraft } from "./serverDrafts";
import { pickConnection, useDbChoice } from "../../lib/legacy/dbChoice";
import { setupApi, useSetups } from "../../lib/legacy/setupApi";
import { Badge, Button, WithReason, cx } from "../../components/ui/primitives";
import { FooterNote } from "../../components/Modal";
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
import { addsOf, always, applyOf, applyWhy, applyWords, changeId, dbSide, fileSide, issuesOf, linkLost, missingRows, MOST, pairOf, planWords, refusedWords, restWords, rowsOf, serverWords, tick, type DbSide, type FileSide } from "./rules";
import { afterChoices, allConfirmed, askedOf, asksSomething, checkWords, conflictId, conflictsOf, conflictWhy, dbStateOf, destinationWords, expectsWords, planName, stateWords, type Choice, type Conflict, awayWords } from "./planRules";
import { useReviewFrame } from "./frame";
import { useReviewOnScreen } from "./onScreen";
import { ReviewFrame } from "./ReviewFrame";

const SELECT = "h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0";
/** The checks listed; the table's Problems has the rest. */
const MOST_ISSUES = 20;

/** What a save did, shown until the review is closed: the plan as it was saved, and each place as it was last read
 *  again. */
interface Done {
  applied: Applied;
  checks: Check[];
  database: string;
}

/** How much of a value a button names. */
const BRIEF = 24;
const brief = (text: string): string => (text.length > BRIEF ? `${text.slice(0, BRIEF)}…` : text || "empty");

export default function ReviewLayer() {
  const tableId = useReviewAsk((s) => s.tableId);
  // Review was asked for another table while this one's save runs: said, since nothing else shows it.
  const refused = useReviewAsk((s) => s.refused);
  useEffect(() => void (refused > 0 && useApp.getState().toast("warn", "Review changes is saving: it opens for another table once that save has answered")), [refused]);
  const info = useApp((s) => (tableId === null ? undefined : s.tables[tableId]));
  const lost = tableId !== null && !info;
  useEffect(() => void (lost && closeReview(true)), [lost]);
  return info ? <ReviewChanges key={info.tableId} info={info} /> : null;
}

function DbCell({ side, state }: { side: DbSide | undefined; state: ReturnType<typeof dbStateOf> }) {
  if (side?.kind === "write") {
    // A NULL, an empty text and a zero are each said as what they are: never a bare blank.
    const plain = !state || state.state === "value";
    return (
      <>
        <span className={cx("font-mono", plain ? "text-text-2" : "text-warn")}>{state ? stateWords(state.state, side.value) : side.value || "empty text"}</span> <span className="text-text-3">in {side.column}</span>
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

/** A value the server holds as neither the old nor the new one: the three values together, and what can be done. */
function ConflictChoice({ c, choice, disabled, onChoose, third }: { c: Conflict; choice: Choice | undefined; disabled: boolean; onChoose: (to: Choice) => void; third: { label: string; why: string | null; run: () => void } }) {
  const there = c.where === "database" ? "the database" : "the server's file";
  return (
    <div role="group" aria-label={`Held differently by ${there}`} className="mt-1.5 flex flex-col gap-1.5 rounded-sm border border-warn/50 bg-warn/5 p-2">
      <p className="text-text-0" data-selectable>
        It was <span className="font-mono">{c.was || "empty"}</span>, you typed <span className="font-mono">{c.now || "empty"}</span>, and {there} holds <span className="font-mono text-warn">{c.theirsWords}</span>.
      </p>
      <div className="flex flex-wrap gap-1.5">
        <Button aria-pressed={choice === "mine"} tone={choice === "mine" ? "primary" : "default"} disabled={disabled} onClick={() => onChoose("mine")}>Write {brief(c.now)} there</Button>
        <Button aria-pressed={choice === "skip"} tone={choice === "skip" ? "primary" : "default"} disabled={disabled} onClick={() => onChoose("skip")}>Leave {brief(c.theirsWords)} there</Button>
        <WithReason reason={third.why}>
          <Button disabled={disabled || !!third.why} onClick={third.run}>{third.label}</Button>
        </WithReason>
      </div>
      {!choice && <p className="text-warn">Nothing is sent until one of these is chosen.</p>}
    </div>
  );
}

function DoneNote({ done, busy, onVerify }: { done: Done; busy: boolean; onVerify: () => void }) {
  const { applied, checks } = done, { plan } = applied;
  const client = plan.destinations.find((d) => d.kind === "client");
  const sent = plan.destinations.find((d) => d.kind === "database");
  const staged = client && (!applied.database || applied.database.staged) ? client.changes : 0;
  const one = staged === 1, confirmed = allConfirmed(checks);
  return (
    <div role="status" className={cx("flex flex-col gap-1 rounded-sm border px-3 py-2 text-sm text-text-0", confirmed ? "border-ok/40 bg-ok/5" : "border-warn/50 bg-warn/5")} data-selectable>
      {applied.file && <p>{applied.file.message}</p>}
      {staged > 0 && !applied.file && (
        <p>
          {staged} change{one ? "" : "s"} staged in the client's change list. Save on the client writes {one ? "it" : "them"} into data.sah and data.saf; Undo there takes {one ? "it" : "them"} back.
        </p>
      )}
      {applied.database && (
        <p>
          {applied.database.rows} row{applied.database.rows === 1 ? "" : "s"} of {done.database} {sent?.kind === "database" && sent.added ? `written (${sent.added} new)` : "changed"} and read back. {keptWords(applied.database)}.
        </p>
      )}
      {applied.staged?.warnings.map((w) => <p key={w.message} className="text-warn">{w.message}</p>)}
      {applied.notes.map((n) => <p key={n} className="text-warn">{n}</p>)}
      <h3 className="mt-1 text-xs font-medium text-text-1">Read again after the save</h3>
      <ul className="flex flex-col gap-0.5 text-xs">
        {checks.map((c) => {
          const w = checkWords(c);
          return <li key={c.destination} className={w.ok ? "text-ok" : "text-warn"}>{w.text}</li>;
        })}
      </ul>
      <h3 className="mt-1 text-xs font-medium text-text-1">What must start again to read it</h3>
      <ul className="flex flex-col gap-0.5 text-xs text-text-1">
        {plan.destinations.map((d) => <li key={d.kind}>{destinationWords(d).title}: {d.startAgain}</li>)}
      </ul>
      <p className="text-xs text-text-2">
        {confirmed ? "Every place was read again by the studio and holds what was saved." : "Not confirmed in every place: see above."} Nothing here was checked in the game. Plan {planName(plan)}.{" "}
        {applied.record ? `Its record is kept in ${applied.record}` : `No record was kept: ${applied.recordProblem ?? "not said"}`}
      </p>
      <div>
        <Button disabled={busy} onClick={onVerify}>Read every place again</Button>
      </div>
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
  const [plan, setPlan] = useState<{ of: string; plan: ReviewPlan } | null>(null);
  // Why the plan of one selection could not be made: shown while that selection stands, and no longer.
  const [planWhy, setPlanWhy] = useState<{ of: string; why: string } | null>(null);
  // Whether this Review is still on screen when its save answers: the answer is said elsewhere if not.
  // Its tab is not on screen: it waits, kept whole, and an answer that comes meanwhile is said as a message.
  const here = useReviewOnScreen();
  const shown = useRef(true);
  useEffect(() => ((shown.current = here), () => void (shown.current = false)), [here]);
  // What happens to each value the server holds differently: nothing is sent while one waits for it.
  const [choices, setChoices] = useState<Readonly<Record<string, Choice>>>({});
  const as = useReviewFrame((s) => s.as);
  const [busy, setBusy] = useState<string | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [done, setDone] = useState<Done | null>(null);
  const [connecting, setConnecting] = useState(false);
  const [again, setAgain] = useState(0);
  const name = tableTitle(info);
  const client = useApp((s) => s.archives[archiveId]?.client);
  // Which client on the disk: two of one name are told apart by name, and the path says it whole.
  const clientPath = useApp((s) => s.archives[archiveId]?.path);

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
  // The table as it was when this opened. Edited or undone since (in its tab, in Quick edit): the list and the plan
  // are made again from it, and a line says so, so a plan never changes under the reader without a word.
  const openedAt = useRef(state.revision);
  const movedOn = state.revision !== openedAt.current;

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
  // A value the server holds as neither the old nor the new one waits for a choice; left to the server, it is not sent.
  const conflicts = useMemo(() => conflictsOf(changes, chosen, sides, files, { database: target.database, file: !!target.file }, read), [changes, chosen, sides, files, target, read]);
  const sidesNow = useMemo(() => afterChoices(sides, "database", conflicts, choices), [sides, conflicts, choices]);
  const filesNow = useMemo(() => afterChoices(files, "file", conflicts, choices), [files, conflicts, choices]);
  const apply = useMemo(() => ({ ...applyOf(changes, chosen, sidesNow, target, filesNow), more, adds }), [changes, chosen, sidesNow, target, filesNow, more, adds]);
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
          return kept ? { drafts: withDraft(s.drafts, archiveId, overNow(kept, m, Date.now())) } : s;
        });
        markWaiting(archiveId);
      }, (e: unknown) => alive && setProblem(`Monster ${d.mob} was not read from the database: ${errorMessage(e)}`));
    }
    return () => void (alive = false);
  }, [schemaId, online, index, archiveId, again]);
  const database = own ? databaseName(own.database) : "";
  const onlyThere = !changes.length && waiting.length > 0 && !target.database;
  const writing = own?.state === "writing";
  const unchosen = conflictWhy(conflicts, choices);
  const waits = (planned: boolean, canWrite: boolean) => applyWhy(apply, target, { ticked: chosen.size + more, stale, reading: !read && rowsOf(changes).length > 0, plan: planned, writing: canWrite, database, readingFile: !fileRead });
  // The plan is of one selection of one state of the table and of each place it goes to: another selection has none
  // until it is made again. None is asked for while the selection itself still waits for something.
  const asked = useMemo(() => (list ? askedOf(list.revision, apply, { index, fileSeen: fileRead?.seen ?? null, extra }) : null), [list, apply, index, fileRead, extra]);
  const plannable = !!asked && asksSomething(asked) && !unchosen && !onlyThere && waits(true, true) === null;
  const of = JSON.stringify([again, writing, asked]);
  const now = plan?.of === of ? plan.plan : null;
  const askedFor = useRef("");
  useEffect(() => {
    askedFor.current = of;
    if (!asked || !plannable) return;
    reviewApi.plan(tableId, asked).then(
      (p) => askedFor.current === of && setPlan({ of, plan: p }),
      (e: unknown) => askedFor.current === of && setPlanWhy({ of, why: errorMessage(e) }),
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `of` names the selection, each place and the table's state
  }, [of, plannable]);
  const sent = now?.destinations.find((d) => d.kind === "database") ?? null;
  const statements = sent?.kind === "database" ? sent : null;

  const noPlan = !now && planWhy?.of === of ? planWords(planWhy.why) : null;
  // The link ended while the database was ticked: said once, until it is connected again or the reader ticks anew.
  const linkWas = useRef({ online, ticked: to.database });
  const [lost, setLost] = useState<string | null>(null);
  useEffect(() => {
    const said = linkLost(linkWas.current, online);
    if (said) setLost(said);
    else if (online) setLost(null);
    linkWas.current = { online, ticked: to.database };
  }, [online, to.database]);
  // A plan that failed is said as that, and not as one still being made.
  const failed = noPlan && waits(true, writing) === null ? `No plan could be made: ${noPlan}` : null;
  const why = busy ?? (onlyThere ? (online ? "Tick the server's database: these values are only there" : "Connect the server's database: these values are only there") : null) ?? unchosen ?? failed ?? waits(!!now, writing) ?? (now ? null : noPlan ? `No plan could be made: ${noPlan}` : "Making the plan");
  const close = useCallback(() => void (!busy && !connecting && closeReview()), [busy, connecting]);
  const choose = (next: ReadonlySet<string> | null) => (setProblem(null), setPicked(next));

  const run = async () => {
    if (why || !list || !asked || !now) return;
    setBusy(asked.file ? "Saving: the server's file, then the client's change list…" : asked.database ? "Saving: the client's file first, then one transaction, read back…" : "Staging in the client's change list…");
    setProblem(null);
    setDone(null);
    // Until the save has answered, Review stays on this table: no second save of it starts beside this one.
    useReviewAsk.setState({ saving: tableId });
    // The button that was pressed takes no keys while it waits: the pane keeps them, so Escape and Tab stay in it.
    document.querySelector<HTMLElement>("[data-review-frame]")?.focus();
    try {
      const applied = await reviewApi.apply(tableId, asked, now.id);
      if (applied.staged) afterStage(tableId, applied.staged);
      if (applied.state) useApp.getState().setTableState(tableId, applied.state);
      if (applied.database) {
        // What was sent is in the database now, and typed no more; what was left out still waits.
        useServerDrafts.setState((s) => ({
          drafts: extra.reduce((all, x) => {
            const kept = all[archiveId]?.[x.mob];
            return kept ? withDraft(all, archiveId, afterSent(kept, x.edits)) : all;
          }, s.drafts),
        }));
        markWaiting(archiveId);
        setAddOn(new Set());
      }
      setDone({ applied, checks: applied.checks, database });
      setPicked(new Set()); // what was left out stays left out
      setChoices({});
      // Its table was closed meanwhile, so this Review is gone: the answer is said all the same.
      if (!shown.current) useApp.getState().toast(allConfirmed(applied.checks) && !applied.notes.length ? "ok" : "warn", awayWords(name, applied.checks, applied.notes, applied.record), true);
    } catch (e) {
      const words = refusedWords(isCommandError(e) ? e.code : null, errorMessage(e));
      setProblem(words);
      if (!shown.current) useApp.getState().toast("error", `Review changes of ${name}: ${words}`, true);
    }
    useReviewAsk.setState({ saving: null });
    // The table and the connections as they are now: a refused save can have closed one, and the list is read again.
    setBeside(null);
    setFile(null);
    await api.tableInfo(tableId).then(useApp.getState().setTableInfo).catch(() => undefined);
    useApp.getState().archiveChanged(archiveId);
    if (asked.database) await refreshSetup(archiveId);
    setBusy(null);
    setAgain((a) => a + 1);
  };
  // Every place of the save read once more, on the person's word: nothing is written.
  const verify = async () => {
    if (!done || busy) return;
    setBusy("Reading every place again…");
    setProblem(null);
    try {
      const checks = await reviewApi.verify(tableId, done.applied.plan);
      setDone({ ...done, checks });
    } catch (e) {
      setProblem(errorMessage(e));
    }
    setBusy(null);
  };
  // The database's value into the table, as one Undo step there: nothing is saved by it.
  const take = async (c: Conflict) => {
    const side = sides.get(c.id);
    if (busy || side?.kind !== "write") return;
    setProblem(null);
    try {
      useApp.getState().setTableState(tableId, await dbApi.import(tableId, index, [side.pick]));
    } catch (e) {
      setProblem(errorMessage(e));
    }
  };
  const exportSql = async () => {
    if (!statements || !own) return;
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
        <ReviewFrame
          as={as}
          hidden={connecting}
          away={!here}
          title={`Review changes: ${name}`}
          onClose={close}
          footer={
            <>
              {problem ? <FooterNote alert tone="text-err">{problem}</FooterNote> : <FooterNote tone="text-text-2">{footnote}</FooterNote>}
              <Button tone="ghost" onClick={close} disabled={!!busy}>{done || nothing ? "Close" : "Cancel"}</Button>
              {!nothing && target.database && <Button icon={Download} onClick={() => void exportSql()} disabled={!!busy || !statements}>Export SQL…</Button>}
              {!nothing && (
                <WithReason reason={why}>
                  <Button tone="primary" icon={Save} onClick={() => void run()} disabled={!!why}>{applyWords(apply)}</Button>
                </WithReason>
              )}
            </>
          }
        >
          <div className="flex flex-col gap-4 text-xs">
            <div className="text-text-2" data-selectable>
              <p>{[client?.name, client?.profile?.name, info.title, info.codePage].filter(Boolean).join(" · ")}</p>
              {clientPath && <p className="mt-0.5 break-all font-mono text-2xs">{clientPath}</p>}
            </div>
            {done && <DoneNote done={done} busy={!!busy} onVerify={() => void verify()} />}
            {movedOn && !done && !busy && (
              <p role="status" className="rounded-sm border border-line p-2.5 text-text-1" data-selectable>
                The table changed after this list was opened. The changes and the plan here were made again from the table as it is now; nothing was sent from the list before.
              </p>
            )}
            {noPlan && !busy && (
              <p role="alert" className="flex flex-wrap items-center gap-2 rounded-sm border border-line p-2.5 text-warn" data-selectable>
                <span className="min-w-0 flex-1">No plan could be made, so nothing can be saved from here yet: {noPlan}</span>
                <Button onClick={() => (setPlanWhy(null), setAgain((a) => a + 1))}>Make the plan again</Button>
              </p>
            )}
            <fieldset className="flex flex-col gap-2 rounded-sm border border-line p-3" disabled={!!busy}>
              <legend className="px-1 text-sm font-medium text-text-0">Where the ticked changes go</legend>
              <label className="flex items-center gap-2 text-sm text-text-0">
                <input type="checkbox" className="accent-gold" checked={to.client} onChange={(e) => (setProblem(null), setTo({ ...to, client: e.target.checked }))} />
                The client: its change list
              </label>
              {paired && (
                <div className="flex flex-wrap items-center gap-2">
                  <label className={cx("flex items-center gap-2 text-sm", online ? "text-text-0" : "text-text-3")}>
                    <input type="checkbox" className="accent-gold" checked={target.database} disabled={!online} onChange={(e) => (setProblem(null), setTo({ ...to, database: e.target.checked }))} />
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
                          // Another database holds its own values: what was chosen for this one's is no choice there.
                          setChoices({});
                          setProblem(null);
                        }}
                      >
                        {open.map((c) => <option key={c.index} value={c.index}>{connectionText(c.connection)} · {STATE_LABEL[c.connection.state]}</option>)}
                      </select>
                      {target.database && <WritingSwitch archiveId={archiveId} index={index} connection={own} disabled={!!busy} />}
                    </>
                  ) : (
                    <>
                      {lost ? <span role="status" className="min-w-0 flex-1 text-warn" data-selectable>{lost}</span> : <span className="text-text-2">Not connected. The client can be saved without it.</span>}
                      <Button icon={Database} onClick={() => setConnecting(true)}>Connect…</Button>
                    </>
                  )}
                </div>
              )}
              {linked && (
                <label className={cx("flex items-center gap-2 text-sm", fileWhy ? "text-text-3" : "text-text-0")}>
                  <input type="checkbox" className="accent-gold" checked={!!target.file} disabled={!!fileWhy} onChange={(e) => (setProblem(null), setTo({ ...to, file: e.target.checked }))} />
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
                          {linked && (
                            <td className="max-w-[260px] border-l border-line px-2 py-2 break-words" data-selectable>
                              <FileCell side={fileWhy ? { kind: "none", why: "Not written" } : filesNow.get(id)} />
                              {conflicts.filter((x) => x.id === id && x.where === "file").map((x) => (
                                <ConflictChoice key={conflictId(x)} c={x} choice={choices[conflictId(x)]} disabled={!!busy} onChoose={(to) => (setProblem(null), setChoices((s) => ({ ...s, [conflictId(x)]: to })))} third={{ label: "Compare the two files", why: pair ? null : x.noTake, run: () => pair && (closeReview(true), openPair(archiveId, pair)) }} />
                              ))}
                            </td>
                          )}
                          {(paired || !linked) && (
                            <td className="max-w-[320px] border-l border-line px-2 py-2 break-words">
                              <DbCell side={sidesNow.get(id)} state={dbStateOf(c, schemaId, read)} />
                              {conflicts.filter((x) => x.id === id && x.where === "database").map((x) => (
                                <ConflictChoice key={conflictId(x)} c={x} choice={choices[conflictId(x)]} disabled={!!busy} onChoose={(to) => (setProblem(null), setChoices((s) => ({ ...s, [conflictId(x)]: to })))} third={{ label: `Use ${brief(x.theirsWords)} in the table`, why: x.noTake, run: () => void take(x) }} />
                              ))}
                            </td>
                          )}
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
            {now && !nothing && (
              <section>
                <h3 className="mb-1 text-sm font-medium text-text-0">
                  The plan <span className="font-mono text-xs font-normal text-text-2" data-selectable>{planName(now)}</span>
                </h3>
                <ul className="flex flex-col gap-2 rounded-sm border border-line p-2.5">
                  {now.destinations.map((d) => {
                    const w = destinationWords(d);
                    return (
                      <li key={d.kind} data-selectable>
                        <p className="font-medium text-text-0">{w.title}</p>
                        <p className="text-text-1">{w.detail}</p>
                        <p className="text-text-2">{d.startAgain}</p>
                      </li>
                    );
                  })}
                </ul>
                <p className="mt-1 text-text-2">Nothing is written until the button is pressed. If the table or one of these places changes first, the save is refused and nothing is sent.</p>
              </section>
            )}
            {sends && (
              <section>
                <h3 className="mb-1 text-sm font-medium text-text-0">What {database} would be sent{statements ? `: ${statements.rows} row${statements.rows === 1 ? "" : "s"}` : ""}</h3>
                <pre className="max-h-[24vh] overflow-auto rounded-sm border border-line bg-bg-1 p-3 font-mono leading-relaxed whitespace-pre-wrap text-text-0" data-selectable>{statements ? statements.statements.join("\n") : (unchosen ?? (noPlan ? `No statements: ${noPlan}` : "Making the statements…"))}</pre>
                <p className="mt-1 text-text-2">{statements ? expectsWords(statements.rows) : "One transaction."} Each row is read back; any difference takes everything back, the client's file too.</p>
              </section>
            )}
          </div>
        </ReviewFrame>
      {connecting &&
        createPortal(
          <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading the connection" />}>
            <DbConnect archiveId={archiveId} saved onClose={() => setConnecting(false)} />
          </Suspense>,
          document.body,
        )}
    </>
  );
}
