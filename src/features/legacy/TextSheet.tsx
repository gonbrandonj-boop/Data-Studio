// A table's texts as a translator's sheet: every language the table has beside the others, typed into here, checked by
// the studio as they are typed (the bytes each takes in its file, letters its code page cannot hold, marks that differ
// from the compared language's) and put into the client's change list as one change (Rust `legacy/translate.rs`).
// Nothing typed is lost: a refused change leaves every text here, the files read again keep what was typed, and closing
// with texts not in the list asks first. Opened from the client's tables page. Its own chunk.
import { useCallback, useDeferredValue, useEffect, useMemo, useRef, useState, type ClipboardEvent, type KeyboardEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ClipboardPaste, Copy, ListChecks, Redo2, RefreshCw, Search, Undo2 } from "lucide-react";
import { api, errorMessage } from "../../lib/api";
import { AUTOMATIC, notKeptWords, type EntryPage } from "../table/pageAdvice";
import { keepChanges } from "../../lib/legacy/editApi";
import { languageOf, shortPath, type ClientTable } from "../../lib/legacy/quick";
import {
  NOTHING_SAID, NO_HISTORY, TYPED_TEXTS, carried, filterCounts, filterTitle, filtersOf, keyOf, pasted, pending, pendingWords, placed, redone, rowFlags, rowsOf, saidOf, seenOf, sheetText, split, stepped, typed, undone,
  type Checked, type Ctx, type Edits, type Filter, type History, type Said, type Sheet, type SheetLanguage,
} from "../../lib/legacy/textSheet";
import { useApp } from "../../stores/app";
import { Button, TextInput, cx } from "../../components/ui/primitives";
import { FooterNote, Modal } from "../../components/Modal";
import { ROW, Review, RowEditor, SheetRows, languageShort, languageTitle } from "./TextSheetParts";

/** How long typing rests before the studio is asked about what is typed. */
const CHECK_AFTER_MS = 350;
/** How many rows a page key moves. */
const PAGE_ROWS = 12;

export default function TextSheet({ archiveId, table, label, language, onClose }: {
  archiveId: number;
  table: ClientTable;
  label?: string;
  /** The language the page opens tables in: the others are compared with it first, when the table has it. */
  language: string;
  onClose: () => void;
}) {
  const [sheet, setSheet] = useState<Sheet | null>(null);
  const [error, setError] = useState<string | null>(null);
  /** Why the studio could not check what is typed; gone with the next answer. */
  const [checkError, setCheckError] = useState<string | null>(null);
  const [edits, setEdits] = useState<Edits>(new Map());
  const [history, setHistory] = useState<History>(NO_HISTORY);
  const [said, setSaid] = useState<Said>(NOTHING_SAID);
  const [notes, setNotes] = useState<string[]>([]);
  const [checking, setChecking] = useState(false);
  const [busy, setBusy] = useState(false);
  const [base, setBase] = useState(-1);
  const [hidden, setHidden] = useState<ReadonlySet<number>>(new Set());
  const [filter, setFilter] = useState<Filter>("all");
  const [needle, setNeedle] = useState("");
  const [active, setActive] = useState<number | null>(null);
  const [reviewing, setReviewing] = useState(false);
  /** The rows are worked out anew when this moves: not while a text is typed, so a row stays under the hand. */
  const [stamp, setStamp] = useState(0);
  const toast = useApp((s) => s.toast);
  const askConfirm = useApp((s) => s.askConfirm);
  const scroll = useRef<HTMLDivElement>(null);
  const boxes = useRef(new Map<number, HTMLTextAreaElement>());
  /** The sheet as it is shown now, for what runs after a wait. */
  const live = useRef<Ctx | null>(null);
  const busyNow = useRef(false);
  busyNow.current = busy;

  /** Which reading is the newest: what an earlier one answers after it was started is not shown. */
  const reading = useRef(0);
  const read = useCallback(() => {
    const mine = ++reading.current;
    setError(null);
    return invoke<Sheet>("legacy_text_sheet", { archiveId, entry: table.entry }).then(
      (s) => {
        if (mine !== reading.current) return s;
        const was = live.current?.sheet ?? null;
        setSheet(s);
        // What is typed stays, whatever was typed while the files were read: only a text the files now hold as typed
        // is no edit any more. The row in hand is found again by its name.
        setEdits((cur) => carried(s, cur));
        setActive((a) => placed(was, s, a));
        setStamp((n) => n + 1);
        return s;
      },
      (e: unknown) => void (mine === reading.current && setError(errorMessage(e))),
    );
  }, [archiveId, table.entry]);

  useEffect(() => {
    void read().then((s) => {
      if (!s) return;
      const at = s.languages.findIndex((l) => languageOf(l.language)?.code === language);
      setBase(s.languages.length > 1 ? Math.max(0, at) : -1);
    });
  }, [read, language]);

  // The pages a language's file can be read in, by label and name.
  const [pages, setPages] = useState<[string, string][]>([]);
  /** Why there are no pages to choose from; null: they were read, or are being read. */
  const [noPages, setNoPages] = useState<string | null>(null);
  const readPages = useCallback(() => {
    setNoPages(null);
    api.projectCodePages().then(setPages, (e: unknown) => setNoPages(errorMessage(e)));
  }, []);
  useEffect(readPages, [readPages]);
  const pageName = (label: string) => pages.find(([l]) => l === label)?.[1] ?? label;

  /** One language's file read and typed in another page, or given back to Automatic: kept for that file alone. The
   *  open tables of it follow, a refusal changes nothing, and the sheet is read again with what was typed kept. */
  const choosePage = async (l: SheetLanguage, label: string) => {
    if (busyNow.current) return;
    setBusy(true);
    try {
      const said = await invoke<EntryPage>("legacy_table_page_set", { id: archiveId, entry: l.entry, label: label === AUTOMATIC ? null : label });
      const now = await Promise.all(said.tables.filter((c) => c.why === null).map((c) => api.tableInfo(c.tableId).catch(() => null)));
      for (const info of now) if (info) useApp.getState().setCodePageAll(info.codePage, [info.tableId], info.pageFrom, info.pageUnsure);
      const kept = said.tables.find((c) => c.why !== null);
      const lost = said.tables.map(notKeptWords).find(Boolean);
      if (kept) toast("warn", `An open table of ${languageShort(l)} keeps the page it had: ${kept.why}.`);
      if (lost) toast("warn", lost);
      await read();
    } catch (e) {
      toast("error", `The code page was not changed: ${errorMessage(e)}`);
    } finally {
      setBusy(false);
    }
  };

  // Texts typed and not in the change list are work the studio asks about before it closes or reloads.
  const unapplied = edits.size > 0;
  useEffect(() => {
    if (!unapplied) return;
    const key = `texts:${archiveId}:${table.entry}`;
    useApp.getState().setPending(key, TYPED_TEXTS);
    return () => useApp.getState().setPending(key, null);
  }, [unapplied, archiveId, table.entry]);

  const shown = useMemo(() => (sheet ? sheet.languages.map((_, i) => i).filter((i) => !hidden.has(i)) : []), [sheet, hidden]);
  const ctx = useMemo<Ctx | null>(() => (sheet ? { sheet, edits, said, base } : null), [sheet, edits, said, base]);
  const typedNow = useMemo(() => (sheet ? pending(sheet, edits) : []), [sheet, edits]);

  // The studio is asked about what is typed once typing rests; a late answer to an earlier question is dropped.
  const asked = useRef(0);
  useEffect(() => {
    if (!sheet) return;
    const mine = ++asked.current;
    if (typedNow.length === 0) return (setSaid(NOTHING_SAID), setNotes([]), setCheckError(null), setChecking(false));
    setChecking(true);
    const timer = setTimeout(() => {
      invoke<Checked>("legacy_text_sheet_check", { archiveId, entry: table.entry, edits: typedNow, seen: seenOf(sheet) }).then(
        (c) => mine === asked.current && (setSaid(saidOf(c)), setNotes(c.notes), setCheckError(null), setChecking(false)),
        // No answer: nothing is said of what is typed, and nothing an earlier answer said is left standing.
        (e: unknown) => mine === asked.current && (setSaid(NOTHING_SAID), setNotes([]), setCheckError(errorMessage(e)), setChecking(false)),
      );
    }, CHECK_AFTER_MS);
    return () => clearTimeout(timer);
  }, [archiveId, table.entry, sheet, typedNow]);

  // The counts follow what is typed a moment behind; the rows only when asked (`stamp`), never under the hand.
  const slow = useDeferredValue(ctx);
  const flags = useMemo(() => (slow ? rowFlags(slow, shown) : []), [slow, shown]);
  // Every text is counted at once; what each lacks a moment behind.
  const counts = useMemo(() => ({ ...filterCounts(flags), all: sheet?.cells.length ?? 0 }), [flags, sheet]);
  live.current = ctx;
  const rows = useMemo(
    () => (live.current ? rowsOf(live.current, rowFlags(live.current, shown), filter, needle, shown) : []),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [sheet, base, shown, filter, needle, stamp],
  );

  const show = (cell: number) => {
    setActive(cell);
    const at = rows.indexOf(cell);
    const el = scroll.current;
    if (at < 0 || !el) return;
    const [top, bottom] = [at * ROW, (at + 1) * ROW];
    if (top < el.scrollTop) el.scrollTop = top;
    else if (bottom > el.scrollTop + el.clientHeight) el.scrollTop = bottom - el.clientHeight;
  };
  const cellOf = (key: string): number => sheet?.cells.findIndex((c) => c.id === split(key).id) ?? -1;
  const back = (step: ReturnType<typeof undone>) => {
    if (!step || busy) return;
    setEdits(step.edits);
    setHistory(step.history);
    setStamp((n) => n + 1);
    const cell = cellOf(step.key);
    if (cell >= 0) setActive(cell);
  };
  const undo = () => back(undone(history, edits));
  const redo = () => back(redone(history, edits));

  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    const at = active === null ? -1 : rows.indexOf(active);
    const move = ({ ArrowDown: 1, ArrowUp: -1, PageDown: PAGE_ROWS, PageUp: -PAGE_ROWS, Home: -rows.length, End: rows.length } as Record<string, number>)[e.key];
    if (move !== undefined && rows.length > 0) {
      e.preventDefault();
      return show(rows[Math.min(rows.length - 1, Math.max(0, (at < 0 ? 0 : at) + move))]!);
    }
    if ((e.key === "Enter" || e.key === "F2") && active !== null) {
      e.preventDefault();
      const box = shown.map((l) => boxes.current.get(l)).find((b) => b && !b.readOnly);
      return box?.focus();
    }
    if (!(e.ctrlKey || e.metaKey)) return;
    const key = e.key.toLowerCase();
    if (key === "z" && !e.shiftKey) (e.preventDefault(), undo());
    else if (key === "y" || (key === "z" && e.shiftKey)) (e.preventDefault(), redo());
  };

  // By the sheet as it is when the text arrives: the clipboard may answer after more was typed.
  const paste = (text: string) => {
    const now = live.current;
    if (!now || busyNow.current) return;
    const got = pasted(now.sheet, now.edits, text);
    if (typeof got === "string") return void toast("error", got);
    setEdits(got.edits);
    setHistory((h) => stepped(h, got.steps));
    setStamp((n) => n + 1);
    const words = `${got.taken.toLocaleString("en-US")} ${got.taken === 1 ? "text" : "texts"} typed in from the paste.`;
    toast(got.left.length ? "info" : "ok", [words, ...got.left].join("\n"), got.left.length ? "message" : undefined);
  };
  const onPaste = (e: ClipboardEvent<HTMLDivElement>) => {
    if ((e.target as HTMLElement).tagName === "TEXTAREA" || (e.target as HTMLElement).tagName === "INPUT") return;
    e.preventDefault();
    paste(e.clipboardData.getData("text/plain"));
  };
  const copy = () => sheet && void navigator.clipboard.writeText(sheetText(sheet, edits, rows, shown)).then(
    () => toast("ok", `Copied ${rows.length.toLocaleString("en-US")} ${rows.length === 1 ? "row" : "rows"}, with a header. Pasted back here, each text is found by its first column.`),
    (e: unknown) => toast("error", errorMessage(e)),
  );

  const apply = () => {
    if (!sheet || busy) return;
    setBusy(true);
    invoke<Checked>("legacy_text_sheet_apply", { archiveId, entry: table.entry, edits: typedNow, seen: seenOf(sheet) }).then(
      (c) => {
        if (c.refused.length > 0) {
          setSaid(saidOf(c));
          setReviewing(true);
          return void toast("error", `Nothing was put in the change list: ${c.refused.length === 1 ? "one text is" : `${c.refused.length} texts are`} refused. Every text you typed is still here.`, "message");
        }
        if (!c.staged) return void toast("info", "These texts are what the files hold already: nothing changed.");
        keepChanges(c.staged);
        toast("ok", `${c.changes.length.toLocaleString("en-US")} ${c.changes.length === 1 ? "text" : "texts"} put in the change list as one change (${c.files.map(shortPath).join(", ")}). It is saved, or taken back, there.`);
        setHistory(NO_HISTORY);
        setReviewing(false);
        // The texts now in the files are no edits any more (`carried`); a sheet that cannot be read again says so.
        return read().then((s) => {
          if (!s) setError((why) => `These texts are in the change list, but the sheet could not be read again${why ? ` (${why})` : ""}. Press Read again before typing more.`);
        });
      },
      (e: unknown) => void toast("error", `${errorMessage(e)} Every text you typed is still here.`, "message"),
    ).finally(() => setBusy(false));
  };

  const close = () => {
    // While the texts are being put in, the sheet stays: its answer is told here.
    if (busy) return;
    // Escape out of a text goes back to the rows, not out of the sheet.
    if (document.activeElement instanceof HTMLTextAreaElement && scroll.current) return scroll.current.focus();
    if (typedNow.length === 0) return onClose();
    askConfirm({ title: "Close the sheet?", text: `${pendingWords(typedNow)}, and not in the change list. Closing loses ${typedNow.length === 1 ? "it" : "them"}.`, yes: "Discard and close", onYes: onClose });
  };

  const title = `Texts of ${label ?? shortPath(table.path)}`;
  const baseName = sheet && base >= 0 ? languageShort(sheet.languages[base]!) : null;
  const refusedCount = said.refused.size + said.whole.size;
  const field = useMemo(() => !!sheet?.cells.some((c) => c.field), [sheet]);
  const status = error ?? (!sheet ? "Reading the table's texts…" : busy ? `${pendingWords(typedNow)}. Putting them in the change list…` : checkError ? `${pendingWords(typedNow)}. The studio could not check them (${checkError}): type again or press Read again.` : checking ? `${pendingWords(typedNow)}. Checking…` : refusedCount > 0 ? `${pendingWords(typedNow)}. ${refusedCount === 1 ? "One is" : `${refusedCount} are`} refused: nothing goes in until it is changed or taken back.` : pendingWords(typedNow));

  return (
    <Modal title={title} onClose={close} width={Math.min(1320, window.innerWidth - 48)}
      footer={
        <>
          <FooterNote alert={!!error || !!checkError || refusedCount > 0} tone={error || checkError || refusedCount > 0 ? "text-err" : "text-text-2"}>{status}</FooterNote>
          <Button icon={Undo2} disabled={busy || (history.done.length === 0 && !unapplied)} title="Takes back the last text typed here (Ctrl+Z in the rows)" onClick={undo}>Undo</Button>
          <Button icon={Redo2} disabled={busy || history.undone.length === 0} title="Types the text taken back again (Ctrl+Y in the rows)" onClick={redo}>Redo</Button>
          <Button icon={ListChecks} aria-pressed={reviewing} disabled={typedNow.length === 0 && !reviewing} title="Every text typed here, before and after" onClick={() => setReviewing((r) => !r)}>{reviewing ? "Back to the sheet" : "Review"}</Button>
          <Button tone="primary" disabled={!sheet || busy || checking || !!checkError || typedNow.length === 0 || refusedCount > 0} title="All of them as one change: it is saved, or taken back, in the change list" onClick={apply}>Put in the change list</Button>
          <Button disabled={busy} onClick={close}>Close</Button>
        </>
      }>
      <div className="flex h-[68vh] min-h-[360px] flex-col gap-2.5" onPaste={onPaste}>
        {sheet && sheet.cells.length === 0 && <p className="text-sm text-text-1">This table has no texts: nothing in it is a name, a description or a line of talk.</p>}
        {sheet && ctx && sheet.cells.length > 0 && (
          <>
            <div className="flex shrink-0 flex-wrap items-center gap-x-3 gap-y-2">
              {sheet.languages.length > 1 && (
                <label className="flex items-center gap-2 text-xs text-text-1">
                  Compared with
                  <select className="h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0 focus:border-gold/70 focus:outline-none" value={base} onChange={(e) => (setBase(Number(e.target.value)), setHidden((h) => new Set([...h].filter((i) => i !== Number(e.target.value)))))}>
                    {sheet.languages.map((l, i) => <option key={l.entry} value={i}>{languageTitle(l)}</option>)}
                  </select>
                </label>
              )}
              {sheet.languages.length > 2 && (
                <div role="group" aria-label="Languages shown" className="flex flex-wrap items-center gap-1">
                  {sheet.languages.map((l, i) => i !== base && (
                    <button key={l.entry} type="button" aria-pressed={!hidden.has(i)} title={`${l.file} · ${pageName(l.page)}`} onClick={() => setHidden((h) => { const next = new Set(h); next.has(i) ? next.delete(i) : next.add(i); return next; })}
                      className={cx("h-6 rounded-sm border px-2 text-2xs", hidden.has(i) ? "border-line text-text-3 hover:text-text-1" : "border-line-strong bg-bg-2 text-text-0")}>
                      {languageOf(l.language)?.name ?? (l.language || "Text")}
                    </button>
                  ))}
                </div>
              )}
              <label className="relative ml-auto flex items-center">
                <Search aria-hidden size={13} className="pointer-events-none absolute left-2 text-text-3" />
                <TextInput aria-label="Find a record or a text" placeholder="Find a record or a text" className="w-60 pl-7" value={needle} onChange={(e) => setNeedle(e.target.value)} />
              </label>
              <Button icon={Copy} disabled={rows.length === 0} title="The rows shown, tab separated with a header, for a spreadsheet" onClick={copy}>Copy rows</Button>
              <Button icon={ClipboardPaste} disabled={busy} title="Types in texts copied from a spreadsheet: each is found by the first column of the copied sheet (Ctrl+V in the rows does the same)" onClick={() => void navigator.clipboard.readText().then(paste, () => toast("info", "The clipboard cannot be read from this button here. Click the rows and press Ctrl+V."))}>Paste</Button>
              <Button icon={RefreshCw} disabled={busy} title="Reads the table's files again; what you typed stays" onClick={() => (void read(), noPages && readPages())}>Read again</Button>
            </div>
            <div role="group" aria-label="Which texts" className="flex shrink-0 flex-wrap items-center gap-1">
              {filtersOf(sheet).map((f) => (
                <button key={f} type="button" aria-pressed={filter === f} disabled={f !== "all" && counts[f] === 0 && filter !== f} onClick={() => (setFilter(f), setStamp((n) => n + 1), setReviewing(false))}
                  className={cx("h-6 rounded-sm border px-2 text-2xs tabular disabled:text-text-3", filter === f ? "border-gold/60 bg-gold/10 text-text-0" : "border-line text-text-1 hover:bg-bg-2")}>
                  {filterTitle(f, baseName)} <span className={cx("ml-1", f === "problems" && counts[f] > 0 ? "text-err" : "text-text-2")}>{counts[f].toLocaleString("en-US")}</span>
                </button>
              ))}
            </div>
            {sheet.languages.some((l) => l.pageFrom) && (
              <div role="group" aria-label="Code page of each language" className="flex shrink-0 flex-wrap items-center gap-x-3 gap-y-1 text-xs text-text-1" title="The code page each language's file is read and typed in. A page chosen here is kept for that file alone, also the next time it opens, until Automatic is chosen. No byte of a file changes.">
                <span>Code page</span>
                {sheet.languages.map((l) => l.pageFrom && (
                  <label key={l.entry} className="flex items-center gap-1.5">
                    {sheet.languages.length > 1 && languageShort(l)}
                    <select aria-label={`Code page of ${languageTitle(l)}`} disabled={busy} className={cx("h-6 max-w-56 rounded-sm border bg-bg-2 px-1.5 text-2xs text-text-0 focus:border-gold/70 focus:outline-none", l.pageUnsure ? "border-warn/70" : "border-line-strong")}
                      value={l.pageFrom === "table" ? l.page : AUTOMATIC} onChange={(e) => void choosePage(l, e.target.value)}>
                      <option value={AUTOMATIC}>{l.pageFrom === "table" ? "Automatic" : `Automatic: ${pageName(l.page)}`}</option>
                      {l.pageFrom === "table" && !pages.some(([label]) => label === l.page) && <option value={l.page}>{l.page}</option>}
                      {pages.map(([label, words]) => <option key={label} value={label}>{words}</option>)}
                    </select>
                  </label>
                ))}
                {noPages && <span role="alert" className="text-warn">The code pages to choose from could not be read ({noPages}). Press Read again to try once more.</span>}
              </div>
            )}
            {sheet.languages.filter((l) => l.readOnly || l.pageUnsure).map((l) => (
              <p key={l.entry} className={cx("shrink-0 text-xs", l.readOnly ? "text-warn" : "text-text-2")}>
                {languageTitle(l)}: {l.readOnly ?? `its texts have letters past the plain ones and nothing settles their code page, so they are read as ${pageName(l.page)}. If they look wrong, choose ${sheet.languages.length > 1 ? "this language's" : "its"} code page above before typing here: no byte of the file changes.`}
              </p>
            ))}
            {reviewing ? (
              <Review ctx={ctx} edits={typedNow} checking={checking} notes={notes}
                onTakeBack={(key) => !busy && (setHistory((h) => stepped(h, [{ key, before: edits.get(key), after: undefined }])), setEdits((e) => { const next = new Map(e); next.delete(key); return next; }), setStamp((n) => n + 1))}
                onShow={(id) => { const cell = sheet.cells.findIndex((c) => c.id === id); setFilter("all"); setNeedle(""); setReviewing(false); setStamp((n) => n + 1); if (cell >= 0) setActive(cell); }} />
            ) : (
              <>
                <SheetRows ctx={ctx} rows={rows} shown={shown} field={field} active={active} onActive={setActive} scroll={scroll} onKey={onKey}
                  onEdit={(cell, l) => (setActive(cell), requestAnimationFrame(() => boxes.current.get(l)?.focus()))} />
                {active !== null && active < sheet.cells.length && (
                  <RowEditor ctx={ctx} cell={active} shown={shown} checking={checking} busy={busy} boxes={boxes}
                    onType={(l, text) => setEdits((e) => typed(e, keyOf(sheet.languages[l]!.entry, sheet.cells[active]!.id), text, sheet.languages[l]!.texts[active] ?? null))}
                    onDone={(key, before) => setHistory((h) => stepped(h, [{ key, before, after: edits.get(key) }]))} />
                )}
              </>
            )}
          </>
        )}
      </div>
    </Modal>
  );
}
