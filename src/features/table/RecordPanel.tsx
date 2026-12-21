// The record panel: every field of the selected row beside the grid or tiles, grouped
// (record.ts), edited with the grid's editors. A commit goes through the editor's `run`, as the grid's do: one undo step,
// queued behind a running save or change, not applied if rows moved meanwhile (typedSet). An open editor belongs to its
// row (panelEdit): when another row or none is selected the panel keeps showing that row; a focused editor stays open
// there (the user may still be typing), an unfocused one commits its text to that row and closes.

import { Fragment, lazy, Suspense, useEffect, useId, useMemo, useRef, useState, type KeyboardEvent, type RefObject } from "react";
import { flushSync } from "react-dom";
import { ChevronRight, Search, X } from "lucide-react";
import type { ColumnView, FieldEdit, RowView, Step, TableInfo } from "../../lib/api";
import { isCharacterFile } from "../../lib/tableNames";
import { cx, IconButton, TextInput } from "../../components/ui/primitives";
import { CellLabel } from "./CellLabel";
import { columnName, DRILL, stepsEqual, type Editing } from "./common";
import { CellEditor } from "./GridRow";
import { Hl } from "./Highlight";
import { afterRefusal, notApplied } from "./autoSave";
import { cellDisplay, isLongText, panelEdit, recordGroups, TONE_CLASS } from "./record";
import { fieldInUse, typedSet } from "./useCellEdit";
import { seenOfRow } from "./seen";
import { afterRun, reopening } from "./pending";
import type { Run } from "./useChange";

const RecordStage = lazy(() => import("../record/RecordStage"));
const NO_EDITS: FieldEdit[] = [];

type PanelEdit = Pick<Editing, "text" | "base" | "path" | "rows" | "seen"> & { si: number; multiline: boolean; row: RowView };

interface RecordPanelProps {
  info: TableInfo;
  row: RowView | undefined;
  /** The list has models: the row's is shown on top, again when `revision` (any table's change) moves. */
  stage: boolean;
  revision: number;
  columns: ColumnView[];
  identityField: string | null;
  search: string[];
  /** The list shown and its row count (unfiltered) when an editor opens: rowsMoved. */
  rows: { list: Step[]; count: number };
  run: Run;
  /** The picker of a column (F4 or Alt+Down on a value, usePick) and the field whose value opens it instead of an editor. */
  pick: (col: ColumnView) => void;
  iconField: string | undefined;
  cellPath: (r: RowView, c: ColumnView) => Step[];
  navigate: (p: Step[]) => void;
  panelRef: RefObject<HTMLElement | null>;
  onClose: () => void;
  onEditing: (on: boolean) => void;
  focusGrid: () => void;
  announce: (t: string) => void;
  toast: (tone: "ok" | "warn" | "error", text: string, sticky?: boolean) => void;
}

export function RecordPanel(p: RecordPanelProps) {
  const { info, columns, run, onEditing } = p;
  const id = useId();
  const own = isCharacterFile(info.schemaId); // the row is the model itself
  const [edit, setEdit] = useState<PanelEdit | null>(null);
  const [cur, setCur] = useState(-1); // the value Tab lands on (roving focus)
  const [query, setQuery] = useState("");
  const searchRef = useRef<HTMLInputElement>(null);
  const fields = useRef<HTMLDivElement>(null);
  const groups = useMemo(() => {
    const all = recordGroups(columns, p.identityField);
    const needle = query.trim().toLowerCase();
    if (!needle) return all;
    // Search labels and schema names, not values: moving to the next row should keep the same fields in view.
    return all.map((g) => g.name.toLowerCase().includes(needle) ? g : {
      ...g, cols: g.cols.filter((i) => edit?.si === i || columnName(columns[i]!).toLowerCase().includes(needle)),
    }).filter((g) => g.cols.length);
  }, [columns, p.identityField, query, edit?.si]);
  useEffect(() => { if (fields.current) fields.current.scrollTop = 0; }, [query]);
  const order = groups.flatMap((g) => g.cols);
  const active = order.includes(cur) ? cur : order[0];
  const latest = useRef(p); // a refused commit reopens on the row selected when it returns
  latest.current = p;
  const open = useRef(false); // this panel is on screen
  useEffect(() => {
    open.current = true;
    return () => void (open.current = false);
  }, []);

  const editing = edit !== null;
  useEffect(() => {
    onEditing(editing);
    return () => onEditing(false);
  }, [editing, onEditing]);

  // While another row (or none) is selected, the panel shows the edited row, so the editor (and its typed text) stays mounted.
  const editCol = edit ? columns[edit.si] : undefined;
  const tie = panelEdit(p.row && editCol ? p.cellPath(p.row, editCol) : null, edit?.path ?? null);
  const row = tie === "close" ? edit?.row : p.row;
  useEffect(() => {
    if (tie !== "close" || !edit) return;
    // A focused editor stays open on its row (Enter, Escape or a blur end it); unfocused, it holds what it opened with.
    const el = document.activeElement;
    if (!(el instanceof HTMLElement && el.closest("[data-panel-editor]"))) void commit(edit, edit.text, true);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tie, edit]);

  const value = (si: number | undefined) => p.panelRef.current?.querySelector<HTMLElement>(`[data-value="${si}"]`);
  /** Closes the editor; from a key (not a blur), focus goes back to its value. */
  const closeEdit = (si: number, refocus: boolean) => {
    if (!refocus) return setEdit(null);
    flushSync(() => setEdit(null));
    value(si)?.focus();
  };

  const openField = (si: number) => {
    const c = columns[si];
    const cell = row?.cells[si];
    if (!row || !c || !cell) return;
    if (DRILL.includes(cell.kind)) return p.navigate(p.cellPath(row, c));
    if (c.key === p.iconField) return p.pick(c);
    if (!cell.editable || !info.editable) return p.toast("warn", info.editable ? `${c.key} cannot be edited here` : (info.readOnlyReason ?? "This file is read-only"));
    if (cell.kind === "bool") {
      const flip = cell.text.startsWith("true") ? "false" : "true";
      return void run(typedSet(info.tableId, { path: p.cellPath(row, c), seen: seenOfRow(row, cell.text) }, flip)).then((ok) => ok && p.announce(`${c.key} changed`));
    }
    setEdit({ si, text: cell.text, base: cell.text, path: p.cellPath(row, c), rows: p.rows, seen: seenOfRow(row, cell.text), multiline: isLongText(cell.text), row });
  };

  const commit = async (e: PanelEdit, text: string, blur?: boolean) => {
    closeEdit(e.si, !blur);
    if (text === e.base) return;
    let now = e.rows?.count;
    const done = await afterRun(info.tableId, run(typedSet(info.tableId, e, text, (n) => void (now = n)), undefined, undefined, true));
    if (done.kept) return p.announce(`${columns[e.si]?.key ?? "Value"} changed`);
    // Refused (run has toasted why): the editor comes back with the typed text while the selected row is that row and
    // no other editor or field is in use. After rows moved it does not (another row may sit at that index): run's toast
    // carries the text. Otherwise a toast that stays does.
    const r = latest.current.row;
    const c = latest.current.columns[e.si];
    const shown = open.current && now === e.rows?.count && !!r && !!c && stepsEqual(latest.current.cellPath(r, c), e.path);
    if (afterRefusal(shown, fieldInUse(), done.closing) === "reopen" && r) {
      // Marked at once: a close before the editor is on screen would drop the text (useSave unmarks it).
      reopening.set(info.tableId, text);
      setEdit({ ...e, text, row: r, seen: seenOfRow(r, e.base) ?? e.seen }); // on the row as it is read now
    }
    else if (now === e.rows?.count) p.toast("error", notApplied(text), true);
  };

  const onKey = (e: KeyboardEvent, si: number) => {
    const at = order.indexOf(si);
    if (e.key === "F4" || (e.altKey && e.key === "ArrowDown")) {
      e.preventDefault();
      const c = columns[si];
      return c && p.pick(c);
    }
    const to = e.key === "ArrowDown" ? at + 1 : e.key === "ArrowUp" ? at - 1 : e.key === "Home" ? 0 : e.key === "End" ? order.length - 1 : null;
    if (to !== null) {
      e.preventDefault();
      value(order[Math.max(0, Math.min(order.length - 1, to))])?.focus();
    } else if (e.key === "F2") {
      e.preventDefault();
      openField(si);
    }
  };

  return (
    <aside
      ref={p.panelRef}
      role="complementary"
      aria-label="Record"
      className={cx("flex min-h-0 shrink-0 flex-col border-l border-line bg-bg-1", own && p.stage ? "w-[min(460px,40%)]" : "w-[clamp(312px,30%,420px)]")}
      onKeyDown={(e) => {
        if (e.key !== "Escape" || editing || e.defaultPrevented) return; // the editor's Escape cancels it and stops there
        e.preventDefault();
        if (e.target === searchRef.current && query) return setQuery("");
        p.focusGrid();
      }}
    >
      <div className="flex shrink-0 items-center gap-2 border-b border-line bg-bg-0 px-3 py-2">
        <h2 className="min-w-0 flex-1" title={row ? `${row.label} ${row.name ?? ""}` : undefined}>
          <span className="block truncate text-2xs font-medium text-text-2">Record{row?.name && <span className="ml-2 font-mono text-gold">{row.label}</span>}</span>
          {row && <span className="block truncate text-[16px] font-semibold tracking-tight text-text-0">{row.name || row.label}</span>}
        </h2>
        <IconButton icon={X} label="Close the record panel" onClick={p.onClose} />
      </div>
      {p.stage && row && (
        <div className={cx("flex min-h-0 shrink-0 flex-col border-b border-line bg-bg-0", own ? "h-[clamp(35%,calc(100%_-_265px),56%)]" : "h-[42%]")}>
          <Suspense fallback={null}>
            <RecordStage tableId={info.tableId} list={p.rows.list} index={row.index} edits={NO_EDITS} own={own} revision={p.revision} />
          </Suspense>
        </div>
      )}
      {!row ? (
        <p className="px-3 py-4 text-xs text-text-2">Select a row to see its record</p>
      ) : (
        <>
        <div className="relative mx-3 mt-3 flex shrink-0 items-center">
          <Search size={14} className="pointer-events-none absolute left-2 text-text-3" />
          <TextInput
            ref={searchRef}
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            placeholder="Filter fields"
            aria-label="Filter record fields"
            className="w-full pr-8 pl-7"
            onKeyDown={(e) => {
              if ((e.key === "ArrowDown" || e.key === "Enter") && order.length && !e.nativeEvent.isComposing) {
                e.preventDefault();
                value(order[0])?.focus();
              }
            }}
          />
          {query && <button type="button" aria-label="Clear field filter" className="absolute right-0 flex h-7 w-7 items-center justify-center rounded-sm text-text-2 hover:text-text-0" onClick={() => { setQuery(""); searchRef.current?.focus(); }}><X size={14} /></button>}
        </div>
        <div ref={fields} className="min-h-0 flex-1 scroll-pt-10 overflow-y-auto px-3 pb-3">
          {!order.length && <p role="status" className="py-4 text-center text-xs text-text-2">No matching fields</p>}
          {groups.map((g) => (
            <section key={g.name}>
              <h3 className="sticky top-0 z-[1] flex items-center gap-2 bg-bg-1 pt-3 pb-1.5 text-xs font-semibold text-text-0">
                {g.name}
                <span aria-hidden className="h-px flex-1 bg-line" />
                <span className="font-mono text-2xs font-normal text-text-3">{g.cols.length}</span>
              </h3>
              <dl className="grid grid-cols-[minmax(0,38%)_minmax(0,1fr)] gap-x-2 gap-y-0.5 text-xs">
                {g.cols.map((si) => {
                  const c = columns[si];
                  const cell = row.cells[si];
                  if (!c || !cell) return null;
                  const shown = cellDisplay(cell);
                  const drill = DRILL.includes(cell.kind);
                  const here = edit?.si === si ? edit : null;
                  return (
                    <Fragment key={si}>
                      <dt id={`${id}-k${si}`} className={cx("truncate py-1.5 text-text-2 has-[+dd:focus-within]:text-gold", !c.title && "font-mono")} title={[columnName(c), c.note].filter(Boolean).join(": ")}>
                        {c.title ?? c.key}
                      </dt>
                      <dd className={cx("min-w-0 py-0.5", here?.multiline && "col-span-2 min-h-24")} data-panel-editor={here ? "" : undefined}>
                        {here ? (
                          <CellEditor
                            column={c}
                            initial={here.text}
                            base={here.base}
                            multiline={here.multiline}
                            onCommit={(t, _dRow, _dCol, blur) => void commit(here, t, blur)}
                            onCancel={(warn, typed) => (closeEdit(si, warn === undefined), warn && p.toast("warn", warn, typed))}
                          />
                        ) : (
                          <button
                            type="button"
                            id={`${id}-v${si}`}
                            data-value={si}
                            aria-labelledby={`${id}-k${si} ${id}-v${si}`}
                            tabIndex={si === active ? 0 : -1}
                            title={cell.absent ? "not stored: the client reads the default" : undefined}
                            onFocus={() => setCur(si)}
                            onClick={() => openField(si)}
                            onKeyDown={(e) => onKey(e, si)}
                            className={cx(
                              "w-full rounded-xs px-2 py-1 text-left break-words whitespace-pre-wrap outline-none hover:bg-bg-3 focus:shadow-[inset_0_0_0_1px_var(--color-gold)]",
                              (drill || (cell.editable && info.editable)) && "bg-bg-2",
                              cell.kind === "utf8" || cell.kind === "codePage" ? "font-sans" : "font-mono",
                              shown.tone !== "value" ? TONE_CLASS[shown.tone] : drill ? "text-gold/90" : cell.editable && info.editable ? "text-text-0" : "text-text-2",
                              cell.kind === "bool" && cell.text.startsWith("true") && "text-ok",
                            )}
                          >
                            <Hl text={shown.text} words={p.search} />
                            {drill && <ChevronRight size={11} className="ml-0.5 inline" />}
                            <CellLabel cell={cell} search={p.search} />
                          </button>
                        )}
                      </dd>
                    </Fragment>
                  );
                })}
              </dl>
            </section>
          ))}
        </div>
        </>
      )}
    </aside>
  );
}
