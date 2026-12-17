// The tile view: the same rows as the grid as name cards, in virtual rows of tiles. The scroll container is the grid's
// (one focus target, the same key handler); selections are whole rows, by position, so switching modes keeps them.

import { useEffect, useLayoutEffect, useState, type RefObject } from "react";
import { defaultRangeExtractor, useVirtualizer, type Range } from "@tanstack/react-virtual";
import type { RowView } from "../../lib/api";
import { cx } from "../../components/ui/primitives";
import { PAGE } from "./common";
import { Hl } from "./Highlight";
import { IconSprite } from "./IconSprite";
import { hasRow, type Bounds, type Selection } from "./selection";
import { perRowFor, TILE_GAP, TILE_HEIGHT, TILE_WIDTH } from "./tiles";
import type { OnMenu } from "./useMenuActions";
import { withKept } from "./virtual";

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
  onTileDown: (e: React.MouseEvent, position: number) => void;
  onTileOpen: (position: number) => void;
  onTileEnter: (position: number, buttons: number) => void;
  onMenu: OnMenu;
}

/** The row's name, else its first text cell, else its label. */
const nameOf = (r: RowView): string => r.name ?? r.cells.find((c) => (c.kind === "utf8" || c.kind === "codePage") && c.text !== "")?.text ?? r.label;

export function TileView(p: TileViewProps) {
  const { scrollRef, gridId, total, row, load, sel, bounds, onPerRow } = p;
  const [per, setPer] = useState(1);
  useLayoutEffect(() => {
    const el = scrollRef.current;
    if (!el) return;
    const measure = () => setPer(perRowFor(el.clientWidth - 2 * TILE_GAP, TILE_WIDTH, TILE_GAP));
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, [scrollRef]);
  useEffect(() => onPerRow(per), [per, onPerRow]);

  const rowCount = Math.ceil(total / per);
  const active = sel ? Math.floor(sel.active.row / per) : undefined;
  const virt = useVirtualizer({
    count: rowCount,
    getScrollElement: () => scrollRef.current,
    estimateSize: () => TILE_HEIGHT + TILE_GAP,
    overscan: 4,
    paddingStart: TILE_GAP,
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

  const activeId = sel && items.some((vi) => vi.index === active) ? `${gridId}-tile-${sel.active.row}` : undefined;
  return (
    <div
      ref={p.scrollRef}
      role="grid"
      aria-label={`${p.title} tiles`}
      aria-rowcount={rowCount}
      aria-colcount={per}
      aria-multiselectable
      aria-activedescendant={activeId}
      className="group min-h-0 flex-1 overflow-auto outline-none select-none"
      tabIndex={0}
      onContextMenu={(e) => e.preventDefault()}
    >
      <div style={{ height: virt.getTotalSize(), position: "relative" }}>
        {items.map((vi) => (
          <div key={vi.key} role="row" aria-rowindex={vi.index + 1} className="absolute" style={{ top: vi.start, left: 0, height: TILE_HEIGHT, width: "100%" }}>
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
                  onMouseDown={(e) => p.onTileDown(e, pos)}
                  onDoubleClick={() => p.onTileOpen(pos)}
                  onMouseEnter={(e) => p.onTileEnter(pos, e.buttons)}
                  onContextMenu={(e) => p.onMenu(e, "row", pos, -1)}
                  className={cx(
                    "absolute flex items-center gap-2 rounded-sm border px-2 text-xs",
                    selected ? "border-gold/50 bg-gold/10" : "border-line bg-bg-1 hover:border-line-strong hover:bg-bg-3/60",
                    sel?.active.row === pos && "shadow-[inset_0_0_0_1px_var(--color-gold)] group-focus:shadow-[inset_0_0_0_2px_var(--color-gold)]",
                  )}
                  style={{ left: TILE_GAP + c * (TILE_WIDTH + TILE_GAP), width: TILE_WIDTH, height: TILE_HEIGHT }}
                >
                  <div aria-hidden={r?.icon ? undefined : "true"} className="flex h-10 w-10 shrink-0 items-center justify-center rounded-sm border border-line/60 bg-bg-2">
                    {r?.icon ? <IconSprite cell={r.icon} size={32} label={nameOf(r)} showInitial /> : r && <span className="text-base font-semibold text-text-2">{nameOf(r).trim().match(/^./u)?.[0]}</span>}
                  </div>
                  {r ? (
                    <div className="flex min-w-0 flex-col">
                      <span className="font-mono text-2xs text-text-3 tabular">#{pos + 1}</span>
                      <span className={cx("truncate font-medium", r.namePlaceholder ? "text-text-3/70 italic" : "text-text-0")} title={nameOf(r)}>
                        <Hl text={nameOf(r)} words={p.search} />
                      </span>
                      <span className="truncate font-mono text-2xs text-text-2">
                        <Hl text={r.label} words={p.search} />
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
      {total === 0 && <div className="px-4 py-6 text-center text-xs text-text-2">No rows match the filter.</div>}
    </div>
  );
}
