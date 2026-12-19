// A floating window over the viewport: a title bar to drag it by, a close button, and its body. It stays inside the box
// it floats in (its nearest positioned parent). `Float` wraps a tool panel's body: a window when the workspace opened
// it (`tool`), the body alone anywhere else.

import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent, type ReactNode } from "react";
import { X } from "lucide-react";
import { IconButton } from "../../components/ui/primitives";
import { setShared } from "./shared";

interface At { x: number; y: number }
const FIRST: At = { x: 12, y: 12 };
/** Where each window was left, until the studio closes. */
const left = new Map<string, At>();
/** A step of the arrow keys on the title bar, and of Shift with them. */
const STEP = 16, BIG = 64;
/** How far a new window stands from the one opened before it. */
const BESIDE = 28;
/** How much of a window stays inside its box. */
const KEPT_IN = 48;

export function Floating({ id, title, onClose, children, wide }: { id: string; title: string; onClose: () => void; children: ReactNode; wide?: boolean }) {
  // A window opened for the first time stands a step off the last one, not on it.
  const [at, put] = useState<At>(() => left.get(id) ?? { x: FIRST.x + (left.size % 8) * BESIDE, y: FIRST.y + (left.size % 8) * BESIDE });
  useEffect(() => void (left.has(id) || left.set(id, at)), [id, at]);
  const setAt = (to: At) => (left.set(id, to), put(to));
  const box = useRef<HTMLDivElement>(null), from = useRef<{ x: number; y: number; at: At } | null>(null);
  const within = (to: At): At => {
    const el = box.current, parent = el?.offsetParent;
    if (!el || !parent) return to;
    return { x: Math.round(Math.min(parent.clientWidth - KEPT_IN, Math.max(KEPT_IN - el.offsetWidth, to.x))), y: Math.round(Math.min(parent.clientHeight - KEPT_IN, Math.max(0, to.y))) };
  };
  // The box it floats in may have shrunk since it was left (a dock opened, the window made smaller): back inside it.
  useEffect(() => {
    const to = within(at);
    if (to.x !== at.x || to.y !== at.y) setAt(to);
  });
  const onDown = (x: PointerEvent<HTMLDivElement>) => {
    if (x.button !== 0 || (x.target as HTMLElement).closest("button")) return;
    x.currentTarget.setPointerCapture(x.pointerId);
    from.current = { x: x.clientX, y: x.clientY, at };
  };
  const onMove = (x: PointerEvent<HTMLDivElement>) => {
    const f = from.current;
    if (f) setAt(within({ x: f.at.x + x.clientX - f.x, y: f.at.y + x.clientY - f.y }));
  };
  const onKey = (x: KeyboardEvent<HTMLDivElement>) => {
    const by = x.shiftKey ? BIG : STEP;
    const to = x.key === "ArrowLeft" ? { x: at.x - by, y: at.y } : x.key === "ArrowRight" ? { x: at.x + by, y: at.y } : x.key === "ArrowUp" ? { x: at.x, y: at.y - by } : x.key === "ArrowDown" ? { x: at.x, y: at.y + by } : null;
    if (!to) return;
    x.preventDefault();
    x.stopPropagation();
    setAt(within(to));
  };
  return (
    <div
      ref={box} role="dialog" aria-label={title}
      // Its own presses are not the map's: nothing under it is chosen or dragged.
      onPointerDown={(x) => x.stopPropagation()} onClick={(x) => x.stopPropagation()} onWheel={(x) => x.stopPropagation()}
      // Escape closes it from anywhere inside; a field that takes Escape for itself (to drop what was typed) stops it first.
      onKeyDown={(x) => x.key === "Escape" && (x.stopPropagation(), onClose())}
      className="pointer-events-auto absolute z-20 flex max-h-[85%] max-w-[90%] flex-col rounded-sm border border-line-strong bg-bg-0 shadow-xl"
      style={{ left: at.x, top: at.y, width: wide ? "34rem" : undefined }}
    >
      <div
        tabIndex={0} title="Drag to move the window; the arrow keys move it too, and Escape closes it" onPointerDown={onDown} onPointerMove={onMove}
        onPointerUp={() => (from.current = null)} onLostPointerCapture={() => (from.current = null)} onKeyDown={onKey}
        className="flex h-7 shrink-0 cursor-move items-center gap-2 border-b border-line bg-bg-2 pr-0.5 pl-2 text-xs font-medium text-text-0 select-none"
      >
        <span className="min-w-0 flex-1 truncate">{title}</span>
        <IconButton icon={X} label={`Close ${title}`} onClick={onClose} className="h-6! w-6!" />
      </div>
      <div className="min-h-0 flex-1 overflow-auto">{children}</div>
    </div>
  );
}

/** A tool panel's body: a floating window when the workspace's menus open the panel (`tool`), the body itself otherwise. */
export function Float({ tool, title, children }: { tool: string | undefined; title: string; children: ReactNode }) {
  return tool === undefined ? <>{children}</> : <Floating id={tool} title={title} onClose={() => setShared(tool, false)}>{children}</Floating>;
}
