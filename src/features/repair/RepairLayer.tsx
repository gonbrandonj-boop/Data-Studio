// The repair of references in an open old client. Three steps, and only the last one writes:
// 1. Choose: each record that is named and is not there (or the one record asked about) is left as it is, set to
//    nothing, or pointed at another record of its kind.
// 2. The dry run: every reference that would be written, with its values before and after, each with a tick. One
//    that cannot be written says why and has no tick. Nothing has changed yet.
// 3. The write: the ticked references, in every table or in none, as one step that one Undo takes back. The tables
//    are open with their changes unsaved, as after any edit: Review and Save are theirs.
import { useEffect, useMemo, useRef, useState } from "react";
import { Undo2 } from "lucide-react";
import { errorMessage } from "../../lib/api";
import { linkPlace } from "../../lib/links";
import { dropSecondClick } from "../../lib/secondClick";
import { openTableBehind, useApp } from "../../stores/app";
import { Badge, Button } from "../../components/ui/primitives";
import { FooterNote, Modal } from "../../components/Modal";
import { FOLD } from "../legacy/OperationUI";
import { askReview } from "../review/ask";
import { CHANGING, current, useRead } from "../uses/read";
import { seenName, TARGET_NAME } from "../uses/rules";
import { repairApi, type DryRun, type Missing, type Plan, type RepairDone } from "./api";
import { useRepairAsk, type RepairAsk } from "./ask";
import { Picker } from "./Picker";
import { changesOf, movesAsked, planRefusal, rowsOf, tablesOf, tally, tallySaid, wouldSaid, writable, writesOf, type Move, type Row } from "./rules";

/** `serial`: the index the plan was listed from; the write is of the tables as that index read them or of none. */
type Ran = { plan: Plan; serial: number; rows: Row[]; open: Record<number, { tableId: number; revision: number }> };

/** The plan of `moves` and its dry run in every table it names: tables that are not open are opened behind the tab
 *  in front (`added` takes their ids, to close the untouched ones again). */
async function dryRun(archiveId: number, moves: readonly Move[], added: number[]): Promise<Ran> {
  let serial = 0;
  const plan = await current(archiveId, async () => {
    const a = await repairApi.plan(archiveId, movesAsked(moves));
    serial = a.indexed.built?.serial ?? 0;
    return a;
  });
  if (!plan) throw new Error(CHANGING);
  const runs: Record<number, DryRun> = {};
  const failed: Record<number, string> = {};
  const open: Ran["open"] = {};
  for (const at of tablesOf(plan)) {
    const table = plan.tables[at]!;
    try {
      let tableId = table.tableId;
      if (tableId === null) {
        const opened = await openTableBehind(archiveId, table.entry);
        tableId = opened.info.tableId;
        if (opened.added) added.push(tableId);
      }
      runs[at] = await repairApi.check(tableId, changesOf(plan, at));
      open[at] = { tableId, revision: runs[at].revision };
    } catch (e) {
      failed[at] = errorMessage(e);
    }
  }
  return { plan, serial, rows: rowsOf(plan, runs, failed), open };
}

function Choice({ move, archiveId, set }: { move: Move; archiveId: number; set: (to: Move["to"]) => void }) {
  const [picking, setPicking] = useState(false);
  const group = `repair-${move.from.target}-${move.from.key}`;
  const radio = "flex cursor-pointer items-center gap-1.5 text-xs text-text-1";
  return (
    <fieldset className="flex flex-wrap items-start gap-x-4 gap-y-1.5">
      <legend className="sr-only">What the references to {seenName(move.from)} shall name</legend>
      <label className={radio}><input type="radio" name={group} checked={move.to === undefined && !picking} onChange={() => (setPicking(false), set(undefined))} />Leave as it is</label>
      <label className={radio}><input type="radio" name={group} checked={move.to === null && !picking} onChange={() => (setPicking(false), set(null))} />Set to nothing</label>
      <label className={radio}><input type="radio" name={group} checked={picking || !!move.to} onChange={() => (setPicking(true), move.to === null && set(undefined))} />Point at another {TARGET_NAME[move.from.target].toLowerCase()}</label>
      {move.to && !picking && <span className="text-xs font-medium text-text-0">{seenName(move.to)}</span>}
      {(picking || move.to) && <Picker archiveId={archiveId} kind={move.from.target} label={`The ${TARGET_NAME[move.from.target].toLowerCase()} to point at`} onPick={(to) => (setPicking(false), set(to))} />}
    </fieldset>
  );
}

function Window({ asked, close }: { asked: RepairAsk; close: () => void }) {
  const name = useApp((s) => s.archives[asked.archiveId]?.client?.name ?? "");
  const there = useApp((s) => asked.archiveId in s.archives);
  const [moves, setMoves] = useState<Move[]>(asked.from ? [{ from: asked.from, to: undefined }] : []);
  const missing = useRead<Missing>(`missing ${asked.archiveId} ${asked.from ? "one" : "all"}`, () => (asked.from ? Promise.resolve({ records: [], more: false, unread: [] }) : current(asked.archiveId, () => repairApi.missing(asked.archiveId))), 0);
  const [ran, setRan] = useState<Ran | null>(null);
  const [ticked, setTicked] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState<"run" | "write" | "undo" | null>(null);
  const [problem, setProblem] = useState<string | null>(null);
  const [done, setDone] = useState<RepairDone[] | null>(null);
  const [undone, setUndone] = useState(false);
  const added = useRef<number[]>([]);
  // A call that reads or writes the tables behind is under way (how many), and the window is gone.
  const under = useRef(0);
  const gone = useRef(false);
  // References are being written or taken back: set at the press itself, before the window is drawn again, so a key
  // that comes right behind the press finds it.
  const writing = useRef(false);
  // The tables the dry run opened and nothing was written into are closed again: never while a call is still at
  // them, which would close a table as it is written.
  const closeAdded = () => {
    const s = useApp.getState();
    // Not the tab in front: one the user went to meanwhile is theirs now.
    for (const id of added.current.splice(0)) if (s.tables[id] && !s.tables[id].state.dirty && s.activeTab !== `table:${id}`) s.closeTab(`table:${id}`);
  };
  const during = async (work: () => Promise<void>) => {
    under.current += 1;
    try {
      await work();
    } finally {
      under.current -= 1;
      writing.current = false;
      setBusy(null);
      if (gone.current && under.current === 0) closeAdded();
    }
  };

  // The records that are not there, once they are known: each left as it is until the user says otherwise.
  useEffect(() => {
    if (!asked.from && missing.found) setMoves(missing.found.records.map((r) => ({ from: r.to, to: undefined })));
  }, [asked.from, missing.found]);
  // When the window goes; a call still under way closes them once it is done (`during`).
  useEffect(() => {
    gone.current = false;
    return () => {
      gone.current = true;
      if (under.current === 0) closeAdded();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once: it reads refs only
  }, []);

  const asks = moves.filter((m) => m.to !== undefined).length;
  const count = useMemo(() => (ran ? tally(ran.rows, ticked) : null), [ran, ticked]);
  const refusal = ran && planRefusal(ran.plan);

  const run = () => {
    setBusy("run");
    setProblem(null);
    return during(async () => {
      try {
        const r = await dryRun(asked.archiveId, moves, added.current);
        setRan(r);
        setTicked(new Set(writable(r.rows)));
      } catch (e) {
        setProblem(errorMessage(e));
      }
    });
  };
  const write = () => {
    if (!ran) return;
    writing.current = true;
    setBusy("write");
    setProblem(null);
    return during(async () => {
      try {
        const written = await repairApi.write(asked.archiveId, ran.serial, writesOf(ran.rows, ticked, ran.open));
        const s = useApp.getState();
        for (const d of written) s.setTableState(d.tableId, d.state);
        useApp.setState((a) => ({ tablesRevision: a.tablesRevision + 1 })); // the tabs' rows are read again
        setDone(written);
      } catch (e) {
        // Refused whole: nothing was written. The dry run is of the tables as they were, so it is run again.
        setProblem(`${errorMessage(e)}\nNothing was written. Run the dry run again to see the tables as they are now.`);
        setRan(null);
      }
    });
  };
  const undo = () => {
    const first = done?.[0];
    if (!first) return;
    writing.current = true;
    setBusy("undo");
    return during(async () => {
      try {
        const { stepGroup } = await import("../table/showGroup");
        const state = await stepGroup("Undo", first.tableId);
        if (state) (useApp.getState().setTableState(first.tableId, state), setUndone(true));
      } catch (e) {
        setProblem(errorMessage(e));
      }
    });
  };
  // While references are written or taken back the window stays: what it says next is whether that was done.
  const leave = () => {
    if (!writing.current) close();
  };
  const review = (tableId: number) => {
    close();
    const s = useApp.getState();
    s.activate(`table:${tableId}`);
    askReview(tableId);
  };
  if (!there) return null; // closed meanwhile

  const title = asked.from ? `Point the references to ${seenName(asked.from)} elsewhere` : `Repair references of ${name}`;
  const total = done?.reduce((sum, d) => sum + d.written, 0) ?? 0;
  const tick = (ids: string[], on: boolean) => setTicked((t) => new Set(on ? [...t, ...ids] : [...t].filter((id) => !ids.includes(id))));
  return (
    <Modal
      title={title}
      width={880}
      onClose={leave}
      footer={
        done ? (
          <>
            <FooterNote tone="text-text-2">{undone ? "Taken back: every table is as it was before the repair." : "Nothing is saved into the client yet: the tables are open with unsaved changes."}</FooterNote>
            {!undone && <Button icon={Undo2} disabled={busy !== null} onClick={() => void undo()}>Undo the repair</Button>}
            <Button tone="primary" disabled={busy !== null} onClick={close}>Close</Button>
          </>
        ) : ran ? (
          <>
            {problem ? <FooterNote alert tone="text-err">{problem}</FooterNote> : <FooterNote tone={refusal ? "text-warn" : "text-text-2"}>{refusal ?? "Nothing has changed yet."}</FooterNote>}
            <Button tone="ghost" disabled={busy !== null} onClick={() => setRan(null)}>Back</Button>
            <Button key="write" tone="primary" disabled={busy !== null || !count?.ticked || !!refusal} onClick={() => void write()}>{count?.ticked ? `Write ${count.ticked.toLocaleString("en-US")} reference${count.ticked === 1 ? "" : "s"}` : "Nothing to write"}</Button>
          </>
        ) : (
          <>
            {problem && <FooterNote alert tone="text-err">{problem}</FooterNote>}
            <Button tone="ghost" onClick={close}>Cancel</Button>
            <Button key="run" tone="primary" disabled={busy !== null || asks === 0} onClick={() => (dropSecondClick(), void run())} title={asks === 0 ? "Choose what at least one record's references shall name" : undefined}>{busy === "run" ? "Looking…" : "Show what would change"}</Button>
          </>
        )
      }
    >
      <div className="flex min-h-[300px] flex-col gap-3">
        {done ? (
          <>
            <p className="text-sm font-medium text-text-0" aria-live="polite">
              {undone ? "The repair was undone." : `${total.toLocaleString("en-US")} reference${total === 1 ? " was" : "s were"} written in ${done.length} table${done.length === 1 ? "" : "s"}, as one step: one Undo takes all of it back.`}
            </p>
            {!undone && (
              <ul className="flex flex-col divide-y divide-line text-sm">
                {done.map((d) => (
                  <li key={d.tableId} className="flex items-center gap-2 py-1.5">
                    <span className="min-w-0 flex-1 truncate text-text-0">{useApp.getState().tabs.find((t) => t.key === `table:${d.tableId}`)?.title ?? `Table ${d.tableId}`}</span>
                    <span className="text-xs text-text-2 tabular">{d.written.toLocaleString("en-US")} written</span>
                    <Button tone="ghost" onClick={() => review(d.tableId)}>Review before and after</Button>
                  </li>
                ))}
              </ul>
            )}
          </>
        ) : ran && count ? (
          <>
            <p className="text-sm font-medium text-text-0" aria-live="polite">{tallySaid(count)}</p>
            {ran.plan.moves.filter((m) => m.refused).map((m) => (
              <p key={`${m.from.target}-${m.from.key}`} className="text-xs text-warn">{seenName(m.from)}: {m.refused}. Nothing of it is planned.</p>
            ))}
            {ran.plan.unread.length > 0 && <p className="text-xs text-warn">{ran.plan.unread.length} table{ran.plan.unread.length === 1 ? " was" : "s were"} not read ({ran.plan.unread.map((u) => u.title).join(", ")}): references in {ran.plan.unread.length === 1 ? "it" : "them"} are not in this plan.</p>}
            {tablesOf(ran.plan).map((at) => {
              const rows = ran.rows.filter((r) => r.table === at);
              const can = rows.filter((r) => r.would).map((r) => r.id);
              const on = can.filter((id) => ticked.has(id)).length;
              return (
                <details key={at} open className={FOLD}>
                  <summary className="cursor-pointer text-sm font-medium text-text-0">{ran.plan.tables[at]!.title} <span className="font-normal text-text-2 tabular">({on} of {rows.length} ticked)</span></summary>
                  <p className="mt-1.5 flex gap-2 text-xs">
                    <button type="button" className="text-gold hover:underline disabled:text-text-3" disabled={on === can.length} onClick={() => tick(can, true)}>Tick all</button>
                    <button type="button" className="text-gold hover:underline disabled:text-text-3" disabled={on === 0} onClick={() => tick(can, false)}>Tick none</button>
                  </p>
                  <ul className="mt-1.5 flex flex-col divide-y divide-line">
                    {rows.map((r) => (
                      <li key={r.id}>
                        <label className="flex cursor-pointer items-start gap-2 py-1.5 text-xs has-disabled:cursor-default">
                          <input type="checkbox" className="mt-0.5" disabled={!r.would} checked={!!r.would && ticked.has(r.id)} onChange={(e) => tick([r.id], e.target.checked)} />
                          <span className="min-w-0 flex-1">
                            <span className="font-medium text-text-0">{r.line.holder ? seenName(r.line.holder) : (r.line.name ?? r.line.key ?? "A row")}</span> <span className="text-text-2">{linkPlace(r.line.path)}</span>
                            <span className="block text-text-1">{seenName(r.from)} → {r.to ? seenName(r.to) : "nothing"}</span>
                            {r.would ? <span className="block font-mono text-text-2">{wouldSaid(r.would)}</span> : <span className="block text-warn"><Badge tone="warn">cannot be written</Badge> {r.problem}</span>}
                          </span>
                        </label>
                      </li>
                    ))}
                  </ul>
                </details>
              );
            })}
          </>
        ) : (
          <>
            <p className="text-xs text-text-2">
              {asked.from ? "Every reference to this record can be made to name another record of its kind, or nothing." : "These records are named by this client's tables, and no row is one of them."} You see every change before anything is written, and you choose which of them to write.
            </p>
            {missing.reading && <p className="text-sm text-text-2" role="status">Reading the client's tables… It shows under Jobs, where Cancel stops it.</p>}
            {missing.problem && <p role="alert" className="text-sm break-words text-err">{missing.problem}</p>}
            {!asked.from && missing.found && moves.length === 0 && <p className="text-sm text-ok">{missing.found.unread.length ? "No reference leads nowhere in the tables that could be read." : "No reference of this client leads nowhere."}</p>}
            {missing.found && missing.found.unread.length > 0 && <p className="text-xs text-warn">{missing.found.unread.length} table{missing.found.unread.length === 1 ? " was" : "s were"} not read: {missing.found.unread.map((u) => u.title).join(", ")}.</p>}
            {missing.found?.more && <p className="text-xs text-text-2">The {moves.length} most named are listed. Repair these, and the list shows the next.</p>}
            <ul className="flex flex-col divide-y divide-line">
              {moves.map((m, i) => {
                const of = missing.found?.records.find((r) => r.to.target === m.from.target && r.to.key === m.from.key);
                return (
                  <li key={`${m.from.target}-${m.from.key}`} className="flex flex-col gap-1.5 py-2">
                    <p className="text-sm">
                      <span className="font-medium text-text-0">{seenName(m.from)}</span>
                      {of && <span className="text-xs text-text-2"> · named {of.refs.toLocaleString("en-US")} time{of.refs === 1 ? "" : "s"} in {of.tables.join(", ")}</span>}
                    </p>
                    <Choice move={m} archiveId={asked.archiveId} set={(to) => setMoves((all) => all.map((x, n) => (n === i ? { ...x, to } : x)))} />
                  </li>
                );
              })}
            </ul>
          </>
        )}
      </div>
    </Modal>
  );
}

/** The window, when a repair was asked for (the client's command, the check of links, the window on a record). */
export default function RepairLayer() {
  const asked = useRepairAsk((s) => s.asked);
  if (!asked) return null;
  return <Window key={`${asked.archiveId}-${asked.from?.target}-${asked.from?.key}`} asked={asked} close={() => useRepairAsk.setState({ asked: null })} />;
}
