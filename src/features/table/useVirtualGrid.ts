// Row and column virtualisation of one grid. Only the rows in view (plus the editing and active ones) and, in a list,
// only the pinned columns and the unpinned ones in view (plus the editing and active ones) are rendered.

import { useCallback, useEffect, useMemo, type RefObject } from "react";
import { defaultRangeExtractor, observeElementRect, useVirtualizer, type Range, type VirtualItem, type Virtualizer } from "@tanstack/react-virtual";
import { PAGE } from "./common";
import { columnOffsets, scrollLeftFor } from "./layout";
import { withKept } from "./virtual";

/** A grid squeezed to no height (a small window with the banners and Output open) counts as 1 px: at 0 no row is rendered, and the cell being edited would close. */
const observeRect = (v: Virtualizer<HTMLDivElement, Element>, cb: (rect: { width: number; height: number }) => void) =>
  observeElementRect(v, (r) => cb({ ...r, height: Math.max(1, r.height) }));

interface VirtualGridArgs {
  scrollRef: RefObject<HTMLDivElement | null>;
  isList: boolean;
  total: number;
  rowHeight: number;
  /** Rows that stay rendered however far the view scrolls (the editing and the active row). */
  keepRows: (number | undefined)[];
  /** Widths of the display columns, pinned first. */
  widths: number[];
  pinnedCount: number;
  numberCol: number;
  /** Display positions that stay rendered (the editing and the active column). */
  keepCols: (number | undefined)[];
  load: (page: number) => void;
}

export function useVirtualGrid(a: VirtualGridArgs): {
  rows: VirtualItem[];
  totalHeight: number;
  /** Display positions to render: the pinned ones, then the window's, ascending. */
  cols: number[];
  scrollToCell: (row: number, col: number) => void;
  scrollToRow: (row: number, align?: "auto" | "center") => void;
} {
  const { scrollRef, isList, total, rowHeight, widths, pinnedCount, numberCol, load } = a;
  const [editRow, activeRow] = a.keepRows;
  const [editCol, activeCol] = a.keepCols;
  const getScrollElement = () => scrollRef.current;

  const rangeExtractor = useCallback(
    (range: Range) => withKept(defaultRangeExtractor(range), [editRow, activeRow], total),
    [editRow, activeRow, total],
  );
  const rowVirt = useVirtualizer({ count: total, getScrollElement, estimateSize: () => rowHeight, overscan: 20, rangeExtractor, observeElementRect: observeRect });
  useEffect(() => rowVirt.measure(), [rowHeight, rowVirt]); // cached row sizes are stale once the density changes
  const rows = rowVirt.getVirtualItems();
  useEffect(() => {
    // Only the pages that hold a rendered row (an edited row far from the others is a page of its own).
    if (rows.length === 0) return void load(0);
    for (const p of new Set(rows.map((vi) => Math.floor(vi.index / PAGE)))) void load(p);
  }, [rows, load]);

  const loose = isList ? Math.max(0, widths.length - pinnedCount) : 0;
  const offsets = columnOffsets(widths, pinnedCount);
  const colExtractor = useCallback(
    (range: Range) => withKept(defaultRangeExtractor(range), [editCol, activeCol].map((c) => (c === undefined ? c : c - pinnedCount)), loose),
    [editCol, activeCol, pinnedCount, loose],
  );
  const colVirt = useVirtualizer({
    horizontal: true,
    count: loose,
    getScrollElement,
    estimateSize: (i) => widths[pinnedCount + i] ?? 100,
    overscan: 2,
    paddingStart: numberCol + offsets.pinnedWidth,
    rangeExtractor: colExtractor,
  });
  const widthKey = `${widths.join()}|${pinnedCount}|${numberCol}`;
  useEffect(() => colVirt.measure(), [widthKey, colVirt]); // cached column sizes are stale once a width changes
  const want = isList ? [...Array.from({ length: pinnedCount }, (_, i) => i), ...colVirt.getVirtualItems().map((v) => pinnedCount + v.index)] : [0];
  const colsKey = want.join();
  const cols = useMemo(() => want, [colsKey]); // eslint-disable-line react-hooks/exhaustive-deps

  const scrollToRow = (row: number, align?: "auto" | "center") => rowVirt.scrollToIndex(row, align ? { align } : undefined);
  /** Scrolls the cell into view in both directions: rows by the virtualizer, columns by the widths (the row numbers and pinned columns are sticky). */
  const scrollToCell = (row: number, col: number) => {
    rowVirt.scrollToIndex(row);
    const el = scrollRef.current;
    if (!el || !isList) return;
    const to = scrollLeftFor(col, offsets, pinnedCount, el.scrollLeft, el.clientWidth, numberCol);
    if (to !== null) el.scrollLeft = to;
  };
  return { rows, totalHeight: rowVirt.getTotalSize(), cols, scrollToCell, scrollToRow };
}
