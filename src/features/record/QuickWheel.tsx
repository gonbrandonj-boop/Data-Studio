// The wheel of "Quick tools" (quickTools.ts): eight ways of the selected row around its name. Opened by Q while the
// stage has the keyboard, by a right click on the stage that did not drag, and by the command of the same name. It
// only leads to ways the studio already has.

import { useEffect, useLayoutEffect, useRef, useState, type KeyboardEvent, type MouseEvent, type PointerEvent } from "react";
import { createPortal } from "react-dom";
import { Box, ClipboardCheck, Columns2, History, Network, Search, SquarePen, Table2, X, type LucideIcon } from "lucide-react";
import { cx } from "../../components/ui/primitives";
import { standTools } from "./pinStore";
import { isQuickKey, isStill, quickKey, spoke, wheelAt, type QuickId, type QuickTool } from "./quickTools.ts";

const ICONS: Record<QuickId, LucideIcon> = { links: Network, workshop: Box, compare: Columns2, editor: SquarePen, history: History, grid: Table2, find: Search, review: ClipboardCheck };
const SIZE = 332, RADIUS = 118;
const OWN = "button, input, select, textarea, [role=menu], [role=dialog], [contenteditable=true]";

const drawn = (el: HTMLElement | null | undefined): el is HTMLElement => !!el && el.isConnected && el.getClientRects().length > 0;

export interface WheelAt { x: number; y: number; /** What had the keyboard: it has it again when the wheel closes on nothing. */ back: HTMLElement | null }

/** When the wheel is asked for. `on`: a row is shown with its ways. The handlers go on the element that holds the
 *  stage (`[data-stage-keys]`); the command asks through pinStore. */
export function useQuickWheel(tableId: number, on: boolean) {
  const [open, setOpen] = useState<WheelAt | null>(null);
  const host = useRef<HTMLElement | null>(null);
  const pressed = useRef<{ x: number; y: number } | null>(null);
  /** The stage, while it is drawn: a window too narrow for the model's column has none to show. */
  const stage = (): HTMLElement | null => {
    const el = host.current?.querySelector<HTMLElement>("[data-stage-keys]");
    return el && el.getClientRects().length > 0 ? el : null;
  };
  // Over the stage; with the stage not drawn, in the middle of the window (never a corner).
  const middle = (): { x: number; y: number } => {
    const r = stage()?.getBoundingClientRect();
    return r ? { x: r.left + r.width / 2, y: r.top + r.height / 2 } : { x: innerWidth / 2, y: innerHeight / 2 };
  };
  /** The list of rows this stage stands beside (the nearest one around it), while it is drawn. */
  const rows = (): HTMLElement | null => {
    for (let el = host.current?.parentElement; el; el = el.parentElement) {
      const list = el.querySelector<HTMLElement>(".record-list");
      if (list) return list.getClientRects().length > 0 ? list : null;
    }
    return null;
  };
  // What had the keyboard. A menu or the search of commands is off the page before its command runs, so nothing has
  // it then: the stage takes it, where Q opens the wheel again; with no stage drawn, the list of rows.
  const back = (): HTMLElement | null => (document.activeElement instanceof HTMLElement && document.activeElement !== document.body ? document.activeElement : (stage() ?? rows()));
  const ask = useRef(() => {});
  useLayoutEffect(() => void (ask.current = () => on && setOpen({ ...middle(), back: back() })));
  useEffect(() => (on ? standTools(tableId, () => ask.current()) : undefined), [tableId, on]);
  // The row went away under the open wheel: it closes, and the keyboard is where it was.
  const shown = useRef(open);
  useLayoutEffect(() => void (shown.current = open));
  useEffect(() => {
    if (on || !shown.current) return;
    const was = shown.current.back;
    setOpen(null);
    (drawn(was) ? was : (stage() ?? rows()))?.focus({ preventScroll: true }); // with the row the stage goes too: the list of rows then
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [on]);
  const onStage = (target: EventTarget) => target instanceof Element && !!target.closest("[data-stage-keys]") && !target.closest(OWN);
  return {
    open,
    close: () => setOpen(null),
    home: (): HTMLElement | null => stage() ?? rows(),
    /** The key was pressed with the keyboard on the model, not in a control of its own. */
    onStage,
    handlers: {
      ref: (el: HTMLElement | null) => void (host.current = el),
      onKeyDown: (e: KeyboardEvent<HTMLElement>) => {
        if (!on || e.defaultPrevented || !isQuickKey({ ...e, isComposing: e.nativeEvent.isComposing }) || !onStage(e.target)) return;
        e.preventDefault();
        ask.current();
      },
      onPointerDownCapture: (e: PointerEvent<HTMLElement>) => void (pressed.current = e.button === 2 && onStage(e.target) ? { x: e.clientX, y: e.clientY } : null),
      onContextMenu: (e: MouseEvent<HTMLElement>) => {
        const from = pressed.current;
        pressed.current = null;
        if (!on || !from || !onStage(e.target) || !isStill(from, { x: e.clientX, y: e.clientY })) return;
        e.preventDefault();
        setOpen({ ...from, back: back() });
      },
    },
  };
}

/** `home`: where the keyboard goes when what had it is no longer drawn (the hook's `home`). */
export function QuickWheel(p: { name: string; sub: string; at: WheelAt; tools: QuickTool[]; run: (id: QuickId) => void; onClose: () => void; home: () => HTMLElement | null }) {
  const box = useRef<HTMLDivElement>(null);
  const [at, setAt] = useState(0);
  const [why, setWhy] = useState<string | null>(null);
  const [pos, setPos] = useState(() => wheelAt(p.at.x, p.at.y, SIZE, { width: innerWidth, height: innerHeight }));
  useLayoutEffect(() => {
    const place = () => setPos(wheelAt(p.at.x, p.at.y, SIZE, { width: innerWidth, height: innerHeight }));
    box.current?.focus({ preventScroll: true });
    window.addEventListener("resize", place);
    return () => window.removeEventListener("resize", place);
  }, [p.at.x, p.at.y]);
  /** Closes on nothing: the keyboard goes back to where it was. */
  // The keyboard goes back to what had it; where that is no longer drawn (the window was made narrow under the open
  // wheel), to the stage or the list of rows.
  const giveBack = () => (drawn(p.at.back) ? p.at.back : p.home())?.focus({ preventScroll: true });
  const leave = () => {
    p.onClose();
    giveBack();
  };
  const run = (i: number) => {
    const tool = p.tools[i];
    if (!tool) return;
    setAt(i);
    if (tool.off) return setWhy(tool.off); // said in the wheel; it stays open
    p.onClose();
    // The keyboard is back where it was before the tool runs: a window the tool opens gives it back there when it
    // closes, and a tool that only says something leaves it there. A tool that moves it (Find field) moves it after.
    giveBack();
    p.run(tool.id);
  };
  const onKey = (e: KeyboardEvent<HTMLDivElement>) => {
    const key = quickKey({ ...e, repeat: e.repeat, isComposing: e.nativeEvent.isComposing }, at, p.tools.length);
    if (!key) return;
    e.preventDefault();
    e.stopPropagation();
    if (key.kind === "wait") return;
    if (key.kind === "close") leave();
    else if (key.kind === "run") run(key.at);
    else (setAt(key.at), setWhy(null));
  };
  const shown = p.tools[at];
  const off = why ?? shown?.off ?? null;
  return createPortal(
    // A press outside closes it and takes nothing else with it: the press is not the page's (the keyboard stays where
    // `leave` put it). A right press outside closes it when its menu is asked for, so that no menu of the window's
    // opens under it; one inside the wheel asks for nothing.
    <div data-quick-wheel className="fixed inset-0 z-40"
      onMouseDown={(e) => { if (e.target !== e.currentTarget) return; e.preventDefault(); if (e.button !== 2) leave(); }}
      onContextMenu={(e) => { e.preventDefault(); if (e.target === e.currentTarget) leave(); }}>
      <div role="dialog" aria-modal="true" aria-label={`Quick tools for ${p.name}`}
        className="studio-hud absolute -translate-x-1/2 -translate-y-1/2 rounded-full" style={{ left: pos.x, top: pos.y, width: SIZE, height: SIZE }}>
        {/* The list of tools has the keyboard, so the tool it stands on is the one a screen reader says. */}
        <div ref={box} role="menu" aria-label={`Quick tools for ${p.name}`} aria-activedescendant={`quick-tool-${at}`} tabIndex={-1} onKeyDown={onKey} className="absolute inset-0 rounded-full outline-none">
          {p.tools.map((tool, i) => {
            const Icon = ICONS[tool.id];
            const s = spoke(i, p.tools.length, RADIUS);
            return (
              <button key={tool.id} id={`quick-tool-${i}`} type="button" role="menuitem" tabIndex={-1} data-quick-tool={tool.id} aria-disabled={tool.off ? true : undefined} aria-keyshortcuts={String(i + 1)}
                title={`${tool.off ?? tool.title} · ${i + 1}`} onMouseEnter={() => (setAt(i), setWhy(null))} onMouseDown={(e) => e.preventDefault()} onClick={() => run(i)}
                className={cx("absolute flex h-[62px] w-[78px] -translate-x-1/2 -translate-y-1/2 flex-col items-center justify-center gap-1 rounded-md border text-2xs font-medium",
                  i === at ? "border-gold/60 bg-gold/10 text-text-0" : "border-transparent text-text-1", tool.off && "opacity-50")}
                style={{ left: SIZE / 2 + s.x, top: SIZE / 2 + s.y }}>
                <Icon size={18} strokeWidth={1.75} aria-hidden />
                <span className="flex items-center gap-1">{tool.name}<kbd aria-hidden className="font-mono text-text-3">{i + 1}</kbd></span>
              </button>
            );
          })}
        </div>
        {/* The words take no press of their own (their corners reach the tools beside them); the name, for its
            tooltip, and the close button do, and a press on those keeps the keyboard in the list of tools. */}
        <div className="pointer-events-none absolute top-1/2 left-1/2 flex w-[150px] -translate-x-1/2 -translate-y-1/2 flex-col items-center gap-0.5 text-center" onMouseDown={(e) => e.preventDefault()}>
          <strong className="pointer-events-auto max-w-full truncate text-xs text-text-0" title={p.name}>{p.name}</strong>
          <small className="max-w-full truncate text-2xs text-text-2">{p.sub}</small>
          <p role="status" className={cx("line-clamp-4 min-h-[30px] text-2xs", off ? "text-warn" : "text-text-2")}>{off ?? shown?.title ?? ""}</p>
          <button type="button" tabIndex={-1} aria-label="Close quick tools" title="Close (Esc or Q)" onClick={leave} className="pointer-events-auto flex size-6 items-center justify-center rounded-sm text-text-2 hover:bg-bg-3 hover:text-text-0"><X size={13} aria-hidden /></button>
        </div>
      </div>
    </div>,
    document.body,
  );
}
