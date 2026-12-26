// The languages of one Episode 8 table beside each other: for each, the records its text file has no row for, the texts
// that are empty there, and the rows that still hold the compared language's texts (Rust `legacy/translations.rs`).
// Opened from the client's tables page. Reads only: a count opens its rows, which can be copied for a translator, and
// the table opens in that language to fill them in. Its own chunk.
import { useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { ChevronLeft, ChevronRight, SquarePen } from "lucide-react";
import { errorMessage } from "../../lib/api";
import { languageOf, shortPath, type ClientTable } from "../../lib/legacy/quick";
import { GAPS, PAGE, baseSummary, gapMeaning, gapTitle, languageName, pageWords, rowsText, type Gap, type LanguageReport, type Report, type RowsPage } from "../../lib/legacy/translations";
import { useApp } from "../../stores/app";
import { Button, cx } from "../../components/ui/primitives";
import { Modal } from "../../components/Modal";

/** The rows of one gap of one language, from `offset`. */
interface Shown { language: string; gap: Gap; offset: number }

const short = (tag: string): string => languageOf(tag)?.name ?? (tag || "no language");

export default function Translations({ archiveId, table, label, language, onOpen, onEdit, onClose }: {
  archiveId: number;
  table: ClientTable;
  label?: string;
  /** The language the page opens tables in: the others are compared with it first, when the table has it. */
  language: string;
  /** Opens the table in the language of that code. */
  onOpen: (code: string) => void;
  /** Opens the table's texts as a sheet, its languages side by side, to type into. */
  onEdit?: () => void;
  onClose: () => void;
}) {
  const [base, setBase] = useState<string | null>(() => table.texts.find((t) => languageOf(t.language)?.code === language)?.language ?? null);
  const [report, setReport] = useState<Report | null | "none">(null);
  const [error, setError] = useState<string | null>(null);
  const [shown, setShown] = useState<Shown | null>(null);
  const [page, setPage] = useState<RowsPage | null>(null);
  const toast = useApp((s) => s.toast);
  const box = useRef<HTMLDivElement>(null);
  useEffect(() => {
    const opener = document.activeElement as HTMLElement | null;
    box.current?.focus();
    return () => opener?.focus();
  }, []);

  useEffect(() => {
    let live = true;
    setReport(null);
    setShown(null);
    invoke<Report | null>("legacy_translations", { archiveId, entry: table.entry, base }).then(
      (r) => live && (setReport(r ?? "none"), setError(null)),
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
  }, [archiveId, table.entry, base]);

  const baseTag = report && report !== "none" ? report.base.language : "";
  useEffect(() => {
    if (!shown) return setPage(null);
    let live = true;
    setPage(null);
    invoke<RowsPage>("legacy_translation_rows", { archiveId, entry: table.entry, base: baseTag, language: shown.language, gap: shown.gap, offset: shown.offset, limit: PAGE }).then(
      (p) => live && (setPage(p), setError(null)),
      (e: unknown) => live && setError(errorMessage(e)),
    );
    return () => void (live = false);
  }, [archiveId, table.entry, baseTag, shown]);

  const copy = (r: Report, s: Shown, rows: RowsPage) =>
    void navigator.clipboard.writeText(rowsText(r.columns, r.base.language || "base", s.language || "other", rows.rows)).then(
      () => toast("ok", `Copied ${rows.rows.length} ${rows.rows.length === 1 ? "row" : "rows"}, with a header`),
      (e: unknown) => toast("error", errorMessage(e)),
    );
  const title = `Translations of ${label ?? shortPath(table.path)}`;

  return (
    <Modal title={title} onClose={onClose} width={Math.min(1080, window.innerWidth - 48)}>
      <div ref={box} tabIndex={-1} className="flex flex-col gap-3 outline-none">
        {error && <p role="alert" className="text-sm text-err">{error}</p>}
        {report === null && !error && <p className="text-xs text-text-2">Reading the table's text files…</p>}
        {report === "none" && (
          <p className="text-sm text-text-1">
            This table's texts are matched to its rows by their place, not by a key, so there is nothing to compare row by row. A text file that does not fit the table is named on the tables page.
          </p>
        )}
        {report && report !== "none" && (
          <>
            <div className="flex flex-wrap items-center gap-x-3 gap-y-2">
              <label className="flex items-center gap-2 text-xs text-text-1">
                Compared with
                <select className="h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0 focus:border-gold/70 focus:outline-none" value={report.base.language} onChange={(e) => setBase(e.target.value)}>
                  {[report.base, ...report.others].map((l) => (
                    <option key={l.file} value={l.language}>{languageName(l.language)}</option>
                  ))}
                </select>
              </label>
              <p className="text-xs text-text-2">{baseSummary(report)}</p>
              {onEdit && <Button icon={SquarePen} className="ml-auto" title="Every text of the table, its languages side by side, to translate or correct" onClick={onEdit}>Edit the texts</Button>}
            </div>
            {report.others.length === 0 ? (
              <p className="text-sm text-text-1">This table has one text file: there is no other language to compare it with.</p>
            ) : (
              <div className="overflow-auto rounded-sm border border-line">
                <table className="w-full border-separate border-spacing-0 text-xs">
                  <thead>
                    <tr className="text-left text-text-2">
                      <th scope="col" className="border-b border-line bg-bg-1 px-2 py-2 font-normal">Language</th>
                      {GAPS.map((g) => <th key={g} scope="col" className="border-b border-line bg-bg-1 px-2 py-2 text-right font-normal">{gapTitle(g, short(report.base.language))}</th>)}
                      <th scope="col" className="border-b border-line bg-bg-1 px-2 py-2 text-right font-normal" title="Records with texts of their own in this language, or with nothing to translate">Fine</th>
                      <th scope="col" className="border-b border-line bg-bg-1 px-2 py-2 text-right font-normal" title="Rows of the text file whose key no record of the table has">Unused rows</th>
                      <th scope="col" className="border-b border-line bg-bg-1 px-2 py-2 text-right font-normal" title="Rows whose key an earlier row of the file has already">Repeated</th>
                      <th scope="col" className="border-b border-line bg-bg-1 px-2 py-2"><span className="sr-only">Open</span></th>
                    </tr>
                  </thead>
                  <tbody>
                    {report.others.map((l) => (
                      <LanguageRow key={l.file} l={l} base={short(report.base.language)} shown={shown} onShow={(gap) => setShown({ language: l.language, gap, offset: 0 })}
                        onOpen={languageOf(l.language) ? () => onOpen(languageOf(l.language)!.code) : undefined} />
                    ))}
                  </tbody>
                </table>
              </div>
            )}
            {shown && (
              <section aria-label="The rows" className="flex flex-col gap-2">
                <p className="text-xs text-text-1">{gapMeaning(shown.gap, short(shown.language), short(report.base.language))}</p>
                <div className="flex flex-wrap items-center gap-2">
                  <p aria-live="polite" className="text-xs text-text-2 tabular">{page ? pageWords(shown.offset, page.rows.length, page.total) : "Reading…"}</p>
                  <div className="ml-auto flex gap-2">
                    <Button icon={ChevronLeft} disabled={!page || shown.offset === 0} onClick={() => setShown({ ...shown, offset: Math.max(0, shown.offset - PAGE) })}>Earlier</Button>
                    <Button icon={ChevronRight} disabled={!page || shown.offset + page.rows.length >= page.total} onClick={() => setShown({ ...shown, offset: shown.offset + PAGE })}>Later</Button>
                    <Button disabled={!page || page.rows.length === 0} title="Tab separated, for a spreadsheet: the rows shown here, with both languages' texts" onClick={() => page && copy(report, shown, page)}>Copy these rows</Button>
                  </div>
                </div>
                {page && page.rows.length > 0 && (
                  <div role="region" aria-label="Records and their texts" tabIndex={0} className="max-h-[42vh] overflow-auto rounded-sm border border-line outline-none focus-visible:border-gold">
                    <table className="w-full table-fixed border-separate border-spacing-0 text-xs">
                      <thead>
                        <tr className="text-left text-text-2">
                          <th scope="col" className="sticky top-0 w-24 border-b border-line bg-bg-1 px-2 py-1.5 font-normal">Key</th>
                          {report.columns.map((c) => <th key={`b${c}`} scope="col" className="sticky top-0 border-b border-line bg-bg-1 px-2 py-1.5 font-normal">{c} · {short(report.base.language)}</th>)}
                          {shown.gap !== "missing" && shown.gap !== "same" && report.columns.map((c) => <th key={`h${c}`} scope="col" className="sticky top-0 border-b border-line bg-bg-1 px-2 py-1.5 font-normal">{c} · {short(shown.language)}</th>)}
                        </tr>
                      </thead>
                      <tbody>
                        {page.rows.map((r) => (
                          <tr key={r.key.join(":")}>
                            <td className="border-b border-line px-2 py-1.5 align-top text-text-1 tabular">{r.key.join(":")}</td>
                            {report.columns.map((c, i) => <Text key={`b${c}`} text={r.base[i]} />)}
                            {shown.gap !== "missing" && shown.gap !== "same" && report.columns.map((c, i) => <Text key={`h${c}`} text={r.here[i]} />)}
                          </tr>
                        ))}
                      </tbody>
                    </table>
                  </div>
                )}
              </section>
            )}
          </>
        )}
      </div>
    </Modal>
  );
}

/** A text of a record; an empty one is said, not left blank. */
function Text({ text }: { text: string | undefined }) {
  return <td data-selectable className={cx("border-b border-line px-2 py-1.5 align-top wrap-anywhere whitespace-pre-line", text ? "text-text-0" : "text-text-3")}>{text || "(empty)"}</td>;
}

function LanguageRow({ l, base, shown, onShow, onOpen }: { l: LanguageReport; base: string; shown: Shown | null; onShow: (gap: Gap) => void; onOpen?: () => void }) {
  const name = short(l.language);
  return (
    <tr>
      <th scope="row" className="border-b border-line px-2 py-1.5 text-left font-normal text-text-0" title={l.file}>{languageName(l.language)}</th>
      {GAPS.map((g) => {
        const on = shown?.language === l.language && shown.gap === g;
        return (
          <td key={g} className="border-b border-line px-2 py-1 text-right tabular">
            {l[g] > 0 ? (
              <button type="button" aria-pressed={on} title={gapMeaning(g, name, base)} aria-label={`${name}, ${gapTitle(g, base)}: ${l[g].toLocaleString("en-US")}. Show them`}
                className={cx("min-h-6 min-w-10 rounded-sm px-2 font-semibold underline decoration-dotted underline-offset-2 hover:bg-bg-3", on ? "bg-gold/15 text-text-0" : g === "same" ? "text-text-1" : "text-warn")} onClick={() => onShow(g)}>
                {l[g].toLocaleString("en-US")}
              </button>
            ) : (
              <span className="px-2 text-text-3">0</span>
            )}
          </td>
        );
      })}
      <td className="border-b border-line px-2 py-1.5 text-right text-text-1 tabular">{l.fine.toLocaleString("en-US")}</td>
      <td className={cx("border-b border-line px-2 py-1.5 text-right tabular", l.unused ? "text-text-0" : "text-text-3")}>{l.unused.toLocaleString("en-US")}</td>
      <td className={cx("border-b border-line px-2 py-1.5 text-right tabular", l.doubled ? "text-warn" : "text-text-3")}>{l.doubled.toLocaleString("en-US")}</td>
      <td className="border-b border-line px-2 py-1 text-right">
        {onOpen && <Button tone="ghost" icon={SquarePen} className="h-7 text-xs" title={`Open the table with its ${name} texts, to fill them in`} onClick={onOpen}>Open in {name}</Button>}
      </td>
    </tr>
  );
}
