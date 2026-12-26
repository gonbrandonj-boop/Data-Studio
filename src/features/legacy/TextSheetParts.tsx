// The parts of the translator's sheet (TextSheet.tsx): its rows, the texts of the row in hand with what each lacks, and
// the review of what is typed before it goes into the change list.
import { useEffect, useRef, type KeyboardEvent, type RefObject } from "react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { Undo2 } from "lucide-react";
import { languageOf } from "../../lib/legacy/quick";
import { languageName } from "../../lib/legacy/translations";
import { flagWords, flagsOf, keyOf, marksApart, marksOf, marksWords, split, textOf, type Ctx, type Flag, type SheetLanguage, type TextEdit } from "../../lib/legacy/textSheet";
import { Button, cx } from "../../components/ui/primitives";

/** A row's height in the list: one line of each text. */
export const ROW = 26;
/** How many typed texts the review lists; the rest are counted. */
const REVIEW_MOST = 400;

export const languageTitle = (l: SheetLanguage): string => (l.language ? languageName(l.language) : "Text");
/** A language in a sentence: `German`. */
export const languageShort = (l: SheetLanguage): string => languageOf(l.language)?.name ?? (l.language || "the text");

const columns = (languages: number, field: boolean): string => `minmax(84px, 150px) ${field ? "minmax(72px, 150px) " : ""}repeat(${languages}, minmax(0, 1fr))`;

/** How a text looks in its row by what it lacks. */
function tone(flags: readonly Flag[], text: string | null): string {
  if (flags.includes("refused") || flags.includes("unheld")) return "text-err";
  if (flags.includes("empty") || text === "") return flags.includes("empty") ? "text-warn" : "text-text-3";
  if (flags.includes("marks")) return "text-warn";
  if (flags.includes("same")) return "text-text-2 italic";
  return "text-text-0";
}

export function SheetRows({ ctx, rows, shown, field, active, onActive, onEdit, onKey, scroll }: {
  ctx: Ctx;
  /** The cells shown, in order. */
  rows: readonly number[];
  shown: readonly number[];
  /** Whether any text has a field beside its record. */
  field: boolean;
  active: number | null;
  onActive: (cell: number) => void;
  /** A text was asked for by a click on it: its row and language. */
  onEdit: (cell: number, language: number) => void;
  onKey: (e: KeyboardEvent<HTMLDivElement>) => void;
  scroll: RefObject<HTMLDivElement | null>;
}) {
  const virt = useVirtualizer({ count: rows.length, getScrollElement: () => scroll.current, estimateSize: () => ROW, overscan: 12 });
  const template = columns(shown.length, field);
  const head = "truncate border-b border-line bg-bg-1 px-2 py-1.5 text-2xs font-medium text-text-2";
  return (
    <div role="grid" aria-label="The table's texts" aria-rowcount={rows.length + 1} aria-colcount={shown.length + (field ? 2 : 1)} className="flex min-h-0 flex-1 flex-col overflow-hidden rounded-sm border border-line">
      <div role="row" className="grid shrink-0 [scrollbar-gutter:stable] overflow-hidden" style={{ gridTemplateColumns: template }}>
        <span role="columnheader" className={head}>Record</span>
        {field && <span role="columnheader" className={head}>Field</span>}
        {shown.map((l) => {
          const language = ctx.sheet.languages[l]!;
          return <span key={language.entry} role="columnheader" className={cx(head, l === ctx.base && "text-text-0")} title={`${language.file} · ${language.page}`}>{languageTitle(language)}{l === ctx.base && ctx.sheet.languages.length > 1 ? " · compared with" : ""}</span>;
        })}
      </div>
      <div ref={scroll} tabIndex={0} onKeyDown={onKey} aria-label="Rows: the arrow keys move, Enter types into the row" className="min-h-0 flex-1 overflow-y-auto [scrollbar-gutter:stable] outline-none focus-visible:shadow-[inset_0_0_0_1px_var(--color-gold)]">
        {rows.length === 0 ? (
          <p className="px-3 py-6 text-center text-xs text-text-2">No text is like that.</p>
        ) : (
          <div className="relative" style={{ height: virt.getTotalSize() }}>
            {virt.getVirtualItems().map((item) => {
              const cell = rows[item.index]!;
              const name = ctx.sheet.cells[cell]!;
              const on = cell === active;
              return (
                <div key={name.id} role="row" aria-rowindex={item.index + 2} aria-selected={on} onMouseDown={() => onActive(cell)}
                  className={cx("absolute right-0 left-0 grid cursor-default border-b border-line text-xs", on ? "bg-gold/10" : "hover:bg-bg-2")} style={{ top: item.start, height: ROW, gridTemplateColumns: template }}>
                  <span role="gridcell" className="truncate px-2 leading-[25px] text-text-1 tabular" title={name.id}>{name.record || "-"}</span>
                  {field && <span role="gridcell" className="truncate px-2 font-mono text-2xs leading-[25px] text-text-2">{name.field}</span>}
                  {shown.map((l) => {
                    const text = textOf(ctx.sheet, ctx.edits, l, cell);
                    const flags = flagsOf(ctx, l, cell);
                    return (
                      <span key={l} role="gridcell" onDoubleClick={() => onEdit(cell, l)} title={flags.filter((f) => f !== "locked").map((f) => flagWords(f, null)).join(". ") || undefined}
                        className={cx("truncate px-2 leading-[25px]", tone(flags, text), flags.includes("changed") && "shadow-[inset_2px_0_0_var(--color-gold)]")}>
                        {text === null ? "(no such text)" : text === "" ? "(empty)" : text}
                      </span>
                    );
                  })}
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}

/** What is said under a text: its bytes, and each thing it lacks. */
function Under({ ctx, language, cell, checking }: { ctx: Ctx; language: number; cell: number; checking: boolean }) {
  const l = ctx.sheet.languages[language]!;
  const key = keyOf(l.entry, ctx.sheet.cells[cell]!.id);
  const base = ctx.base >= 0 && ctx.base !== language ? languageShort(ctx.sheet.languages[ctx.base]!) : null;
  const flags = flagsOf(ctx, language, cell);
  const change = ctx.said.changes.get(key);
  const typedHere = ctx.edits.has(key);
  const bytes = typedHere ? (change ? `${change.bytesAfter} bytes in the file, ${change.bytesBefore} before` : checking ? "Checking…" : "") : `${l.bytes[cell]} bytes in the file`;
  const said: { tone: string; text: string }[] = [];
  const refusal = ctx.said.refused.get(key) ?? (typedHere ? ctx.said.whole.get(l.entry) : undefined);
  if (refusal) said.push({ tone: "text-err", text: refusal });
  if (flags.includes("unheld")) said.push({ tone: "text-err", text: `The file holds letters ${l.page} has no bytes for (${l.unheld[cell]}): it was most likely read in the wrong code page.` });
  if (flags.includes("empty") && base) said.push({ tone: "text-warn", text: flagWords("empty", base) });
  if (flags.includes("same") && base) said.push({ tone: "text-text-2", text: flagWords("same", base) });
  if (flags.includes("marks") && base) {
    const apart = marksApart(marksOf(ctx, ctx.base, cell) ?? [], marksOf(ctx, language, cell) ?? []);
    said.push({ tone: "text-warn", text: `Marks differ. ${marksWords(apart, base)}` });
  } else if (flags.includes("marks")) {
    const apart = marksApart(l.marks[cell] ?? [], marksOf(ctx, language, cell) ?? []);
    said.push({ tone: "text-warn", text: `Marks changed: the game fills them in or draws by them. ${marksWords(apart, "the text before")}` });
  }
  return (
    <span className="flex flex-col gap-0.5 text-2xs">
      <span className="text-text-3 tabular">{bytes}</span>
      {said.map((s) => <span key={s.text} role={s.tone === "text-err" ? "alert" : undefined} className={cx(s.tone, "wrap-anywhere")} data-selectable>{s.text}</span>)}
    </span>
  );
}

export function RowEditor({ ctx, cell, shown, checking, busy, onType, onDone, boxes }: {
  ctx: Ctx;
  cell: number;
  shown: readonly number[];
  /** The studio is asked about what is typed and has not answered. */
  checking: boolean;
  /** The typed texts are being put in the change list: nothing is typed until that is answered. */
  busy: boolean;
  onType: (language: number, text: string) => void;
  /** The keyboard left the text of `key`: what it was before it came, for taking back. */
  onDone: (key: string, before: string | undefined) => void;
  /** Each shown language's text box, by the language's place. */
  boxes: RefObject<Map<number, HTMLTextAreaElement>>;
}) {
  const name = ctx.sheet.cells[cell]!;
  /** The text the keyboard is in, and what was typed there before it came. Kept by the text's own key, never by the
   *  row shown: a click on another row changes the row before the box is left, and the step is still this text's. */
  const held = useRef<{ key: string; language: number; before: string | undefined } | null>(null);
  const leave = () => {
    const was = held.current;
    held.current = null;
    if (was) onDone(was.key, was.before);
  };
  // The row changed under a box the keyboard is still in: what was typed in the row left is its own step, and the box
  // is the new row's text from here on.
  useEffect(() => {
    const was = held.current;
    const l = was ? ctx.sheet.languages[was.language] : undefined;
    if (!was || !l) return;
    const key = keyOf(l.entry, name.id);
    if (key === was.key) return;
    onDone(was.key, was.before);
    // Each row has boxes of its own, so the keyboard is in none of the new row's until it is put there.
    held.current = document.activeElement === boxes.current.get(was.language) ? { key, language: was.language, before: ctx.edits.get(key) } : null;
  });
  return (
    <section aria-label="The texts of the row" className="flex shrink-0 flex-col gap-2 rounded-sm border border-line bg-bg-1 p-2.5">
      <p className="text-xs text-text-1" data-selectable>
        <span className="font-medium text-text-0 tabular">{name.record || "-"}</span>
        {name.field && <span className="ml-2 font-mono text-2xs text-text-2">{name.field}</span>}
      </p>
      <div className="grid gap-2.5" style={{ gridTemplateColumns: `repeat(${Math.min(shown.length, 3)}, minmax(0, 1fr))` }}>
        {shown.map((l) => {
          const language = ctx.sheet.languages[l]!;
          const text = textOf(ctx.sheet, ctx.edits, l, cell);
          const locked = text === null ? "This language's table has no such text." : (language.readOnly ?? language.locked[cell] ?? null);
          const key = keyOf(language.entry, name.id);
          return (
            <label key={key} className="flex min-w-0 flex-col gap-1">
              <span className="text-2xs font-medium text-text-1">{languageTitle(language)}{l === ctx.base && ctx.sheet.languages.length > 1 ? " · compared with" : ""}</span>
              <textarea
                ref={(el) => void (el ? boxes.current.set(l, el) : boxes.current.delete(l))}
                rows={3} spellCheck={false} readOnly={!!locked || busy} value={text ?? ""} title={locked ?? undefined}
                onFocus={() => (held.current = locked || busy ? null : { key, language: l, before: ctx.edits.get(key) })}
                onChange={(e) => onType(l, e.target.value)}
                onBlur={leave}
                className={cx("studio-input resize-y rounded-sm border border-line-strong bg-bg-2 px-2 py-1.5 font-mono text-xs text-text-0 focus:border-gold/70 focus:outline-none", locked && "text-text-2")}
              />
              {locked ? <span className="text-2xs text-text-2 wrap-anywhere">{locked}</span> : <Under ctx={ctx} language={l} cell={cell} checking={checking} />}
            </label>
          );
        })}
      </div>
    </section>
  );
}

/** What is typed, text by text, before it goes into the change list: before and after, the bytes, what refuses it. */
export function Review({ ctx, edits, checking, notes, onTakeBack, onShow }: {
  ctx: Ctx;
  edits: readonly TextEdit[];
  checking: boolean;
  /** What the files' writers said of the files these texts would make. */
  notes: readonly string[];
  onTakeBack: (key: string) => void;
  /** Shows the text's row in the sheet. */
  onShow: (id: string) => void;
}) {
  const cell = "border-b border-line px-2 py-1.5 align-top";
  const ofEntry = (entry: number) => ctx.sheet.languages.find((l) => l.entry === entry);
  const names = new Map(ctx.sheet.cells.map((c) => [c.id, c]));
  return (
    <section aria-label="What goes into the change list" className="flex min-h-0 flex-1 flex-col gap-2">
      {notes.length > 0 && <ul className="list-disc pl-5 text-xs text-text-1">{notes.map((n) => <li key={n}>{n}</li>)}</ul>}
      {edits.length > REVIEW_MOST && <p className="text-xs text-text-2">The first {REVIEW_MOST} of {edits.length.toLocaleString("en-US")} are listed; all of them go in together.</p>}
      <div className="min-h-0 flex-1 overflow-auto rounded-sm border border-line">
        <table className="w-full table-fixed border-separate border-spacing-0 text-xs">
          <thead>
            <tr className="text-left text-text-2">
              <th scope="col" className="sticky top-0 w-32 border-b border-line bg-bg-1 px-2 py-1.5 font-normal">Language</th>
              <th scope="col" className="sticky top-0 w-40 border-b border-line bg-bg-1 px-2 py-1.5 font-normal">Record and text</th>
              <th scope="col" className="sticky top-0 border-b border-line bg-bg-1 px-2 py-1.5 font-normal">Before</th>
              <th scope="col" className="sticky top-0 border-b border-line bg-bg-1 px-2 py-1.5 font-normal">After</th>
              <th scope="col" className="sticky top-0 w-28 border-b border-line bg-bg-1 px-2 py-1.5 text-right font-normal">Bytes</th>
              <th scope="col" className="sticky top-0 w-28 border-b border-line bg-bg-1 px-2 py-1.5"><span className="sr-only">Take back</span></th>
            </tr>
          </thead>
          <tbody>
            {edits.slice(0, REVIEW_MOST).map((e) => {
              const key = keyOf(e.entry, e.id);
              const l = ofEntry(e.entry);
              const name = names.get(e.id);
              const at = name ? ctx.sheet.cells.indexOf(name) : -1;
              const was = l && at >= 0 ? (l.texts[at] ?? null) : null;
              const change = ctx.said.changes.get(key);
              const refusal = ctx.said.refused.get(key) ?? ctx.said.whole.get(e.entry);
              return (
                <tr key={key}>
                  <td className={cx(cell, "text-text-1")}>{l ? languageTitle(l) : `File ${split(key).entry}`}</td>
                  <td className={cx(cell, "text-text-1")}>
                    {name ? <button type="button" className="text-left underline decoration-dotted underline-offset-2 hover:text-text-0" onClick={() => onShow(e.id)}>{name.record || "-"} <span className="font-mono text-2xs text-text-2">{name.field}</span></button> : <span data-selectable>{e.id}</span>}
                  </td>
                  <td data-selectable className={cx(cell, "wrap-anywhere whitespace-pre-wrap", was ? "text-text-1" : "text-text-3")}>{was === null ? "(not in the sheet now)" : was || "(empty)"}</td>
                  <td data-selectable className={cx(cell, "wrap-anywhere whitespace-pre-wrap", e.text ? "text-text-0" : "text-text-3")}>
                    {e.text || "(empty)"}
                    {refusal && <span role="alert" className="mt-1 block text-2xs text-err">{refusal}</span>}
                  </td>
                  <td className={cx(cell, "text-right text-text-2 tabular")}>{change ? `${change.bytesBefore} to ${change.bytesAfter}` : checking ? "…" : ""}</td>
                  <td className={cx(cell, "text-right")}><Button tone="ghost" icon={Undo2} className="h-6 text-xs" title="Takes this text back to the file's own" onClick={() => onTakeBack(key)}>Take back</Button></td>
                </tr>
              );
            })}
          </tbody>
        </table>
      </div>
    </section>
  );
}
