// What Find (Ctrl+K) shows: commands, the records of the open clients and of the open tables by name and number, the
// open tabs, then files. A first word narrows it: `item 1001`, `mob wolf`, `file .3dc`, `> compare` (findRules.ts
// `asked`). Nothing is done on a highlight: only Enter or a click opens the row chosen.

import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type RefObject } from "react";
import { Command, File, PanelTop, Rows3 } from "lucide-react";
import { FIND_HINT, FIND_INPUT } from "../components/FindLayer";
import { cx } from "../components/ui/primitives";
import { errorMessage } from "../lib/api";
import { dropSecondClick } from "../lib/secondClick";
import { useApp } from "../stores/app";
import type { Found } from "./findMore";
import { KIND_NAME, asked, type Scope } from "./findRules";

/** The row chosen before anything is typed: none, so Enter opens no open tab. */
const NO_QUERY = -1;
/** How long after a key the search starts: long enough for keys that come in one burst to count as one, short enough that
 *  the results are painted within 100 ms of the key (docs/PERFORMANCE.md: the search and its painting take about 35 ms). */
const SEARCH_AFTER_MS = 40;

/** `early`: what was typed while this file loaded. */
export default function Find({ early, onClose }: { early: RefObject<string>; onClose: (open: () => unknown) => void }) {
  const [query, setQuery] = useState("");
  const [found, setFound] = useState<{ for: string; records: Found[]; more?: boolean; problem?: string; reading?: boolean } | null>(null);
  const [filed, setFiled] = useState<{ for: string; files: Found[]; problem?: string } | null>(null);
  const [more, setMore] = useState<typeof import("./findMore") | null>(null);
  const [broken, setBroken] = useState<string | null>(null); // why findMore did not load: nothing is searched then
  const searching = useRef<Promise<unknown>>(Promise.resolve());
  const [at, setAt] = useState(NO_QUERY);
  const [told, setTold] = useState<string | null>(null); // why the command chosen cannot run now
  const list = useRef<HTMLDivElement>(null);
  const q = query.trim();
  const { scope, text } = useMemo(() => asked(query), [query]);

  useLayoutEffect(() => (setQuery(early.current), setAt(early.current.trim() ? 0 : NO_QUERY)), [early]); // once on the page: React can hold a finished render back
  useEffect(() => {
    // The clients' names are read behind the box as it opens: typing does not wait for them, and a search made
    // meanwhile is of what is kept and asks again once they are read.
    import("./findMore").then((m) => (setMore(m), m.warm()), (e: unknown) => setBroken(`Find did not load, so nothing is searched: ${errorMessage(e)}`));
  }, []);
  useEffect(() => {
    setTold(null);
    if (!q || !more) return;
    let live = true; // a late answer is dropped
    const records = async () => {
      if (scope === "command" || scope === "file") return void (live && setFound({ for: q, records: [] }));
      try {
        // The rows of the other open tables are looked through only when no kind was asked for.
        const rows = scope === "any" ? more.records(text) : Promise.resolve({ records: [], more: false });
        const [own, others] = await Promise.all([more.clientRecords(scope, text), rows]);
        const merged = (of: typeof own) => ({ for: q, records: [...of.records, ...more.withoutSame(of.records, others.records)], more: of.more || others.more, problem: of.problem });
        if (live) setFound({ ...merged(own), reading: own.late });
        if (!own.late || !live) return;
        const read = await more.clientRecords(scope, text, true); // the names are read first, once
        if (live) setFound(merged(read));
      } catch (e) {
        if (live) setFound({ for: q, records: [], problem: errorMessage(e) });
      }
    };
    const files = async () => {
      const f = scope === "any" || scope === "file" ? await more.files(text).catch((e: unknown) => ({ files: [], problem: errorMessage(e) })) : { files: [] };
      if (live) setFiled({ for: q, ...f });
    };
    const timer = setTimeout(() => {
      // One search at a time: it waits for the last one, and what was typed over meanwhile is not searched at all.
      searching.current = searching.current.then(() => (live ? Promise.all([records(), files()]) : null));
    }, SEARCH_AFTER_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [q, scope, text, more]);
  useEffect(() => {
    list.current?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" });
  }, [at]);

  const names = q && found?.for === q ? found : null; // never those of another text: Enter would open one
  const files = names && filed?.for === q ? filed : null; // after the names, so that no row moves under the chosen one
  const commands = useMemo(() => (scope === "any" || scope === "command" ? (more?.commands(text, scope === "command") ?? []) : []), [more, scope, text]);
  const tabs = useApp((s) => s.tabs);
  const active = useApp((s) => s.activeTab);
  const editors: Found[] = tabs
    .filter((t) => scope === "any" && t.key !== active && t.kind !== "dashboard" && (!q || (t.title + " " + (t.file ?? "")).toLowerCase().includes(q.toLowerCase())))
    .map((t) => ({ name: t.title, kind: "Open tab", id: t.file === t.title ? "" : t.file ?? "", open: () => useApp.getState().activate(t.key) }));
  const rows: Found[] = [
    ...commands,
    ...(names?.records ?? []),
    ...(names || !q ? editors : []), // after the names, as the files
    ...(files?.files ?? []),
  ];
  const problem = broken ?? ([names?.problem, files?.problem].filter(Boolean).join("\n") || null);
  const status = told
    ? told
    : q && !files
      ? "Searching…"
      : names?.reading
        ? "Reading the open clients' records, once…"
        : q && names?.more
          ? "Only the first matches are shown: type more of the name to see others"
          : q && rows.length === 0
            ? nothing(scope, text, q)
            : files?.files.length === more?.MOST_FILES
              ? `Only the first ${more?.MOST_FILES} files are shown: type more of the name to see others`
              : null;
  /** Opens the row, or says why its command cannot run now and stays. */
  const choose = (row: Found) => {
    if (row.off) return setTold(`${row.name} cannot be done now: ${row.off}`);
    onClose(row.open);
  };

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.nativeEvent.isComposing) return;
    if (e.key === "Tab") return e.preventDefault(); // the box is all there is to go to
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      setAt(Math.max(0, Math.min(rows.length - 1, at + (e.key === "ArrowDown" ? 1 : -1))));
    } else if (e.key === "Enter") {
      e.preventDefault();
      const row = rows[at];
      if (row && !e.repeat) choose(row); // a held Enter is the one that opened Find
    }
  };

  const iconFor = (kind: string) => {
    switch (kind) {
      case "Open tab": return PanelTop;
      case "Studio": case "View": case "Table": case "Client": case "On this page": return Command;
      case "File": return File;
      default: return Rows3;
    }
  };
  return (
    <>
      <input
        autoFocus
        role="combobox"
        aria-label="Find"
        aria-expanded="true"
        aria-controls="find-list"
        aria-activedescendant={rows[at] ? `find-${at}` : undefined}
        placeholder={FIND_HINT}
        spellCheck={false}
        className={FIND_INPUT}
        value={query}
        onChange={(e) => (setQuery(e.target.value), setAt(e.target.value.trim() ? 0 : NO_QUERY))}
        onKeyDown={onKeyDown}
      />
      {/* A press here leaves the keyboard in the box. */}
      <div className="flex min-h-0 flex-col border-t border-line" onMouseDown={(e) => e.preventDefault()}>
        <div ref={list} id="find-list" role="listbox" aria-label="What was found" className="min-h-0 overflow-y-auto p-1.5 empty:hidden">
          {rows.map((r, i) => {
            const Icon = iconFor(r.kind);
            return (
            <div
              key={i}
              id={`find-${i}`}
              role="option"
              aria-selected={i === at}
              onMouseMove={() => setAt(i)}
              aria-disabled={r.off ? true : undefined}
              title={r.off ?? r.where}
              onClick={() => (dropSecondClick(), choose(r))}
              className={cx("flex h-10 cursor-pointer items-center gap-3 rounded-sm px-3.5 text-sm", i === at ? "bg-bg-3 text-text-0" : "text-text-1", r.off && "opacity-60")}
            >
              <Icon size={16} strokeWidth={1.65} aria-hidden="true" className={cx("shrink-0", i === at ? "text-gold" : "text-text-3")} />
              <span className="min-w-0 flex-1 truncate font-medium" title={r.name}>{r.name}</span>
              <span className={cx("max-w-[45%] shrink-0 truncate text-2xs text-text-2", !r.off && "font-mono")}>{r.id}</span>
              {r.why && <span className="shrink-0 rounded-sm border border-line px-1 text-2xs text-text-3">{r.why}</span>}
              <span className="w-24 shrink-0 truncate text-right text-xs text-text-2">{r.kind}</span>
            </div>
            );
          })}
        </div>
        {problem && <p role="alert" className="px-5 py-2.5 text-sm break-words whitespace-pre-line text-err">{problem}</p>}
        <p aria-live="polite" className="px-5 py-2.5 text-xs text-text-2 empty:hidden">{problem ? null : status}</p>
      </div>
      <div aria-hidden="true" className="flex shrink-0 items-center gap-4 border-t border-line bg-bg-1 px-4 py-2.5 text-2xs text-text-2">
        <span><kbd>↑</kbd> <kbd>↓</kbd> Navigate</span>
        <span><kbd>Enter</kbd> Open</span>
        <span className="min-w-0 truncate">item 1001 · 1:1 · mob wolf · skill heal · file .3dc · &gt; commands</span>
        <span className="ml-auto"><kbd>Esc</kbd> Close</span>
      </div>
    </>
  );
}

/** What is said when nothing answers, by what was asked for. */
function nothing(scope: Scope, text: string, typed: string): string {
  if (scope === "command") return `No command is called “${text}”. Type > alone to see them all`;
  if (scope === "file") return `No file of an open client or folder is called “${text}”`;
  if (scope !== "any") return `No ${KIND_NAME[scope].toLowerCase()} of an open client is called “${text}” or has that number. Open the client first if it is not open`;
  return `Nothing here is called “${typed}”. Records are found in every open client, and in the other tables that are open`;
}
