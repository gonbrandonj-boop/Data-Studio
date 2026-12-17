// One drag with the pointer, from the press to its end, for the column headers (useHeaderDrag.ts) and a merchant's goods
// (useGoodsDrag.ts). Everything is heard on the window, not captured: the pressed element may leave the page meanwhile.

import { useEffect, useRef } from "react";

type Follow = {
  /** Whether a pointer this far from the press drags; less is a click. */
  far: (dx: number, dy: number) => boolean;
  move: (m: PointerEvent) => void;
  /** Let go while dragging; after `end`. */
  drop: (u: PointerEvent) => void;
  /** The drag is over, dropped or not. */
  end: () => void;
};

/** The release makes a click, which must not sort or choose. After Escape it is still to come, so this waits for the click
 *  or the next press. A key's click (detail 0) is never held back. */
function holdClick() {
  const off = new AbortController();
  const listen = { capture: true, signal: off.signal };
  window.addEventListener("click", (c) => { if (c.detail > 0) (c.stopPropagation(), off.abort()); }, listen);
  window.addEventListener("pointerdown", () => off.abort(), listen);
}

/** Follows the pointer pressed at `e`. Escape, a lost focus, a lost pointer, a move with no button held and the function
 *  returned end the drag without a drop. */
export function followPointer(e: { pointerId: number; clientX: number; clientY: number }, on: Follow): () => void {
  const off = new AbortController();
  const { signal } = off;
  let dragging = false;
  const stop = () => {
    if (signal.aborted) return;
    off.abort();
    if (dragging) (holdClick(), on.end());
  };
  window.addEventListener("pointermove", (m) => {
    if (m.pointerId !== e.pointerId) return;
    if ((m.buttons & 1) === 0) return stop();
    dragging ||= on.far(m.clientX - e.clientX, m.clientY - e.clientY);
    if (dragging) on.move(m);
  }, { signal });
  window.addEventListener("pointerup", (u) => {
    if (u.pointerId !== e.pointerId) return;
    stop();
    if (dragging) on.drop(u);
  }, { signal });
  window.addEventListener("pointercancel", (c) => { if (c.pointerId === e.pointerId) stop(); }, { signal });
  window.addEventListener("blur", stop, { signal });
  window.addEventListener("keydown", (k) => {
    if (k.key !== "Escape" || !dragging) return;
    k.preventDefault();
    k.stopImmediatePropagation(); // it ends the drag, and closes nothing
    stop();
  }, { signal, capture: true });
  return stop;
}

/** [`followPointer`] for a mouse or pen's main button, ended when the component goes. A touch scrolls instead. */
export function usePointerDrag() {
  const stop = useRef<(() => void) | null>(null);
  useEffect(() => () => stop.current?.(), []);
  return (e: React.PointerEvent, on: Follow) => {
    if (e.button !== 0 || e.pointerType === "touch") return;
    stop.current?.();
    stop.current = followPointer(e, on);
  };
}
