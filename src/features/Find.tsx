// What Find (Ctrl+K) shows: commands, the records of the open tables by name and number, the open tabs, then files.

import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type RefObject } from "react";
import { Command, File, PanelTop } from "lucide-react";
import { FIND_HINT, FIND_INPUT } from "../components/FindLayer";
import { cx } from "../components/ui/primitives";
import { errorMessage } from "../lib/api";
import { dropSecondClick } from "../lib/secondClick";
import { useApp } from "../stores/app";
import type { Found } from "./findMore";

/** The row chosen before anything is typed: none, so Enter opens no open tab. */
const NO_QUERY = -1;

/** `early`: what was typed while this file loaded. */
export default function Find({ early, onClose }: { early: RefObject<string>; onClose: (open: () => unknown) => void }) {
  const [query, setQuery] = useState("");
  const [found, setFound] = useState<{ for: string; records: Found[]; more?: boolean; problem?: string } | null>(null);
  const [filed, setFiled] = useState<{ for: string; files: Found[]; problem?: string } | null>(null);
  const [more, setMore] = useState<typeof import("./findMore") | null>(null);
  const [broken, setBroken] = useState<string | null>(null); // why findMore did not load: nothing is searched then
  const searching = useRef<Promise<unknown>>(Promise.resolve());
  const [at, setAt] = useState(NO_QUERY);
  const list = useRef<HTMLDivElement>(null);
  const q = query.trim();

  useLayoutEffect(() => (setQuery(early.current), setAt(early.current.trim() ? 0 : NO_QUERY)), [early]); // once on the page: React can hold a finished render back
  useEffect(() => {
    import("./findMore").then((m) => setMore(m), (e: unknown) => setBroken(`Find did not load, so nothing is searched: ${errorMessage(e)}`));
  }, []);
  useEffect(() => {
    if (!q || !more) return;
    let live = true; // a late answer is dropped
    const timer = setTimeout(() => {
      // One search at a time: it waits for the last one, and what was typed over meanwhile is not searched at all.
      searching.current = searching.current.then(() =>
        live
          ? Promise.all([
              more.records(q).then(
                (n) => live && setFound({ for: q, ...n }),
                (e: unknown) => live && setFound({ for: q, records: [], problem: errorMessage(e) }),
              ),
              more.files(q).then(
                (f) => live && setFiled({ for: q, ...f }),
                (e: unknown) => live && setFiled({ for: q, files: [], problem: errorMessage(e) }),
              ),
            ])
          : null,
      );
    }, 150);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [q, more]);
  useEffect(() => {
    list.current?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" });
  }, [at]);

  const names = q && found?.for === q ? found : null; // never those of another text: Enter would open one
  const files = names && filed?.for === q ? filed : null; // after the names, so that no row moves under the chosen one
  const commands = useMemo(() => more?.commands(q) ?? [], [more, q]);
  const tabs = useApp((s) => s.tabs);
  const active = useApp((s) => s.activeTab);
  const editors: Found[] = tabs
    .filter((t) => t.key !== active && t.kind !== "dashboard" && (!q || (t.title + " " + (t.file ?? "")).toLowerCase().includes(q.toLowerCase())))
    .map((t) => ({ name: t.title, kind: "Open tab", id: t.file === t.title ? "" : t.file ?? "", open: () => useApp.getState().activate(t.key) }));
  const rows: Found[] = [
    ...commands,
    ...(names?.records ?? []),
    ...(names || !q ? editors : []), // after the names, as the files
    ...(files?.files ?? []),
  ];
  const problem = broken ?? ([names?.problem, files?.problem].filter(Boolean).join("\n") || null);
  const status =
    q && !files
      ? "Searching…"
      : q && names?.more
        ? "Only the first matches are shown: type more of the name to see others"
        : q && rows.length === 0
          ? `Nothing here is called “${q}”. Names are found in tables that are open`
          : files?.files.length === more?.MOST_FILES
            ? `Only the first ${more?.MOST_FILES} files are shown: type more of the name to see others`
            : null;

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.nativeEvent.isComposing) return;
    if (e.key === "Tab") return e.preventDefault(); // the box is all there is to go to
    if (e.key === "ArrowDown" || e.key === "ArrowUp") {
      e.preventDefault();
      setAt(Math.max(0, Math.min(rows.length - 1, at + (e.key === "ArrowDown" ? 1 : -1))));
    } else if (e.key === "Enter") {
      e.preventDefault();
      const row = rows[at];
      if (row && !e.repeat) onClose(row.open); // a held Enter is the one that opened Find
    }
  };

  const iconFor = (kind: string) => {
    switch (kind) {
      case "Open tab": return PanelTop;
      case "Command": return Command;
      default: return File;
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
              onClick={() => (dropSecondClick(), onClose(r.open))}
              className={cx("flex h-10 cursor-pointer items-center gap-3 rounded-sm px-3.5 text-sm", i === at ? "bg-bg-3 text-text-0" : "text-text-1")}
            >
              <Icon size={16} strokeWidth={1.65} aria-hidden="true" className={cx("shrink-0", i === at ? "text-gold" : "text-text-3")} />
              <span className="min-w-0 flex-1 truncate font-medium" title={r.name}>{r.name}</span>
              <span className="max-w-[45%] shrink-0 truncate font-mono text-2xs text-text-2">{r.id}</span>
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
        <span className="ml-auto"><kbd>Esc</kbd> Close</span>
      </div>
    </>
  );
}
