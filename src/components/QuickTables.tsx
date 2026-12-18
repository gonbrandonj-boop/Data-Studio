// Quick edit's body: a search over every table of the client in front, the pins, and that client's most edited tables.
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Pin as PinIcon, Search } from "lucide-react";
import { errorMessage } from "../lib/api";
import { matchTables, quickTables, shortPath, type ClientTable, type ClientTables } from "../lib/legacy/quick";
import { pin } from "../lib/openPin";
import type { Pin } from "../lib/pins";
import { openClientTable, storedLanguage } from "../features/legacy/ClientTables";
import { frontClient } from "../features/legacy/shownRoots";
import { useApp } from "../stores/app";
import Pins from "./Pins";
import { ROW } from "./QuickEdit";
import { cx, IconButton } from "./ui/primitives";

/** The most matches listed; more letters find the rest. */
const MOST_FOUND = 50;

/** The pin of a client's table, as Quick edit's Pinned lists it. */
const tablePinOf = (home: string, table: ClientTable, name: string): Pin => ({ kind: "archive", home, file: table.path.toLowerCase(), record: null, name, sub: home });

const texts = (t: ClientTable) => (t.damaged ? "Damaged, read only" : t.texts.length ? (t.texts.length === 1 ? "1 language" : `${t.texts.length} languages`) : "");

export default function QuickTables({ run, onRows }: { run: (what: () => Promise<unknown>) => void; onRows: () => void }) {
  const archiveId = useApp(frontClient);
  const home = useApp((s) => (archiveId === null ? "" : (s.archives[archiveId]?.path ?? "")));
  const toast = useApp((s) => s.toast);
  const [list, setList] = useState<ClientTables | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [query, setQuery] = useState("");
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

  const open = (table: ClientTable) => archiveId !== null && run(() => openClientTable(archiveId, table, storedLanguage()));
  const quick = list ? quickTables(list) : [];
  const labels = new Map(quick.map(({ table, label }) => [table.entry, label]));
  const found = list && query.trim() ? matchTables(list, query, labels).sort((a, b) => Number(labels.has(b.entry)) - Number(labels.has(a.entry))) : [];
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

  return (
    <>
      <div className="relative mb-1 flex items-center">
        <Search aria-hidden size={14} className="pointer-events-none absolute left-2.5 text-text-2" />
        <input
          autoFocus
          aria-label="Find a table"
          placeholder={archiveId === null ? "Open a client to find its tables" : "Find a table by name or path"}
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={(e) => {
            if (e.key !== "Enter" || e.nativeEvent.isComposing || !found[0]) return;
            e.preventDefault();
            open(found[0]);
          }}
          className="h-8 w-full rounded-sm border border-line-strong bg-bg-2 pr-2 pl-8 text-sm text-text-0 placeholder:text-text-3 focus:border-gold/70 focus:outline-none"
        />
      </div>
      {query.trim() ? (
        (waiting ?? (
          <div>
            {!found.length && note("No matching tables")}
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
