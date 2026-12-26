// One record in two open clients, field by field (fields.ts), drawn as Direction D v31's Compare (the source at the
// left, this client as the destination, the differences ticked, what the copy does beside), and its values taken from the other client into this
// one: the ticked ones, as one change of this client's table that one Undo takes back. The other client is only
// read. Nothing is saved: the table is open with the change unsaved, as after any edit.
//
// Both tables are opened behind the tab in front to be read; one this window opened and nothing was written into
// is closed again when the window goes.
import { useEffect, useMemo, useRef, useState } from "react";
import { ArrowLeft, ArrowLeftRight, ArrowRight, ListChecks, Search, Undo2 } from "lucide-react";
import { api, errorMessage, type GridView, type TableInfo } from "../../lib/api";
import { graphApi } from "../../lib/legacy/graph";
import { openTableBehind, useApp } from "../../stores/app";
import { Badge, Button, cx } from "../../components/ui/primitives";
import type { UsesAsk } from "./ask";
import { SOURCE_CHANGED, compareFields, countsOf, deltaSaid, fieldsFound, saidOf, sideSaid, tablesSaid, takeable, tickedAtFirst, writesOf, type Field, type Row, type Side } from "./fields";
import { CHANGING, current, useRead } from "./read";

interface Loaded { info: TableInfo; view: GridView; list: string; copies: number; row: Row }
type Read = { here: Loaded; there: Loaded } | { missing: "here" | "there" };

export function rowOf(view: GridView, info: Pick<TableInfo, "codePage" | "format">, episode?: string): Row {
  const cells = view.rows[0]?.cells ?? [];
  const fields: Record<string, Side> = {};
  view.columns.forEach((c, i) => {
    const cell = cells[i];
    if (!cell) return;
    fields[c.key] = { ty: c.ty, kind: c.kind, text: cell.text, label: cell.label ?? null, absent: cell.absent, editable: c.editable && cell.editable, title: c.title ?? null, step: c.step };
  });
  return { fields, order: view.columns.map((c) => c.key).filter((k) => k in fields), protectedFields: view.protectedFields, oneNumber: view.oneNumber ?? [], codePage: info.codePage, format: info.format, episode };
}

/** The table's kind, the client's episodes when its profile names them, and how its texts are read. */
const kindSaid = (row: Row): string => `${row.format}${row.episode ? ` (${row.episode})` : ""}, texts read as ${row.codePage}`;

/** The record's row in the client `id`, read from its table as it is now; null: no table of it has such a row. */
async function load(id: number, asked: UsesAsk, added: number[]): Promise<Loaded | null> {
  const rows = await current(id, () => graphApi.recordRows(id, asked.target, asked.key));
  if (!rows) throw new Error(CHANGING);
  const first = rows[0];
  if (!first) return null;
  const opened = await openTableBehind(id, first.table.entry);
  if (opened.added) added.push(opened.info.tableId);
  const view = await api.tableView(opened.info.tableId, [first.list], first.row, 1, "", []);
  if (view.rows[0]?.index !== first.row) throw new Error(CHANGING);
  return { info: opened.info, view, list: first.list, copies: rows.length, row: rowOf(view, opened.info, useApp.getState().archives[id]?.client?.profile?.name) };
}

function Value({ side, other }: { side: Side | null; other: Side | null }) {
  return <span className={cx("min-w-0 break-words font-mono text-xs", !side || side.absent ? "text-text-3" : other && side.text !== other.text ? "text-text-0" : "text-text-2")}>{sideSaid(side)}</span>;
}

/** `again`: how many times the window was told to read again; `changed`: this client's row was written or taken
 *  back here, so what the window read of it is late. */
export function CompareFields({ asked, other, names, back, swap, again: outer, changed }: { asked: UsesAsk; other: number; names: { here: string; there: string }; back: () => void; swap: (() => void) | null; again: number; changed: () => void }) {
  const added = useRef<number[]>([]);
  // A call that reads or writes the tables behind is under way (how many), and this view is gone.
  const under = useRef(0);
  const gone = useRef(false);
  // The tables this view opened and nothing was written into are closed again: never while a call is still at them,
  // which would close a table as it is written.
  const closeAdded = () => {
    const s = useApp.getState();
    // Not the tab in front: one the user went to meanwhile is theirs now.
    for (const id of added.current.splice(0)) if (s.tables[id] && !s.tables[id].state.dirty && s.activeTab !== `table:${id}`) s.closeTab(`table:${id}`);
  };
  const during = async <T,>(work: () => Promise<T>): Promise<T> => {
    under.current += 1;
    try {
      return await work();
    } finally {
      under.current -= 1;
      if (gone.current && under.current === 0) closeAdded();
    }
  };
  const [again, setAgain] = useState(0);
  const [all, setAll] = useState(false);
  const [words, setWords] = useState("");
  const [unticked, setUnticked] = useState<Set<string>>(new Set());
  const [extra, setExtra] = useState<Set<string>>(new Set());
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [took, setTook] = useState<{ count: number; tableId: number; undone: boolean } | null>(null);
  const read = useRead<Read>(
    `fields ${asked.archiveId} ${other} ${asked.target} ${asked.key}`,
    () =>
      during<Read>(async () => {
        const here = await load(asked.archiveId, asked, added.current);
        if (!here) return { missing: "here" };
        const there = await load(other, asked, added.current);
        return there ? { here, there } : { missing: "there" };
      }),
    again + outer,
  );
  // When the view goes; a call still under way closes them once it is done (`during`).
  useEffect(() => {
    gone.current = false;
    return () => {
      gone.current = true;
      if (under.current === 0) closeAdded();
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once: it reads refs only
  }, []);
  const both = read.found && "here" in read.found ? read.found : null;
  const fields = useMemo(() => (both ? compareFields(both.here.row, both.there.row) : []), [both]);
  const counts = useMemo(() => countsOf(fields), [fields]);
  const ticked = useMemo(() => new Set([...tickedAtFirst(fields).filter((k) => !unticked.has(k)), ...takeable(fields).filter((f) => extra.has(f.key)).map((f) => f.key)]), [fields, unticked, extra]);
  const tick = (f: Field, on: boolean) => {
    const set = (s: Set<string>, add: boolean) => new Set(add ? [...s, f.key] : [...s].filter((k) => k !== f.key));
    if (f.careful) setExtra((s) => set(s, on));
    else setUnticked((s) => set(s, !on));
  };
  const take = () => {
    if (!both) return;
    const writes = writesOf(fields, ticked);
    if (!writes.length) return;
    setBusy(true);
    setProblem(null);
    const { info, view, list } = both.here;
    return during(async () => {
      try {
        // The other client's values are the ones that were read and shown: when its table changed since, they may
        // not be its values any more, and nothing is written.
        const there = both.there;
        const source = await api.tableView(there.info.tableId, [there.list], there.view.rows[0]!.index, 1, "", []);
        if (source.tableRevision !== there.view.tableRevision) throw new Error(SOURCE_CHANGED);
        // The table's change count as the row was read goes with the write, alone: any change of this client's
        // table since is refused, with nothing written. (With the rows' shape beside it, only moved rows would be:
        // a value changed since, which this write may be about to replace unseen, would pass.)
        const state = await api.tableSetFields(info.tableId, [list, view.rows[0]!.step], writes, view.tableRevision);
        useApp.getState().setTableState(info.tableId, state);
        useApp.setState((s) => ({ tablesRevision: s.tablesRevision + 1 }));
        setTook({ count: writes.length, tableId: info.tableId, undone: false });
        setUnticked(new Set());
        setExtra(new Set());
        changed();
      } catch (e) {
        // The values are read again: a field that may mean something else there was ticked for the values shown
        // before, not for these, and is unticked again.
        setProblem(`Nothing was written: ${errorMessage(e)}${extra.size ? " The fields you ticked yourself are unticked again: look at their values as they are now." : ""}`);
        setExtra(new Set());
        setAgain((n) => n + 1);
      } finally {
        setBusy(false);
      }
    });
  };
  const undo = () => {
    if (!took) return;
    setBusy(true);
    return during(async () => {
      try {
        const { stepGroup } = await import("../table/showGroup");
        const state = await stepGroup("Undo", took.tableId);
        if (state) {
          useApp.getState().setTableState(took.tableId, state);
          useApp.setState((s) => ({ tablesRevision: s.tablesRevision + 1 }));
          setTook({ ...took, undone: true });
          changed();
        }
      } catch (e) {
        setProblem(errorMessage(e));
      } finally {
        setBusy(false);
      }
    });
  };
  const shown = fieldsFound(all ? fields : fields.filter((f) => f.state !== "same" || f.meansOther), words);
  const first = tickedAtFirst(fields);
  const every = first.length > 0 && first.every((k) => ticked.has(k));
  // Every difference that is safe to take, ticked; or, with all of them ticked already, none.
  const selectAll = () => (every ? (setUnticked(new Set(first)), setExtra(new Set())) : setUnticked(new Set()));
  const going = takeable(fields).filter((f) => ticked.has(f.key));
  return (
    <div data-compare-fields className="flex flex-col gap-2">
      <div className="flex flex-wrap items-center gap-2 text-sm">
        <Button tone="ghost" icon={ArrowLeft} disabled={busy} onClick={back}>The other clients</Button>
        {swap && <Button tone="ghost" icon={ArrowLeftRight} disabled={busy} title={`Lay ${names.here} beside ${names.there} the other way: ${names.there} becomes the one that takes the values`} onClick={swap}>Swap clients</Button>}
        <label className="flex h-7 w-[min(30vw,230px)] items-center gap-2 rounded-sm border border-line-strong bg-bg-1 px-2 focus-within:border-gold">
          <Search size={14} className="text-text-3" aria-hidden />
          <input type="search" aria-label="Find a field by its name" placeholder="Find property" value={words} onChange={(e) => setWords(e.target.value)} className="min-w-0 flex-1 text-xs outline-none" />
        </label>
        <label className="flex cursor-pointer items-center gap-1.5 text-xs text-text-1"><input type="checkbox" checked={!all} onChange={(e) => setAll(!e.target.checked)} />Differences only</label>
        {both && <span className="ml-auto text-xs font-medium text-text-0 tabular" aria-live="polite">{saidOf(counts)}</span>}
      </div>
      {read.reading && !both && <p className="text-sm text-text-2" role="status">Reading the record in both clients…</p>}
      {read.problem && <p role="alert" className="text-sm break-words text-err">{read.problem}</p>}
      {read.found && "missing" in read.found && <p className="text-sm text-warn">{read.found.missing === "here" ? names.here : names.there} has no row with this number: there is nothing to lay beside.</p>}
      {both && (
        <>
          <ul className="flex flex-col gap-0.5 text-xs text-text-2">
            <li>{names.here}: {both.here.info.title}, {kindSaid(both.here.row)}{both.here.copies > 1 ? `. ${both.here.copies} rows have this number: the first one is shown, as the game takes the first` : ""}</li>
            <li>{names.there}: {both.there.info.title}, {kindSaid(both.there.row)}{both.there.copies > 1 ? `. ${both.there.copies} rows have this number: the first one is shown` : ""}</li>
            {tablesSaid(both.here.row, both.there.row, counts).map((line) => <li key={line} className="text-warn">{line}</li>)}
          </ul>
          {took && (
            <p className="flex flex-wrap items-center gap-2 rounded-sm border border-line bg-bg-1 px-2.5 py-1.5 text-xs text-text-1" role="status">
              {took.undone ? "Taken back: the row is as it was." : `${took.count} value${took.count === 1 ? " is" : "s are"} now as ${names.there} has ${took.count === 1 ? "it" : "them"}, as one change. Nothing is saved yet: the table is open with it unsaved.`}
              {!took.undone && <Button tone="ghost" icon={Undo2} disabled={busy} onClick={() => void undo()}>Undo</Button>}
            </p>
          )}
          {problem && <p role="alert" className="text-xs break-words text-err">{problem}</p>}
          <div className="flex flex-wrap items-center gap-2">
            <Button tone="ghost" icon={ListChecks} disabled={busy || first.length === 0} aria-pressed={every} onClick={selectAll}>Select differences</Button>
            <span className="text-xs text-text-2 tabular">{shown.length} shown · {takeable(fields).length} can be taken</span>
            <Button tone="primary" className="ml-auto" disabled={busy || ticked.size === 0 || !both.here.info.editable} title={both.here.info.editable ? undefined : (both.here.info.readOnlyReason ?? "This table is read-only")} onClick={() => void take()}>
              {ticked.size ? `Take the ${ticked.size} ticked into ${names.here}` : "Nothing is ticked"}
            </Button>
          </div>
          <div className="grid items-start gap-3 min-[1180px]:grid-cols-[minmax(0,1fr)_270px]">
            <div className="min-w-0">
              <table className="w-full table-fixed border-collapse text-left">
                <thead>
                  <tr className="border-b border-line text-2xs text-text-2">
                    <th className="w-8 py-1.5 font-normal"><span className="sr-only">Take</span></th>
                    <th className="w-[24%] py-1.5 font-normal">Property</th>
                    <th className="py-1.5 pr-2 font-normal">Source · <span className="font-medium text-text-0">{names.there}</span></th>
                    <th className="w-8 py-1.5 font-normal"><span className="sr-only">Goes to</span></th>
                    <th className="py-1.5 font-normal">Destination · <span className="font-medium text-text-0">{names.here}</span></th>
                  </tr>
                </thead>
                <tbody>
                  {shown.map((f) => {
                    const can = f.state === "differs" && !f.cannot;
                    const delta = f.state === "differs" ? deltaSaid(f.here, f.there) : null;
                    return (
                      <tr key={f.key} data-field={f.key} data-differs={f.state === "differs" ? "" : undefined} className={cx("border-b border-line align-top", f.state === "differs" && "bg-bg-1")}>
                        <td className={cx("py-1.5 pl-1.5", f.state === "differs" && "shadow-[inset_2px_0_0_var(--text-color-gold)]")}>{can && <input type="checkbox" aria-label={`Take ${f.title} from ${names.there}`} disabled={busy} checked={ticked.has(f.key)} onChange={(e) => tick(f, e.target.checked)} />}</td>
                        <td className="py-1.5 pr-2 text-xs text-text-0">
                          <span className="break-words">{f.title}</span>
                          {f.title !== f.key && <span className="block font-mono text-2xs text-text-3">{f.key}</span>}
                        </td>
                        <td className="py-1.5 pr-2">
                          <Value side={f.there} other={f.here} />
                          {delta && <span data-delta className="ml-2 rounded-sm bg-bg-3 px-1 py-px text-2xs whitespace-nowrap text-gold tabular">{delta}</span>}
                          {f.state === "onlyHere" && <span className="block text-2xs text-text-3">Only this client's table has it</span>}
                          {f.cannot && <span className="block text-2xs text-warn"><Badge tone="warn">not taken</Badge> {f.cannot}</span>}
                          {f.careful && <span className="block text-2xs text-warn">{f.careful}</span>}
                          {f.meansOther && <span className="block text-2xs text-warn">The same number, another name: it may be another thing there</span>}
                        </td>
                        <td className="py-1.5 text-center text-xs text-text-3" aria-hidden>{f.state === "same" ? "=" : can ? <ArrowRight size={14} className={cx("inline", ticked.has(f.key) ? "text-gold" : "text-text-3")} /> : ""}</td>
                        <td className="py-1.5"><Value side={f.here} other={f.there} /></td>
                      </tr>
                    );
                  })}
                </tbody>
              </table>
              {shown.length === 0 && <p className={cx("pt-2 text-sm", words.trim() ? "text-text-2" : "text-ok")}>{words.trim() ? "No field has that in its name." : "Every field both tables have holds the same value."}</p>}
            </div>
            <aside data-transfer aria-label="What the copy does" className="rounded-sm border border-line bg-bg-1 p-3">
              <h3 className="text-sm font-semibold text-text-0">Transfer preview</h3>
              <p className="mt-1 flex items-center gap-2 text-xs text-text-1"><span className="truncate">{names.there}</span><ArrowRight size={13} aria-hidden className="shrink-0 text-text-3" /><span className="truncate font-medium text-text-0">{names.here}</span></p>
              <p className="mt-2 text-xs text-text-2" role="status">{going.length === 0 ? "Tick the fields to copy." : `${going.length} field${going.length === 1 ? "" : "s"} will be copied, as one change that one Undo takes back. ${names.there} is only read.`}</p>
              <ul className="mt-2 flex max-h-[38vh] flex-col gap-2 overflow-y-auto">
                {going.map((f) => (
                  <li key={f.key} className="min-w-0 border-t border-line pt-2 text-xs">
                    <span className="block truncate font-medium text-text-0">{f.title}</span>
                    <span className="flex min-w-0 items-center gap-1.5 font-mono">
                      <s className="truncate text-text-3">{sideSaid(f.here)}</s>
                      <ArrowRight size={12} aria-hidden className="shrink-0 text-text-3" />
                      <span className="truncate text-gold">{sideSaid(f.there)}</span>
                    </span>
                  </li>
                ))}
              </ul>
            </aside>
          </div>
        </>
      )}
    </div>
  );
}
