// The column manager panel under the toolbar's "Columns" button: show/hide, reorder (drag or Alt+Arrow), pin, width, fit.

import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { ChevronDown, ChevronUp, GripVertical, Pin, PinOff } from "lucide-react";
import type { ColumnView } from "../../lib/api";
import { Button, cx } from "../../components/ui/primitives";
import { keepInside } from "./common";
import { EMPTY_COLUMNS, fullOrder, groupVisible, moveColumn, setGroupVisible, setHidden, setPinned, setWidth, type ColumnGroup, type ColumnLayout } from "./layout";
import { inFront } from "../../components/paneFocus";

export interface ColumnManagerProps {
  columns: ColumnView[];
  layout: ColumnLayout;
  setLayout: (l: ColumnLayout) => void;
  groups: ColumnGroup[];
  fit: (keys: string[]) => void;
  onClose: () => void;
}

export default function ColumnManager({ columns, layout, setLayout, groups, fit, onClose }: ColumnManagerProps) {
  const keys = columns.map((c) => c.key);
  const order = fullOrder(keys, layout);
  const byKey = new Map(columns.map((c) => [c.key, c]));
  const panel = useRef<HTMLDivElement>(null);
  const [dragging, setDragging] = useState<{ key: string; over: string } | null>(null);
  // A moved row keeps focus: React re-inserts it, which drops focus in some browsers.
  const refocus = useRef<string | null>(null);
  useEffect(() => {
    if (refocus.current) panel.current?.querySelector<HTMLElement>(refocus.current)?.focus();
    refocus.current = null;
  });
  useLayoutEffect(() => keepInside(panel.current));
  useEffect(() => {
    const refit = () => keepInside(panel.current);
    window.addEventListener("resize", refit);
    return () => window.removeEventListener("resize", refit);
  }, []);
  useEffect(() => panel.current?.focus(), []);
  useEffect(() => {
    const down = (e: MouseEvent) => {
      const t = e.target as Node;
      if (!panel.current?.contains(t) && !(t as Element).closest?.("[data-columns-button]")) onClose();
    };
    document.addEventListener("mousedown", down);
    return () => document.removeEventListener("mousedown", down);
  }, [onClose]);

  const move = (key: string, to: number, focus: string) => {
    refocus.current = focus;
    setLayout(moveColumn(layout, keys, key, to));
  };
  const shown = keys.filter((k) => !layout.hidden.includes(k));

  return (
    <div
      ref={panel}
      role="dialog"
      aria-label="Columns"
      tabIndex={-1}
      onKeyDown={(e) => {
        if (e.key === "Escape") {
          e.stopPropagation();
          onClose();
          inFront("[data-columns-button]")?.focus();
        }
      }}
      className="absolute top-full right-0 z-30 mt-1 flex max-h-[70vh] w-[460px] flex-col rounded-md border border-line-strong bg-bg-1 text-xs float-shadow outline-none"
    >
      <div className="flex flex-wrap gap-1 border-b border-line p-2">
        {groups.map((g) => {
          const on = groupVisible(layout, g.keys);
          return (
            <button
              key={g.id}
              type="button"
              aria-pressed={on}
              title={`${on ? "Hide" : "Show"} ${g.keys.length} column${g.keys.length === 1 ? "" : "s"}`}
              onClick={() => setLayout(setGroupVisible(layout, keys, g.keys, !on))}
              className={cx("min-h-6 rounded-sm border px-2 py-0.5", on ? "border-gold/60 bg-gold/10 text-text-0" : "border-line text-text-3 hover:bg-bg-3")}
            >
              {g.name} ({g.keys.length})
            </button>
          );
        })}
      </div>
      <ul className="min-h-0 flex-1 overflow-auto p-1">
        {order.map((key, at) => {
          const c = byKey.get(key) as ColumnView;
          const pinned = layout.pinned.includes(key);
          const width = layout.widths[key];
          return (
            <li
              key={key}
              data-col={key}
              tabIndex={0}
              aria-label={`${key} column`}
              onKeyDown={(e) => {
                if (!e.altKey || (e.key !== "ArrowUp" && e.key !== "ArrowDown")) return;
                e.preventDefault();
                move(key, at + (e.key === "ArrowUp" ? -1 : 1), `[data-col="${CSS.escape(key)}"]`);
              }}
              className={cx("flex items-center gap-1.5 rounded-sm px-1 py-0.5 focus:bg-bg-3 focus:outline-none", dragging?.key === key && "opacity-50", dragging && dragging.key !== key && dragging.over === key && "bg-gold/15")}
            >
              <span
                aria-hidden="true"
                title="Drag to reorder"
                // Not HTML drag and drop: on Windows its drops go to the window's own file drop (FileDrop).
                onPointerDown={(e) => {
                  e.currentTarget.setPointerCapture(e.pointerId);
                  setDragging({ key, over: key });
                }}
                onPointerMove={(e) => {
                  const over = document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>("[data-col]")?.dataset.col ?? key;
                  if (dragging && dragging.over !== over) setDragging({ key, over });
                }}
                onPointerUp={() => {
                  if (dragging && dragging.over !== key) setLayout(moveColumn(layout, keys, key, order.indexOf(dragging.over)));
                  setDragging(null);
                }}
                onPointerCancel={() => setDragging(null)}
                className="cursor-grab touch-none text-text-3"
              >
                <GripVertical size={13} />
              </span>
              <input
                type="checkbox"
                aria-label={`Show ${key}`}
                checked={!layout.hidden.includes(key)}
                onChange={(e) => setLayout(setHidden(layout, keys, key, !e.target.checked))}
              />
              <span className="min-w-0 flex-1 truncate" title={c.note || undefined}>
                <span className="text-text-0">{c.title ?? key}</span> <span className="font-mono text-2xs text-text-3">{c.title ? `${key} ${c.ty}` : c.ty}</span>
              </span>
              <button type="button" aria-label={pinned ? `Unpin ${key}` : `Pin ${key}`} title={pinned ? "Unpin" : "Pin to the left"} onClick={() => setLayout(setPinned(layout, key, !pinned))} className={cx("grid size-6 shrink-0 place-items-center rounded-sm hover:bg-bg-4", pinned ? "text-gold" : "text-text-3")}>
                {pinned ? <PinOff size={12} /> : <Pin size={12} />}
              </button>
              <button type="button" aria-label={`Move ${key} up`} disabled={at === 0} onClick={() => move(key, at - 1, `[data-col="${CSS.escape(key)}"] [data-move="up"]`)} data-move="up" className="grid size-6 shrink-0 place-items-center rounded-sm text-text-2 hover:bg-bg-4 disabled:text-text-3/40">
                <ChevronUp size={12} />
              </button>
              <button type="button" aria-label={`Move ${key} down`} disabled={at === order.length - 1} onClick={() => move(key, at + 1, `[data-col="${CSS.escape(key)}"] [data-move="down"]`)} data-move="down" className="grid size-6 shrink-0 place-items-center rounded-sm text-text-2 hover:bg-bg-4 disabled:text-text-3/40">
                <ChevronDown size={12} />
              </button>
              <input
                key={width ?? "auto"}
                type="number"
                aria-label={`Width of ${key}`}
                placeholder="auto"
                min={48}
                max={800}
                defaultValue={width}
                onBlur={(e) => e.target.value !== "" && Number(e.target.value) !== width && setLayout(setWidth(layout, key, Number(e.target.value)))}
                onKeyDown={(e) => e.key === "Enter" && e.currentTarget.blur()}
                className="h-6 w-16 rounded-sm border border-line-strong bg-bg-2 px-1 font-mono text-2xs text-text-0 focus:border-gold/70 focus:outline-none"
              />
              <button type="button" aria-label={`Fit ${key}`} onClick={() => fit([key])} className="h-6 min-w-6 shrink-0 rounded-sm px-1 text-text-2 hover:bg-bg-4">
                Fit
              </button>
            </li>
          );
        })}
      </ul>
      <div className="flex justify-end gap-2 border-t border-line p-2">
        <Button tone="ghost" onClick={() => fit(shown)}>
          Fit all
        </Button>
        <Button tone="ghost" onClick={() => setLayout(EMPTY_COLUMNS)}>
          Restore default
        </Button>
      </div>
    </div>
  );
}
