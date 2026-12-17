// Dragging a merchant's goods (MerchantGoods.tsx) with the pointer: HTML drag and drop does not work in the app, as on
// Windows its drops go to the window's own file drop (FileDrop).

import { useRef, useState } from "react";
import { usePointerDrag } from "../table/pointerDrag.ts";
import { DRAG_START } from "../table/quick.ts";
import type { Dragged } from "./goods.ts";

/** The `data-slot` under the pointer: a slot's place, "" beside the slots, undefined outside the goods. */
const placeAt = (e: PointerEvent) => document.elementFromPoint(e.clientX, e.clientY)?.closest<HTMLElement>("[data-slot]")?.dataset.slot;

/** `drop`: what was dragged and the place it was let go over. `ghost`: the element that follows the mouse. */
export function useGoodsDrag(drop: (from: Dragged, place: string | undefined) => void) {
  const [drag, setDrag] = useState<{ name: string; over: string | undefined; translate: string } | null>(null);
  const ghost = useRef<HTMLDivElement>(null);
  const latest = useRef(drop);
  latest.current = drop;
  const follow = usePointerDrag();
  /** A row's handler. Touch keeps scrolling the list: its way is a tap and "<< Add". */
  const row = (from: Dragged, name: string) => ({
    onPointerDown: (e: React.PointerEvent) => {
      if ((e.target as Element).closest("input, button")) return;
      follow(e, {
        far: (dx, dy) => Math.hypot(dx, dy) >= DRAG_START,
        move: (m) => {
          const translate = `${m.clientX + 12}px ${m.clientY + 12}px`;
          if (ghost.current) ghost.current.style.translate = translate; // no render for a move over the same slot
          const over = placeAt(m);
          setDrag((d) => (d && d.over === over ? d : { name, over, translate }));
        },
        end: () => setDrag(null),
        drop: (u) => latest.current(from, placeAt(u)),
      });
    },
  });
  return { drag, ghost, row };
}
