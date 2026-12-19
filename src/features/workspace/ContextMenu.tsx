// A menu at the pointer: the commands for what was right-clicked. Escape, a press elsewhere or a command closes it.

import { useEffect, useRef } from "react";
import { cx } from "../../components/ui/primitives";
import { modalOpen } from "./commands";
import type { Command } from "./MenuBar";

export function ContextMenu({ at, items, onClose, label = "For what is chosen" }: { at: { x: number; y: number }; items: readonly (Command | null)[]; onClose: () => void; label?: string }) {
  const box = useRef<HTMLDivElement>(null), close = useRef(onClose);
  close.current = onClose; // the listeners are set once: a new function at each render of the opener does not set them again
  useEffect(() => {
    // A press on the button that opened it is that button's: it closes the menu itself.
    const away = (x: PointerEvent) => box.current && !box.current.contains(x.target as Node) && !(x.target as Element).closest?.('[aria-haspopup="menu"][aria-expanded="true"]') && close.current();
    const keys = (x: KeyboardEvent) => x.key === "Escape" && (x.stopPropagation(), close.current());
    window.addEventListener("pointerdown", away, true);
    window.addEventListener("keydown", keys, true);
    box.current?.querySelector<HTMLButtonElement>("button:not([aria-disabled=true])")?.focus();
    return () => (window.removeEventListener("pointerdown", away, true), window.removeEventListener("keydown", keys, true));
  }, []);
  const move = (by: 1 | -1) => {
    const all = [...(box.current?.querySelectorAll<HTMLButtonElement>("button:not([aria-disabled=true])") ?? [])], now = all.indexOf(document.activeElement as HTMLButtonElement);
    all[(now + by + all.length) % all.length]?.focus();
  };
  return (
    <div
      ref={box} role="menu" aria-label={label} onContextMenu={(x) => x.preventDefault()}
      onKeyDown={(x) => (x.key === "ArrowDown" || x.key === "ArrowUp") && (x.preventDefault(), x.stopPropagation(), move(x.key === "ArrowDown" ? 1 : -1))}
      // Kept inside the window: a menu opened near its right or bottom edge is drawn to the pointer's other side.
      className="fixed z-50 min-w-52 rounded-sm border border-line-strong bg-bg-0 p-1 shadow-xl"
      style={{ left: at.x, top: at.y, transform: `translate(${at.x > window.innerWidth - 240 ? "-100%" : "0"}, ${at.y > window.innerHeight - 320 ? "-100%" : "0"})` }}
    >
      {items.map((c, n) =>
        c === null ? (
          <div key={`line-${n}`} role="separator" className="my-1 border-t border-line" />
        ) : (
          <button
            key={c.id} type="button" role="menuitem" aria-disabled={!!c.why} title={c.why ?? undefined} onClick={() => c.why || (onClose(), modalOpen() || c.run())}
            className={cx("flex h-7 w-full items-center gap-2 rounded-xs px-2 text-left text-xs focus:outline-none", c.why ? "cursor-not-allowed text-text-3" : "text-text-1 hover:bg-gold/15 hover:text-text-0 focus:bg-gold/15 focus:text-text-0")}
          >
            <span className="min-w-0 flex-1 truncate">{c.name}</span>
            {c.keys && <kbd className="shrink-0 font-mono text-2xs text-text-3">{c.keys}</kbd>}
          </button>
        ),
      )}
    </div>
  );
}
