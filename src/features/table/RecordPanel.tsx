// The record panel: every field of the selected row beside the grid or tiles, grouped
// (record.ts), edited with the grid's editors. A commit goes through the editor's `run`, as the grid's do: one undo step,
// queued behind a running save or change, not applied if rows moved meanwhile (typedSet). An open editor belongs to its
// row (panelEdit): when another row or none is selected the panel keeps showing that row; a focused editor stays open
// there (the user may still be typing), an unfocused one commits its text to that row and closes.

import { Fragment, lazy, Suspense, useEffect, useId, useMemo, useRef, useState, type KeyboardEvent, type RefObject } from "react";
import { flushSync } from "react-dom";
import { ChevronDown, ChevronLeft, ChevronRight, ChevronsDownUp, ChevronsUpDown, Columns3, LayoutList, List, ListChecks, ListFilter, PanelsTopLeft, Search, SlidersHorizontal, SquarePen, X } from "lucide-react";
import type { ColumnView, FieldEdit, GridView, RowView, Step, TableInfo } from "../../lib/api";
import { isCharacterFile } from "../../lib/tableNames";
import { tableTitle, useApp } from "../../stores/app";
import type { Part } from "../record/loadout.ts";
import { LoadoutDock } from "./LoadoutDock";
import { chosenOf, mine } from "./myFields.ts";
import { keepFields, useKeptFields } from "./myFieldsStore.ts";
import { MyFieldsDialog } from "./MyFieldsDialog";
import { Button, cx, IconButton, TextInput } from "../../components/ui/primitives";
import { CellLabel } from "./CellLabel";
import { RecordCentre, type RowWays } from "./RecordCentre";
import { columnName, DRILL, stepsEqual, type Editing } from "./common";
import { CellEditor } from "./GridRow";
import { anyGroupOpen, FormGroups, groupsOf, setGroupsOpen } from "./FormGroups";
import { groupIcon } from "./groupIcon.ts";
import { standField, standFind, standTrial } from "../record/pinStore";
import { TryEdit } from "../record/TryEdit";
import { bindTrial, endTrial, openTrial, useTrials } from "../record/trialStore";
import { runCommand } from "../../components/frame/run";
import { hasForm, isFindKey, leftover, narrowed, onlyFields, rowFooter, rowKeyOf, textsBeside } from "./recordForm.ts";
import { clientKey } from "../../lib/drafts";
import { useRecordForm } from "./useRecordForm";
import { editsSaid, useSavedFields } from "./useSavedFields";
import { RowFooter } from "./RowFooter";
import { Hl } from "./Highlight";
import { namesMaterials } from "./menu";
import { afterRefusal, notApplied } from "./autoSave";
import { cellDisplay, isLongText, panelEdit, recordGroups, TONE_CLASS } from "./record";
import { fieldInUse, typedSet } from "./useCellEdit";
import { seenOfRow } from "./seen";
import { afterRun, reopening } from "./pending";
import { ValuesDrop } from "./RowDrop";
import { PartDetails } from "../record/PartDetails";
import { useParts } from "../record/partStore.ts";
import { useRowDrag } from "./rowDrag.ts";
import type { Run } from "./useChange";

const RecordStage = lazy(() => import("../record/RecordStage"));
const NO_EDITS: FieldEdit[] = [];
/** The lists whose Properties show every column under its own name instead of the row's form, while the studio runs. */
const byColumns = new Set<string>();
/** The one group of properties a list shows alone (the head's menu), for as long as the studio runs. */
const sections = new Map<string, string>();
/** The head's menu's name for "every column as the table stores it": no group is named so. */
const COLUMNS = "\u0000columns";
/** The lists whose panel shows "My fields" alone (myFields.ts), and its place in the head's menu. */
const personals = new Set<string>();
const MINE = "\u0000mine";

type PanelEdit = Pick<Editing, "text" | "base" | "path" | "rows" | "seen"> & { si: number; multiline: boolean; row: RowView };

export interface FieldAction { label: string; title: string; run: () => void }

/** Under an item's Description: the row menu's "Enchant material names in descriptions…" for the rows selected, as the
 *  full editor offers it under the same field (record/AddMaterial.tsx). `open`: the window that shows the change first. */
export const materialNames = (typeName: string, columns: readonly ColumnView[], open: () => void): Partial<Record<string, FieldAction>> | undefined =>
  namesMaterials(typeName, columns)
    ? { description: { label: "Add the enchant material's name…", title: "Puts the name of this item's enchant material at the end of its description. A window shows the text before and after first: nothing changes until you agree there", run: open } }
    : undefined;

interface RecordPanelProps {
  info: TableInfo;
  row: RowView | undefined;
  /** The list has models: the row's is shown on top, again when `revision` (any table's change) moves. */
  stage: boolean;
  /** The panel is part of the record view (the list, the stage and it): it is not closed by itself. */
  docked?: boolean;
  /** A row is selected whose page of the list is still being read. */
  waiting?: boolean;
  /** In the record view: where the head over the stage leads (the model editor, the grid, the row's menu). */
  ways?: RowWays;
  revision: number;
  columns: ColumnView[];
  /** The list shown: its type decides whether the row has a form of its own (recordForm.ts). */
  head: GridView | null;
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
  /** The row's full editor (the form with every field's tools), or null where a list has no records. */
  editor: (() => void) | null;
  /** What the full editor offers under a field, offered under the same field here: by the column's key. Each opens
   *  the window the row's menu opens, so what would change is shown first and nothing is written before it is agreed. */
  more?: Partial<Record<string, FieldAction>>;
  /** The table's own save (the head's "Save to change list" or "Save file"), offered under the fields of a row that is
   *  not as saved; `busy`: the table is being read or written. */
  save?: { run: () => void; busy: boolean };
  /** The editor's own Undo, as its Ctrl+Z takes it (the guided edit's "Undo this edit"). */
  undo?: () => Promise<unknown>;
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
  const latest = useRef(p); // a refused commit reopens on the row selected when it returns
  latest.current = p;
  const open = useRef(false); // this panel is on screen
  useEffect(() => {
    open.current = true;
    return () => void (open.current = false);
  }, []);

  const editing = edit !== null;
  const [typing, setTyping] = useState(false); // a field of the form holds the keyboard
  useEffect(() => {
    onEditing(editing || typing);
    return () => onEditing(false);
  }, [editing, typing, onEditing]);

  // While another row (or none) is selected, the panel shows the edited row, so the editor (and its typed text) stays mounted.
  const editCol = edit ? columns[edit.si] : undefined;
  const tie = panelEdit(p.row && editCol ? p.cellPath(p.row, editCol) : null, edit?.path ?? null);
  const row = tie === "close" ? edit?.row : p.row;
  // The row's own form (an item's name and look, who can use it...), where its type has one; else, or when asked,
  // every column under its own name.
  const listKey = `${info.tableId}|${JSON.stringify(p.rows.list)}`;
  const [, redraw] = useState(0);
  const raw = byColumns.has(listKey); // of the list shown now: another list has its own
  const formed = hasForm(p.head?.typeName ?? "");
  // The row's form is read whichever of the two is shown: the numbers in Game preview are of it and lead into it.
  const read = useRecordForm(info, p.head, columns, p.rows.list, row, formed);
  const ownForm = read !== null && typeof read === "object" ? read : null;
  const form = raw ? null : read;
  const reading = form === "reading";
  const shownForm = form !== null && typeof form === "object" ? form : null;
  // What of the row is not as last saved (the head's "Edits"); pressed, only that is shown, each with its saved value.
  const saved = useSavedFields(info, p.head?.typeName ?? "", columns, p.rows.list, tie === "close" ? undefined : row, shownForm, ownForm);
  // The view holds the fields it opened with, and those changed while it is open join it: none leaves it under the
  // keyboard (one put back stays, and says it is as saved). Another row, or a second press, shows every field again.
  const rowAt = row ? rowKeyOf(info.tableId, p.rows.list, row) : "";
  const [only, setOnly] = useState<{ at: string; fields: ReadonlySet<string>; columns: ReadonlySet<string> } | null>(null);
  const edits = only !== null && only.at === rowAt;
  useEffect(() => {
    if (!only) return;
    if (only.at !== rowAt) return setOnly(null);
    if ([...saved.fields.keys()].every((k) => only.fields.has(k)) && [...saved.columns.keys()].every((k) => only.columns.has(k))) return;
    setOnly({ at: rowAt, fields: new Set([...only.fields, ...saved.fields.keys()]), columns: new Set([...only.columns, ...saved.columns.keys()]) });
  }, [only, rowAt, saved.fields, saved.columns]);
  // The line under the fields while the row is not as saved: where the change goes, and the table's save (RowFooter.tsx).
  const half = useApp((s) => !!s.pending[clientKey(info.tableId)]);
  const footer = row && tie !== "close" && p.save ? rowFooter({ count: saved.state === "new" ? "new" : saved.count, table: tableTitle(info), file: info.file, shown: edits, busy: p.save.busy, also: textsBeside(info.format), half }) : null;
  // While another row's saved values are read the line's place stays as it was: walking down edited rows moves nothing.
  const footerWas = useRef(false);
  useEffect(() => { if (saved.state !== "reading") footerWas.current = footer !== null; });
  const footerKept = !footer && !!row && saved.state === "reading" && footerWas.current;
  // The line went while it had the keyboard (the row was saved from it): the head's Edits takes it, and where that went
  // with the row, the list of rows.
  const lineWent = useRef(false);
  const footerGone = () => { lineWent.current = true; p.panelRef.current?.querySelector<HTMLElement>("[data-form-edits]")?.focus({ preventScroll: true }); };
  useEffect(() => {
    if (!lineWent.current) return;
    lineWent.current = false;
    if (document.activeElement === document.body) p.focusGrid();
  });
  // "Try edit" (record/TryEdit.tsx): its three steps stand over these fields while a value is tried on the row. It is
  // of the row it was opened on: another row, no row or this panel going ends it.
  // Only whether there is one and whose it is: the value tried changes with every key, and is the strip's to draw.
  const trialAt = useTrials((s) => (s[info.tableId] ? s[info.tableId]!.at : undefined));
  const trialGuided = useTrials((s) => s[info.tableId]?.guided);
  const canTry = !!p.docked && formed && !!row && tie !== "close";
  const client = useApp((s) => (info.archiveId ? (s.archives[info.archiveId]?.client?.name ?? null) : null));
  const closeTrial = () => {
    let back: HTMLElement | null = null;
    flushSync(() => void (back = endTrial(info.tableId)));
    const was = back as HTMLElement | null;
    const to = was && was.isConnected && was.getClientRects().length > 0 ? was : p.panelRef.current?.parentElement?.querySelector<HTMLElement>("[data-strip-try]");
    to && to.getClientRects().length > 0 ? to.focus({ preventScroll: true }) : p.focusGrid();
  };
  const trialCloser = useRef(closeTrial);
  trialCloser.current = closeTrial;
  useEffect(() => (canTry ? standTrial(info.tableId, () => (useTrials.getState()[info.tableId] ? trialCloser.current() : openTrial(info.tableId))) : undefined), [info.tableId, canTry]);
  useEffect(() => {
    if (trialAt === undefined) return;
    if (!canTry || (trialAt !== null && trialAt !== rowAt)) return void endTrial(info.tableId);
    if (trialAt === null) bindTrial(info.tableId, rowAt);
  }, [trialAt, canTry, rowAt, info.tableId]);
  useEffect(() => () => void endTrial(info.tableId), [info.tableId]);
  const trying = trialAt !== undefined && canTry && (trialAt === null || trialAt === rowAt);
  // A row dragged out of the record view's list can be let go here: its values beside this row's (rowDrag.ts). Not
  // while a value is tried, which has the panel.
  const takesRow = useRowDrag((s) => s.drag?.tableId === info.tableId) && p.docked && !trying;
  // While the stage names the model's parts, their details stand over the row's fields (PartDetails.tsx); a trial
  // of a value comes before them.
  const parts = useParts((s) => (s.shown?.tableId === info.tableId ? s.shown : null)), partsFolded = useParts((s) => s.folded);
  const parting = parts !== null && Boolean(p.docked) && !trying;
  // One group alone, chosen in the head's menu: only while the row's type has it, and never over "Edits" or a search.
  const sectionAt = shownForm ? shownForm.groups.findIndex((g) => g.name === sections.get(listKey)) : -1;
  const section = sectionAt >= 0 && !edits && query.trim() === "" ? shownForm!.groups[sectionAt]!.name : null;
  // "My fields": the chosen fields alone, in their order (myFields.ts); kept by the kind of row. Never over "Edits",
  // a search or one group alone.
  const typeName = p.head?.typeName ?? "";
  const keptFields = useKeptFields(typeName);
  const personal = !!shownForm && !!p.docked && personals.has(listKey) && !edits && query.trim() === "" && section === null;
  const my = useMemo(() => (shownForm && personal ? mine(chosenOf(keptFields), shownForm.groups) : null), [shownForm, personal, keptFields]);
  const [customizing, setCustomizing] = useState(false);
  const formGroups = useMemo(() => (shownForm ? (my ? [my.group] : narrowed(edits ? onlyFields(shownForm.groups, only.fields) : section !== null ? shownForm.groups.filter((g) => g.name === section) : shownForm.groups, query)) : []), [shownForm, query, edits, only, section, my]);
  /** The head's menu: one group, all of them, "My fields", or every column. */
  const scope = (to: string) => {
    if (to === COLUMNS) byColumns.add(listKey);
    else {
      byColumns.delete(listKey);
      to === MINE ? personals.add(listKey) : personals.delete(listKey);
      to && to !== MINE ? sections.set(listKey, to) : sections.delete(listKey);
      setOnly(null);
      setQuery("");
    }
    redraw((n) => n + 1);
    // A button that goes away with its own press ("all again", "show all properties") leaves the keyboard nowhere:
    // it goes to the menu that says what is shown.
    requestAnimationFrame(() => {
      if (document.activeElement && document.activeElement !== document.body) return;
      fields.current?.closest("aside")?.querySelector<HTMLElement>("[data-form-scope] select")?.focus();
    });
  };
  const step = (by: number) => shownForm && sectionAt >= 0 && scope(shownForm.groups[(sectionAt + by + shownForm.groups.length) % shownForm.groups.length]!.name);
  // The field search is behind "Find" (Ctrl+Shift+F): open while it holds text, or once asked for.
  const [finding, setFinding] = useState(false);
  const findShown = finding || query !== "";
  // A field asked for while the trial stands over the fields: the trial gives way, since a field under it takes no
  // keyboard. One whose edit is being written says what became of it in a message (TryEdit.tsx).
  const uncover = () => useTrials.getState()[info.tableId] && flushSync(() => void endTrial(info.tableId));
  const find = () => {
    uncover();
    flushSync(() => setFinding(true));
    searchRef.current?.focus();
    searchRef.current?.select();
  };
  /** A field of the form brought into view with the keyboard on it ("Try a loadout" names the one that keeps a
   *  character out): every group shown again, its own opened. */
  const reveal = (part: Part | (string & {})) => {
    // Said, never a press that does nothing: the form is on its way, or it could not be read.
    if (!ownForm) return void (formed && p.toast("warn", read === "reading" ? "This row's fields are still being read: press again in a moment" : "This row's own fields could not be read, so that one cannot be shown. \"Every column\" in Properties has its value under the column's name."));
    uncover();
    // Asked for while every column is shown: the row's own form comes back, where the field is.
    if (raw) (byColumns.delete(listKey), flushSync(() => redraw((n) => n + 1)));
    const group = ownForm.groups.find((g) => g.items.some((i) => (i.kind === "flags" ? i.set === part : i.field.label === part)));
    flushSync(() => {
      if (group) setGroupsOpen(groupsOf(info.tableId, p.rows.list), [group], true);
      // "My fields" stays when it shows the field asked for; else every group is shown again.
      if (!my?.group.items.some((i) => (i.kind === "flags" ? i.set === part : i.field.label === part))) scope("");
      else (setOnly(null), setQuery(""));
      setFinding(false);
    });
    const el = fields.current?.querySelector<HTMLElement>(part === "Classes" ? '[data-flag-set="Classes"] [data-flag]' : `[data-form-field="${CSS.escape(part)}"] :is(input, select, textarea)`);
    el?.scrollIntoView({ block: "nearest" });
    // A table that is not edited has its boxes off, and a box that is off takes no keyboard: its line does.
    const line = el && "disabled" in el && el.disabled ? el.closest<HTMLElement>("[data-form-field], [data-flag-set]") : null;
    if (line) return void ((line.tabIndex = -1), line.focus());
    el?.focus();
    if (el instanceof HTMLInputElement) el.select();
  };
  // A number beside the tooltip in Game preview goes to its field through this (record/readout.ts).
  const revealer = useRef(reveal);
  revealer.current = reveal;
  useEffect(() => standField(info.tableId, (label) => revealer.current(label)), [info.tableId]);
  const finder = useRef(find);
  finder.current = find;
  useEffect(() => standFind(info.tableId, () => finder.current()), [info.tableId]);
  // Ctrl+Shift+F, while this table's tab is in front and no window stands over the page (AltGr is Ctrl+Alt: never this).
  useEffect(() => {
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (!isFindKey(e) || e.defaultPrevented || document.querySelector('[role="dialog"], [aria-modal]')) return;
      // Text being typed outside this panel (a cell of the grid, the list's filter) keeps the keyboard: the key would
      // end it half typed. In the panel's own boxes it is as leaving one for the next.
      const box = e.target instanceof Element ? e.target.closest("input, textarea, select, [contenteditable]") : null;
      if (box && !box.closest('aside[aria-label="Record"]')) return;
      const s = useApp.getState();
      if (s.tabs.find((t) => t.key === s.activeTab)?.tableId !== info.tableId) return;
      e.preventDefault();
      finder.current();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [info.tableId]);
  const groups = useMemo(() => {
    if (reading || section !== null || personal) return [];
    const every = recordGroups(columns, p.identityField);
    const left = shownForm ? leftover(every, columns, shownForm.used) : every;
    const all = edits ? left.map((g) => ({ ...g, cols: g.cols.filter((i) => edit?.si === i || only.columns.has(columns[i]!.key)) })).filter((g) => g.cols.length) : left;
    const needle = query.trim().toLowerCase();
    if (!needle) return all;
    // Search labels and schema names, not values: moving to the next row should keep the same fields in view.
    return all.map((g) => g.name.toLowerCase().includes(needle) ? g : {
      ...g, cols: g.cols.filter((i) => edit?.si === i || columnName(columns[i]!).toLowerCase().includes(needle)),
    }).filter((g) => g.cols.length);
  }, [columns, p.identityField, query, edit?.si, shownForm, reading, edits, only, section, personal]);
  useEffect(() => { if (fields.current) fields.current.scrollTop = 0; }, [query, raw, edits, section, personal]);
  const order = groups.flatMap((g) => g.cols);
  const active = order.includes(cur) ? cur : order[0];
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
    <>
    {/* The record view: the row's model has the centre, and this panel is its fields. */}
    {p.docked && <RecordCentre info={info} row={row} waiting={p.waiting} columns={columns} list={p.rows.list} own={own} revision={p.revision} ways={p.ways} head={p.head} edited={saved.state === "new" ? "new" : saved.count} was={saved.formFields} editor={p.editor ?? undefined} />}
    <aside
      ref={p.panelRef}
      role="complementary"
      aria-label="Record"
      data-row-drop={p.docked && !trying ? "values" : undefined}
      data-row-table={info.tableId}
      // Direction D v31's inspector: a panel on the surface, its head one step down, its fields as wells of 33.
      // While a value is tried, the trial stands over everything else of the panel, which keeps its state under it.
      className={cx("@container/props flex min-h-0 shrink-0 flex-col border-l border-line bg-bg-0", takesRow && "relative", trying && "relative [&>:not([data-trial])]:invisible", parting && (partsFolded ? "relative" : "relative [&>:not([data-part-details])]:invisible"), own && p.stage ? "w-[min(460px,40%)]" : p.docked ? "w-[clamp(320px,27.5%,394px)] @max-[780px]:w-auto @max-[780px]:min-w-0 @max-[780px]:flex-1" : "w-[clamp(338px,26.25%,488px)]")}
      onKeyDown={(e) => {
        if (e.key !== "Escape" || editing || e.defaultPrevented) return; // the editor's Escape cancels it and stops there
        e.preventDefault();
        if (e.target === searchRef.current && query) return setQuery("");
        if (e.target === searchRef.current) setFinding(false); // an empty search is put away with the same key
        p.focusGrid();
      }}
    >
      {/* Six things in 394: the name stays whole beside "Edits 12" only with these gaps (measured in the window). In
          a panel under 360 the count and "Find" are their icons alone (their words stay for a screen reader). */}
      <div className="flex min-h-[46px] shrink-0 items-center gap-1 border-b border-line bg-[var(--chrome-low)] py-1.5 pr-2 pl-4">
        <h2 className="min-w-0 flex-1" title={row ? `${row.label} ${row.name ?? ""}` : undefined}>
          {p.docked ? (
            // The record view names the row over its stage; here the panel says what it is, and its menu shows one
            // group alone, all of them, or every column (Direction D v31's "Properties" with its section menu).
            (() => {
              const Icon = raw ? Columns3 : personal ? ListChecks : section !== null ? groupIcon(section) : SlidersHorizontal;
              const name = raw ? "Columns" : personal ? "My fields" : section ?? "Properties";
              const words = <><Icon size={15} strokeWidth={1.75} aria-hidden className="shrink-0 text-text-2" /><span className="truncate text-md font-semibold tracking-tight text-text-0">{name}</span></>;
              if (!formed || !row || tie === "close") return <span className="flex min-w-0 items-center gap-1.5">{words}</span>;
              return (
                <label data-form-scope title="Show one group of properties alone, all of them, or every column as the table stores it" className="relative inline-flex h-7 max-w-full min-w-0 items-center gap-1 rounded-sm pr-1 align-middle hover:bg-bg-3 has-[:focus-visible]:shadow-[0_0_0_2px_color-mix(in_srgb,var(--color-gold)_45%,transparent)]">
                  {words}
                  <ChevronDown size={13} aria-hidden className="shrink-0 text-text-3" />
                  <select aria-label="Which properties are shown" value={raw ? COLUMNS : personal ? MINE : section ?? ""} onChange={(e) => scope(e.target.value)} className="absolute inset-0 cursor-pointer opacity-0">
                    <option value="">All properties</option>
                    {shownForm && <option value={MINE}>My fields</option>}
                    {(shownForm?.groups ?? []).map((g) => <option key={g.name} value={g.name}>{g.name}</option>)}
                    <option value={COLUMNS}>Every column, as the table stores it</option>
                  </select>
                </label>
              );
            })()
          ) : (
            <>
              <span className="block truncate text-2xs font-medium text-text-2">Record{row?.name && <span className="ml-2 font-mono text-gold">{row.label}</span>}</span>
              {row && <span className="block truncate text-md font-semibold tracking-tight text-text-0">{row.name || row.label}</span>}
            </>
          )}
        </h2>
        {/* The fields here are the grid's own editors. The row's full editor has each field's tools (a picker by name,
            a colour, the classes as buttons, the enchant material's name, the comparison): it is one press away. */}
        {row && tie !== "close" && (() => {
          const said = editsSaid(saved);
          // Off, it keeps the keyboard and says why: a disabled button would drop both.
          return (
            <button type="button" data-form-edits={saved.state} title={edits ? "Show every field again" : said.title} aria-pressed={edits} aria-disabled={!edits && saved.count === 0 ? true : undefined} onClick={() => (edits ? setOnly(null) : saved.count > 0 && setOnly({ at: rowAt, fields: new Set(saved.fields.keys()), columns: new Set(saved.columns.keys()) }))}
              className={cx("inline-flex h-7 shrink-0 items-center gap-1 rounded-sm border px-1.5 font-mono text-xs whitespace-nowrap outline-none focus-visible:border-gold", edits ? "border-gold/60 bg-bg-4 text-gold" : saved.count > 0 ? "border-line-strong text-gold hover:bg-bg-3" : "border-transparent text-text-2")}>
              <ListFilter size={13} aria-hidden className="shrink-0" />
              {said.text.startsWith("Edits ") ? <><span className="@max-[359px]/props:sr-only">Edits </span>{said.text.slice(6)}</> : said.text}
            </button>
          );
        })()}
        {section !== null && (
          <>
            <IconButton icon={ChevronLeft} label="The group before" onClick={() => step(-1)} />
            <IconButton icon={ChevronRight} label="The next group" onClick={() => step(1)} />
            <IconButton icon={PanelsTopLeft} label="All properties again" onClick={() => scope("")} />
          </>
        )}
        {shownForm && p.docked && row && tie !== "close" && section === null && (
          <IconButton icon={ListChecks} data-form-mine active={personal} aria-pressed={personal} label={personal ? "Show all properties again (a right-click chooses My fields)" : "My fields: only the fields you chose, in your order (a right-click chooses them)"}
            onClick={() => scope(personal ? "" : MINE)} onContextMenu={(e) => (e.preventDefault(), setCustomizing(true))} />
        )}
        {row && tie !== "close" && (
          <button type="button" data-form-find aria-pressed={findShown} aria-keyshortcuts="Control+Shift+F" title="Find a property by its name (Ctrl+Shift+F)" onClick={() => (findShown && query === "" ? setFinding(false) : find())}
            className={cx("inline-flex h-7 shrink-0 items-center gap-1 rounded-sm border px-1.5 text-xs outline-none focus-visible:border-gold", findShown ? "border-gold/60 bg-bg-4 text-text-0" : "border-transparent text-text-1 hover:bg-bg-3 hover:text-text-0")}>
            <Search size={13} aria-hidden className="shrink-0" />
            <span className="@max-[359px]/props:sr-only">Find</span>
          </button>
        )}
        {shownForm && section === null && !personal && !edits && query.trim() === "" && row && tie !== "close" && (() => {
          const kind = groupsOf(info.tableId, p.rows.list);
          const some = anyGroupOpen(kind, shownForm.groups);
          return <IconButton icon={some ? ChevronsDownUp : ChevronsUpDown} label={some ? "Close every group" : "Open every group"} data-form-fold onClick={() => (setGroupsOpen(kind, shownForm.groups, !some), redraw((n) => n + 1))} />;
        })()}
        {p.editor && row && tie !== "close" && (
          p.docked
            ? <IconButton icon={SquarePen} data-form-editor label="Open this row's full editor: every field with its tools, its picture and model, and the comparison with other rows (a double-click on the row does the same)" onClick={p.editor} />
            : (
              <Button tone="ghost" icon={SquarePen} className="h-7! shrink-0 px-2!" title="Open this row's full editor: every field with its tools, its picture and model, and the comparison with other rows (a double-click on the row does the same)" onClick={p.editor}>
                Open editor
              </Button>
            )
        )}
        {formed && tie !== "close" && !p.docked && (
          <IconButton
            icon={raw ? LayoutList : Columns3}
            label={raw ? "Show the row's own groups" : "Show every column under its own name, as the table stores it"}
            aria-pressed={raw}
            onClick={() => (raw ? byColumns.delete(listKey) : byColumns.add(listKey), redraw((n) => n + 1))}
          />
        )}
        {!p.docked && <IconButton icon={X} label="Close the record panel" onClick={p.onClose} />}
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
        <div className={cx("relative mx-4 mt-3 flex shrink-0 items-center", !findShown && "hidden")}>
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
        <div ref={fields} className="mt-2 min-h-0 flex-1 scroll-pt-10 overflow-y-auto pb-3">
          {shownForm && p.docked && tie !== "close" && <LoadoutDock fields={shownForm.fields} get={shownForm.get} was={saved.fields} unsaved={saved.state === "new" ? "new" : saved.state === "unread" ? "unread" : null} peers={row ? { info, list: p.rows.list, row, columns, revision: p.revision } : undefined} onReveal={reveal} />}
          {my && (
            <div data-my-fields className="mx-4 mt-3 flex items-center gap-2 text-xs text-text-2">
              <b className="text-base font-semibold tracking-tight text-text-0">My fields</b>
              <span className="min-w-0 flex-1 truncate">{my.group.count === 0 ? "None of them is on this row" : my.missing > 0 ? `${my.missing} more on other kinds of row` : ""}</span>
              <Button tone="ghost" icon={SlidersHorizontal} className="h-7! shrink-0 px-2!" title="Choose the fields and their order" onClick={() => setCustomizing(true)}>Customize</Button>
            </div>
          )}
          {!order.length && !formGroups.length && !reading && <p role="status" className="py-4 text-center text-xs text-text-2">No matching fields</p>}
          {form === "unread" && <p role="status" className="mx-4 mb-2 text-xs text-warn">A part of this row could not be read, so its own groups are not shown: these are its columns.</p>}
          {shownForm && (
            <FormGroups
              info={info} form={shownForm} groups={formGroups} searching={query.trim() !== "" || edits} row={row} columns={columns} rows={p.rows} run={run} iconField={p.iconField} pick={p.pick}
              editor={tie !== "close" ? p.editor : null} more={tie !== "close" ? p.more : undefined} onSession={setTyping} announce={p.announce} toast={p.toast} was={saved.fields} wasShown={edits} single={section !== null || personal} onIsolate={p.docked ? scope : undefined}
            />
          )}
          {my && (
            <div className="mx-4 mt-1">
              <Button tone="ghost" icon={List} className="h-7! px-2!" data-my-all onClick={() => scope("")}>Show all properties</Button>
            </div>
          )}

          {groups.map((g) => (
            <section key={g.name} className="border-t border-line/75 px-4 pb-[15px]">
              <h3 className="sticky top-0 z-[1] flex h-[39px] items-center gap-2 bg-bg-0 text-base font-semibold tracking-tight text-text-0">
                {g.name}
                <span aria-hidden className="flex-1" />
                <span className="font-mono text-2xs font-normal text-text-3">{g.cols.length}</span>
              </h3>
              <dl className="grid grid-cols-[minmax(0,34%)_minmax(0,1fr)] items-start gap-x-[9px] gap-y-[9px] text-base">
                {g.cols.map((si) => {
                  const c = columns[si];
                  const cell = row.cells[si];
                  if (!c || !cell) return null;
                  const shown = cellDisplay(cell);
                  const drill = DRILL.includes(cell.kind);
                  const here = edit?.si === si ? edit : null;
                  const was = saved.columns.get(c.key);
                  return (
                    <Fragment key={si}>
                      <dt id={`${id}-k${si}`} className={cx("truncate py-[7px] text-text-2 has-[+dd:focus-within]:text-gold", !c.title && "font-mono")} title={[[columnName(c), c.note].filter(Boolean).join(": "), was !== undefined && `Saved: ${was === "" ? "(empty)" : was}`].filter(Boolean).join(". ")}>
                        {c.title ?? c.key}{was !== undefined && <><span className="sr-only">, not as last saved</span><span aria-hidden data-form-edited className="ml-1.5 inline-block size-[6px] rounded-full bg-gold align-middle" /></>}
                      </dt>
                      <dd className={cx("min-w-0", here?.multiline && "col-span-2 min-h-24")} data-panel-editor={here ? "" : undefined}>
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
                              // A value's name (CellLabel) is one line in the grid; here it wraps with the value, so a long one never widens the panel.
                              "min-h-[33px] w-full rounded-xs border border-transparent px-2 py-[6px] text-left break-words whitespace-pre-wrap outline-none [&_.truncate]:whitespace-normal hover:border-line-strong focus:border-gold focus:shadow-[0_0_0_2px_color-mix(in_srgb,var(--color-gold)_25%,transparent)]",
                              (drill || (cell.editable && info.editable)) && "border-text-0/5 bg-[var(--well)]",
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
                        {!here && edits && <p data-form-was className="mt-0.5 truncate text-xs text-text-2" title={was}>{was === undefined ? "As saved" : `Saved: ${was === "" ? "(empty)" : was}`}</p>}
                        {!here && p.more?.[c.key] && cell.editable && info.editable && tie !== "close" && (
                          <button type="button" data-field-action={c.key} className="mt-1 min-h-6 text-left text-xs text-gold hover:underline focus-visible:underline" title={p.more[c.key]!.title} onClick={p.more[c.key]!.run}>
                            {p.more[c.key]!.label}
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
      {/* Under the fields while the row is not as saved: where the change goes, and the table's save (RowFooter.tsx). */}
      {footer ? (
        <RowFooter said={footer} shown={edits} onSave={p.save!.run} home={footerGone}
          onShow={() => setOnly(edits ? null : { at: rowAt, fields: new Set(saved.fields.keys()), columns: new Set(saved.columns.keys()) })} />
      ) : footerKept ? <div data-row-footer="reading" aria-hidden className="h-10 flex-none border-t border-line bg-bg-1" /> : null}
      {trying && row && (ownForm ? (
        <TryEdit key={rowAt} info={info} list={p.rows.list} count={p.rows.count} row={row} columns={columns} typeName={typeName} form={ownForm} saved={saved.state === "same" || saved.state === "known" ? saved.formFields : null}
          client={client} table={tableTitle(info)} run={run} onClose={closeTrial} home={p.focusGrid} guided={trialGuided} onUndo={p.undo} onReview={() => (closeTrial(), void runCommand("review.all"))} />
      ) : (
        <section data-trial="reading" aria-label="Edit preview" onKeyDown={(e) => e.key === "Escape" && (e.preventDefault(), e.stopPropagation(), closeTrial())} className="absolute inset-0 z-[3] flex flex-col items-start gap-3 bg-bg-0 p-4">
          <p role="status" aria-busy={read === "reading" || undefined} className="text-sm text-text-1">{read === "reading" ? "This row's fields are being read…" : "This row's own fields could not be read, so no value can be tried on them."}</p>
          <Button onClick={closeTrial}>Close</Button>
        </section>
      ))}
      {takesRow && <ValuesDrop tableId={info.tableId} editable={info.editable} />}
      {parting && parts && <PartDetails shown={parts} />}
    </aside>
    {/* Beside the panel, not in it: the panel's own Escape (back to the grid) is not this window's. */}
    {customizing && shownForm && (
      <MyFieldsDialog groups={shownForm.groups} chosen={chosenOf(keptFields)} onClose={() => setCustomizing(false)}
        onApply={(list) => {
          keepFields(typeName, list);
          setCustomizing(false);
          scope(MINE);
        }} />
    )}
    </>
  );
}
