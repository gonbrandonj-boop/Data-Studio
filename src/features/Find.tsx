// What Find (Ctrl+K) shows: commands, the records of the open clients and of the open tables by name and number, the
// open tabs, the work under way, files, then the texts of the clients' records. A first word narrows it: `item 1001`,
// `mob wolf`, `file .3dc`, `text ring`, `> compare` (findRules.ts `asked`), and so do the chips under the box, which
// write that word; `in:`, `lang:`, `is:` and quotes narrow further (findAsk.ts). Nothing is done on a highlight: only
// Enter or a click opens the row chosen.

import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent, type RefObject, type UIEvent } from "react";
import { Command, File, ListChecks, PanelTop, Rows3, TextSearch } from "lucide-react";
import { FIND_HINT, FIND_INPUT } from "../components/FindLayer";
import { cx } from "../components/ui/primitives";
import { errorMessage } from "../lib/api";
import { dropSecondClick } from "../lib/secondClick";
import { useApp } from "../stores/app";
import { SCOPE_CHIPS, askedFor, stepTo, withClient, withScope } from "./findAsk";
import type { Found } from "./findMore";
import { SEARCH_AFTER_MS, KIND_NAME, ROWS_DRAWN, distinctKeys, drawnOf, heldAt, placeKept, tabsApart, type Scope } from "./findRules";
import { frontClient } from "./legacy/shownRoots";

/** The row chosen before anything is typed: none, so Enter opens no open tab. */
const NO_QUERY = -1;
/** What makes a row the same row when the rows change under it: what it is, its number or place, its name, and
 *  where it is from (two clients named alike differ there). */
const rowKey = (r: Found): string => [r.kind, r.id, r.name, r.where ?? ""].join("\u0001");
const TEXTS_NOT_READ = "The texts of some clients are not read yet: choose Texts to search them too";
/** How close to the end of the drawn rows a scroll asks for the next ones. */
const NEAR_END_PX = 600;

/** `early`: what was typed while this file loaded. */
export default function Find({ early, onClose }: { early: RefObject<string>; onClose: (open: () => unknown) => void }) {
  const [query, setQuery] = useState("");
  const [found, setFound] = useState<{ for: string; records: Found[]; more?: boolean; problem?: string; reading?: boolean } | null>(null);
  const [filed, setFiled] = useState<{ for: string; files: Found[]; problem?: string } | null>(null);
  const [texted, setTexted] = useState<{ for: string; texts: Found[]; more?: boolean; reading?: boolean; problem?: string } | null>(null);
  const [more, setMore] = useState<typeof import("./findMore") | null>(null);
  const [broken, setBroken] = useState<string | null>(null); // why findMore did not load: nothing is searched then
  const searching = useRef<Promise<unknown>>(Promise.resolve());
  const [placed, setAt] = useState(NO_QUERY);
  // The row chosen, by what it is: rows that arrive late above it do not put another row under Enter.
  const chosen = useRef<{ for: string; key: string } | null>(null);
  const [told, setTold] = useState<string | null>(null); // why the command chosen cannot run now
  const list = useRef<HTMLDivElement>(null);
  const [asked, setAsked] = useState(ROWS_DRAWN); // how many rows scrolling has asked for
  const q = query.trim();
  const ask = useMemo(() => askedFor(query), [query]);
  const { scope, text } = ask;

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
    const only = more.clientsOf(ask); // the clients `in:` names; undefined: every one
    const how = { exact: ask.exact, clients: only };
    const records = async () => {
      if (scope === "command" || scope === "file" || scope === "text" || scope === "task") return void (live && setFound({ for: q, records: [] }));
      try {
        // The rows of the other open tables are looked through only when no kind, no client and no exact name was asked for.
        const rows = scope === "any" && !ask.exact && !only ? more.records(text) : Promise.resolve<{ records: Found[]; more: boolean; problem?: string }>({ records: [], more: false });
        const [own, others] = await Promise.all([more.clientRecords(scope, text, false, undefined, how), rows]);
        const merged = (of: typeof own) => ({ for: q, records: [...of.records, ...more.withoutSame(of.records, others.records)], more: of.more || others.more, problem: of.problem ?? others.problem });
        if (live) setFound({ ...merged(own), reading: own.late });
        if (!own.late || !live) return;
        const read = await more.clientRecords(scope, text, true, undefined, how); // the names are read first, once
        if (live) setFound(merged(read));
      } catch (e) {
        if (live) setFound({ for: q, records: [], problem: errorMessage(e) });
      }
    };
    const files = async () => {
      const wanted = (scope === "any" && !ask.exact) || scope === "file";
      const f = wanted ? await more.files(text, only, ask.fresh).catch((e: unknown) => ({ files: [], problem: errorMessage(e) })) : { files: [] };
      if (live) setFiled({ for: q, ...f });
    };
    const texts = async () => {
      const none = { texts: [], more: false, reading: false };
      const failed = (e: unknown) => ({ ...none, problem: errorMessage(e) });
      if (scope !== "text" && (scope !== "any" || ask.exact || ask.fresh)) return void (live && setTexted({ for: q, ...none }));
      const kept = await more.texts(text, ask.language, false, only).catch(failed);
      if (live) setTexted({ for: q, ...kept });
      // Asked for by name, the texts not read yet are read first (a job, once). Among everything, only the clients
      // whose texts are read already are searched: a search of names never starts a reading of every table.
      if (!kept.reading || scope !== "text" || !live) return;
      const read = await more.texts(text, ask.language, true, only).catch(failed);
      if (live) setTexted({ for: q, ...read, reading: false });
    };
    const timer = setTimeout(() => {
      // One search at a time: it waits for the last one, and what was typed over meanwhile is not searched at all.
      searching.current = searching.current.then(() => (live ? Promise.all([records(), files()]) : null));
      void texts(); // beside the others: a reading of a client's tables holds no name back
    }, SEARCH_AFTER_MS);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, [q, ask, scope, text, more]);
  useEffect(() => setAsked(ROWS_DRAWN), [q]); // another search starts at its top

  const names = q && found?.for === q ? found : null; // never those of another text: Enter would open one
  const files = names && filed?.for === q ? filed : null; // after the names, so that no row moves under the chosen one
  const texts = files && texted?.for === q ? texted : null; // last, for the same reason
  const narrowed = ask.exact || ask.fresh !== null; // a name as written, or how it stands: of records only
  const commands = useMemo(() => (!narrowed && (scope === "any" || scope === "command") ? (more?.commands(text, scope === "command") ?? []) : []), [more, scope, text, narrowed]);
  const jobs = useApp((s) => s.jobs);
  const tasks = useMemo(() => (more && !narrowed && (scope === "task" || (scope === "any" && text.length >= 2)) ? more.tasks(text) : []), [more, scope, text, narrowed, jobs]); // eslint-disable-line react-hooks/exhaustive-deps -- `jobs`: asked again as the work goes on
  const clients = useMemo(() => more?.clientNames() ?? [], [more, names]); // eslint-disable-line react-hooks/exhaustive-deps -- as they are at each search
  const only = useMemo(() => more?.clientsOf(ask), [more, ask]);
  // How a row stands is asked of records and files alike; one whose standing is not known answers to none of them.
  const stands = (rows: Found[]) => (ask.fresh ? rows.filter((r) => !r.notKnown && (r.fresh ?? "saved") === ask.fresh) : rows);
  const notKnown = ask.fresh ? (files?.files ?? []).filter((r) => r.notKnown).length : 0;
  const tabs = useApp((s) => s.tabs);
  const active = useApp((s) => s.activeTab);
  const front = useApp(frontClient);
  const open = tabsApart(tabs.filter((t) => scope === "any" && !narrowed && t.key !== active && t.kind !== "dashboard" && (!q || (t.title + " " + (t.file ?? "")).toLowerCase().includes(text.toLowerCase()))), front);
  const asRow = (t: (typeof tabs)[number]): Found => ({ name: t.title, kind: "Open tab", id: t.file === t.title ? "" : t.file ?? "", open: () => useApp.getState().activate(t.key) });
  const editors = open.own.map(asRow);
  const rows: Found[] = [
    ...commands,
    ...stands(names?.records ?? []),
    ...(names || !q ? editors : []), // after the names, as the files
    ...(names ? tasks : []),
    ...stands(files?.files ?? []),
    ...(names || !q ? open.others.map(asRow) : []), // another client's open tab: after this client's files of that name
    ...(texts?.texts ?? []),
  ];
  const keys = distinctKeys(rows.map(rowKey));
  const at = heldAt(keys, chosen.current?.for === q ? chosen.current.key : null, placed);
  // What is under Enter now is what stays there.
  useEffect(() => {
    chosen.current = keys[at] === undefined ? null : { for: q, key: keys[at] };
    const keep = placeKept(keys.length, at, placed);
    if (keep !== placed) setAt(keep);
  });
  useEffect(() => {
    list.current?.querySelector("[aria-selected=true]")?.scrollIntoView({ block: "nearest" });
  }, [at]);
  /** The user's own move: the row at `to` is the chosen one from now on. */
  const moveTo = (to: number) => {
    chosen.current = keys[to] === undefined ? null : { for: q, key: keys[to] };
    setAt(to);
  };
  const drawn = drawnOf(rows.length, asked, at);
  /** Near the end of what is drawn, the next rows are. */
  const onScroll = (e: UIEvent<HTMLDivElement>) => {
    const el = e.currentTarget;
    if (drawn < rows.length && el.scrollTop + el.clientHeight >= el.scrollHeight - NEAR_END_PX) setAsked(drawn + ROWS_DRAWN);
  };
  const problem = broken ?? ([names?.problem, files?.problem, texts?.problem].filter(Boolean).join("\n") || null);
  const unknown = ask.unknown.length ? `${ask.unknown.map((u) => `“${u}”`).join(", ")} says nothing here. What narrows a search: in:a client, lang:GER, is:unsaved, is:listed, is:saved, kind:item, id:1001, and quotes for a whole name` : null;
  const noClient = q && only?.length === 0 ? `No open client is called “${ask.clients.join("”, “")}”: nothing was searched` : null;
  const status = told
    ? told
    : unknown || noClient
      ? [unknown, noClient].filter(Boolean).join("\n")
      : q && !files
      ? "Searching…"
      : names?.reading
        ? "Reading the open clients' records, once…"
        : scope === "text" && (!texts || texts.reading)
          ? text.length < (more?.TEXT_FROM ?? 3)
            ? "Type three letters or more to search the texts"
            : "Reading the clients' tables for their texts, once. Cancel is in Jobs…"
          : texts?.more
            ? "Only the first texts are shown: type more to see others"
        : q && names?.more
          ? "Only the first matches are shown: type more of the name to see others"
          : notKnown > 0
            ? `${notKnown.toLocaleString("en-US")} file${notKnown === 1 ? " is" : "s are"} left out: whether ${notKnown === 1 ? "it is" : "they are"} saved is not known, because the client's change list could not be read whole`
          : q && rows.length === 0
            ? [nothing(scope, text, q), texts?.reading ? TEXTS_NOT_READ : scope === "any" && !narrowed && text.length < (more?.TEXT_FROM ?? 3) ? "Texts are searched from three letters on" : null].filter(Boolean).join("\n")
            : files?.files.length === more?.MOST_FILES
              ? `Only the first ${more?.MOST_FILES} files are shown: type more of the name to see others`
              : texts?.reading && rows.length > 0
                ? TEXTS_NOT_READ
                : null;
  /** Opens the row, or says why its command cannot run now and stays. */
  const choose = (row: Found) => {
    if (row.off) return setTold(`${row.name} cannot be done now: ${row.off}`);
    onClose(row.open);
  };
  /** What else a record offers: what uses it, or the same record in the other open clients. */
  const also = (row: Found, what: "uses" | "compare") => {
    const run = row[what];
    if (run) return onClose(run);
    setTold(what === "uses" || !row.uses ? "Only a record or a file of an open client says what uses it: choose an item, a monster, a quest, a file or another record" : "This record is compared when a second client is open");
  };
  const retype = (to: string) => ((chosen.current = null), setQuery(to), setAt(to.trim() ? 0 : NO_QUERY));

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.nativeEvent.isComposing) return;
    if (e.key === "Tab") {
      // The box is all there is to go to: Tab goes through what is looked for instead, as the chips do.
      e.preventDefault();
      const now = SCOPE_CHIPS.findIndex(([s]) => s === scope);
      const next = SCOPE_CHIPS[(now + (e.shiftKey ? -1 : 1) + SCOPE_CHIPS.length) % SCOPE_CHIPS.length]!;
      return retype(withScope(query, next[0]));
    }
    const ends = (e.key === "Home" || e.key === "End") && e.ctrlKey; // alone they move in the box
    if (e.key === "ArrowDown" || e.key === "ArrowUp" || e.key === "PageDown" || e.key === "PageUp" || ends) {
      e.preventDefault();
      moveTo(stepTo(at, rows.length, e.key as Parameters<typeof stepTo>[2]));
    } else if (e.key === "Enter") {
      e.preventDefault();
      const row = rows[at];
      if (!row || e.repeat) return; // a held Enter is the one that opened Find
      if (e.altKey) also(row, "uses");
      else if (e.ctrlKey) also(row, "compare");
      else choose(row);
    }
  };

  const iconFor = (kind: string) => {
    switch (kind) {
      case "Open tab": return PanelTop;
      case "Studio": case "View": case "Table": case "Client": case "On this page": return Command;
      case "File": return File;
      case "Text": return TextSearch;
      case "Task": return ListChecks;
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
        onChange={(e) => retype(e.target.value)}
        onKeyDown={onKeyDown}
      />
      {/* A press here leaves the keyboard in the box. */}
      <div className="flex min-h-0 flex-col border-t border-line" onMouseDown={(e) => e.preventDefault()}>
        <div role="toolbar" aria-label="What to look for" className="flex shrink-0 flex-wrap gap-1 px-3 pt-2 pb-1">
          {SCOPE_CHIPS.map(([s, says]) => (
            <button key={s} type="button" tabIndex={-1} aria-pressed={s === scope} onClick={() => retype(withScope(query, s))} className={cx(CHIP, s === scope ? CHIP_ON : CHIP_OFF)}>
              {says}
            </button>
          ))}
        </div>
        {clients.length > 1 && (
          <div role="toolbar" aria-label="Which client" className="flex shrink-0 gap-1 overflow-x-auto px-3 pb-1.5">
            <button type="button" tabIndex={-1} aria-pressed={!only} onClick={() => retype(withClient(query, null))} className={cx(CHIP, !only ? CHIP_ON : CHIP_OFF)}>
              All clients
            </button>
            {clients.map((c) => {
              const on = only?.length === 1 && only[0] === c.id;
              return (
                <button key={c.id} type="button" tabIndex={-1} aria-pressed={on} title={c.name} onClick={() => retype(withClient(query, on ? null : c.name))} className={cx(CHIP, "max-w-56 shrink-0 truncate", on ? CHIP_ON : CHIP_OFF)}>
                  {c.name}
                </button>
              );
            })}
          </div>
        )}
        <div ref={list} id="find-list" role="listbox" aria-label="What was found" onScroll={onScroll} className="min-h-0 overflow-y-auto border-t border-line p-1.5 empty:hidden">
          {rows.slice(0, drawn).map((r, i) => {
            const Icon = iconFor(r.kind);
            return (
            <div
              key={i}
              id={`find-${i}`}
              role="option"
              aria-selected={i === at}
              onMouseMove={() => i !== at && moveTo(i)}
              aria-disabled={r.off ? true : undefined}
              title={r.off ?? r.where}
              onClick={() => (dropSecondClick(), choose(r))}
              className={cx("flex h-10 cursor-pointer items-center gap-3 rounded-sm px-3.5 text-sm", i === at ? "bg-bg-3 text-text-0" : "text-text-1", r.off && "opacity-60")}
            >
              <Icon size={16} strokeWidth={1.65} aria-hidden="true" className={cx("shrink-0", i === at ? "text-gold" : "text-text-3")} />
              <span className="min-w-0 flex-1 truncate font-medium" title={r.name}>{r.name}</span>
              <span className={cx("max-w-[45%] shrink-0 truncate text-2xs text-text-2", !r.off && "font-mono")}>{r.id}</span>
              {r.fresh && <span title={r.fresh === "unsaved" ? "From a table that is open with edits not saved yet" : "From the change list's copy: not in the client yet"} className="shrink-0 rounded-sm border border-warn px-1 text-2xs text-warn">{r.fresh === "unsaved" ? "unsaved" : "change list"}</span>}
              {r.notKnown && <span title="Its client's change list could not be read whole, so whether this file is as saved is not known" className="shrink-0 rounded-sm border border-line px-1 text-2xs text-text-2">state not known</span>}
              {r.why && <span className="shrink-0 rounded-sm border border-line px-1 text-2xs text-text-3">{r.why}</span>}
              <span className="w-24 shrink-0 truncate text-right text-xs text-text-2">{r.kind}</span>
            </div>
            );
          })}
          {drawn < rows.length && <p role="presentation" className="px-3.5 py-2 text-2xs text-text-3">{(rows.length - drawn).toLocaleString("en-US")} more below: scroll, or keep going down</p>}
        </div>
        {problem && <p role="alert" className="px-5 py-2.5 text-sm break-words whitespace-pre-line text-err">{problem}</p>}
        <p aria-live="polite" className="px-5 py-2.5 text-xs whitespace-pre-line text-text-2 empty:hidden">{problem ? null : status}</p>
      </div>
      <div aria-hidden="true" className="flex shrink-0 items-center gap-4 border-t border-line bg-bg-1 px-4 py-2.5 text-2xs text-text-2">
        <span><kbd>↑</kbd> <kbd>↓</kbd> Navigate</span>
        <span><kbd>Tab</kbd> What</span>
        <span><kbd>Enter</kbd> Open</span>
        <span><kbd>Alt</kbd> <kbd>Enter</kbd> What uses it</span>
        <span><kbd>Ctrl</kbd> <kbd>Enter</kbd> Other clients</span>
        <span className="min-w-0 truncate">item 1001 · mob wolf · text ring · in:ep5 · is:unsaved · &quot;whole name&quot;</span>
        <span className="ml-auto"><kbd>Esc</kbd> Close</span>
      </div>
    </>
  );
}

const CHIP = "h-6 rounded-sm border px-2 text-2xs";
const CHIP_ON = "border-gold bg-bg-3 text-text-0";
const CHIP_OFF = "border-line text-text-2 hover:border-line-strong hover:text-text-0";

/** What is said when nothing answers, by what was asked for. */
function nothing(scope: Scope, text: string, typed: string): string {
  if (scope === "command") return `No command is called “${text}”. Type > alone to see them all`;
  if (scope === "file") return `No file of an open client or folder is called “${text}”`;
  if (scope === "text") return `No text of an open client holds “${text}”. Names, descriptions, greetings and quest texts were searched, in every language a table has a file for`;
  if (scope === "task") return `No work under way or done since the studio started is called “${text}”`;
  if (scope !== "any") return `No ${KIND_NAME[scope].toLowerCase()} of an open client is called “${text}” or has that number. Open the client first if it is not open`;
  return `Nothing here is called “${typed}”. Records are found in every open client, and in the other tables that are open`;
}
