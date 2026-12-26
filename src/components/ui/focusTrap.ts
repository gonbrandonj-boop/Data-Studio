// A window over the page keeps the keyboard inside it: Tab goes round its own controls, Escape closes only the one in
// front, and the control that opened it has the keyboard again when it closes (docs/REDESIGN.md, task B12).

import { useEffect, useRef, useState, type RefObject } from "react";

/** What Tab can land on. A control that is off, hidden or taken out of the order (`tabindex="-1"`) is not among them. */
export const TABBABLE =
  'a[href], button:not([disabled]), input:not([disabled]):not([type="hidden"]), select:not([disabled]), textarea:not([disabled]), summary, [contenteditable="true"], [tabindex]:not([tabindex="-1"])';

/** Where Tab goes among `count` controls from the one at `at` (-1: the keyboard is not on any of them): round and
 *  round, never out. `undefined` when the window holds nothing to land on. */
export function nextInTrap(count: number, at: number, back: boolean): number | undefined {
  if (count <= 0) return undefined;
  if (at < 0 || at >= count) return back ? count - 1 : 0;
  return (at + (back ? count - 1 : 1)) % count;
}

/** Whether a key press belongs to the window in front: the last one opened that is still open. */
export const inFront = <T,>(open: readonly T[], one: T): boolean => open.length > 0 && open[open.length - 1] === one;

const open: HTMLElement[] = [];

// Inside a folded <details> a control can still have a box: it is not shown, and Tab does not land on it.
const shown = (el: HTMLElement) => el.getClientRects().length > 0 && (typeof el.checkVisibility !== "function" || el.checkVisibility());

/** Keeps the keyboard in `box` while it is open, and gives Escape to `onClose` only when `box` is the window in front. */
export function useFocusTrap(box: RefObject<HTMLElement | null>, onClose: () => void): void {
  // Where the keyboard was as the window was first drawn. Read here and not in the effect below: a window that puts
  // the keyboard on a control of its own (`autoFocus`) has done so by then, and the way back would be lost.
  const [from] = useState(() => (document.activeElement instanceof HTMLElement ? document.activeElement : null));
  const inside = useRef<HTMLElement | null>(null);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    // `from` may be gone by now: a window drawn in the place of another (the editor after "Loading the editor") read
    // it while the first still had the keyboard. The first has given the keyboard back as it went, so what has it now
    // is the way back; without this the second window would close onto nothing.
    const before = from?.isConnected && !el.contains(from) ? from : document.activeElement instanceof HTMLElement && document.activeElement !== document.body && !el.contains(document.activeElement) ? document.activeElement : null;
    open.push(el);
    // A window that put the keyboard on a control of its own (`autoFocus`) keeps it there. In development every
    // effect is run, undone and run again: the control that had the keyboard at the undoing has it again.
    const own = inside.current?.isConnected && el.contains(inside.current) ? inside.current : el;
    if (!el.contains(document.activeElement)) own.focus({ preventScroll: true });
    return () => {
      inside.current = document.activeElement instanceof HTMLElement && el.contains(document.activeElement) ? document.activeElement : null;
      const at = open.lastIndexOf(el);
      if (at >= 0) open.splice(at, 1);
      if (before?.isConnected) before.focus({ preventScroll: true });
    };
  }, [box, from]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const el = box.current;
      if (!el || !inFront(open, el)) return;
      if (e.key === "Escape") return onClose();
      if (e.key !== "Tab") return;
      const stops = [...el.querySelectorAll<HTMLElement>(TABBABLE)].filter(shown);
      const at = stops.indexOf(document.activeElement as HTMLElement);
      const edge = at < 0 || (e.shiftKey ? at === 0 : at === stops.length - 1);
      if (!edge) return; // inside its own order the browser's Tab is right, and stays the browser's
      e.preventDefault();
      const to = nextInTrap(stops.length, at, e.shiftKey);
      ((to === undefined ? undefined : stops[to]) ?? el).focus();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [box, onClose]);
}
