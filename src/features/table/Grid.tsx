import { useEffect, useId, useMemo, useRef, type CSSProperties, type RefObject } from "react";
import type { VirtualItem } from "@tanstack/react-virtual";
import { ArrowDown, ArrowUp, Info } from "lucide-react";
import type { ColumnView, GridView, RowView, SortKey, Step, TableInfo } from "../../lib/api";
import { cx } from "../../components/ui/primitives";
import { atRight, type Editing } from "./common";
import { GridRow, type RowHandlers } from "./GridRow";
import { ROW_HEAD, wheelAcross, type Offsets } from "./layout";
import { useHeaderDrag } from "./useHeaderDrag";
import type { OnMenu } from "./useMenuActions";
import { rowSelection, type Bounds, type Selection } from "./selection";
import { usePinnedRows } from "../record/usePinnedRows";

export interface GridProps {
  info: TableInfo;
  head: GridView | null;
  scrollRef: RefObject<HTMLDivElement | null>;
  items: VirtualItem[];
  /** Display positions of the rendered columns (pinned first, then the visible window). */
  cols: number[];
  totalSize: number;
  rowHeight: number;
  total: number;
  isList: boolean;
  columns: ColumnView[];
  /** Schema indexes of the columns whose cells have a name beside their value. */
  labelled: Set<number>;
  /** Schema index of each displayed column, in display order (pinned first). */
  display: number[];
  pinnedCount: number;
  offsets: Offsets;
  numberCol: number;
  /** Drag-resize and double-click fit of a column's header edge, by key. */
  resizeColumn: (key: string, px: number) => void;
  fitColumn: (key: string) => void;
  /** A column's header dropped on another's, by key. */
  dropColumn: (key: string, over: string) => void;
  widths: number[];
  gridWidth: number | undefined;
  gridTemplate: string;
  hasNames: boolean;
  sort: SortKey[];
  toggleSort: (key: string, additive: boolean) => void;
  row: (i: number) => RowView | undefined;
  sel: Selection | null;
  bounds: Bounds;
  editing: Editing | null;
  cancelEdit: (e: Editing, warn?: string, typed?: boolean) => void;
  onCellDown: (e: React.MouseEvent, position: number, col: number) => void;
  onRowDown: (e: React.MouseEvent, position: number) => void;
  onCellEnter: (position: number, col: number, buttons: number) => void;
  /** Right-click or the menu key: the context menu of a cell, row number or header (col: display position). */
  onMenu: OnMenu;
  startEdit: (position: number, col: number) => void;
  /** Double-click: the record editor, where the list has one; else the cell is edited. */
  editRow: ((position: number, col?: number) => void) | null;
  commit: (e: Editing, text: string, dRow: number, dCol: number, blur?: boolean) => Promise<void>;
  navigate: (path: Step[]) => void;
  cellPath: (r: RowView, c: ColumnView) => Step[];
}

const NO_WORDS: string[] = [];

export function Grid(p: GridProps) {
  const { info, head, scrollRef, items, cols, totalSize, total, isList, columns, display, pinnedCount, offsets, numberCol, gridWidth, gridTemplate, hasNames, sort, toggleSort } = p;
  const { row, sel, bounds, editing } = p;
  const gridId = useId();
  // The list's pinned rows (Quick Edit's "Pinned", the star of the record view): each has its star here too.
  const pins = usePinnedRows(info, head);
  const starred = (r: RowView | undefined): boolean => isList && pins.can && !!r && pins.has(r);
  const { drag, press } = useHeaderDrag(p.dropColumn);
  // The rows read the latest handlers through one stable ref, so a new function each render never re-renders them.
  const handlers = useRef<RowHandlers>(p);
  handlers.current = p;
  // Not React's onWheel: React's wheel listener is passive, so the rows would move as well.
  useEffect(() => {
    scrollRef.current!.onwheel = wheelAcross;
  }, [scrollRef]);
  const pinnedKey = offsets.left.slice(0, pinnedCount).join();
  const pinnedLeft = useMemo(() => offsets.left.slice(0, pinnedCount).map((x) => numberCol + x), [pinnedKey, numberCol]); // eslint-disable-line react-hooks/exhaustive-deps
  // aria-activedescendant must name a rendered element: keyboard moves scroll the cell in, and otherwise it is omitted.
  const activeId =
    sel && cols.includes(sel.active.col) && items.some((vi) => vi.index === sel.active.row) && row(sel.active.row)?.cells[display[sel.active.col] ?? -1]
      ? `${gridId}-cell-r${sel.active.row}-c${sel.active.col}`
      : undefined;
  // `labelled` grows in place as pages load; the memoised rows need a new array when it does.
  const labelledKey = [...p.labelled].join();
  const right = useMemo(() => columns.map((c, i) => atRight(c.kind, p.labelled.has(i) || c.named !== undefined)), [columns, labelledKey]); // eslint-disable-line react-hooks/exhaustive-deps
  const colCount = isList ? display.length + 1 : 2;
  // Pinned columns stay beside the row numbers while the rest scroll under them.
  const sticky = (hi: number): CSSProperties => ({ gridColumnStart: hi + 2, ...(hi < pinnedCount ? { position: "sticky", left: pinnedLeft[hi], zIndex: 1 } : null) });
  // hi -1: the row header, whose width is the number column's.
  const startResize = (e: React.MouseEvent, key: string, hi: number) => {
    e.preventDefault();
    e.stopPropagation();
    const x0 = e.clientX;
    const w0 = hi < 0 ? numberCol : (p.widths[hi] ?? 0);
    const move = (m: MouseEvent) => p.resizeColumn(key, w0 + m.clientX - x0);
    const up = () => {
      window.removeEventListener("mousemove", move);
      window.removeEventListener("mouseup", up);
    };
    window.addEventListener("mousemove", move);
    window.addEventListener("mouseup", up);
  };
  return (
    <div
      ref={scrollRef}
      role="grid"
      aria-label={`${info.title} table`}
      aria-rowcount={total + 1}
      aria-colcount={colCount}
      aria-multiselectable={isList}
      aria-activedescendant={activeId}
      className="group min-h-0 flex-1 overflow-auto outline-none select-none"
      tabIndex={0}
      onContextMenu={(e) => e.preventDefault()}
    >
      <div style={{ width: gridWidth, minWidth: "100%" }}>
        <div role="row" aria-rowindex={1} className="group/head sticky top-0 z-10 grid border-b border-line bg-[var(--grid-head)] shadow-[0_3px_7px_-5px_var(--edge-shadow)]" style={{ gridTemplateColumns: gridTemplate }}>
          {isList ? (
            <>
              <div role="columnheader" aria-colindex={1} className="sticky left-0 z-[3] flex items-center gap-2 overflow-hidden bg-[var(--grid-head)] px-2 py-[7px] text-right text-2xs font-semibold text-text-1 shadow-[1px_0_0_var(--color-line-strong)]">
                <span className={hasNames ? "min-w-11 shrink-0" : "flex-1"}>#</span>
                {hasNames && <span className="truncate">Record</span>}
                <div
                  aria-hidden="true"
                  title="Drag to resize the row numbers and names"
                  onMouseDown={(e) => startResize(e, ROW_HEAD, -1)}
                  className="absolute top-0 right-0 z-[2] h-full w-1.5 cursor-col-resize border-r border-transparent group-hover/head:border-line-strong hover:bg-gold/50"
                />
              </div>
              {cols.map((hi) => {
                const c = columns[display[hi] as number] as ColumnView;
                return (
                <div
                  key={c.key}
                  style={sticky(hi)}
                  role="columnheader"
                  data-col={c.key}
                  data-pinned={hi < pinnedCount}
                  aria-colindex={hi + 2}
                  aria-sort={(() => {
                    const k = sort.find((s) => s.key === c.key);
                    return k ? (k.descending ? "descending" : "ascending") : undefined;
                  })()}
                  // isolate: a resize edge scrolled under the pinned headers stays under them. The drop's color lies over the header: a
                  // pinned one's own background hides the columns under it.
                  className={cx("relative isolate flex min-w-0", hi < pinnedCount && "bg-[var(--grid-head)]", hi === pinnedCount - 1 && "border-r border-line-strong/55", drag?.key === c.key ? "[&>button]:opacity-50" : drag?.over === c.key && "after:pointer-events-none after:absolute after:inset-0 after:z-[3] after:bg-gold/25")}
                  onContextMenu={(e) => p.onMenu(e, "column", -1, hi)}
                >
                <button
                  type="button"
                  onPointerDown={(e) => press(e, c.key)}
                  onClick={(e) => toggleSort(c.key, e.shiftKey)}
                  onKeyDown={(e) => (e.key === "ContextMenu" || (e.key === "F10" && e.shiftKey)) && p.onMenu(e, "column", -1, hi)}
                  // Reversed, the title ends where its numbers end, and a sort's arrow comes before it without moving it.
                  className={cx(
                    "flex w-full min-w-0 items-center gap-1 px-3 py-[7px] text-left text-2xs font-semibold hover:bg-bg-3",
                    sel?.active.col === hi ? "bg-gold/10 text-gold shadow-[inset_0_-2px_var(--color-gold)]" : "text-text-1",
                    right[display[hi] as number] && "flex-row-reverse",
                  )}
                  title={[c.title, c.key, c.ty, c.fixedLen ? `exactly ${c.fixedLen} values` : "", c.note, c.editable ? "" : "read-only"].filter(Boolean).join(" · ")}
                >
                  <span className="truncate">{c.title ?? c.key}</span>
                  {(() => {
                    const at = sort.findIndex((k) => k.key === c.key);
                    if (at < 0) return null;
                    const SortIcon = sort[at]?.descending ? ArrowDown : ArrowUp;
                    return (
                      <>
                        <SortIcon size={12} className="shrink-0 text-gold" />
                        {sort.length > 1 && <span className="font-mono text-2xs text-gold">{at + 1}</span>}
                      </>
                    );
                  })()}
                  {c.note && <Info size={9} className="shrink-0 text-text-3" />}
                </button>
                <div
                  aria-hidden="true"
                  title="Drag to resize; double-click to fit"
                  onMouseDown={(e) => startResize(e, c.key, hi)}
                  onDoubleClick={() => p.fitColumn(c.key)}
                  className="absolute top-0 right-0 z-[2] h-full w-1.5 cursor-col-resize border-r border-transparent group-hover/head:border-line-strong hover:bg-gold/50"
                />
                </div>
                );
              })}
            </>
          ) : (
            <>
              <div role="columnheader" aria-colindex={1} className="px-3 py-2 text-xs font-medium text-text-3">Field</div>
              <div role="columnheader" aria-colindex={2} className="px-3 py-2 text-xs font-medium text-text-3">Value</div>
            </>
          )}
        </div>
        <div style={{ height: totalSize, position: "relative" }}>
          {items.map((vi) => (
            <GridRow
              key={vi.key}
              r={row(vi.index)}
              position={vi.index}
              top={vi.start}
              height={p.rowHeight}
              template={gridTemplate}
              cols={cols}
              display={display}
              columns={columns}
              right={right}
              pinnedCount={pinnedCount}
              pinnedLeft={pinnedLeft}
              selKey={rowSelection(sel, vi.index, bounds)}
              sel={sel}
              bounds={bounds}
              editing={editing}
              search={head?.search ?? NO_WORDS}
              isList={isList}
              hasNames={hasNames}
              typeName={head?.typeName ?? ""}
              editable={info.editable}
              starred={starred(row(vi.index))}
              gridId={gridId}
              handlers={handlers}
            />
          ))}
        </div>
        {head && total === 0 && (
          <div className="sticky left-0 w-fit px-4 py-6 text-xs text-text-2">{head.count === 0 ? "This list is empty." : "No rows match the filter."}</div>
        )}
      </div>
    </div>
  );
}
