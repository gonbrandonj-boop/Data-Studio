// The tile view: the same rows as the grid as name cards, in virtual rows of tiles. The scroll container is the grid's
// (one focus target, the same key handler); selections are whole rows, by position, so switching modes keeps them.

import { useEffect, useLayoutEffect, useMemo, useRef, useState, type RefObject } from "react";
import { defaultRangeExtractor, useVirtualizer, type Range } from "@tanstack/react-virtual";
import type { ColumnView, GridView, RowView, SortKey, TableInfo } from "../../lib/api";
import { ListHead } from "./ListHead";
import { emptyWords, levelKey, levelOrder, listName, nextLevel } from "./listHeadRules.ts";
import { isEdited, withEdited, type Chip } from "./filters";
import { factColumns, rowFacts, secondLine, type FactColumns } from "./recordRow";
import { Button, cx } from "../../components/ui/primitives";
import { PAGE } from "./common";
import { Hl } from "./Highlight";
import { IconSprite } from "./IconSprite";
import { hasRow, type Bounds, type Selection } from "./selection";
import { COLUMN_ROW, COLUMN_WIDTH, perRowFor, TILE_GAP, TILE_HEIGHT, TILE_WIDTH } from "./tiles";
import type { OnMenu } from "./useMenuActions";
import { PinnedMark } from "../record/RowStar";
import { usePinnedRows } from "../record/usePinnedRows";
import { useChangedRows } from "./useChangedRows";
import { withKept } from "./virtual";
import { usePointerDrag } from "./pointerDrag.ts";
import { dropRow, useRowDrag } from "./rowDrag.ts";
import { mayDrag, moveKind, zoneOf } from "./rowDragRules.ts";
import { RowGhost } from "./RowDrop";

/** What a press on a tile says of itself: the button and the keys held with it. */
export type TilePress = Pick<React.MouseEvent, "button" | "shiftKey" | "ctrlKey" | "metaKey">;
/** A press with the main button and no key: what a row's press is once it turned out not to be a drag. */
const PLAIN: TilePress = { button: 0, shiftKey: false, ctrlKey: false, metaKey: false };
/** The place a dragged row is over (rowDragRules.ts `zoneOf`): by what lies under the pointer. Only its own table's
 *  model and Properties take it: beside another table's, in another area, a row let go does nothing. */
function zoneAt(m: { clientX: number; clientY: number }, tableId: number) {
  const under = document.elementFromPoint(m.clientX, m.clientY)?.closest<HTMLElement>("[data-row-drop]");
  if (under?.dataset.rowTable !== String(tableId)) return null;
  return zoneOf(under.dataset.rowDrop, m.clientY, under.getBoundingClientRect().bottom);
}

interface TileViewProps {
  scrollRef: RefObject<HTMLDivElement | null>;
  title: string;
  gridId: string;
  total: number;
  row: (i: number) => RowView | undefined;
  load: (page: number) => void;
  sel: Selection | null;
  bounds: Bounds;
  search: string[];
  onPerRow: (n: number) => void;
  /** `pressed` false: the press is already let go (a click), so no moves that follow select a run of rows. */
  onTileDown: (e: TilePress, position: number, pressed?: boolean) => void;
  onTileOpen: (position: number) => void;
  onTileEnter: (position: number, buttons: number) => void;
  onMenu: OnMenu;
  /** The record view's list: one column of name rows beside the stage, in place of the tiles. */
  column?: boolean;
  /** The list's columns: the record view's rows read their number, kind and level from them (recordRow.ts). */
  columns?: ColumnView[];
  /** The table and the list's head: a pinned row has a star (record/usePinnedRows.ts). */
  info: TableInfo;
  head: GridView | null;
  /** The list's order and what sets it, and what shows the table's changes: the record view's list has them in its head. */
  sort?: SortKey[];
  setSort?: (next: SortKey[]) => void;
  showChanges?: () => void;
  /** The list's filter chips: the head's switch for the rows with unsaved changes alone is one (filters.ts). */
  chips?: Chip[];
  setChips?: (next: Chip[]) => void;
}

/** What each view is drawn by: tiles in rows of as many as fit, or one column of rows that fill it. */
const SHAPE = {
  tiles: { step: TILE_HEIGHT + TILE_GAP, height: TILE_HEIGHT, start: TILE_GAP, picture: 32 },
  column: { step: COLUMN_ROW, height: COLUMN_ROW, start: 3, picture: 36 },
};

/** The row's name, else its first text cell, else its label. */
const nameOf = (r: RowView): string => r.name ?? r.cells.find((c) => (c.kind === "utf8" || c.kind === "codePage") && c.text !== "")?.text ?? r.label;

/** A row of the record view's list in words: its name, under it its number and kind, at the right its level. */
/** The mark of a row that holds unsaved changes (useChangedRows.ts). */
const ChangedDot = () => <span role="img" aria-label="unsaved changes" title="This row has unsaved changes" data-row-changed className="size-[6px] shrink-0 rounded-full bg-gold" />;

function ColumnWords({ r, at, selected, search, pinned, changed }: { r: RowView; at: FactColumns; selected: boolean; search: string[]; pinned: boolean; changed: boolean }) {
  const f = rowFacts(r, at);
  return (
    <>
      <div className="flex min-w-0 flex-1 flex-col gap-0.5">
        <span className="flex min-w-0 items-center gap-1.5">
          <span className={cx("truncate text-base", selected ? "font-semibold" : "font-medium", r.namePlaceholder ? "text-text-3/70 italic" : "text-text-0")} title={nameOf(r)}>
            <Hl text={nameOf(r)} words={search} />
          </span>
          {changed && <ChangedDot />}
        </span>
        <span className="flex min-w-0 items-center gap-1">
          <span className={cx("truncate text-2xs tabular", selected ? "text-text-1" : "text-text-3")}>
            <Hl text={secondLine(r, f)} words={search} />
          </span>
          {pinned && <PinnedMark />}
        </span>
      </div>
      {f.level !== null && <span className="shrink-0 self-end pb-[9px] text-2xs text-text-3 tabular">Lv <span className="font-medium text-text-2">{f.level}</span></span>}
    </>
  );
}

export function TileView(p: TileViewProps) {
  const { scrollRef, gridId, total, row, load, sel, bounds, onPerRow, column = false } = p;
  const shape = column ? SHAPE.column : SHAPE.tiles;
  const at = useMemo(() => factColumns(p.columns ?? []), [p.columns]);
  const pins = usePinnedRows(p.info, p.head);
  const changed = useChangedRows(p.info, p.head?.path, p.head?.shape, true);
  const only = p.chips?.some(isEdited) ?? false;
  const [per, setPer] = useState(1);
  useLayoutEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    const measure = () => setPer(column ? 1 : perRowFor(el.clientWidth - 2 * TILE_GAP, TILE_WIDTH, TILE_GAP));
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, [scrollRef, column]);
  useEffect(() => onPerRow(per), [per, onPerRow]);

  const rowCount = Math.ceil(total / per);
  const active = sel ? Math.floor(sel.active.row / per) : undefined;
  const virt = useVirtualizer({
    count: rowCount,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => shape.step,
    overscan: 4,
    paddingStart: shape.start,
    rangeExtractor: (r: Range) => withKept(defaultRangeExtractor(r), [active], rowCount), // the active tile stays rendered for aria-activedescendant
  });
  const items = virt.getVirtualItems();
  useEffect(() => {
    if (items.length === 0) return void load(0);
    const first = (items[0] as (typeof items)[0]).index * per;
    const last = Math.min(total, ((items[items.length - 1] as (typeof items)[0]).index + 1) * per) - 1;
    for (let pg = Math.floor(first / PAGE); pg <= Math.floor(last / PAGE); pg++) void load(pg);
  }, [items, per, total, load]);
  const activeRow = sel?.active.row;
  useEffect(() => {
    if (activeRow !== undefined && activeRow < total) virt.scrollToIndex(Math.floor(activeRow / per));
  }, [activeRow, per]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => virt.measure(), [column]); // eslint-disable-line react-hooks/exhaustive-deps -- the other view's rows are another height

  // A row of the record view's list dragged onto the open row's model or Properties (rowDrag.ts). The press does not
  // select at once there, or the dragged row would be the open one: it selects when it is let go as a click, or when
  // the pointer goes up or down the list, which selects a run of rows as before. Any other way it is a drag.
  const follow = usePointerDrag();
  const held = useRef<number | null>(null);
  // The table and the list as they are drawn: a drag that began on another state of them (an undo by its key, a step
  // to another list while the button is held) names rows that may be others by now, so it ends without a drop.
  const tableId = p.info.tableId;
  const drawn = `${p.info.state.revision}|${JSON.stringify(p.head?.path ?? null)}`;
  const now = useRef(drawn);
  now.current = drawn;
  useEffect(() => void (useRowDrag.getState().drag?.tableId === tableId && useRowDrag.setState({ drag: null })), [drawn, tableId]);
  const press = (e: React.PointerEvent, pos: number) => {
    held.current = null;
    const open = sel?.active.row, from = row(pos), shown = open === undefined ? undefined : row(open), list = p.head?.path, count = p.head?.count;
    if (!from || !shown || !list || count === undefined) return;
    if (!mayDrag({ column, button: e.button, modified: e.shiftKey || e.ctrlKey || e.metaKey || e.altKey, touch: e.pointerType === "touch", position: pos, open, loaded: true })) return;
    held.current = pos;
    const began = drawn;
    const pair = { tableId, open: { index: shown.index, name: nameOf(shown), icon: shown.icon }, row: { index: from.index, name: nameOf(from), icon: from.icon } };
    follow(e, {
      far: (dx, dy) => {
        const kind = held.current === pos ? moveKind(dx, dy) : null;
        if (kind === null) return false;
        held.current = null;
        if (kind === "select") {
          // The run starts at the pressed row and reaches the row the pointer is over by now.
          p.onTileDown(PLAIN, pos);
          const over = document.elementFromPoint(e.clientX + dx, e.clientY + dy)?.closest<HTMLElement>('[role="gridcell"]')?.id;
          if (over?.startsWith(`${gridId}-tile-`)) p.onTileEnter(Number(over.slice(gridId.length + 6)), 1);
          return false;
        }
        useRowDrag.setState({ drag: { ...pair, zone: null, at: [e.clientX, e.clientY] } });
        return true;
      },
      move: (m) => useRowDrag.setState((s) => (s.drag ? { drag: { ...s.drag, zone: zoneAt(m, tableId), at: [m.clientX, m.clientY] } } : s)),
      drop: (u) => void (now.current === began && dropRow(pair, zoneAt(u, tableId), list, count)),
      end: () => useRowDrag.setState({ drag: null }),
    });
  };
  /** The press let go without a move: now it selects its row. Heard on the list, as a press at a row's edge may be
   *  let go a pixel over the next row, where no click follows. */
  const release = () => {
    const pos = held.current;
    if (pos !== null) ((held.current = null), p.onTileDown(PLAIN, pos, false));
  };

  const activeId = sel && items.some((vi) => vi.index === active) ? `${gridId}-tile-${sel.active.row}` : undefined;
  const by = column ? levelKey(p.columns ?? []) : null;
  const sorted = p.sort ?? [];
  const list = (
    <div
      ref={p.scrollRef}
      role="grid"
      aria-label={column ? `${p.title} list` : `${p.title} tiles`}
      aria-rowcount={rowCount}
      aria-colcount={per}
      aria-multiselectable
      aria-activedescendant={activeId}
      className={cx("group min-h-0 flex-1 outline-none select-none", column ? "record-list overflow-x-hidden overflow-y-auto" : "overflow-auto")}
      tabIndex={0}
      onContextMenu={(e) => e.preventDefault()}
      onPointerUp={release}
    >
      <div style={{ height: virt.getTotalSize() + (column ? 5 : 0), position: "relative" }}>
        {items.map((vi) => (
          <div key={vi.key} role="row" aria-rowindex={vi.index + 1} className="absolute" style={{ top: vi.start, left: 0, height: shape.height, width: "100%" }}>
            {Array.from({ length: Math.min(per, total - vi.index * per) }, (_, c) => {
              const pos = vi.index * per + c;
              const r = row(pos);
              const selected = sel ? hasRow(sel, pos, bounds) : false;
              return (
                <div
                  key={pos}
                  id={`${gridId}-tile-${pos}`}
                  role="gridcell"
                  aria-colindex={c + 1}
                  aria-selected={selected}
                  onPointerDown={(e) => press(e, pos)}
                  onMouseDown={(e) => void (held.current === pos || p.onTileDown(e, pos))}
                  onDoubleClick={() => p.onTileOpen(pos)}
                  onMouseEnter={(e) => p.onTileEnter(pos, e.buttons)}
                  onContextMenu={(e) => p.onMenu(e, "row", pos, -1)}
                  data-active={sel?.active.row === pos || undefined}
                  className={column
                    ? "record-row absolute flex items-center gap-[11px] rounded-sm px-[9px]"
                    : cx(
                      "absolute flex items-center gap-2 rounded-sm border px-2 text-xs",
                      selected ? "border-gold/50 bg-gold/10" : "border-line bg-bg-1 hover:border-line-strong hover:bg-bg-3/60",
                      sel?.active.row === pos && "shadow-[inset_0_0_0_1px_var(--color-gold)] group-focus:shadow-[inset_0_0_0_2px_var(--color-gold)]",
                    )}
                  style={column ? { left: 7, right: 7, height: COLUMN_ROW } : { left: TILE_GAP + c * (TILE_WIDTH + TILE_GAP), width: TILE_WIDTH, height: TILE_HEIGHT }}
                >
                  <div aria-hidden={r?.icon ? undefined : "true"} className={cx("flex shrink-0 items-center justify-center bg-bg-2", column ? "h-[42px] w-[42px] rounded-md shadow-[inset_0_0_0_1px_color-mix(in_srgb,var(--color-gold)_22%,var(--color-line))]" : "h-10 w-10 rounded-sm border border-line/60")}>
                    {r?.icon ? <IconSprite cell={r.icon} size={shape.picture} label={nameOf(r)} showInitial /> : r && <span className="text-base font-semibold text-text-2">{nameOf(r).trim().match(/^./u)?.[0]}</span>}
                  </div>
                  {r && column ? (
                    <ColumnWords r={r} at={at} selected={selected} search={p.search} pinned={pins.has(r)} changed={changed.rows.has(r.index)} />
                  ) : r ? (
                    <div className="flex min-w-0 flex-col">
                      <span className="font-mono text-2xs text-text-3 tabular">#{pos + 1}</span>
                      <span className="flex min-w-0 items-center gap-1.5">
                        <span className={cx("truncate font-medium", r.namePlaceholder ? "text-text-3/70 italic" : "text-text-0")} title={nameOf(r)}>
                          <Hl text={nameOf(r)} words={p.search} />
                        </span>
                        {changed.rows.has(r.index) && <ChangedDot />}
                      </span>
                      <span className="flex min-w-0 items-center gap-1">
                        <span className="truncate font-mono text-2xs text-text-2">
                          <Hl text={r.label} words={p.search} />
                        </span>
                        {pins.has(r) && <PinnedMark />}
                      </span>
                    </div>
                  ) : (
                    <span aria-busy="true" className="h-2 w-24 rounded-xs bg-bg-3" />
                  )}
                </div>
              );
            })}
          </div>
        ))}
      </div>
      {total === 0 && (
        <div data-list-empty className="flex flex-col items-center gap-2 px-4 py-6 text-center text-xs text-text-2">
          {emptyWords(only)}
          {only && <Button onClick={(e) => (e.currentTarget.closest("[data-list-column]")?.querySelector<HTMLElement>("[data-list-only-edited]")?.focus(), p.setChips?.(withEdited(p.chips ?? [], false)))}>Show every row</Button>}
        </div>
      )}
    </div>
  );
  if (!column) return list;
  // The record view's list under its head: the head stays, the rows scroll.
  return (
    <div data-list-column className="flex min-h-0 shrink-0 flex-col border-r border-line bg-[var(--chrome-low)]" style={{ width: COLUMN_WIDTH }}>
      <ListHead
        name={listName(p.info.schemaId, p.head?.path ?? [])}
        shown={total}
        all={p.head?.count}
        edited={{ rows: changed.rows.size, partial: changed.partial }}
        onEdited={p.showChanges}
        only={(p.info.editable || only) && p.chips && p.setChips ? { on: only, press: () => p.setChips?.(withEdited(p.chips ?? [], !only)) } : null}
        level={by && p.setSort ? { order: levelOrder(sorted, by), other: (p.columns ?? []).find((c) => c.key === sorted[0]?.key)?.title ?? sorted[0]?.key ?? "", press: () => p.setSort!(nextLevel(sorted, by)) } : null}
      />
      {list}
      <RowGhost tableId={p.info.tableId} />
    </div>
  );
}
