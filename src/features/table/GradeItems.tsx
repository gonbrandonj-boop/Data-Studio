// The items of one open bag (Grades.tsx), two in a line. A bag can hold thousands: only the lines in view are there.
import { useEffect, useRef } from "react";
import { X } from "lucide-react";
import { useVirtualizer } from "@tanstack/react-virtual";
import { IconButton } from "../../components/ui/primitives";
import { IconSprite } from "./IconSprite";
import type { BagItem } from "./gradeBags";

const LINE = 34;

export function ItemName({ item }: { item: BagItem }) {
  return (
    <>
      {item.icon ? <IconSprite cell={item.icon} size={26} label="" quiet /> : <span className="w-[26px] shrink-0" />}
      <span className="min-w-0 flex-1 truncate text-xs text-text-0" title={`${item.name} (${item.key})`}>{item.name || `Item ${item.key}`}</span>
    </>
  );
}

/** `takeOut` says whether the item went. The focus then goes to the item that came into its place. */
export function GradeItems({ grade, items, busy, takeOut }: { grade: number; items: BagItem[]; busy: boolean; takeOut: (item: BagItem) => Promise<boolean> }) {
  const box = useRef<HTMLDivElement>(null);
  const gone = useRef<{ key: string; at: number } | null>(null);
  const lines = useVirtualizer({ count: Math.ceil(items.length / 2), getScrollElement: () => box.current, estimateSize: () => LINE, overscan: 4 });
  useEffect(() => {
    const was = gone.current;
    if (!was || busy || items.some((i) => i.key === was.key)) return;
    gone.current = null;
    const at = Math.min(was.at, items.length - 1);
    if (at < 0) return box.current?.focus();
    lines.scrollToIndex(Math.floor(at / 2));
    requestAnimationFrame(() => box.current?.querySelector<HTMLElement>(`[data-at="${at}"] button`)?.focus());
  }, [items, busy, lines]);
  const take = (item: BagItem, at: number) => {
    gone.current = { key: item.key, at };
    void takeOut(item).then((went) => !went && (gone.current = null));
  };
  return (
    <div ref={box} tabIndex={-1} className="max-h-[24vh] shrink-0 overflow-y-auto">
      <ul aria-label={`Items of grade ${grade}`} className="relative" style={{ height: lines.getTotalSize() }}>
        {lines.getVirtualItems().flatMap((line) =>
          [line.index * 2, line.index * 2 + 1].map((at) => {
            const item = items[at];
            return item && (
              <li key={item.key} data-at={at} aria-setsize={items.length} aria-posinset={at + 1} style={{ height: LINE - 4, top: line.start, left: at % 2 ? "calc(50% + 2px)" : 0 }} className="absolute flex w-[calc(50%-2px)] items-center gap-1.5 rounded-sm border border-line bg-bg-1 pl-1.5">
                <ItemName item={item} />
                <IconButton icon={X} label={`Take ${item.name || item.key} out`} disabled={busy} onClick={() => take(item, at)} />
              </li>
            );
          }),
        )}
      </ul>
    </div>
  );
}
