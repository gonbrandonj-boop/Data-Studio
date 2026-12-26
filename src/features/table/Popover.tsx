// A panel under its button, fixed to the window so the card around it never cuts it. Escape and a press outside close it.

import { useEffect, useLayoutEffect, useRef, type ReactNode } from "react";
import { cx } from "../../components/ui/primitives";
import { inFront } from "../../components/paneFocus";

/** `button`: the selector of the button it hangs from, which gets the focus back on Escape. */
export function Popover({ button, label, className, onClose, children, end = false }: { button: string; label: string; className?: string; onClose: () => void; children: ReactNode; /** Hung by its right edge (a button at the right edge of what it stands over). */ end?: boolean }) {
  const panel = useRef<HTMLDivElement>(null);
  useLayoutEffect(() => {
    const el = panel.current;
    const at = inFront(button)?.getBoundingClientRect();
    if (!el || !at) return;
    el.style.left = `${Math.max(4, Math.min(end ? at.right - el.offsetWidth : at.left, window.innerWidth - el.offsetWidth - 12))}px`;
    el.style.top = `${at.bottom + 4}px`;
    el.style.maxHeight = `${window.innerHeight - at.bottom - 12}px`;
    el.focus();
  }, [button, end]);
  useEffect(() => {
    const away = (e: MouseEvent) => {
      const t = e.target as Element;
      if (!panel.current?.contains(t) && !t.closest?.(button)) onClose();
    };
    document.addEventListener("mousedown", away);
    window.addEventListener("resize", onClose);
    return () => {
      document.removeEventListener("mousedown", away);
      window.removeEventListener("resize", onClose);
    };
  });
  return (
    <div
      ref={panel}
      role="dialog"
      aria-label={label}
      tabIndex={-1}
      onKeyDown={(e) => {
        if (e.key !== "Escape") return;
        e.stopPropagation();
        onClose();
        inFront(button)?.focus();
      }}
      className={cx("fixed z-30 overflow-auto rounded-md border border-line-strong bg-bg-1 text-xs float-shadow outline-none", className)}
    >
      {children}
    </div>
  );
}
