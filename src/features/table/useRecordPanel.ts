// The record panel's state in the editor: open or not, whether its value editor is open, and Inspect.
import { useEffect, useRef, useState, type RefObject } from "react";
import { useKept } from "../../lib/useKept";

/** `first`: open until the user closes it. The panel's open state, whether its value editor is open (auto-save waits), and Inspect. */
export function useRecordPanel(tableId: number, scrollRef: RefObject<HTMLDivElement | null>, first: boolean) {
  const [open, setOpen] = useKept(`table:${tableId}:record`, first);
  const [editing, setEditing] = useState(false);
  const [asked, setAsked] = useState(0);
  const ref = useRef<HTMLElement>(null);
  const focusGrid = () => scrollRef.current?.focus({ preventScroll: true });
  // Inspect focuses the first value once the panel is drawn: after the key handler or the menu has focused the grid.
  // An effect, not a frame callback: a late frame would take focus from an editor opened meanwhile.
  useEffect(() => {
    if (asked) ref.current?.querySelector<HTMLElement>("[data-value]")?.focus();
  }, [asked]);
  return {
    open,
    editing,
    setEditing,
    ref,
    focusGrid,
    toggle: () => setOpen((o) => !o),
    close: () => (setOpen(false), focusGrid()),
    /** Opens the panel and focuses its first value. */
    inspect: () => (setOpen(true), setAsked((n) => n + 1)),
  };
}
