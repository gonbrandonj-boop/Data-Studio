// An old client's tables page: Quick edit's most edited tables for its episode (Ctrl+E holds them too), then its tables by set. In Episode 8, BinarySData's tables are the game's and the older .SData files are also shipped; quests
// whose texts do not fit them are named damaged and open read only. A table opens in the language chosen here, kept between
// runs. An Episode 8 table with text files also has its languages compared (Translations.tsx). Part of LegacyHome's chunk.
import { lazy, Suspense, useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ChevronRight, Languages, RefreshCw, Save, Search, Table2, TextCursorInput, X } from "lucide-react";
import { api, errorMessage } from "../../lib/api";
import { LANGUAGE_KEY, LANGUAGES, SETS, entryFor, matchTables, missingLanguages, quickLabels, quickTables, savedLanguage, setTitle, shortPath, type ClientTable, type ClientTables } from "../../lib/legacy/quick";
import { useApp } from "../../stores/app";
import { Badge, Button, cx, EmptyState, IconButton, TextInput } from "../../components/ui/primitives";
import { Banner } from "../../components/ui/Banner";
import { useTextsAsk } from "./textsAsk";

const Translations = lazy(() => import("./Translations"));
const TextSheet = lazy(() => import("./TextSheet"));

const MESSAGES_LABEL = "System messages";
/** The client's message file as the sheet takes a table: by its entry. */
const messagesOf = (entry: number): ClientTable => ({ path: "sysmsg-uni.txt", entry, set: "game", texts: [], damaged: null });
const SpkCopy = lazy(() => import("./SpkCopy"));

function stored(): string | null {
  try {
    return localStorage.getItem(LANGUAGE_KEY);
  } catch {
    return null;
  }
}

/** The language tables open in, as chosen here last. */
export const storedLanguage = (): string => savedLanguage(stored());

/** Opens `table` in `language`: what clicking it here does, and Quick edit too. */
export const openClientTable = (archiveId: number, table: ClientTable, language: string) => useApp.getState().openTable(archiveId, entryFor(table, language));

/** A table the mouse rests on, or the keys reach, shows its file in the inspector; one only passed over is not read. */
const REST_MS = 250;
let resting = 0;
function inspect(archiveId: number, entry: number) {
  clearTimeout(resting);
  const timer = (resting = window.setTimeout(() => {
    const here = () => timer === resting && useApp.getState().tabs.some((t) => t.key === useApp.getState().activeTab && t.archiveId === archiveId && t.kind === "archive");
    // A file that cannot be read says so when its table is opened.
    api.archiveEntryDetail(archiveId, entry).then((detail) => here() && useApp.getState().setInspector({ archiveId, detail }), () => undefined);
  }, REST_MS));
}
const passed = () => clearTimeout(resting);

function Row({ table, label, language, archiveId, onTranslations, onTexts }: { table: ClientTable; label?: string; language: string; archiveId: number; onTranslations: (table: ClientTable, label?: string) => void; onTexts: (table: ClientTable, label?: string) => void }) {
  const missing = missingLanguages(table);
  const open = () => void openClientTable(archiveId, table, language);
  return (
    <li className="flex min-w-0 items-stretch border-b border-line">
      <button type="button" onClick={open} onMouseEnter={() => inspect(archiveId, table.entry)} onMouseLeave={passed} onFocus={() => inspect(archiveId, table.entry)} title={`Open ${shortPath(table.path)}`} className="group/row flex h-7 min-w-0 flex-1 items-center gap-2.5 pr-2 pl-4 text-left text-xs text-text-0 outline-offset-[-2px] hover:bg-bg-2 focus-visible:bg-bg-2">
        <Table2 aria-hidden size={14} className="shrink-0 text-text-3 group-hover/row:text-gold" />
        {/* One line a table: its name as the game's editors call it, then its file, which is what the name is of. */}
        <span className="flex min-w-0 flex-1 items-baseline gap-2.5">
          {/* The name keeps one width down the list, so every file starts at the same place. */}
          {label && <span className="w-[200px] shrink-0 truncate text-sm font-medium text-text-0">{label}</span>}
          <span className={cx("min-w-0 truncate font-mono", label ? "text-2xs text-text-2" : "text-xs")}>{shortPath(table.path)}</span>
        </span>
        {table.texts.length > 0 && <span className="text-2xs text-text-2 tabular" title={table.texts.map((t) => t.language || "no language").join(", ")}>{table.texts.length === 1 ? "1 language" : `${table.texts.length} languages`}</span>}
        {missing.length > 0 && missing.length < 6 && <Badge tone="warn" title={`No text file in ${missing.join(", ")}. Opens in English or the first available language.`}>{`${missing.length} missing`}</Badge>}
        {table.damaged && <Badge tone="err" title={table.damaged}>Damaged, read only</Badge>}
      </button>
      {!table.damaged && <IconButton icon={TextCursorInput} className="my-auto mr-1 h-6! w-6! shrink-0" label={`Texts of ${label ?? shortPath(table.path)}: every name and description${table.texts.length > 1 ? ", its languages side by side" : ""}, to translate or correct`} onClick={() => onTexts(table, label)} />}
      {table.texts.length > 0 && <IconButton icon={Languages} className="my-auto mr-1 h-6! w-6! shrink-0" label={`Translations of ${label ?? shortPath(table.path)}: what each language lacks`} onClick={() => onTranslations(table, label)} />}
    </li>
  );
}

// A group's head: one line, the list's own height, kept in sight while its rows pass under it.
// A group's head is a list's head (Direction D v31): one step lighter than the rows under it, 31 high.
const GROUP = "sticky top-0 z-[1] flex h-[31px] items-center border-b border-line bg-[var(--grid-head)] px-4 text-2xs font-semibold text-text-1";

export default function ClientTablesPage({ archiveId }: { archiveId: number }) {
  const [list, setList] = useState<ClientTables | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [language, setLanguage] = useState(storedLanguage);
  const [query, setQuery] = useState("");
  const [translating, setTranslating] = useState<{ table: ClientTable; label?: string } | null>(null);
  const translations = (table: ClientTable, label?: string) => setTranslating({ table, label });
  const [texts, setTexts] = useState<{ table: ClientTable; label?: string } | null>(null);
  const editTexts = (table: ClientTable, label?: string) => setTexts({ table, label });
  // A data.spk is never written: its tables open to read, and a change goes into a copy of it.
  const archive = useApp((s) => s.archives[archiveId]);
  const spk = !!archive && /\.spk$/i.test(archive.path);
  const [copying, setCopying] = useState(false);

  const load = useCallback(() => {
    let live = true;
    setError(null);
    invoke<ClientTables>("legacy_client_tables", { id: archiveId }).then(
      (l) => live && setList(l),
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
  }, [archiveId]);
  useEffect(load, [load]);
  // Texts asked for from outside the page (the Records list's "Languages"): opened as the button on the table's line opens them.
  const textsAsked = useTextsAsk((s) => (s.asked?.id === archiveId ? s.asked.label : null));
  useEffect(() => {
    if (textsAsked === null || !list) return;
    useTextsAsk.setState({ asked: null });
    const table = quickTables(list).find((t) => t.label === textsAsked)?.table;
    if (table && !table.damaged) setTexts({ table, label: textsAsked });
    else useApp.getState().toast("info", table ? `${textsAsked} is damaged and read only: its texts are not edited` : `This client has no ${textsAsked} table`);
  }, [textsAsked, list]);
  useEffect(() => () => (passed(), void (resting = 0)), []); // no answer after the page is left

  const choose = (code: string) => {
    setLanguage(code);
    try {
      localStorage.setItem(LANGUAGE_KEY, code);
    } catch {
      // Kept for this run only.
    }
  };

  if (error) return <Banner tone="err" title="The client's tables could not be read">{error}</Banner>;
  if (!list) return <p className="text-xs text-text-2">Reading the client's tables…</p>;
  if (!list.tables.length)
    return (
      <EmptyState icon={Table2} title="No tables">
        This client holds no .SData file and no character or model list.
      </EmptyState>
    );
  const labels = quickLabels(list);
  const needle = query.trim();
  const matches = matchTables(list, query, labels);
  const damaged = list.tables.filter((t) => t.damaged);
  const quick = new Set(quickTables(list).map((q) => q.table.entry));
  return (
    <div className="flex min-h-full flex-col">
      {spk && (
        <div className="flex flex-wrap items-center gap-3 border-b border-line bg-bg-1 px-4 py-2">
          <p className="min-w-0 flex-1 text-xs text-text-1">
            A data.spk is read only here. To change it: extract its files (Client folder), open that folder and change them there, then save a changed copy of this data.spk.
          </p>
          <Button icon={Save} onClick={() => setCopying(true)}>Save a changed copy…</Button>
        </div>
      )}
      {copying && archive && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading Save a changed copy" />}>
          <SpkCopy archive={archive} onClose={() => setCopying(false)} />
        </Suspense>
      )}
      <div className="flex min-h-10 shrink-0 flex-wrap items-center gap-x-3 gap-y-1 border-b border-line px-4 py-1.5">
        <div className="relative flex w-[280px] max-w-full items-center">
          <Search aria-hidden size={14} className="pointer-events-none absolute left-2 text-text-2" />
          <TextInput aria-label="Filter tables" placeholder="Filter by name or path" value={query} onChange={(e) => setQuery(e.target.value)}
            className="w-full pr-7 pl-7" onKeyDown={(e) => {
              if (e.nativeEvent.isComposing) return;
              if (e.key === "Escape" && query) { e.preventDefault(); setQuery(""); }
              if (e.key === "Enter" && needle && matches.length === 1) {
                e.preventDefault();
                void openClientTable(archiveId, matches[0]!, language);
              }
            }}
          />
          {query && <button type="button" aria-label="Clear table filter" className="absolute right-0 flex size-7 items-center justify-center rounded-sm text-text-2 hover:text-text-0" onClick={() => setQuery("")}><X size={14} /></button>}
        </div>
        <span role="status" className="text-xs text-text-2 tabular">{needle && `${matches.length} of `}{list.tables.length} {list.tables.length === 1 ? "table" : "tables"}</span>
        {list.ep8 && (
          <label className="flex items-center gap-2 text-xs text-text-1">
            Texts in
            <select className="h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0 focus:border-gold/70 focus:outline-none" value={language} onChange={(e) => choose(e.target.value)}>
              {LANGUAGES.map((l) => (
                <option key={l.code} value={l.code}>
                  {l.name}
                </option>
              ))}
            </select>
          </label>
        )}
        <span className="flex-1" />
        <Button
          tone="ghost"
          icon={RefreshCw}
          onClick={() => {
            setList(null);
            load();
          }}
        >
          Read again
        </Button>
      </div>
      {list.ep8 && (
        <p className="border-b border-line px-4 py-1.5 text-xs text-text-2">
          A table and its selected language save together as one change. Adding or deleting a row affects every language.
          New rows use the selected text. Undo reverses the whole change.
        </p>
      )}
      {damaged.length > 0 && (
        <div className="flex flex-col gap-2 border-b border-line p-4">
          {damaged.map((t) => (
            <Banner key={t.entry} tone="warn" title={`${shortPath(t.path)} is damaged and opens read only`}>
              {t.damaged}
            </Banner>
          ))}
        </div>
      )}
      {!matches.length && <p className="px-4 py-2 text-sm text-text-2">No matching tables</p>}
      {!needle && list.messages != null && (
        <section>
          <h3 className={GROUP}>The game's messages</h3>
          <ul>
            <li className="flex min-w-0 items-stretch border-b border-line">
              <button type="button" onClick={() => editTexts(messagesOf(list.messages!), MESSAGES_LABEL)} title="Every message the game shows, by its number, to translate or correct" className="group/row flex h-7 min-w-0 flex-1 items-center gap-2.5 pr-2 pl-4 text-left text-xs text-text-0 outline-offset-[-2px] hover:bg-bg-2">
                <TextCursorInput aria-hidden size={14} className="shrink-0 text-text-3 group-hover/row:text-gold" />
                <span className="flex min-w-0 flex-1 items-baseline gap-2.5">
                  <span className="w-[200px] shrink-0 truncate text-sm font-medium text-text-0">{MESSAGES_LABEL}</span>
                  <span className="min-w-0 truncate font-mono text-2xs text-text-2">sysmsg-uni.txt</span>
                </span>
              </button>
            </li>
          </ul>
        </section>
      )}
      {!needle && quickTables(list).length > 0 && (
        <section>
          <h3 className={GROUP}>Quick edit</h3>
          <ul>
            {quickTables(list).map(({ label, table }) => (
              <Row key={table.entry} table={table} label={label} language={language} archiveId={archiveId} onTranslations={translations} onTexts={editTexts} />
            ))}
          </ul>
        </section>
      )}
      {SETS.map((set) => {
        // A table that Quick edit already lists by its name is not listed a second time under its file's.
        const tables = matches.filter((t) => t.set === set && (needle || !quick.has(t.entry)));
        if (!tables.length) return null;
        const rows = (
          <ul>
            {tables.map((t) => (
              <Row key={t.entry} table={t} label={needle ? labels.get(t.entry) : undefined} language={language} archiveId={archiveId} onTranslations={translations} onTexts={editTexts} />
            ))}
          </ul>
        );
        return !needle && (set === "other" || set === "cloak") ? (
          <details key={set} className="group/set">
            <summary className={cx(GROUP, "cursor-pointer gap-1 hover:text-text-0")}><ChevronRight aria-hidden size={12} className="-ml-1 shrink-0 group-open/set:rotate-90" />{setTitle(set, list.ep8)} <span className="ml-1.5 font-mono font-normal text-text-3">{tables.length}</span></summary>
            {rows}
          </details>
        ) : (
          <section key={set}>
            <h3 className={GROUP}>{set === "game" && !needle && quick.size > 0 ? "Other tables" : setTitle(set, list.ep8)} <span className="ml-1.5 font-mono font-normal text-text-3">{tables.length}</span></h3>
            {rows}
          </section>
        );
      })}
      {texts && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading the texts" />}>
          <TextSheet key={`${archiveId}:${texts.table.entry}`} archiveId={archiveId} table={texts.table} label={texts.label} language={language} onClose={() => setTexts(null)} />
        </Suspense>
      )}
      {translating && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading Translations" />}>
          <Translations
            archiveId={archiveId} table={translating.table} label={translating.label} language={language}
            onOpen={(code) => (setTranslating(null), void openClientTable(archiveId, translating.table, code))}
            onEdit={() => (setTexts(translating), setTranslating(null))}
            onClose={() => setTranslating(null)}
          />
        </Suspense>
      )}
    </div>
  );
}
