// A record edited inside Quick edit, without its table coming to the front. Its table is opened in a tab behind, so the
// edits are the table's own: undone there, listed there, asked about when it closes. A tab opened for this alone goes
// again when nothing was changed. A typed value is checked as it is typed and written on Enter or when its box is left;
// a value the table refuses stays in its box with the reason.
import { useCallback, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { ArrowLeft, ChevronLeft, ChevronRight, CopyPlus, ExternalLink, Undo2 } from "lucide-react";
import { api, errorMessage, type GridView, type RowView } from "../lib/api";
import { openRecord, openRecordBehind, type Named } from "../lib/openRecord";
import { focusOn } from "../lib/recordRules";
import { tableTitle, useApp } from "../stores/app";
import { recordId, type RecordKind } from "../features/findRules";
import { useReviewAsk } from "../features/review/ask";
import { nameView } from "../features/record/names";
import { runningChange, track } from "../features/table/pending";
import { seenAt } from "../features/table/seen";
import { keepTyped, typedDone } from "../features/table/typedSend";
import { findFields, FIRST_SHOWN, kindFilter, quickFields, rowKey, type QuickField } from "./quickFields";
import QuickClone from "./QuickClone";
import QuickServer from "./QuickServer";
import QuickUsed from "./QuickUsed";
import { formOf } from "../features/table/create";
import { useServerDrafts, waitingWords } from "../features/review/serverDrafts";
import { Button, cx, IconButton } from "./ui/primitives";

/** The record shown: the client it is of, and its kind and number. */
export interface QuickAt {
  archiveId: number;
  named: Named;
  /** Its name and kind as the search gave them, until the table is read. */
  name: string;
  kind: string;
  /** The row gone on to from there (Next, Previous). */
  row?: number;
}

interface Shown {
  view: GridView;
  row: RowView;
}

/** How long after the last key a typed value is checked. */
const CHECK_DELAY = 200;

async function readRow(tableId: number, list: string, at: number): Promise<Shown | null> {
  const read = await api.tableView(tableId, [list], at, 1, "", []);
  const row = read.rows[0];
  if (!row) return null;
  const view = nameView(read, kindFilter(read, row));
  return { view, row: view.rows[0]! };
}

export default function QuickRecord({ at, onBack, run, review, onGo }: { at: QuickAt; onBack: () => void; run: (what: () => Promise<unknown>) => void; review: (tableId: number, at: QuickAt) => void; /** Shows another record. */ onGo: (at: QuickAt) => void }) {
  const [place, setPlace] = useState<{ tableId: number; list: string; row: number } | null>(null);
  const [shown, setShown] = useState<Shown | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [typed, setTyped] = useState<Record<string, string>>({});
  const [refused, setRefused] = useState<Record<string, string>>({});
  const [query, setQuery] = useState("");
  const [all, setAll] = useState(false);
  const [cloning, setCloning] = useState(false);
  const info = useApp((s) => (place ? s.tables[place.tableId] : undefined));
  const client = useApp((s) => s.archives[at.archiveId]?.client);
  // A monster's values only the server has, typed below and waiting for a review.
  const waiting = useServerDrafts((s) => waitingWords(s.drafts[at.archiveId]));
  const added = useRef<number | null>(null);
  const queue = useRef<Promise<unknown>>(Promise.resolve());
  const box = useRef<HTMLDivElement>(null);

  useEffect(() => {
    let live = true;
    openRecordBehind(at.archiveId, at.named).then(
      (r) => {
        if (r.added) added.current = r.tableId;
        if (live) setPlace({ ...r, row: at.row ?? r.row });
      },
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
  }, [at]);

  // The row as the table has it now, read again after every change of the table, also one made elsewhere.
  const revision = info?.state.revision;
  useEffect(() => {
    if (!place || revision === undefined) return;
    let live = true;
    readRow(place.tableId, place.list, place.row).then(
      (r) => live && (r ? (setShown(r), setError(null)) : setError("That row is not in the table any more")),
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
  }, [place, revision]);
  const ready = shown && place && shown.row.index === place.row ? shown : null;
  const fields = useMemo(() => (ready ? quickFields(ready.view, ready.row) : []), [ready]);
  // What is typed and not written yet is kept on every key, so a stop before it is written loses none of it.
  useEffect(() => {
    if (!place || !ready) return;
    const { tableId, list } = place;
    const kept = fields.flatMap((f) => {
      const text = typed[f.key];
      return text === undefined || text === f.text ? [] : [{ path: [list, ready.row.step, f.step], text, was: f.text }];
    });
    if (kept.length > 0) keepTyped(tableId, "quick", kept);
    else typedDone(tableId, "quick");
  }, [place, ready, fields, typed]);
  const typedTable = place?.tableId;
  useEffect(() => () => void (typedTable !== undefined && typedDone(typedTable, "quick")), [typedTable]);

  /** Writes what was typed for `f`, after the writes before it. False: refused, with the text still in its box. */
  const write = useCallback((of: Shown, tableId: number, list: string, f: QuickField, text: string): Promise<boolean> => {
    const drop = (from: Record<string, string>) => Object.fromEntries(Object.entries(from).filter(([k, v]) => k !== f.key || v !== text));
    const one = async (): Promise<boolean> => {
      if (text === f.text) return setTyped(drop), setRefused((r) => ({ ...r, [f.key]: "" })), true;
      try {
        const state = await track(tableId, api.tableSetFields(tableId, [list, of.row.step], [{ path: [f.step], text }], seenAt(of.view, f.text)));
        useApp.getState().setTableState(tableId, state);
        setTyped(drop);
        setRefused((r) => ({ ...r, [f.key]: "" }));
        return true;
      } catch (e) {
        setRefused((r) => ({ ...r, [f.key]: errorMessage(e) }));
        // The box can be gone by now (Quick edit closed as it was left): the text is said, in full.
        if (!box.current) useApp.getState().toast("error", `${f.title} was not changed: ${errorMessage(e)}. Your text: «${text}»`, "message");
        return false;
      }
    };
    const next = queue.current.then(one, one);
    queue.current = next;
    return next;
  }, []);

  // What closing finds typed is written, not lost.
  const latest = useRef({ ready, place, typed, fields });
  useEffect(() => void (latest.current = { ready, place, typed, fields }));
  useEffect(
    () => () => {
      const { ready, place, typed, fields } = latest.current;
      if (ready && place) for (const f of fields) if (typed[f.key] !== undefined && typed[f.key] !== f.text) void write(ready, place.tableId, place.list, f, typed[f.key]!);
      const id = added.current;
      if (id === null) return;
      // A change of the table still on its way (a clone just sent) is waited for: its tab is not closed unasked, and
      // not asked about, before the table says whether it changed.
      const settled = queue.current.then(() => runningChange(id)).catch(() => undefined);
      void settled.then(() => {
        const s = useApp.getState();
        const table = s.tables[id];
        // Its tab stays while values typed for the server wait: their review is this table's.
        const waits = !!useServerDrafts.getState().drafts[at.archiveId];
        if (table && !table.state.dirty && !table.fromStaged && !waits && s.activeTab !== `table:${id}` && useReviewAsk.getState().tableId !== id) s.closeTab(`table:${id}`);
      });
    },
    [write],
  );

  // A value is checked as it is typed; nothing is written by the check.
  useEffect(() => {
    if (!ready || !place) return;
    const edits = fields.flatMap((f) => (typed[f.key] !== undefined && typed[f.key] !== f.text ? [{ f, text: typed[f.key]! }] : []));
    if (!edits.length) return;
    let live = true;
    const timer = setTimeout(() => {
      api.tableDraft(place.tableId, [place.list, ready.row.step], edits.map(({ f, text }) => ({ path: [f.step], text }))).then(
        ({ problems }) => live && setRefused((r) => ({ ...r, ...Object.fromEntries(edits.map(({ f }, i) => [f.key, problems.find(([n]) => n === i)?.[1] ?? ""])) })),
        () => undefined, // the write says it
      );
    }, CHECK_DELAY);
    return () => ((live = false), clearTimeout(timer));
  }, [typed, ready, place, fields]);

  /** Writes everything typed; false when a value was refused. */
  const settle = async (): Promise<boolean> => {
    if (!ready || !place) return true;
    const left = fields.filter((f) => typed[f.key] !== undefined);
    const kept = await Promise.all(left.map((f) => write(ready, place.tableId, place.list, f, typed[f.key]!)));
    return kept.every(Boolean);
  };
  const go = async (by: number) => {
    if (!place || !ready || place.row + by < 0 || place.row + by >= ready.view.count || !(await settle())) return;
    setTyped({});
    setRefused({});
    setCloning(false);
    setPlace({ ...place, row: place.row + by });
  };
  /** The list's kind when "Create new" can copy a row of it into a new one (an item, a skill, a monster). */
  const thing = info && place ? formOf(info.schemaId, [place.list]) : null;
  const clone = () => void settle().then((kept) => kept && setCloning(true));
  /** The copy is the record shown now, to be changed. */
  const cloned = (row: number) => {
    if (!place) return;
    setCloning(false);
    setTyped({});
    setRefused({});
    setPlace({ ...place, row });
  };
  const undo = async () => {
    if (!place) return;
    try {
      useApp.getState().setTableState(place.tableId, await track(place.tableId, api.tableUndo(place.tableId)));
    } catch (e) {
      useApp.getState().toast("error", errorMessage(e));
    }
  };
  const full = () =>
    void settle().then((kept) => {
      if (!kept || !place) return;
      added.current = null;
      run(async () => {
        const { activate, focusTable } = useApp.getState();
        activate(`table:${place.tableId}`);
        const focus = ready && focusOn(place.list, ready.view, ready.row);
        if (focus) focusTable(place.tableId, focus);
      });
    });
  const toReview = () => void settle().then((kept) => kept && place && review(place.tableId, { ...at, row: place.row }));

  const onKeyDown = (e: KeyboardEvent) => {
    // A key that belongs to a word being composed (Korean, Chinese, Japanese input) is no command.
    if (e.nativeEvent.isComposing) return;
    const by = e.altKey ? { ArrowDown: 1, ArrowUp: -1 }[e.key] : undefined;
    if (by) return e.preventDefault(), e.stopPropagation(), void go(by);
    if (e.ctrlKey && e.key === "Enter") return e.preventDefault(), e.stopPropagation(), toReview();
  };
  const found = findFields(fields, query);
  const listed = query.trim() || all ? found : found.slice(0, FIRST_SHOWN);
  const count = ready?.view.count ?? 0;
  const name = ready?.row.name || (place?.row !== undefined && shown && !ready ? "" : at.name);
  const key = ready && rowKey(ready.view, ready.row);
  const id = key === null ? (ready?.row.label ?? "") : recordId(at.named.target as RecordKind, key);
  return (
    <div ref={box} data-form onKeyDown={onKeyDown}>
      <div className="mb-1 flex items-center gap-1">
        <IconButton icon={ArrowLeft} label="Back to the search" onClick={() => void settle().then((kept) => kept && onBack())} />
        <div className="min-w-0 flex-1 px-1">
          <p className="truncate text-sm font-medium text-text-0">{name || "No name"} <span className="font-mono text-xs font-normal text-text-2">{id}</span></p>
          <p className="truncate text-2xs text-text-2" title={info?.title}>
            {[at.kind, client?.name, client?.profile?.name, info && tableTitle(info), info?.codePage].filter(Boolean).join(" · ")}
          </p>
        </div>
        <IconButton icon={ChevronLeft} label="Previous record (Alt+↑)" disabled={!ready || !place || place.row === 0} onClick={() => void go(-1)} />
        <IconButton icon={ChevronRight} label="Next record (Alt+↓)" disabled={!ready || !place || place.row + 1 >= count} onClick={() => void go(1)} />
      </div>
      {error && <p role="alert" className="px-2.5 py-1 text-xs break-words text-err">{error}</p>}
      {!error && !ready && <p className="px-2.5 py-1 text-xs text-text-2">Reading the record…</p>}
      {ready && info && !info.editable && <p className="px-2.5 py-1 text-xs text-warn">Read only: {info.readOnlyReason}</p>}
      {ready && (
        <>
          <input aria-label="Find a field" placeholder={`Find one of ${fields.length} fields`} value={query} onChange={(e) => setQuery(e.target.value)} className="mb-1 h-7 w-full rounded-sm border border-line bg-bg-0 px-2.5 text-xs text-text-0 placeholder:text-text-3 focus:border-gold/70 focus:outline-none" />
          <div className="flex max-h-[46vh] flex-col gap-0.5 overflow-y-auto">
            {listed.map((f, i) => {
              const text = typed[f.key] ?? f.text, why = refused[f.key];
              return (
                <label key={`${place!.row} ${f.key}`} className="flex flex-wrap items-center gap-x-2 rounded-sm px-2.5 py-0.5 text-xs hover:bg-bg-2" title={f.note || undefined}>
                  <span className="w-36 shrink-0 truncate text-text-1">{f.title}</span>
                  <input
                    autoFocus={i === 0 && !query}
                    aria-label={f.title}
                    aria-invalid={!!why}
                    readOnly={!info?.editable}
                    value={text}
                    spellCheck={false}
                    onChange={(e) => setTyped((t) => ({ ...t, [f.key]: e.target.value }))}
                    onBlur={() => typed[f.key] !== undefined && place && void write(ready, place.tableId, place.list, f, typed[f.key]!)}
                    onKeyDown={(e) => {
                      if (e.nativeEvent.isComposing) return;
                      if (e.key === "Enter" && !e.ctrlKey && typed[f.key] !== undefined && place) return e.preventDefault(), void write(ready, place.tableId, place.list, f, typed[f.key]!);
                      if (e.key !== "Escape" || typed[f.key] === undefined) return;
                      // The first Escape drops what was typed here; the next one closes.
                      e.stopPropagation();
                      setTyped((t) => Object.fromEntries(Object.entries(t).filter(([k]) => k !== f.key)));
                      setRefused((r) => ({ ...r, [f.key]: "" }));
                    }}
                    className={cx("h-7 min-w-0 flex-1 rounded-sm border bg-bg-2 px-2 font-mono text-text-0 focus:outline-none", why ? "border-err" : typed[f.key] !== undefined && text !== f.text ? "border-gold/70" : "border-line-strong focus:border-gold/70")}
                  />
                  {f.says && text === f.text && <span className="max-w-32 shrink-0 truncate text-text-3" title={f.says}>{f.says}</span>}
                  {why && <span role="alert" className="w-full pl-38 break-words text-err">{why}</span>}
                </label>
              );
            })}
            {!listed.length && <p className="px-2.5 py-1 text-xs text-text-2">No field of the client matches</p>}
            {info?.schemaId === "MONS" && place && !ready.view.ownColumns && <QuickServer archiveId={at.archiveId} tableId={place.tableId} row={place.row} name={name} query={query} />}
          </div>
          {!query.trim() && fields.length > FIRST_SHOWN && (
            <button type="button" className="px-2.5 py-1 text-xs text-text-2 hover:text-text-0" onClick={() => setAll(!all)}>{all ? "Show the first fields" : `Show all ${fields.length} fields`}</button>
          )}
          {info?.schemaId === "ITEM" && place?.list === "items" && typeof key === "number" && !query.trim() && (
            <QuickUsed
              archiveId={at.archiveId}
              itemKey={key}
              name={name || "The item"}
              run={run}
              onGo={(named, name, kind) => void settle().then((kept) => kept && onGo({ archiveId: at.archiveId, named, name, kind }))}
              onReview={(tableId) => void settle().then((kept) => kept && review(tableId, { ...at, row: place.row }))}
            />
          )}
          {cloning && thing && place && <QuickClone key={`${place.tableId}/${ready.row.index}/${rowKey(ready.view, ready.row) ?? name}`} archiveId={at.archiveId} tableId={place.tableId} list={place.list} thing={thing} view={ready.view} row={ready.row} name={name} onDone={cloned} onClose={() => setCloning(false)} />}
          <div className="mt-2 flex items-center gap-1.5 border-t border-line pt-2">
            <IconButton icon={Undo2} label={info?.state.undoWhy ?? "Undo the last change of this table"} disabled={!info?.state.canUndo} onClick={() => void undo()} />
            {thing && <IconButton icon={CopyPlus} label={`Clone this ${thing}: a copy with the next free number`} disabled={!info?.editable || cloning} onClick={clone} />}
            <span className="min-w-0 flex-1 truncate text-2xs text-text-2">{[info?.state.dirty ? `${info.state.unsaved} unsaved in this table` : waiting ? "" : "Nothing unsaved in this table", waiting].filter(Boolean).join(" · ")}</span>
            <Button tone="ghost" icon={ExternalLink} onClick={full}>Full editor</Button>
            <Button tone="primary" disabled={!info?.state.dirty && !waiting && !fields.some((f) => typed[f.key] !== undefined && typed[f.key] !== f.text)} onClick={toReview} title="Ctrl+Enter">Review changes</Button>
          </div>
        </>
      )}
      {error && place === null && (
        <Button className="mt-1" onClick={() => run(() => openRecord(at.archiveId, at.named, at.name))}>Open its table</Button>
      )}
    </div>
  );
}
