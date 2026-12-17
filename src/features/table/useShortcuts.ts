import { Suspense, createElement, lazy, useRef, useState, type ReactNode } from "react";

// Loaded on first use: the panel stays out of the startup chunk.
const ShortcutsPanel = lazy(() => import("./ShortcutsPanel"));

/** F1, More and the map inspector's Keyboard shortcuts button: `layer` goes in the editor's tree; closing puts focus back where it was. */
export function useShortcuts(): { show: () => void; layer: ReactNode } {
  const [open, setOpen] = useState(false);
  const from = useRef<Element | null>(null);
  const close = () => (setOpen(false), (from.current as HTMLElement | null)?.focus?.({ preventScroll: true }));
  return {
    show: () => ((from.current = document.activeElement), setOpen(true)),
    // While the chunk loads the fallback is a dialog, so grid keys and auto-save wait.
    layer: open ? createElement(Suspense, { fallback: createElement("div", { role: "dialog", "aria-busy": true, "aria-label": "Loading" }) }, createElement(ShortcutsPanel, { onClose: close })) : null,
  };
}
