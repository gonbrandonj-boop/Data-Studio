// Quick edit's body: a search over every table of the client in front and, by the same search Find uses
// (features/findMore.ts `clientRecords`), its records by name or number; the pins; and that client's most edited tables.
import { useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Pin as PinIcon, Search } from "lucide-react";
import { errorMessage } from "../lib/api";
import { matchTables, quickTables, shortPath, type ClientTable, type ClientTables } from "../lib/legacy/quick";
import { pin } from "../lib/openPin";
import type { Pin } from "../lib/pins";
import { openClientTable, storedLanguage } from "../features/legacy/ClientTables";
import type { Found } from "../features/findMore";
import { asked, SEARCH_AFTER_MS } from "../features/findRules";
import { frontClient } from "../features/legacy/shownRoots";
import { useApp } from "../stores/app";
import { TABLE_NAMED } from "../lib/recordRules";
import Pins from "./Pins";
import QuickRecord, { type QuickAt } from "./QuickRecord";
import { ROW } from "./QuickEdit";
import { cx, IconButton } from "./ui/primitives";

/** The most matches listed; more letters find the rest. */
const MOST_FOUND = 50;
/** Records listed under the tables: Find (Ctrl+K) lists them all. */
const MOST_RECORDS = 12;

/** The pin of a client's table, as Quick edit's Pinned lists it. */
const tablePinOf = (home: string, table: ClientTable, name: string): Pin => ({ kind: "archive", home, file: table.path.toLowerCase(), record: null, name, sub: home });

const texts = (t: ClientTable) => (t.damaged ? "Damaged, read only" : t.texts.length ? (t.texts.length === 1 ? "1 language" : `${t.texts.length} languages`) : "");

interface Props {
  /** The record to come back at, and what was searched for it. */
  from: { at: QuickAt; query: string } | null;
  run: (what: () => Promise<unknown>) => void;
  /** Opens Review changes on a table, from the record shown. */
  review: (tableId: number, at: QuickAt, query: string) => void;
  onRows: () => void;
}

export default function QuickTables({ from, run, review, onRows }: Props) {
  const archiveId = useApp(frontClient);
  const home = useApp((s) => (archiveId === null ? "" : (s.archives[archiveId]?.path ?? "")));
  const toast = useApp((s) => s.toast);
  const [list, setList] = useState<ClientTables | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState(from?.query ?? "");
  const [shown, setShown] = useState<QuickAt | null>(from?.at ?? null);
  const [entered, setEntered] = useState(false); // Enter came before the records did
  const [pinned, setPinned] = useState(0); // Pinned is read again after a pin made here (one pinned again keeps its place)

  useEffect(() => {
    let live = true;
    setList(null);
    setError(null);
    if (archiveId === null) return;
    invoke<ClientTables>("legacy_client_tables", { id: archiveId }).then(
      (l) => live && setList(l),
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
  }, [archiveId]);

  // The client's records the text names, by the search Find uses; an answer for text typed over is dropped.
  const { scope, text } = useMemo(() => asked(query), [query]);
  const [records, setRecords] = useState<{ for: string; rows: Found[]; more: boolean; problem?: string; reading?: boolean } | null>(null);
  const searching = useRef<Promise<void>>(Promise.resolve());
  useEffect(() => {
    const q = query.trim();
    if (archiveId === null || !q || scope === "command" || scope === "file") return setRecords(null);
    let live = true;
    const timer = setTimeout(() => {
      // One search at a time, as in Find: it waits for the last one, and text typed over meanwhile is not searched.
      const search = () => (live ? import("../features/findMore") : Promise.reject(new Error("typed over")));
      searching.current = searching.current
        .then(search)
        .then(async (m) => {
          const now = await m.clientRecords(scope, text, false, archiveId);
          if (live) setRecords({ for: q, rows: now.records, more: now.more, problem: now.problem, reading: now.late });
          if (!now.late || !live) return;
          const read = await m.clientRecords(scope, text, true, archiveId);
          if (live) setRecords({ for: q, rows: read.records, more: read.more, problem: read.problem });
        })
        .catch((e: unknown) => void (live && setRecords({ for: q, rows: [], more: false, problem: errorMessage(e) })));
    }, SEARCH_AFTER_MS);
    return () => (live = false, clearTimeout(timer));
  }, [archiveId, query, scope, text]);
  const named = records?.for === query.trim() ? records : null; // never those of another text: Enter would open one

  const open = (table: ClientTable) => archiveId !== null && run(() => openClientTable(archiveId, table, storedLanguage()));
  const quick = list ? quickTables(list) : [];
  const labels = new Map(quick.map(({ table, label }) => [table.entry, label]));
  const found = list && query.trim() ? matchTables(list, query, labels).sort((a, b) => Number(labels.has(b.entry)) - Number(labels.has(a.entry))) : [];
  const show = (r: Found) => {
    if (r.at && TABLE_NAMED[r.at.named.target]) setShown({ ...r.at, name: r.name, kind: r.kind });
    else run(async () => r.open());
  };
  // One of the most edited tables the text names comes first, then the first record, then any other file.
  const enter = () => {
    const record = named?.rows[0];
    if (found[0] && (labels.has(found[0].entry) || !record)) return open(found[0]);
    if (record) show(record);
  };
  const looking = !named || !!named.reading;
  useEffect(() => {
    if (!entered || looking) return;
    setEntered(false);
    enter();
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once the records are there
  }, [entered, looking]);
  const keep = (p: Pin) => {
    try {
      pin(p);
      setPinned(pinned + 1);
    } catch (e) {
      toast("error", `The pins were not kept: ${errorMessage(e)}`);
    }
  };
  const note = (text: string) => <p className="px-2.5 py-1 text-xs text-text-2">{text}</p>;
  const waiting = archiveId === null ? note("Open an old client first: its tables show here.") : error ? note(`The client's tables could not be read: ${error}`) : !list ? note("Reading the client's tables…") : null;

  if (shown) return <QuickRecord key={`${shown.archiveId} ${shown.named.target} ${shown.named.key}`} at={shown} run={run} onBack={() => setShown(null)} onGo={setShown} review={(tableId, at) => review(tableId, at, query)} />;
  return (
    <>
      <div className="relative mb-1 flex items-center">
        <Search aria-hidden size={14} className="pointer-events-none absolute left-2.5 text-text-2" />
        <input
          autoFocus
          aria-label="Find a table or a record"
          placeholder={archiveId === null ? "Open a client to find its tables" : "A table, or a record: item 1001, mob wolf"}
          value={query}
          onChange={(e) => (setQuery(e.target.value), setEntered(false))}
          onKeyDown={(e) => {
            if (e.key !== "Enter" || e.nativeEvent.isComposing || e.repeat) return;
            e.preventDefault();
            if (looking && query.trim() && !(found[0] && labels.has(found[0].entry))) setEntered(true);
            else enter();
          }}
          className="h-8 w-full rounded-sm border border-line-strong bg-bg-2 pr-2 pl-8 text-sm text-text-0 placeholder:text-text-3 focus:border-gold/70 focus:outline-none"
        />
      </div>
      {query.trim() ? (
        (waiting ?? (
          <div>
            {!found.length && !named?.rows.length && note(named?.reading || !named ? "Looking…" : "No table or record matches")}
            {found.slice(0, MOST_FOUND).map((t) => (
              <button key={t.entry} type="button" title={`Open ${shortPath(t.path)}`} className={ROW} onClick={() => open(t)}>
                <span className="min-w-0 flex-1 truncate">
                  {labels.get(t.entry) && <span className="mr-2">{labels.get(t.entry)}</span>}
                  <span className="font-mono text-xs text-text-2">{shortPath(t.path)}</span>
                </span>
                <span className={cx("shrink-0 text-xs", t.damaged ? "text-warn" : "text-text-3")}>{texts(t)}</span>
              </button>
            ))}
            {found.length > MOST_FOUND && note(`${found.length - MOST_FOUND} more: type more of the name`)}
            {!!named?.rows.length && <h2 className="mt-2 px-2.5 py-1 text-xs font-medium text-text-0">Records</h2>}
            {named?.rows.slice(0, MOST_RECORDS).map((r, i) => (
              <button key={i} type="button" title={`Edit ${r.name} here${r.where ? `\n${r.where}` : ""}`} aria-label={`${r.name}, ${r.kind} ${r.id}${r.why ? `, found by ${r.why}` : ""}${r.where ? `, in ${r.where}` : ""}`} className={ROW} onClick={() => show(r)}>
                <span className="min-w-0 flex-1 truncate">{r.name}</span>
                {r.why && <span className="shrink-0 rounded-sm border border-line px-1 text-2xs text-text-3">{r.why}</span>}
                <span className="shrink-0 font-mono text-xs text-text-2">{r.id}</span>
                <span className="w-20 shrink-0 truncate text-right text-xs text-text-3">{r.kind}</span>
              </button>
            ))}
            {named && (named.rows.length > MOST_RECORDS || named.more) && note("More records answer: type more, or use Find (Ctrl+K) to see them all")}
            {named?.problem && <p role="alert" className="px-2.5 py-1 text-xs break-words text-err">{named.problem}</p>}
          </div>
        ))
      ) : (
        <>
          <Pins key={pinned} run={run} onRows={onRows} />
          <h2 className="mt-2 px-2.5 py-1 text-xs font-medium text-text-0">Most edited</h2>
          {waiting ??
            (!quick.length ? note("None of the most edited tables is in this client.") : quick.map(({ label, table }) => {
              return (
                <div key={table.entry} className="flex items-center gap-1">
                  <button type="button" title={`Open ${shortPath(table.path)}`} className={cx(ROW, "flex-1")} onClick={() => open(table)}>
                    <span className="min-w-0 flex-1 truncate">{label}</span>
                    <span className={cx("max-w-[50%] shrink-0 truncate text-xs", table.damaged ? "text-warn" : "text-text-3")}>{texts(table)}</span>
                  </button>
                  <IconButton icon={PinIcon} label={`Pin ${label}`} onClick={() => keep(tablePinOf(home, table, label))} />
                </div>
              );
            }))}
        </>
      )}
    </>
  );
}
