// An old client's tables page: Quick edit's most edited tables for its episode (Ctrl+E holds them too), then its tables by set. In Episode 8, BinarySData's tables are the game's and the older .SData files are also shipped; quests
// whose texts do not fit them are named damaged and open read only. A table opens in the language chosen here, kept between
// runs. An Episode 8 table with text files also has its languages compared (Translations.tsx). Part of LegacyHome's chunk.
import { lazy, Suspense, useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ChevronRight, Languages, RefreshCw, Save, Search, Table2, X } from "lucide-react";
import { api, errorMessage } from "../../lib/api";
import { LANGUAGE_KEY, LANGUAGES, SETS, entryFor, matchTables, missingLanguages, quickLabels, quickTables, savedLanguage, setTitle, shortPath, type ClientTable, type ClientTables } from "../../lib/legacy/quick";
import { useApp } from "../../stores/app";
import { Badge, Button, EmptyState, IconButton, TextInput } from "../../components/ui/primitives";
import { Banner } from "../../components/ui/Banner";

const Translations = lazy(() => import("./Translations"));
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

function Row({ table, label, language, archiveId, onTranslations }: { table: ClientTable; label?: string; language: string; archiveId: number; onTranslations: (table: ClientTable, label?: string) => void }) {
  const missing = missingLanguages(table);
  const open = () => void openClientTable(archiveId, table, language);
  return (
    <li className="flex min-w-0 items-stretch">
      <button type="button" onClick={open} onMouseEnter={() => inspect(archiveId, table.entry)} onMouseLeave={passed} onFocus={() => inspect(archiveId, table.entry)} title={`Open ${shortPath(table.path)}`} className="group/row flex min-w-0 flex-1 flex-wrap items-center gap-x-3 gap-y-1 px-3 py-2 text-left text-xs text-text-0 outline-offset-[-2px] hover:bg-bg-3/70 hover:text-gold">
        <Table2 aria-hidden size={15} className="shrink-0 text-text-3 group-hover/row:text-gold" />
        <span className="min-w-36 flex-1">
          {label && <span className="block truncate text-sm font-medium">{label}</span>}
          <span className="block truncate font-mono text-2xs text-text-2">{shortPath(table.path)}</span>
        </span>
        {table.texts.length > 0 && <span className="text-2xs text-text-2 tabular" title={table.texts.map((t) => t.language || "no language").join(", ")}>{table.texts.length === 1 ? "1 language" : `${table.texts.length} languages`}</span>}
        {missing.length > 0 && missing.length < 6 && <Badge tone="warn" title={`No text file in ${missing.join(", ")}. Opens in English or the first available language.`}>{`${missing.length} missing`}</Badge>}
        {table.damaged && <Badge tone="err" title={table.damaged}>Damaged, read only</Badge>}
        <ChevronRight aria-hidden size={14} className="pointer-events-none text-text-3 group-hover/row:text-gold" />
      </button>
      {table.texts.length > 0 && <IconButton icon={Languages} className="my-auto mr-1.5 shrink-0" label={`Translations of ${label ?? shortPath(table.path)}: what each language lacks`} onClick={() => onTranslations(table, label)} />}
    </li>
  );
}

export default function ClientTablesPage({ archiveId }: { archiveId: number }) {
  const [list, setList] = useState<ClientTables | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [language, setLanguage] = useState(storedLanguage);
  const [query, setQuery] = useState("");
  const [translating, setTranslating] = useState<{ table: ClientTable; label?: string } | null>(null);
  const translations = (table: ClientTable, label?: string) => setTranslating({ table, label });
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
  return (
    <div className="flex max-w-6xl flex-col gap-4">
      {spk && (
        <div className="flex flex-wrap items-center gap-3 rounded-sm border border-line bg-bg-1 px-3 py-2">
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
      <div className="flex flex-wrap items-center gap-3">
        <div className="relative flex min-w-44 flex-1 items-center">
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
        <p className="max-w-[88ch] text-xs text-text-2">
          A table and its selected language save together as one change. Adding or deleting a row affects every language.
          New rows use the selected text. Undo reverses the whole change.
        </p>
      )}
      {damaged.map((t) => (
        <Banner key={t.entry} tone="warn" title={`${shortPath(t.path)} is damaged and opens read only`}>
          {t.damaged}
        </Banner>
      ))}
      {!matches.length && <p className="rounded-sm border border-line py-6 text-center text-sm text-text-2">No matching tables</p>}
      {!needle && quickTables(list).length > 0 && (
        <section>
          <h3 className="mb-2 text-[16px] font-semibold tracking-tight text-text-0">Quick edit</h3>
          <ul className="grid grid-cols-[repeat(auto-fit,minmax(min(100%,430px),1fr))] gap-2 [&>li]:overflow-hidden [&>li]:rounded-sm [&>li]:border [&>li]:border-line [&>li]:bg-bg-1">
            {quickTables(list).map(({ label, table }) => (
              <Row key={table.entry} table={table} label={label} language={language} archiveId={archiveId} onTranslations={translations} />
            ))}
          </ul>
        </section>
      )}
      {SETS.map((set) => {
        const tables = matches.filter((t) => t.set === set);
        if (!tables.length) return null;
        const rows = (
          <ul className="flex flex-col divide-y divide-line overflow-hidden rounded-sm border border-line">
            {tables.map((t) => (
              <Row key={t.entry} table={t} label={needle ? labels.get(t.entry) : undefined} language={language} archiveId={archiveId} onTranslations={translations} />
            ))}
          </ul>
        );
        return !needle && (set === "other" || set === "cloak") ? (
          <details key={set} className="[&[open]>summary]:mb-2">
            <summary className="cursor-pointer text-sm font-semibold text-text-1 hover:text-text-0">{`${setTitle(set, list.ep8)} (${tables.length})`}</summary>
            {rows}
          </details>
        ) : (
          <section key={set}>
            <h3 className="mb-2 text-sm font-semibold text-text-0">{setTitle(set, list.ep8)} <span className="ml-1.5 font-mono text-xs font-normal text-text-2">{tables.length}</span></h3>
            {rows}
          </section>
        );
      })}
      {translating && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading Translations" />}>
          <Translations
            archiveId={archiveId} table={translating.table} label={translating.label} language={language}
            onOpen={(code) => (setTranslating(null), void openClientTable(archiveId, translating.table, code))}
            onClose={() => setTranslating(null)}
          />
        </Suspense>
      )}
    </div>
  );
}
