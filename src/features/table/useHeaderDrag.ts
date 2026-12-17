// Moving a column by dragging its header. The keyboard's way is the column list (ColumnManager.tsx).

import { useRef, useState } from "react";
import { edgeScroll, isDrag } from "./layout.ts";
import { usePointerDrag } from "./pointerDrag.ts";

const TICK = 16;

/** `press`: a header's onPointerDown. `drag`: the column on the move and the one under the mouse. */
export function useHeaderDrag(drop: (key: string, over: string) => void) {
  const [drag, setDrag] = useState<{ key: string; over: string } | null>(null);
  const latest = useRef(drop);
  latest.current = drop;
  const follow = usePointerDrag();
  const press = (e: React.PointerEvent, key: string) => {
    const header = e.currentTarget.closest<HTMLElement>("[data-col]")!;
    const { pinned } = header.dataset; // it moves among its own kind only
    const grid = header.closest<HTMLElement>("[role=grid]")!;
    const y = e.clientY;
    const right = grid.getBoundingClientRect().left + grid.clientWidth;
    // The columns scroll under the row numbers and the pinned ones.
    const left = Math.max(...Array.from(header.parentElement!.children as HTMLCollectionOf<HTMLElement>, (h) => (h.dataset.pinned === "false" ? 0 : h.getBoundingClientRect().right)));
    let x = e.clientX;
    let over = key;
    let timer: ReturnType<typeof setInterval> | undefined;
    const look = () => {
      over = document.elementFromPoint(x, y)?.closest<HTMLElement>(`[data-col][data-pinned=${pinned}]`)?.dataset.col ?? key;
      setDrag((d) => (d?.key === key && d.over === over ? d : { key, over }));
    };
    follow(e, {
      far: isDrag,
      move: (m) => {
        x = m.clientX;
        look();
        if (pinned === "true") return;
        timer ??= setInterval(() => {
          const by = edgeScroll(x, left, right);
          if (by) (grid.scrollLeft += by, look());
        }, TICK);
      },
      end: () => (clearInterval(timer), setDrag(null)),
      drop: () => latest.current(key, over),
    });
  };
  return { drag, press };
}
