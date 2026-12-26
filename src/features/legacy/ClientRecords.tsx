// The Items and Monsters pages of a client's own page (Direction D v31's client page, recordsPageRules.ts): the
// client's records as a list in their table's own order, found by name or number, and beside it the selected one's
// model, where it is from and its numbers, with the way to it in its table. The rows are the table's own: the page
// opens the table behind the client's tab, once, and reads it; it writes nothing.
import { lazy, Suspense, useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ArrowUpRight, Eye, Search, Table2 } from "lucide-react";
import { api, errorMessage, type FieldEdit, type GridView, type RowView } from "../../lib/api";
import { entryFor, quickTables, type ClientTables } from "../../lib/legacy/quick";
import { focusOn } from "../../lib/recordRules";
import { openTableBehind, useApp } from "../../stores/app";
import { useHeld } from "../../lib/useKept";
import { Button, cx } from "../../components/ui/primitives";
import { clientName, language } from "../../components/frame/railGo";
import { monsterFilter } from "../lineup/rules";
import { wordsFilter } from "../record/goods";
import { nameView } from "../record/names";
import { AS_DRAWN } from "../record/stageDisplay";
import type { OpenTable } from "../shelf/rules";
import { IconSprite, useClientIcons } from "../table/IconSprite";
import { askMode } from "../table/modeAsk";
import { useOwnNames } from "../table/ownTypes";
import { factColumns, rowFacts } from "../table/recordRow";
import { countSaid, emptySaid, factsOf, MODEL_ROWS, modelRows, modelSources, modelWords, RECORD_PAGES, sourceLabel, sourceOf, stepped, tableOf, type ModelSource, type RecordsPage } from "./recordsPageRules";

const RecordStage = lazy(() => import("../record/RecordStage"));

/** Rows read at a time, and the most the list holds before it asks for narrower words. */
const READ = 240, MOST = 1200;
const NO_EDITS: FieldEdit[] = [];
const BARE = { display: AS_DRAWN };
const HEAD = "grid grid-cols-[minmax(0,1.6fr)_minmax(0,1fr)_64px_44px] items-center gap-3 pr-4 pl-3.5";
const fileOf = (title: string) => title.split(/[\\/]/).at(-1) ?? title;
/** A column's key as a heading: "texture" is "Texture". */
const headOf = (key: string | null) => (key ? key.charAt(0).toUpperCase() + key.slice(1).replaceAll("_", " ") : "");

export default function ClientRecords({ archiveId, page }: { archiveId: number; page: RecordsPage }) {
  const words = RECORD_PAGES[page];
  const client = useApp((s) => clientName(s, archiveId));
  const tabs = useApp((s) => s.tabs);
  const tables = useApp((s) => s.tables);
  const open = useMemo(
    () => tabs.flatMap((t): (OpenTable & { entry: number })[] => { const info = t.kind === "table" && t.tableId !== undefined ? tables[t.tableId] : undefined; return info ? [{ key: t.key, tableId: info.tableId, archiveId: info.archiveId, title: info.title, file: Boolean(info.file), entry: info.entry }] : []; }),
    [tabs, tables],
  );
  // Models: the client's model lists, and the one shown (kept per client). The others: the client's own table of that name.
  const [sources, setSources] = useState<ModelSource[] | null>(null);
  const [keptSource, setSource] = useHeld(`client-records:${archiveId}:models:source`, "");
  const source = page === "models" && sources ? sourceOf(sources, keptSource) : null;
  const table = page === "models" ? ((source && open.find((t) => !t.file && t.archiveId === archiveId && t.entry === source.entry)) ?? null) : tableOf(open, archiveId, page);
  const tableId = table?.tableId ?? null;
  const info = useApp((s) => (tableId === null ? undefined : s.tables[tableId]));
  const revision = info?.state.revision ?? 0;
  const list = info?.mainPath;
  useClientIcons(table ? archiveId : null);
  const own = useOwnNames(archiveId);

  // The table is opened behind the client's tab once for this page; closed later by the user, it stays closed until asked for.
  const [state, setState] = useState<"reading" | "none" | "closed" | string>("reading");
  const asked = useRef<string | null>(null);
  const bring = (path?: string) => {
    setState("reading");
    const show = async (entry: number) => {
      const { info: opened, added } = await openTableBehind(archiveId, entry);
      // One this page opened starts as the rail's Items opens it: on the record view, where its rows have models.
      if (added) askMode(opened.tableId, "record");
      setState("closed"); // what is said once it is closed again
    };
    invoke<ClientTables>("legacy_client_tables", { id: archiveId })
      .then(async (all) => {
        if (page === "models") {
          const lists = modelSources(all.tables);
          setSources(lists);
          const pick = sourceOf(lists, path ?? keptSource);
          return pick ? show(pick.entry) : setState("none");
        }
        const found = quickTables(all).find((t) => t.label === words.label)?.table;
        return found ? show(entryFor(found, language())) : setState("none");
      })
      .catch((e: unknown) => setState(`The ${words.one} ${page === "models" ? "list" : "table"} did not open: ${errorMessage(e)}`));
  };
  useEffect(() => {
    const key = `${archiveId}|${page}`;
    if (asked.current === key) return;
    asked.current = key;
    if (table) return setState("closed");
    bring();
  }, [archiveId, page]); // eslint-disable-line react-hooks/exhaustive-deps

  const [typed, setTyped] = useHeld(`client-records:${archiveId}:${page}:words`, "");
  // A model list is read whole and narrowed here (recordsPageRules.ts `modelRows`): a model's name is no column to filter by.
  const filter = useMemo(() => (page === "items" ? wordsFilter(typed) : page === "monsters" ? monsterFilter(typed) : ""), [page, typed]);
  // What was read, with the table it was read from: rows of another table are never drawn under this one's name.
  // and its words: the count and "none has that name" speak of the rows drawn, not of words typed since.
  const [read, setGot] = useState<{ tableId: number; filter: string; head: GridView; rows: RowView[]; left: number } | null>(null);
  const got = read && read.tableId === tableId ? read : null;
  const [problem, setProblem] = useState<string | null>(null);
  // How far the list was read is kept as the selection is: back from the table's tab, a row from further down is
  // still in the list. Other words, or another table, start at its top again; the page being shown again does not.
  const [more, setMore] = useHeld(`client-records:${archiveId}:${page}:more`, 0);
  const readOf = useRef<{ tableId: number | null; filter: string }>({ tableId, filter });
  useEffect(() => {
    const was = readOf.current;
    readOf.current = { tableId, filter };
    if (was.tableId !== null && (was.tableId !== tableId || was.filter !== filter)) setMore(0);
  }, [tableId, filter]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => {
    if (tableId === null || !list) return void setGot(null);
    let live = true;
    const timer = setTimeout(() => {
      api.tableView(tableId, list, 0, page === "models" ? MODEL_ROWS : READ * (more + 1), filter, []).then(
        // The columns under their names and the kinds in words, as the table's own grid shows them. The "???" rows a
        // client's table holds are not records to show, unless the words ask for them.
        (raw) => {
          if (!live) return;
          const head = nameView(raw, filter, own);
          setProblem(null);
          setGot({ tableId, filter, head, rows: page === "models" || typed.includes("?") ? head.rows : head.rows.filter((r) => !r.namePlaceholder), left: (filter ? head.matched : head.count) - head.rows.length });
        },
        (e: unknown) => live && (setGot(null), setProblem(errorMessage(e))),
      );
    }, 140);
    return () => ((live = false), clearTimeout(timer));
  }, [tableId, list, filter, more, revision, own]); // eslint-disable-line react-hooks/exhaustive-deps

  // The selected row: kept with its table while the studio runs, so the page comes back to it from the table's tab.
  // It is the row as the table holds it now; where the words leave it out, the first row shown stands in.
  const [picked, setPicked] = useHeld<{ tableId: number; index: number } | null>(`client-records:${archiveId}:${page}:row`, null);
  const mine = picked && picked.tableId === tableId ? picked.index : null;
  // The rows drawn: a model list's, narrowed by the words typed.
  const rows = useMemo(() => (!got ? [] : page === "models" ? modelRows(got.rows, typed) : got.rows), [got, page, typed]);
  const searching = page === "models" ? typed.trim() !== "" : (got?.filter ?? "") !== "";
  const selected = got ? (rows.find((r) => r.index === mine) ?? rows[0] ?? null) : null;
  const facts = useMemo(() => (got ? factColumns(got.head.columns) : null), [got]);
  const box = useRef<HTMLDivElement>(null);
  // Back on the page, the selected row is in sight.
  const seen = useRef(false);
  useEffect(() => {
    if (seen.current || !selected) return;
    seen.current = true;
    box.current?.querySelector<HTMLElement>(`[data-record="${selected.index}"]`)?.scrollIntoView({ block: "nearest" });
  }, [selected]);

  const openRecord = (row: RowView) => {
    const name = list?.[0];
    if (!table || !got || typeof name !== "string") return;
    const focus = focusOn(name, got.head, row);
    const s = useApp.getState();
    s.activate(table.key);
    if (focus) s.focusTable(table.tableId, focus);
  };
  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    if (!got || !tableId || e.altKey || e.ctrlKey || e.metaKey) return;
    // "Show more" stands in the list too: its Enter is its own.
    const on = e.target as HTMLElement;
    if (on.closest("button") && !on.closest("[role=option]")) return;
    if (e.key === "Enter" && selected) return void (e.preventDefault(), openRecord(selected));
    const to = stepped(rows.map((r) => r.index), selected?.index ?? null, e.key);
    if (to === null) return;
    e.preventDefault();
    const row = rows.find((r) => r.index === to)!;
    setPicked({ tableId, index: row.index });
    const el = box.current?.querySelector<HTMLElement>(`[data-record="${to}"]`);
    el?.focus({ preventScroll: true });
    el?.scrollIntoView({ block: "nearest" });
  };

  if (!table || !info || !list) {
    const failed = !["reading", "none", "closed"].includes(state);
    return (
      <div className="flex h-full flex-col items-center justify-center gap-3 px-6 text-center text-sm text-text-2">
        <p role={failed ? "alert" : "status"} className={cx("max-w-prose break-words", failed && "text-err")}>{failed ? state : emptySaid(page, state as "reading" | "none" | "closed")}</p>
        {(state === "closed" || failed) && <Button onClick={() => bring()}>Open it again</Button>}
      </div>
    );
  }
  const count = got?.head.count ?? 0;
  const f = selected && facts ? rowFacts(selected, facts) : null;
  const columns = got?.head.columns ?? [];
  const nameOf = (r: RowView) => (page === "models" ? modelWords(r, columns).name : r.name?.trim() || r.label);
  const name = selected ? nameOf(selected) : "";
  const numbers = selected && got ? factsOf(info.schemaId, selected, got.head.columns) : [];
  return (
    <div data-client-records={page} className="flex h-full min-h-0 bg-bg-0">
      <section aria-label={`${words.label} of ${client ?? "this client"}`} className="flex min-w-0 flex-1 flex-col">
        <header className="flex h-11 shrink-0 items-center gap-2.5 pr-3 pl-3.5">
          {page === "models" && sources && source ? (
            <select aria-label="The model list shown" title="The model list shown: the monsters', the NPCs', an item type's" value={source.path} onChange={(e) => (setSource(e.target.value), bring(e.target.value))}
              className="h-7 w-[210px] max-w-[50%] shrink-0 rounded-sm border border-line-strong bg-bg-2 px-1.5 text-sm font-semibold text-text-0">
              {sources.map((x) => <option key={x.entry} value={x.path}>{sourceLabel(x)}</option>)}
            </select>
          ) : (
            <h2 className="truncate text-base font-semibold text-text-0" title={info.title}>{fileOf(info.title)}</h2>
          )}
          <span role="status" className="shrink-0 font-mono text-2xs text-text-2 tabular">{got ? countSaid(page === "models" ? rows.length : got.head.matched, count, searching) : problem ? "Not read" : "Reading…"}</span>
          <span className="flex-1" />
          {page !== "models" && <span className="shrink-0 text-xs text-text-2 @max-[560px]:hidden" title="The rows stand in the order the table holds them">Source order</span>}
          <Button tone="ghost" icon={Table2} title={`Open ${fileOf(info.title)} as a table: every row and every column`} onClick={() => useApp.getState().activate(table.key)}>Open as a table</Button>
        </header>
        <div className="shrink-0 px-3.5 pb-2">
          <label className="flex h-8 items-center gap-2 rounded-sm border border-line-strong bg-bg-1 px-2.5 focus-within:border-gold">
            <Search size={14} aria-hidden className="shrink-0 text-text-3" />
            <input type="search" aria-label={page === "models" ? "Find models by file name or number" : `Find ${words.many} by name or number`} placeholder={page === "models" ? "Search a file name or a number" : "Search name or number"} value={typed} onChange={(e) => setTyped(e.target.value)} className="min-w-0 flex-1 bg-transparent text-sm text-text-0 outline-none" />
          </label>
        </div>
        <div aria-hidden className={cx(HEAD, "h-8 shrink-0 border-y border-line text-2xs text-text-2")}>
          <span>{page === "models" ? "Model" : "Record"}</span><span>{page === "models" ? headOf(rows[0] ? modelWords(rows[0], columns).secondOf : null) : "Type"}</span><span className="text-right">{page === "models" ? "Row" : "ID"}</span><span className="text-right">{page === "models" ? "" : "Level"}</span>
        </div>
        <div ref={box} role="listbox" aria-label={`${words.label}: the arrows select, Enter opens the record`} tabIndex={-1} onKeyDown={onKey} className="min-h-0 flex-1 overflow-y-auto outline-none">
          {problem && <p role="alert" className="px-3.5 py-3 text-sm break-words text-err">{problem}</p>}
          {got && rows.length === 0 && !problem && <p className="px-3.5 py-6 text-center text-sm text-text-2">{got.left > 0 && !searching ? `None of the first ${got.head.rows.length.toLocaleString("en-US")} rows has a name.` : searching ? `No ${words.one} has that name or number.` : `This table has no ${words.many}.`}</p>}
          {rows.map((r) => {
            const model = page === "models" ? modelWords(r, columns) : null;
            const said = model?.name ?? (r.name?.trim() || r.label);
            const rf = model ? { kind: model.second, id: r.label, level: "" } : facts ? rowFacts(r, facts) : null;
            const on = selected?.index === r.index;
            return (
              <button key={r.index} type="button" role="option" aria-selected={on} data-record={r.index} tabIndex={on ? 0 : -1} title={`${said}: Enter or a double press opens it in ${fileOf(info.title)}`}
                onClick={() => setPicked({ tableId: table.tableId, index: r.index })} onDoubleClick={() => openRecord(r)}
                className={cx(HEAD, "h-10 w-full border-b border-line/60 text-left text-sm outline-none focus-visible:shadow-[inset_0_0_0_1px_var(--color-gold)]", on ? "bg-bg-4 text-text-0 shadow-[inset_2px_0_0_var(--color-gold)]" : "text-text-1 hover:bg-bg-2 hover:text-text-0")}>
                <span className="flex min-w-0 items-center gap-2.5">
                  <span aria-hidden className="flex h-7 w-7 shrink-0 items-center justify-center rounded-sm bg-bg-2 shadow-[inset_0_0_0_1px_var(--color-line-strong)]">
                    {r.icon ? <IconSprite cell={r.icon} size={24} label="" from={archiveId} quiet showInitial /> : <span className="text-xs font-semibold text-text-2">{said.match(/^./u)?.[0]}</span>}
                  </span>
                  <span className={cx("min-w-0 truncate", on && "font-semibold")}>{said}</span>
                </span>
                <span className="min-w-0 truncate text-text-2">{rf?.kind ?? ""}</span>
                <span className="truncate text-right font-mono text-xs tabular">{rf?.id ?? r.label}</span>
                <span className="truncate text-right font-mono text-xs tabular">{rf?.level ?? ""}</span>
              </button>
            );
          })}
          {got && got.left > 0 && got.head.rows.length < MOST && <button type="button" className="flex h-10 w-full items-center justify-center border-b border-line/60 text-xs text-text-1 hover:bg-bg-2 hover:text-text-0" onClick={() => setMore((k) => k + 1)}>Show more: {got.left.toLocaleString("en-US")} rows are not read yet</button>}
          {got && got.left > 0 && got.head.rows.length >= MOST && <p className="px-3.5 py-3 text-2xs text-text-2">This list holds {got.head.rows.length.toLocaleString("en-US")} rows at most: type a name or a number for the rest, or open the table.</p>}
        </div>
      </section>
      <aside aria-label="Preview of the selected record" data-record-preview className="flex w-[min(40%,435px)] shrink-0 flex-col border-l border-line bg-bg-1 @max-[760px]:hidden">
        <header className="flex h-11 shrink-0 items-center gap-2 border-b border-line px-4 text-base font-semibold text-text-0"><Eye size={15} aria-hidden className="text-text-2" />Preview</header>
        {selected ? (
          <>
            <div className="relative flex min-h-[150px] flex-1 flex-col border-b border-line">
              <Suspense fallback={<div className="flex-1" aria-busy="true" />}>
                <RecordStage tableId={table.tableId} list={list} index={selected.index} edits={NO_EDITS} own={false} revision={revision} bare={BARE} />
              </Suspense>
            </div>
            <div className="shrink-0 px-4 pt-3 pb-4">
              <h3 className="truncate text-lg font-semibold tracking-tight text-text-0" title={name}>{name}</h3>
              <p className="truncate text-xs text-text-2">{page === "models" ? [modelWords(selected, columns).second, `Row ${selected.label}`].filter(Boolean).join(" · ") : [f?.kind, f?.id ?? selected.label].filter(Boolean).join(" · ")}</p>
              <dl className="mt-3 grid grid-cols-[84px_minmax(0,1fr)] gap-x-3 gap-y-1.5 text-sm">
                <dt className="text-text-2">Source</dt><dd className="truncate text-text-0" title={info.title}>{fileOf(info.title)}</dd>
                <dt className="text-text-2">Client</dt><dd className="truncate text-text-0">{client ?? "This client"}</dd>
                <dt className="text-text-2">Access</dt><dd className="truncate text-text-0" title={info.readOnlyReason ?? undefined}>{info.editable ? "Can be edited" : "Read only"}</dd>
              </dl>
              {numbers.length > 0 && (
                <dl className="mt-3 grid grid-cols-3 gap-2 border-t border-line pt-3">
                  {numbers.map((x) => (
                    <div key={x.label} className="min-w-0">
                      <dt className="truncate text-2xs text-text-2">{x.label}</dt>
                      <dd className="truncate font-mono text-base font-semibold text-text-0 tabular">{x.value}</dd>
                    </div>
                  ))}
                </dl>
              )}
              <Button tone="tinted" icon={ArrowUpRight} className="mt-3.5 h-9 w-full justify-center" title={`Show ${name} in ${fileOf(info.title)}, selected there`} onClick={() => openRecord(selected)}>Open record</Button>
            </div>
          </>
        ) : (
          <p className="m-auto px-6 text-center text-xs text-text-2">{got ? "Select a row to see its model and its numbers here." : problem ? "The rows could not be read." : "Reading…"}</p>
        )}
      </aside>
    </div>
  );
}
