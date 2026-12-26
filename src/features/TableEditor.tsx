// The table editor. Documents live in Rust: this screen asks for pages of cells and sends typed text back. Every edit is
// checked there against the value's type and the client's rules; nothing is written to disk until Save (or auto-save).

import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, type RowView, type ColumnView, type Step, type TableInfo } from "../lib/api";
import { isCharacterFile } from "../lib/tableNames";
import { useApp } from "../stores/app";
import { FileHeader } from "./table/FileHeader";
import { StepsKept, typingIn } from "./table/StepsKept";
import { clientKey } from "../lib/drafts";
import { FilterChips } from "./table/FilterChips";
import { Grid, type GridProps } from "./table/Grid";
import { TileView } from "./table/TileView";
import { IssuesPanel } from "./table/IssuesPanel";
import { useIssues } from "./table/useIssues";
import { LocationBar } from "./table/LocationBar";
import { Toolbar, type ToolbarProps } from "./table/Toolbar";
import { nextSort } from "./table/sort";
import { useAnnounce } from "./table/Announcer";
import { useClipboard } from "./table/useClipboard";
import { rowSpan, select } from "./table/selection";
import { useCellEdit } from "./table/useCellEdit";
import { useSelection } from "./table/useSelection";
import { useFind } from "./table/useFind";
import { useRowIdentity } from "./table/useRowIdentity";
import { useRowIndexes } from "./table/useRowIndexes";
import { useSel } from "./table/useSel";
import { useTileMode } from "./table/useTileMode";
import { stopCompare, useCompared } from "./table/compared";
import { backFrom, cellPath as cellPathOf, NAMED_NUMBER_COL, NUMBER_COL, stepsEqual, TIGHT, WORD, type Editing } from "./table/common";
import { useReplace, type BatchOpen } from "./table/useReplace";
import { DENSITY, dropColumn, ROW_HEAD, setWidth } from "./table/layout";
import { useNpcAsk } from "./table/npcAsk";
import { useChange, WAIT } from "./table/useChange";
import { useFocusRow } from "./table/useFocusRow";
import { lastPath, useAskedList, usePlace } from "./table/usePlace";
import { useColumns } from "./table/useColumns";
import { useGrid } from "./table/useGrid";
import { useContextMenu } from "./table/useMenuActions";
import { useViews } from "./table/useViews";
import { useIconAtlases } from "./table/IconSprite";
import { useVirtualGrid } from "./table/useVirtualGrid";
import { QUICK_LISTS, viewKey } from "./table/views";
import { useTableActions } from "./table/useTableActions";
import { useSave } from "./table/useSave";
import { materialNames, RecordPanel } from "./table/RecordPanel";
import { useRecordPanel } from "./table/useRecordPanel";
import { useTransfer } from "./table/useTransfer";
import { stagedList, usePick } from "./table/usePick";
import { useShortcuts } from "./table/useShortcuts";
import { useStage, type Stage } from "./table/useStage";
import { useRecordEditor } from "./record/useRecordEditor";
import { Database } from "lucide-react";
import { Button } from "../components/ui/primitives";
import { PAIRED } from "./legacy/pairedTables";
const BatchDialog = lazy(() => import("./table/BatchDialog"));
const QuickBar = lazy(() => import("./table/QuickBar"));
// An old client's items, item mall, monsters and skills beside the old server's database.
const DbSync = lazy(() => import("./legacy/DbSync"));
const DbMarks = lazy(() => import("./legacy/DbMarks"));
const NpcNumbers = lazy(() => import("./table/NpcNumbers"));
const ChangedFields = lazy(() => import("./table/ChangedFields"));
const NO_COLUMNS: ColumnView[] = [];
type Scroller = Pick<ReturnType<typeof useVirtualGrid>, "scrollToCell" | "scrollToRow">;
const LISTS = ["tables", "structs", "scalars", "strings", "array"];

/** `stage`: a page shown instead of the toolbar, location bar and grid while `on`; it edits through the same queue. */
export function TableEditor({ tableId, stage }: { tableId: number; stage?: Stage }) {
  const info = useApp((s) => s.tables[tableId]);
  if (!info) return null;
  return <Editor key={tableId} info={info} stage={stage} />;
}

function Editor({ info, stage }: { info: TableInfo; stage: Stage | undefined }) {
  const tableId = info.tableId;
  const appToast = useApp((s) => s.toast);
  const announce = useAnnounce();
  // Every message is also announced to screen readers; errors keep their toast too.
  const toast = useCallback(
    (tone: Parameters<typeof appToast>[0], text: string, sticky?: boolean) => {
      announce(text);
      return appToast(tone, text, sticky);
    },
    [appToast, announce],
  );

  const tablesRevision = useApp((s) => s.tablesRevision);
  // Find by name leaves a row to show: its list opens, and the grid filters to its key once the identity is known.
  const [focus, setFocus] = useState(() => useApp.getState().tableFocus[tableId] ?? null);
  const [path, setPath] = useState<Step[]>(() => [...(focus?.path ?? lastPath.get(tableId) ?? info.mainPath)]);
  // A new array each time: leftLists knows a list by it. The views reset the text, chips and sort for the new path.
  const navigate = (next: Step[]) => setPath([...next]);
  const [adding, setAdding] = useState<string | null>(null);
  const [revision, setRevision] = useState(0);
  const { sel, selRef, setSel } = useSel();
  const [editing, setEditing] = useState<Editing | null>(null);
  if (editing) typingIn(editing, tableId);
  const [batchOpen, setBatchOpen] = useState<BatchOpen>(false), [dbOpen, setDbOpen] = useState(false), [changesOpen, setChangesOpen] = useState(false), [grades, setGrades] = useState(false);
  const npcAsk = useNpcAsk((s) => s.ask);
  const other = useCompared((s) => s.names[tableId]);
  const paired = useApp((s) => !!s.archives[info.archiveId]?.client) && info.editable && Object.hasOwn(PAIRED, info.schemaId);
  const filterRef = useRef<HTMLInputElement>(null);

  // The view state (typed filter, chips, sort, density, column layout) lives in the active view of this list. The view
  // (and erase) is given the columns, the identity field and the key fields only once the head belongs to the path shown.
  const [known, setKnown] = useState<{ columns: ColumnView[]; identityField: string | null; protectedFields: string[] | null }>({ columns: NO_COLUMNS, identityField: null, protectedFields: null });
  const views = useViews({ info, path, ...known, toast });
  const { text, setText, focus: focusView, filter, chips, setChips, sort, setSort, density, setDensity, setColumnLayout: setLayout } = views;
  const quick = QUICK_LISTS.find((l) => l === viewKey(info.schemaId, path));
  const ownChips = quick ? chips.filter((c) => !c.quick) : chips; // the quick bar shows its own
  const rowHeight = DENSITY[density];
  const sortKeys = sort;
  const { head, error, row, load, labelled, loaded, names, seen } = useGrid(tableId, path, filter, sortKeys, revision, tablesRevision, info.schemaId === "ITEM" ? info.archiveId : undefined);
  useEffect(() => {
    const here = head && stepsEqual(head.path, path) && LISTS.includes(head.kind);
    const id = here ? head.identity : null;
    const next = { columns: here ? head.columns : NO_COLUMNS, identityField: id && "field" in id ? id.field : null, protectedFields: here ? head.protectedFields : null };
    setKnown((k) => (k.columns === next.columns && k.identityField === next.identityField && k.protectedFields?.join() === next.protectedFields?.join() ? k : next));
  }, [head, path]);
  const isList = head ? LISTS.includes(head.kind) : false;
  const columns = head?.columns ?? NO_COLUMNS;
  const layout = useMemo(() => views.layoutFor(columns), [views.layoutFor, columns]); // eslint-disable-line react-hooks/exhaustive-deps
  const total = head?.matched ?? 0;
  const scrollRef = useRef<HTMLDivElement>(null);
  const rp = useRecordPanel(tableId, scrollRef, isCharacterFile(info.schemaId));
  const inspect = isList ? rp.inspect : null; // no record panel in the map inspector or a record view
  const { display, widths, pinnedCount, offsets, groups, fit } = useColumns({ columns, typeName: head?.typeName ?? "", isList, layout, setLayout, labelled: labelled.columns, loaded });
  const displayKey = display.join();
  const bounds = useMemo(() => ({ rows: total, cols: display.length }), [total, display.length]);
  const tm = useTileMode(views, isList, stagedList(info, head));
  const hasNames = isList && labelled.names;
  const numberCol = layout.widths[ROW_HEAD] ?? (hasNames ? NAMED_NUMBER_COL : NUMBER_COL) + (isList && head?.iconField ? 40 : 0) + (head?.rows.some((r) => r.form) ? 60 : 0); // dragged, or fits a sprite or a model row's form
  useIconAtlases(tableId); // one atlas fetch per file and client index, kept across tab switches; failures asked again when archives change
  // Selected rows: counts come from the block extents; the rows themselves are only listed when an operation runs.
  const span = useMemo(() => (sel && isList ? rowSpan(sel, bounds) : { count: 0, min: 0, max: -1 }), [sel, isList, total, display.length]);
  const rowIndexes = useRowIndexes({ tableId, path, filter, sort: sortKeys, sel, count: span.count, bounds, revision, tablesRevision, names });

  // Scrolling re-renders only GridHost and the grid: the virtualizer lives there, and lends its scroll calls through a ref.
  const scroller = useRef<Scroller | null>(null);
  const scrollToCell = useCallback((r: number, c: number) => scroller.current?.scrollToCell(r, c), []);
  const scrollToRow = useCallback((r: number, align?: "auto" | "center") => scroller.current?.scrollToRow(r, align), []);

  // Find by name: the row's key in the identity field filters the grid to it; a list without a key field has no
  // filter for one row, so its position is selected and scrolled to instead.
  const rowIdentity = useRowIdentity({ tableId, path, filter, sort: sortKeys, bounds, names });
  const change = useChange({ tableId, setRevision, selRef, setSel, rowIdentity, toast });
  const { busy, setBusy, inFlight} = change;
  const { showRow } = useFocusRow({ tableId, focus, setFocus, head, row, path, navigate, toast, isList, viewsReady: views.ready, focusView, display, displayKey, text, filter, sort, revision, sel, setSel, setEditing, scrollToRow, focusGrid: () => scrollRef.current?.focus({ preventScroll: true }) });
  const st = useStage({ stage, info, path, navigate, filter, sort, revision, sel, selRef, setSel, row, change, showRow, setFocus });
  const { run } = st;
  usePlace({ tableId, path, head, filter, sort, row, focus, scrollRef, selRef, setSel, toast, stage: st }); // after useFocusRow, which clears the selection

  // The right drawer shows the selection of the table in front (features/drawer): told here, with the table's own row
  // and columns as it read them, and taken back when the table closes.
  // Only what is of the list shown: while another list's rows are on their way, its columns are not this one's.
  const settled = !!head && stepsEqual(head.path, path) && known.columns === head.columns;
  const picked = sel && isList && settled ? row(sel.active.row) : undefined;
  const listCount = settled ? head.count : 0;
  useEffect(() => {
    useApp.getState().selectRows(tableId, { list: path, rows: span.count, count: listCount, row: picked, columns: known.columns, identityField: known.identityField });
  }, [tableId, path, span.count, listCount, picked, known.columns, known.identityField]);
  useEffect(() => {
    return () => useApp.getState().selectRows(tableId, null);
  }, [tableId]);

  const cellPath = (r: RowView, c: ColumnView): Step[] => cellPathOf(path, isList, r, c);

  useAskedList(tableId, path, navigate, views.ready, focusView);
  const backTo = backFrom(path, info.mainPath, info.lists.map((l) => l.field));
  const back = () => {
    if (!backTo) return;
    navigate(backTo);
    scrollRef.current?.focus({ preventScroll: true }); // the Back button is gone at the top
  };

  const gridTemplate = isList ? `${numberCol}px ${widths.map((w) => `${w}px`).join(" ")}` : "260px minmax(320px, 1fr)";
  const gridWidth = isList ? numberCol + offsets.total : undefined;

  const { undo, redo, revert, take, insertRow, insertAt, insertKey, createRow, deleteKey, removeRows, setCodePage } = useTableActions({
    info,
    path,
    navigate,
    rowIndexes, seen,
    selectRow: async (index, open) => {
      const [p] = await api.tablePositions(tableId, path, filter, sortKeys, [index]).catch(() => []);
      if (open) rec.openAt?.(index); // a created row's editor, also when the filter hides it
      if (p == null) return false;
      setSel(select({ row: p, col: 0 }));
      scrollToRow(p);
      return true;
    },
    grow: () => ({ canGrow, identity, canRemove, count: head?.count ?? 0, active: sel ? (row(sel.active.row)?.index ?? null) : null }),
    setRevision,
    run,
  });
  const tr = useTransfer({ info, path, filter, sort, display, total, count: head?.count ?? 0, sel, bounds, names, ...known, columns, busy, run, toast });
  const typing = editing !== null || rp.editing || st.typing;
  const issues = useIssues({ info, typing, navigate: st.on ? () => undefined : navigate, setFocus: st.goTo, toast });
  const save = useSave({ info, editing: typing, inFlight, setBusy, showIssues: issues.check, toast });
  const saveNow = () => {
    if (inFlight.current) toast("warn", WAIT);
    else if (info.editable && (useApp.getState().tables[tableId]?.state.dirty || useApp.getState().pending[clientKey(tableId)])) void save.stage(); // the store: a value may have been written just now
  };

  const { commit, cancelEdit, startEdit, toggle, clear, erase } = useCellEdit({
    info,
    path,
    filter,
    sortKeys,
    sel,
    setSel,
    bounds,
    rows: head?.count,
    columns,
    protectedFields: known.protectedFields,
    display,
    row, names, seen,
    cellPath,
    navigate,
    setEditing,
    scrollRef,
    tiles: tm.tiles !== null,
    scrollTo: scrollToCell,
    run,
    toast,
    announce,
  });

  const sc = useShortcuts();
  const pk = usePick({ info, path, head, display, sel, rowAt: row, run, toast, announce, focusGrid: () => scrollRef.current?.focus({ preventScroll: true }), rowIndexes });
  const rec = useRecordEditor({
    info, head, path, filter, sort, models: pk.stage, drops: pk.drops, display, row, rowIndexes, run, navigate, toast, announce,
    onShow: (p) => (setSel(select({ row: p, col: selRef.current?.active.col ?? 0 })), scrollToRow(p)),
    focusGrid: () => scrollRef.current?.focus({ preventScroll: true }),
  });
  const identity = head?.identity ?? null;
  const canGrow = !!(info.editable && head?.growable && isList);
  const positionLocked = identity?.by === "position" || identity?.by === "idIsPosition";
  // With no filter or sort a row's position is its index, so the end-only rule can be checked on positions.
  const canRemove =
    canGrow &&
    span.count > 0 &&
    sel?.mode !== "cols" &&
    (!positionLocked || (span.min >= (head?.count ?? 0) - span.count && !filter && !sort.length));

  const { copy, cut, copyRecords, pasteText, pasteRecordsText, armPasteNew } = useClipboard({ info, columns, insertAt, path, filter, sortKeys, sel, bounds, display, names, seen, scrollRef, clear, run, toast });
  const menu = useContextMenu({
    info, path, isList, typeName: head?.typeName ?? "", identity, canGrow, canRemove, sel, rowCount: span.count, sort, tiles: tm.tiles !== null, scrollRef, pick: pk.pick, pickKind: pk.kind, openModel: pk.openModel, models: pk.models, rowFiles: pk.rowFiles, glb: pk.glb, drops: pk.drops, uses: pk.uses,
    columns, display, bounds, row, columnLayout: layout, setColumnLayout: setLayout, fit, setSel, setSort, setAdding,
    startEdit, copy, cut, copyRecords, pasteText, pasteRecordsText, clear, erase, insertRow, removeRows, openBatch: (materials) => setBatchOpen(materials ? "materials" : true), inspect, editRow: rec.open, toast, compareItems: rec.compare,
  });
  const rep = useReplace({ info, head, usable: isList && !st.on, columns, display, sel, total, selected: span.count, filter, rowIndexes, opened: batchOpen, open: setBatchOpen, toast });
  const { findNext } = useFind({ tableId, path, filter, sort: sortKeys, display, head, names, tiles: tm.tiles !== null, selRef, setSel, scrollToCell, toast, announce, uncommitted: text !== views.expr, commitNow: () => views.setTextNow(text) });
  const { onCellDown, onRowDown, onCellEnter, onTileDown, onTileOpen, onTileEnter } = useSelection({
    sel,
    setSel,
    editing,
    bounds,
    isList,
    scrollRef,
    filterBox: filterRef,
    rowHeight,
    scrollTo: scrollToCell,
    tiles: tm.tiles, tileStep: tm.step,
    openRow: (row) => (tm.column ? rp.inspect() : (tm.setMode("grid"), showRow(row))),
    editRow: rec.open,
    startEdit,
    toggle,
    clear,
    openMenu: menu.openKey,
    copy,
    cut,
    armPasteNew,
    global: {
      undo,
      redo,
      save: saveNow,
      find: () => filterRef.current?.focus(), replace: rep.open,
      shortcuts: sc.show,
      back,
      findNext: st.on ? () => undefined : findNext,
    },
    record: { inspect: () => inspect?.(), pick: () => pk.pick(), model: pk.openModel, insert: insertKey, deleteRows: deleteKey, erase },
  });

  const toggleSort = (key: string, additive: boolean) => {
    if (isList) setSort((s) => nextSort(s, key, additive));
  };

  const bar: ToolbarProps = {
    info, head, isList, busy, total, selectedCount: span.count, near: sel ? row(sel.active.row) : undefined, text, setText, filterSaid: views.problemOf(head?.filterProblems), filterRef, filtered: filter !== "", filterOpen: adding !== null,
    toggleFilter: () => setAdding((a) => (a === null ? "" : null)),
    canGrow, canRemove, positionLocked, undo, redo, insertRow, insertKey: () => void insertKey(), seen, create: (like, form, read) => void (form ? createRow(form, read) : insertKey(like, true)), createNumbered: (open, at, key) => insertRow(false, at, undefined, open, key), removeRows, openBatch: () => setBatchOpen(true),
    openExport: tr.openExport, openImport: tr.openImport, showShortcuts: sc.show, setCodePage, density, setDensity,
    cols: { columns, layout, setLayout, groups, fit }, views, tileMode: tm, record: rp,
  };

  return (
    <div className="@container flex h-full min-h-0 flex-col">
      <FileHeader
        {...bar} isList={isList && !st.on} path={path} navigate={navigate} status={save.status} autoSave={save.autoSave} autoSaveLocked={save.autoSaveLocked} setAutoSave={save.setAutoSave}
        onValidate={issues.check} showChanges={() => setChangesOpen(true)} onStage={() => save.stage()} copying={save.copying} setCopying={save.setCopying}
        grades={grades} setGrades={setGrades} run={run}
      />
      <StepsKept info={info} run={run} toast={toast} saveCopy={() => save.setCopying(true)} />
      {st.body({ save: saveNow, undo, redo, shortcuts: sc.show }) ?? <>
      <Toolbar
        {...bar}
        tools={<>{stage?.tools}{paired && <Button tone="ghost" icon={Database} className={TIGHT} onClick={() => setDbOpen(true)} title="Database: this table beside the old server's database"><span className={WORD}>Database</span></Button>}{paired && <Suspense fallback={null}><DbMarks tableId={tableId} archiveId={info.archiveId} revision={info.state.revision} onOpen={() => setDbOpen(true)} /></Suspense>}</>}
        quick={quick && <Suspense fallback={<div className="flex-1" />}><QuickBar tableId={tableId} list={quick} chips={chips} setChips={setChips} archiveId={info.archiveId} itemTypes={info.itemTypes} onGrades={quick === "ITEM:items" && info.editable ? () => setGrades(true) : null} /></Suspense>}
      />

      {isList && (ownChips.length > 0 || adding !== null) && <FilterChips columns={columns} chips={ownChips} setChips={(c) => setChips([...chips.filter((x) => !ownChips.includes(x)), ...c])} adding={adding} setAdding={setAdding} />}

      <LocationBar info={info} head={head} path={path} error={error} navigate={navigate} backTo={backTo} back={back} />

      <div className="flex min-h-0 flex-1">
      {tm.tiles !== null ? (
        <TileView column={tm.column} columns={columns} info={info} head={head} scrollRef={scrollRef} title={info.title} gridId={tm.gridId} total={total} row={row} load={load} sel={sel} bounds={bounds} search={head?.search ?? []} onPerRow={tm.onPerRow} onTileDown={onTileDown} onTileOpen={onTileOpen} onTileEnter={onTileEnter} onMenu={menu.onMenu} sort={sort} setSort={setSort} showChanges={() => setChangesOpen(true)} chips={chips} setChips={setChips} />
      ) : (
      <GridHost
        scroller={scroller}
        keepRows={[editing?.row, sel?.active.row]}
        keepCols={[editing?.col, sel?.active.col]}
        load={load}
        info={info}
        head={head}
        scrollRef={scrollRef}
        rowHeight={rowHeight}
        total={total}
        isList={isList}
        columns={columns}
        labelled={labelled.columns}
        display={display}
        widths={widths}
        pinnedCount={pinnedCount}
        offsets={offsets}
        numberCol={numberCol}
        resizeColumn={(key, px) => setLayout((l) => setWidth(l, key, px))}
        fitColumn={(key) => fit([key])} dropColumn={(key, over) => setLayout((l) => dropColumn(l, columns.map((c) => c.key), key, over))}
        gridWidth={gridWidth}
        gridTemplate={gridTemplate}
        hasNames={hasNames}
        sort={sort}
        toggleSort={toggleSort}
        row={row}
        sel={sel}
        bounds={bounds}
        editing={editing}
        cancelEdit={cancelEdit}
        onCellDown={onCellDown}
        onRowDown={onRowDown}
        onCellEnter={onCellEnter}
        onMenu={menu.onMenu}
        startEdit={startEdit}
        editRow={rec.open}
        commit={commit}
        navigate={navigate}
        cellPath={cellPath}
      />
      )}
      {(rp.open || tm.column) && inspect && (
        <RecordPanel
          info={info} row={sel ? row(sel.active.row) : undefined} waiting={!!sel && sel.active.row < total && !row(sel.active.row)} stage={pk.stage && !tm.column} docked={tm.column} ways={{ model: pk.openModel, icon: !!head?.iconField, grid: () => (tm.setMode("grid"), sel && showRow(sel.active.row, true)), menu: (e) => sel && menu.onMenu(e, "row", sel.active.row, sel.active.col), show: (index) => void api.tablePositions(tableId, path, filter, sortKeys, [index]).then(([at]) => (at == null ? toast("info", "That row is not among the rows shown: clear the filter to go to it") : showRow(at)), () => toast("error", "That row could not be looked up in the list shown. Try again")), run, models: pk.canModel }} revision={tablesRevision} columns={columns} head={head} identityField={known.identityField} search={head?.search ?? []}
          rows={{ list: path, count: head?.count ?? 0 }} run={run} pick={pk.pick} iconField={head?.iconField} cellPath={cellPath} navigate={navigate} panelRef={rp.ref}
          onClose={rp.close} onEditing={rp.setEditing} focusGrid={rp.focusGrid} announce={announce} toast={toast} save={{ run: () => void save.stage(), busy }} undo={undo} editor={rec.open && sel ? () => rec.open?.(sel.active.row) : null} more={materialNames(head?.typeName ?? "", columns, () => setBatchOpen("materials"))}
        />
      )}
      </div>
      </>}

      {menu.layer}{tr.layer}{pk.layer}{rec.layer}{sc.layer}
      {issues.panel && <IssuesPanel {...issues.panel} />}
      {(changesOpen || other) && (
        <Suspense fallback={<div aria-busy="true" />}><ChangedFields key={other} info={info} other={other} grid={!st.on} navigate={navigate} setFocus={st.goTo} revert={other ? take : revert} onClose={() => (setChangesOpen(false), stopCompare(tableId), scrollRef.current?.focus({ preventScroll: true }))} /></Suspense>
      )}
      {npcAsk?.tableId === tableId && <Suspense fallback={<div aria-busy="true" />}><NpcNumbers ask={npcAsk} run={run} /></Suspense>}
      {dbOpen && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading the database" />}>
          <DbSync tableId={tableId} archiveId={info.archiveId} onClose={() => setDbOpen(false)} />
        </Suspense>
      )}
      {batchOpen && head && (
        <Suspense fallback={<div role="dialog" aria-busy="true" aria-label="Loading Batch edit" />}>
        <BatchDialog
          materials={batchOpen === "materials"} {...rep.dialog}
          busy={busy}
          tableId={tableId}
          path={path} filter={filter}
          names={names()}
          seen={seen}
          run={run}
          toast={toast}
          onClose={() => setBatchOpen(false)}
        />
        </Suspense>
      )}
    </div>
  );
}

type GridHostProps = Omit<GridProps, "items" | "cols" | "totalSize"> & {
  scroller: { current: Scroller | null };
  keepRows: (number | undefined)[];
  keepCols: (number | undefined)[];
  load: (page: number) => void;
};

/** The grid with its virtualizer: the row and column being edited and the active ones stay rendered however far the view
 *  scrolls (an editor must never unmount mid-edit, and the active cell is what aria-activedescendant names). */
function GridHost({ scroller, keepRows, keepCols, load, ...p }: GridHostProps) {
  const { rows: items, totalHeight, cols, scrollToCell, scrollToRow } = useVirtualGrid({
    scrollRef: p.scrollRef, isList: p.isList, total: p.total, rowHeight: p.rowHeight, keepRows, widths: p.widths, pinnedCount: p.pinnedCount, numberCol: p.numberCol, keepCols, load,
  });
  const mine = useRef<Scroller | null>(null);
  mine.current = scroller.current = { scrollToCell, scrollToRow };
  // Lent again after StrictMode's trial unmount; none while the tile view (which scrolls itself) is shown.
  useEffect(() => ((scroller.current = mine.current), () => void (scroller.current = null)), [scroller]);
  return <Grid {...p} items={items} cols={cols} totalSize={totalHeight} />;
}
