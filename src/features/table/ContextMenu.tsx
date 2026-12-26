// A context menu at a point: role="menu", clamped inside the window. Arrows wrap, Home/End jump, Enter/Space run,
// Escape/Tab close. The actions that cannot run show as one muted "Not here" line, the reasons in its title.

import { useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { cx } from "../../components/ui/primitives";

interface ContextMenuProps<A extends string> {
  label?: string;
  x: number;
  y: number;
  /** `group`: a line is drawn where it differs from the item before. */
  items: { action: A; label: string; shortcut?: string; group?: number }[];
  absent?: { label: string; reason: string }[];
  onAction: (a: A) => void;
  onClose: () => void;
}

export function ContextMenu<A extends string>({ label = "Table menu", x, y, items, absent = [], onAction, onClose }: ContextMenuProps<A>) {
  const ref = useRef<HTMLDivElement>(null);
  const noteId = useId();
  const [at, setAt] = useState({ x, y });
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const { width, height } = el.getBoundingClientRect();
    setAt({ x: Math.max(4, Math.min(x, window.innerWidth - width - 4)), y: Math.max(4, Math.min(y, window.innerHeight - height - 4)) });
    el.querySelector<HTMLElement>("[role=menuitem]")?.focus();
  }, [x, y]);
  useEffect(() => {
    const away = (e: Event) => ref.current && !ref.current.contains(e.target as Node) && onClose();
    window.addEventListener("mousedown", away, true);
    window.addEventListener("blur", onClose);
    window.addEventListener("resize", onClose);
    return () => {
      window.removeEventListener("mousedown", away, true);
      window.removeEventListener("blur", onClose);
      window.removeEventListener("resize", onClose);
    };
  }, [onClose]);

  const onKeyDown = (e: React.KeyboardEvent) => {
    const els = [...(ref.current?.querySelectorAll<HTMLElement>("[role=menuitem]") ?? [])];
    const cur = els.indexOf(document.activeElement as HTMLElement);
    const go = (i: number) => (e.preventDefault(), els[(i + els.length) % els.length]?.focus());
    if (e.key === "ArrowDown") go(cur + 1);
    else if (e.key === "ArrowUp") go(cur - 1);
    else if (e.key === "Home") go(0);
    else if (e.key === "End") go(-1);
    else if (e.key === "Escape" || e.key === "Tab") (e.preventDefault(), onClose());
  };

  return (
    <div
      ref={ref}
      role="menu"
      aria-label={label}
      aria-describedby={absent.length ? noteId : undefined}
      onKeyDown={onKeyDown}
      onContextMenu={(e) => e.preventDefault()}
      // The shared menu plane and rows (studio.css `.studio-pop`, `.menu-item`): Direction D v31's context menu.
      className="studio-pop fixed z-50 max-h-[calc(100vh-8px)] max-w-[340px] min-w-[232px] overflow-y-auto p-[5px]"
      style={{ left: at.x, top: at.y }}
    >
      {items.map((i, n) => (
        <button
          key={i.action}
          type="button"
          role="menuitem"
          className={cx("menu-item justify-between gap-6 px-2.5!", n > 0 && i.group !== undefined && i.group !== items[n - 1]?.group && "menu-divided")}
          onClick={() => onAction(i.action)}
        >
          <span className="min-w-0 truncate">{i.label}</span>
          {i.shortcut && <kbd>{i.shortcut}</kbd>}
        </button>
      ))}
      {absent.length > 0 && (
        <div id={noteId} className="mt-[5px] max-w-[320px] border-t border-[var(--hair)] px-2.5 pt-1.5 pb-1 text-2xs text-text-3" title={absent.map((a) => `${a.label}: ${a.reason}`).join("\n")}>
          Not here: {absent.map((a) => a.label).join(", ")}
        </div>
      )}
    </div>
  );
}
