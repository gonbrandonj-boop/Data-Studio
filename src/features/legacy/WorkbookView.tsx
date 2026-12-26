// The table view of a client's Excel-style XML config table (data\ExcelXml), inside the text editor: the sheets as the
// game's reader takes them (workbook.ts): row 1 a heading, row 2 the columns' names, the records from row 3, and no
// more rows and columns than the sheet says it has. A value typed, a row put in or taken out is a change of the
// file's text, which stays what is saved: the text editor's own save, change list and "Changes" view show it, and
// everything not changed stays character for character. What is typed in a cell is in the text with every key, in the
// cell the typing began in, so nothing typed waits to be kept; Escape puts the cell back. Undo and redo take back and
// repeat the changes made here, while this view stays open and the text is not typed in as text. The arrows, Page Up
// and Down, Home and End move the chosen cell; Enter or F2 types in it, and there Enter goes down, Tab goes right and
// Alt+Enter starts a new line in the cell. Tab in the grid itself leaves it. A block copied from a sheet program is
// pasted from the chosen cell on, all of it or none. Only the rows and columns in view are drawn.

import { useCallback, useEffect, useId, useMemo, useRef, useState, type ClipboardEvent, type KeyboardEvent } from "react";
import { defaultRangeExtractor, useVirtualizer, type Range } from "@tanstack/react-virtual";
import { Plus, Redo2, Table2, Trash2, TriangleAlert, Undo2 } from "lucide-react";
import { useApp } from "../../stores/app";
import { Button, EmptyState, IconButton, TextInput, cx } from "../../components/ui/primitives";
import { addRow, copiedCell, letters, pastedCells, readBook, recordsWith, removeRow, setCell, setCells, spliced, type BookCell, type BookColumn, type Changed, type Splice } from "./workbook";

/** Pixels: a record's line, the two lines over the columns, the row numbers' column, a column. */
const LINE = 26;
const HEAD = 44;
const GUTTER = 56;
const COLUMN = 152;
/** The changes kept to take back. */
const UNDO_MOST = 200;
/** The rows Page Up and Page Down move by. */
const PAGE = 15;
/** The cells one paste changes at most. */
const PASTE_MOST = 50_000;

/** One change to take back or repeat: its splices, each made on the text the one before it left. */
type Step = Splice[][];

interface At {
  /** The row's place among the sheet's rows, from 0: the game's row number less one. */
  row: number;
  col: number;
}

/** A cell being typed in: what is typed, the text and the steps as they were before the first key, and why what is
 *  typed now is not in the text (then the text is as it was before). */
interface Typing {
  at: At;
  value: string;
  base: string;
  steps: Step[];
  /** What could be made again before the first key: Escape gives it back. */
  again: Step[];
  refused: string | null;
}

/** The rows or columns in view, and `keep` (none: -1) with them: the cell typed in stays drawn, and so keeps the keys,
 *  wherever the grid is scrolled to. */
const withKept = (keep: number) => (range: Range) => {
  const all = defaultRangeExtractor(range);
  return keep < 0 || all.includes(keep) ? all : [...all, keep].sort((a, b) => a - b);
};

const columnTitle = (c: BookColumn, col: number): string =>
  [
    c.heading && `Row 1: ${c.heading}`,
    c.name === null ? `Column ${letters(col + 1)}: the game finds no column by a name from the first one row 2 leaves without a name on` : `The game finds this column by the name ${c.name} (row 2, spaces and capitals aside)`,
    c.twice && "A column before it has the same name: the game finds only one of them by it",
  ]
    .filter(Boolean)
    .join("\n");

const cellTitle = (cell: BookCell | null): string | undefined => {
  if (!cell) return undefined;
  if (cell.kind === "other") return `Formatted text, which the game reads no value from: ${cell.text}`;
  return cell.formula ? `${cell.text}\nAn Excel formula's result (${cell.formula}): a value typed here takes the formula's place` : cell.text || undefined;
};

export default function WorkbookView({ text, readOnly, onChange }: { text: string; readOnly: boolean; onChange: (text: string) => void }) {
  const book = useMemo(() => readBook(text), [text]);
  const [place, setPlace] = useState(1);
  const [find, setFind] = useState("");
  const [chosenAt, setAt] = useState<At | null>(null);
  const [typing, setTyping] = useState<Typing | null>(null);
  const live = useRef<Typing | null>(null); // the typing as the last key left it, for a key or a click before the next drawing
  const showTyping = (now: Typing | null) => ((live.current = now), setTyping(now));
  const [, redraw] = useState(0);
  const undo = useRef<Step[]>([]);
  const redo = useRef<Step[]>([]);
  const mine = useRef(text); // the text as this view left it: typed in as text since, its steps are of another text
  const scroll = useRef<HTMLDivElement>(null);
  const uid = useId();
  const { toast } = useApp.getState();

  useEffect(() => {
    if (text === mine.current) return;
    // Another text than this view left: its steps, and a typing begun in the text before, are not of it.
    mine.current = text;
    undo.current = [];
    redo.current = [];
    live.current = null;
    setTyping(null);
    redraw((n) => n + 1);
  }, [text]);

  const sheets = "not" in book ? [] : book.sheets;
  const sheet = sheets.find((s) => s.place === place) ?? sheets[0];
  const typedRow = typing?.at.row;
  // The record typed in stays shown, whatever Find makes of what is typed.
  const shown = useMemo(() => {
    const rows = sheet ? recordsWith(sheet, find) : [];
    return typedRow === undefined || rows.includes(typedRow) ? rows : [...rows, typedRow].sort((a, b) => a - b);
  }, [sheet, find, typedRow]);
  const columns = sheet?.columns ?? [];
  const locked = readOnly || !sheet || !!sheet.problem;
  // What is chosen is a record that is shown: one that Find hides, or that a change took out, is not.
  const at = chosenAt && shown.includes(chosenAt.row) && chosenAt.col < columns.length ? chosenAt : null;

  const typedLine = typedRow === undefined ? -1 : shown.indexOf(typedRow);
  const typedCol = typing?.at.col ?? -1;
  const keptRows = useMemo(() => withKept(typedLine), [typedLine]);
  const keptCols = useMemo(() => withKept(typedCol), [typedCol]);
  const rowsV = useVirtualizer({ count: shown.length, getScrollElement: () => scroll.current, estimateSize: () => LINE, overscan: 12, paddingStart: HEAD, scrollPaddingStart: HEAD, rangeExtractor: keptRows });
  const colsV = useVirtualizer({ horizontal: true, count: columns.length, getScrollElement: () => scroll.current, estimateSize: () => COLUMN, overscan: 3, paddingStart: GUTTER, scrollPaddingStart: GUTTER, rangeExtractor: keptCols });

  const show = useCallback(
    (to: At) => {
      const line = shown.indexOf(to.row);
      if (line >= 0) rowsV.scrollToIndex(line);
      colsV.scrollToIndex(to.col);
    },
    [shown, rowsV, colsV],
  );
  // A cell to bring into view once the records are drawn that hold it (a row just added is not among them yet).
  const wanted = useRef<At | null>(null);
  useEffect(() => {
    const to = wanted.current;
    if (!to || !shown.includes(to.row)) return;
    wanted.current = null;
    show(to);
  }, [shown, show]);

  /** Makes the changes one after another on the text each leaves; all of them or none. */
  const change = useCallback(
    (steps: ((t: string) => Changed)[]): boolean => {
      const from = mine.current;
      let now = from;
      const backs: Step = [];
      for (const step of steps) {
        const made = step(now);
        if ("refused" in made) return toast("warn", made.refused), false;
        if (made.text === now) continue;
        backs.push(made.back);
        now = made.text;
      }
      if (now === from) return true;
      undo.current = [...undo.current.slice(-(UNDO_MOST - 1)), backs];
      redo.current = [];
      mine.current = now;
      onChange(now);
      return true;
    },
    [onChange, toast],
  );

  /** Takes the last step of `from` back and keeps what repeats it in `to`. */
  const step = (from: { current: Step[] }, to: { current: Step[] }) => {
    end(false); // a typing is a step of its own by now: the steps are of the text it left
    const last = from.current[from.current.length - 1];
    if (!last || readOnly) return;
    let now = mine.current;
    const again: Step = [];
    try {
      for (const back of [...last].reverse()) {
        const made = spliced(now, back);
        again.push(made.back);
        now = made.text;
      }
    } catch {
      // The steps are not of this text after all: nothing is changed, and they are let go.
      undo.current = [];
      redo.current = [];
      redraw((n) => n + 1);
      return void toast("warn", "That change can no longer be taken back here: the text is not the one it was made in. Nothing was changed");
    }
    from.current = from.current.slice(0, -1);
    to.current = [...to.current, again];
    mine.current = now;
    onChange(now);
  };

  /** What is typed goes into the text at once, as one change from the text before the first key. */
  const type = (value: string) => {
    const now = live.current;
    if (!now || !sheet) return;
    const made = setCell(now.base, sheet.place, now.at.row + 1, now.at.col + 1, value);
    const next = "refused" in made ? now.base : made.text;
    showTyping({ ...now, value, refused: "refused" in made ? made.refused : null });
    undo.current = next === now.base || "refused" in made ? now.steps : [...now.steps.slice(-(UNDO_MOST - 1)), [made.back]];
    if (next !== now.base) redo.current = [];
    if (next === mine.current) return;
    mine.current = next;
    onChange(next);
  };
  const begin = (cell: At, first?: string) => {
    if (locked || !sheet) return;
    const held = sheet.rows[cell.row]?.[cell.col];
    if (held?.kind === "other") return void toast("warn", "This cell holds formatted text, which the game reads no value from: change it as text, or in Excel");
    setAt(cell);
    show(cell);
    showTyping({ at: cell, value: held?.kind === "value" ? held.text.replace(/\r\n?/g, "\n") : "", base: mine.current, steps: undo.current, again: redo.current, refused: null });
    if (first !== undefined) type(first);
  };
  /** Ends the typing; `back`: the cell as it was before it. `to`: the cell chosen next, with the keys back in the grid. */
  const end = (back: boolean, to?: At | null) => {
    const now = live.current;
    if (!now) return;
    showTyping(null);
    if (back) {
      undo.current = now.steps;
      redo.current = now.again;
      if (mine.current !== now.base) (mine.current = now.base), onChange(now.base);
    } else if (now.refused) toast("warn", `${now.refused}. The cell is as it was`);
    if (to) setAt(to), show(to);
    if (to !== undefined) scroll.current?.focus();
  };

  /** The cell `rows` records and `cols` columns from the chosen one, kept inside what is shown. */
  const moved = (rows: number, cols: number): At | null => {
    if (!at || shown.length === 0) return null;
    const line = Math.max(0, shown.indexOf(at.row));
    const row = shown[Math.min(shown.length - 1, Math.max(0, line + rows))] ?? at.row;
    return { row, col: Math.min(columns.length - 1, Math.max(0, at.col + cols)) };
  };
  const go = (to: At | null) => to && (setAt(to), show(to));

  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    if (typing || !sheet) return;
    const ctrl = e.ctrlKey || e.metaKey;
    const key = e.key;
    if (ctrl && !e.altKey && (key.toLowerCase() === "z" || key.toLowerCase() === "y")) {
      e.preventDefault();
      e.stopPropagation();
      return key.toLowerCase() === "y" || e.shiftKey ? step(redo, undo) : step(undo, redo);
    }
    // AltGr, which Windows gives as Ctrl and Alt together, types a character on many keyboards.
    if (((ctrl || e.altKey) && !e.getModifierState("AltGraph")) || !at) return;
    const moves: Record<string, [number, number]> = { ArrowUp: [-1, 0], ArrowDown: [1, 0], ArrowLeft: [0, -1], ArrowRight: [0, 1], PageUp: [-PAGE, 0], PageDown: [PAGE, 0], Home: [0, -columns.length], End: [0, columns.length] };
    const move = moves[key];
    if (move) return e.preventDefault(), void go(moved(move[0], move[1]));
    if (locked) return;
    if (key === "Enter" || key === "F2") return e.preventDefault(), begin(at);
    if (key === "Delete" || key === "Backspace") return e.preventDefault(), void change([(t) => setCell(t, sheet.place, at.row + 1, at.col + 1, "")]);
    if (key.length === 1) e.preventDefault(), begin(at, key);
  };

  const onCopy = (e: ClipboardEvent<HTMLDivElement>) => {
    if (typing || !at || !sheet) return;
    e.preventDefault();
    e.clipboardData.setData("text/plain", copiedCell(sheet.rows[at.row]?.[at.col]?.text ?? ""));
  };

  /** A block pasted from a sheet program goes into the records shown, from the chosen cell on. */
  const onPaste = (e: ClipboardEvent<HTMLDivElement>) => {
    if (typing || !at || !sheet) return;
    e.preventDefault();
    const lines = pastedCells(e.clipboardData.getData("text/plain"));
    if (locked || lines.length === 0) return;
    const first = shown.indexOf(at.row);
    const wide = lines.reduce((n, l) => Math.max(n, l.length), 0);
    const count = lines.reduce((n, l) => n + l.length, 0);
    if (first + lines.length > shown.length || at.col + wide > columns.length) {
      return void toast("warn", `What you pasted is ${lines.length} rows of ${wide} cells, which does not fit from this cell on (${shown.length - first} rows and ${columns.length - at.col} columns are left): add the rows first. Nothing was changed`);
    }
    if (count > PASTE_MOST) return void toast("warn", `What you pasted is ${count} cells; at most ${PASTE_MOST} are pasted at once. Nothing was changed`);
    const values = lines.flatMap((cells, r) => cells.map((value, c) => ({ row: (shown[first + r] ?? 0) + 1, col: at.col + c + 1, value })));
    change([(t) => setCells(t, sheet.place, values)]);
  };

  if ("not" in book) {
    return (
      <EmptyState icon={Table2} title="This text is not shown as a table">
        {book.not}. Switch Table off to see and change it as text.
      </EmptyState>
    );
  }
  if (!sheet) return <EmptyState icon={Table2} title="The workbook has no sheet">Switch Table off to see it as text.</EmptyState>;

  const records = Math.max(0, sheet.rows.length - 2);
  const chosenRow = at && at.row >= 2 && at.row < sheet.rows.length ? at.row : null;
  const add = () => {
    end(false);
    const after = chosenRow === null ? sheet.rows.length : chosenRow + 1;
    const to = { row: after, col: at?.col ?? 0 };
    if (change([(t) => addRow(t, sheet.place, after)])) setFind(""), setAt(to), (wanted.current = to);
  };
  const remove = () => (end(false), chosenRow !== null && change([(t) => removeRow(t, sheet.place, chosenRow + 1)]));
  const fixed = readOnly ? "The file is read only" : (sheet.problem ?? sheet.fixed);
  const cols = colsV.getVirtualItems();

  return (
    <div className="flex h-full min-h-0 flex-col">
      <div className="flex min-h-10 shrink-0 flex-wrap items-center gap-2 border-b border-line bg-bg-1 px-3 py-1">
        <div role="tablist" aria-label="Sheets" className="flex min-w-0 items-center gap-1">
          {sheets.map((s) => (
            <button
              key={s.place}
              type="button"
              role="tab"
              aria-selected={s.place === sheet.place}
              title={`Sheet ${s.place}, as the game asks for it by its place: ${Math.max(0, s.rows.length - 2)} records`}
              className={cx("h-7 max-w-44 truncate rounded-sm border px-2 text-xs", s.place === sheet.place ? "border-gold/70 bg-bg-3 text-text-0" : "border-line bg-bg-2 text-text-2 hover:text-text-0")}
              onClick={() => (end(false), setPlace(s.place), setAt(null), setFind(""))}
            >
              {s.place} · {s.name || "no name"}
            </button>
          ))}
        </div>
        <div className="flex-1" />
        <TextInput aria-label="Find in this sheet" placeholder="Find in this sheet" value={find} onChange={(e) => (end(false), setFind(e.target.value))} className="h-7! w-44 text-xs!" />
        <span className="text-2xs text-text-3" aria-live="polite">
          {find.trim() ? `${shown.length} of ${records} records` : `${records} records`}
        </span>
        <IconButton icon={Undo2} label="Take the last change here back (Ctrl+Z)" disabled={readOnly || undo.current.length === 0} onClick={() => step(undo, redo)} />
        <IconButton icon={Redo2} label="Make the change taken back again (Ctrl+Y)" disabled={readOnly || redo.current.length === 0} onClick={() => step(redo, undo)} />
        <Button icon={Plus} disabled={!!fixed || sheet.rows.length < 2} title={fixed ?? "An empty record after the chosen one, or at the end: the sheet's row count goes up with it, so the game reads it"} onClick={add}>
          Add row
        </Button>
        <Button icon={Trash2} disabled={!!fixed || chosenRow === null} title={fixed ?? (chosenRow === null ? "Choose a record first" : `Take row ${chosenRow + 1} out; the sheet's row count goes down with it`)} onClick={remove}>
          Remove row
        </Button>
      </div>
      <p className="shrink-0 border-b border-line bg-bg-1 px-3 py-1.5 text-2xs leading-relaxed text-text-3">
        As the game reads it: row 1 is a heading, row 2 names the columns and the records start at row 3. The game reads {sheet.declared} rows and {columns.length} columns of this sheet, by the sheet&apos;s place ({sheet.place}). Enter or a double click
        changes a cell; what you change is a change of the file&apos;s text, saved with it.
      </p>
      {(book.unread || sheet.problem) && (
        <p className="flex shrink-0 gap-1.5 border-b border-line bg-bg-1 px-3 py-1.5 text-xs text-text-1">
          <TriangleAlert size={13} className="mt-0.5 shrink-0 text-warn" />
          {book.unread ?? sheet.problem}
        </p>
      )}
      <div
        ref={scroll}
        role="grid"
        tabIndex={0}
        aria-label={`Sheet ${sheet.place}, ${sheet.name}`}
        aria-rowcount={shown.length + 2}
        aria-colcount={columns.length + 1}
        aria-readonly={locked}
        aria-activedescendant={at ? `${uid}-${at.row}-${at.col}` : undefined}
        className="relative min-h-0 flex-1 overflow-auto bg-bg-0 focus:outline-none"
        onKeyDown={onKey}
        onCopy={onCopy}
        onPaste={onPaste}
      >
        <div className="relative" style={{ width: colsV.getTotalSize(), height: rowsV.getTotalSize() }}>
          <div role="row" aria-rowindex={2} className="sticky top-0 z-20 border-b border-line-strong bg-bg-1" style={{ height: HEAD, width: colsV.getTotalSize() }}>
            <div className="sticky left-0 z-30 flex h-full items-end border-r border-line-strong bg-bg-1 px-2 pb-1 text-2xs text-text-3" style={{ width: GUTTER }} title="The row's number, as the game counts the sheet's rows">
              Row
            </div>
            {cols.map((v) => {
              const c = columns[v.index];
              if (!c) return null;
              return (
                <div key={v.index} role="columnheader" aria-colindex={v.index + 2} title={columnTitle(c, v.index)} className="absolute top-0 flex h-full flex-col justify-end border-r border-line px-2 pb-1" style={{ left: v.start, width: v.size }}>
                  <span className="truncate text-2xs text-text-3">{c.heading}</span>
                  <span className={cx("truncate text-xs font-medium", c.name === null ? "text-text-3" : c.twice ? "text-warn" : "text-text-0")}>{c.name === null ? `${letters(v.index + 1)}${c.label ? ` · ${c.label}` : ""}` : c.label}</span>
                </div>
              );
            })}
          </div>
          {rowsV.getVirtualItems().map((v) => {
            const row = shown[v.index];
            const line = row === undefined ? undefined : sheet.rows[row];
            if (row === undefined || !line) return null;
            return (
              <div key={row} role="row" aria-rowindex={v.index + 3} className={cx("absolute left-0 border-b border-line", chosenRow === row && "bg-bg-2")} style={{ top: v.start, height: v.size, width: colsV.getTotalSize() }}>
                <div role="rowheader" className="sticky left-0 z-10 flex h-full items-center border-r border-line-strong bg-bg-1 px-2 font-mono text-2xs text-text-3" style={{ width: GUTTER }}>
                  {row + 1}
                </div>
                {cols.map((c) => {
                  const cell = line[c.index] ?? null;
                  const chosen = at?.row === row && at.col === c.index;
                  const typed = typing?.at.row === row && typing.at.col === c.index ? typing : null;
                  return (
                    <div
                      key={c.index}
                      id={`${uid}-${row}-${c.index}`}
                      role="gridcell"
                      aria-colindex={c.index + 2}
                      aria-selected={chosen}
                      title={cellTitle(cell)}
                      className={cx("absolute top-0 flex h-full items-center border-r border-line px-2 text-xs", chosen ? "z-[5] outline outline-1 -outline-offset-1 outline-gold" : "", cell?.kind === "other" ? "text-text-3 italic" : "text-text-0")}
                      style={{ left: c.start, width: c.size }}
                      onMouseDown={() => (end(false), setAt({ row, col: c.index }))}
                      onDoubleClick={() => begin({ row, col: c.index })}
                    >
                      {typed ? (
                        <textarea
                          autoFocus
                          rows={typed.value.split("\n").length}
                          aria-label={`Row ${row + 1}, ${columns[c.index]?.label || letters(c.index + 1)}`}
                          aria-invalid={!!typed.refused}
                          title={typed.refused ?? "Enter goes down, Tab goes right, Alt+Enter starts a new line in the cell, Escape puts the cell back"}
                          value={typed.value}
                          className={cx("absolute inset-x-0 top-0 z-10 min-h-full resize-none overflow-hidden bg-bg-2 px-2 font-mono text-xs leading-[25px] whitespace-pre text-text-0 outline outline-1 -outline-offset-1 outline-gold focus:outline-gold", typed.refused && "text-err")}
                          onChange={(e) => type(e.target.value)}
                          onFocus={(e) => e.currentTarget.setSelectionRange(e.currentTarget.value.length, e.currentTarget.value.length)}
                          onBlur={(e) => end(false, e.relatedTarget ? undefined : null)}
                          onMouseDown={(e) => e.stopPropagation()}
                          onDoubleClick={(e) => e.stopPropagation()}
                          onKeyDown={(e) => {
                            if (e.nativeEvent.isComposing) return;
                            if (e.key === "Escape") return e.preventDefault(), end(true, typed.at);
                            if (e.key === "Enter" && e.altKey) {
                              e.preventDefault();
                              const box = e.currentTarget;
                              const [from, to] = [box.selectionStart, box.selectionEnd];
                              type(`${typed.value.slice(0, from)}\n${typed.value.slice(to)}`);
                              return void requestAnimationFrame(() => box.setSelectionRange(from + 1, from + 1));
                            }
                            if (e.key === "Enter") return e.preventDefault(), end(false, moved(1, 0));
                            if (e.key === "Tab") e.preventDefault(), end(false, moved(0, e.shiftKey ? -1 : 1));
                          }}
                        />
                      ) : (
                        <>
                          <span className="truncate font-mono">{cell?.text ?? ""}</span>
                          {cell?.formula && <span className="ml-auto shrink-0 pl-1 text-2xs text-info" aria-label="a formula's result">ƒ</span>}
                        </>
                      )}
                    </div>
                  );
                })}
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}
