// The sidebar's Quick edit (Ctrl+E): one click opens what the user pinned.

import { lazy, Suspense, useEffect, useRef, useState, type KeyboardEvent } from "react";
import { Zap } from "lucide-react";
import { errorMessage } from "../lib/api";
import { FORMS, useApp } from "../stores/app";
import { cx } from "./ui/primitives";

const Pins = lazy(() => import("./Pins"));

export const ROW = "flex min-h-8 w-full min-w-0 items-center gap-2 rounded-sm px-2.5 py-1 text-left text-sm text-text-1 hover:bg-bg-3 hover:text-text-0 focus:bg-bg-3 focus:text-text-0 focus:outline-none";

export function QuickEdit() {
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const toast = useApp((s) => s.toast);
  const box = useRef<HTMLDivElement>(null);
  const button = useRef<HTMLButtonElement>(null);
  const rows = () => [...(box.current?.querySelectorAll<HTMLButtonElement>("[role=dialog] button") ?? [])];

  useEffect(() => {
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (!e.ctrlKey || e.altKey || e.shiftKey || e.key.toLowerCase() !== "e" || document.querySelector(FORMS)) return;
      e.preventDefault();
      setOpen(true);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  useEffect(() => {
    if (!open) return;
    rows()[0]?.focus();
    const away = (e: MouseEvent) => !box.current?.contains(e.target as Node) && setOpen(false);
    window.addEventListener("mousedown", away, true);
    return () => window.removeEventListener("mousedown", away, true);
  }, [open]);

  const run = async (what: () => Promise<unknown>) => {
    setOpen(false);
    setBusy(true);
    await what().catch((e) => toast("error", errorMessage(e)));
    setBusy(false);
  };
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape") return setOpen(false), button.current?.focus();
    const step = { ArrowDown: 1, ArrowUp: -1, ArrowRight: 1, ArrowLeft: -1 }[e.key];
    if (!step) return;
    e.preventDefault();
    const all = rows();
    const now = document.activeElement as HTMLButtonElement;
    const beside = all[all.indexOf(now) + step];
    if (e.key === "ArrowRight" || e.key === "ArrowLeft") return beside?.focus();
    // Rows hold one button or two: the nearest row that way, then its button nearest to this one.
    const from = now.getBoundingClientRect();
    const far = (b: Element) => [(b.getBoundingClientRect().top - from.top) * step, Math.abs(b.getBoundingClientRect().left - from.left)] as const;
    const [to] = all.filter((b) => far(b)[0] > from.height / 2).sort((x, y) => far(x)[0] - far(y)[0] || far(x)[1] - far(y)[1]);
    to?.focus();
  };
  return (
    <div ref={box} className="studio-quick relative mb-2 shrink-0" onBlur={(e) => e.relatedTarget && !box.current?.contains(e.relatedTarget) && setOpen(false)}>
      <button
        ref={button}
        type="button"
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-busy={busy}
        title="The tables and records you pinned (Ctrl+E)"
        onClick={() => setOpen(!open)}
        className={cx("flex h-9 w-full items-center gap-2.5 rounded-sm border px-2.5 text-sm", open ? "border-gold/60 bg-gold/15 text-gold" : "border-line-strong bg-bg-0 text-text-2 hover:border-text-0 hover:text-text-0")}
      >
        <Zap size={16} className={cx("text-gold", busy && "animate-pulse")} /> {busy ? "Opening…" : "Quick edit"}
        <kbd aria-hidden="true" className="ml-auto font-mono text-2xs">
          Ctrl E
        </kbd>
      </button>
      {open && (
        <div role="dialog" aria-label="Quick edit" onKeyDown={onKeyDown} className="absolute top-full left-0 z-50 mt-1 max-h-[calc(100vh-9.5rem)] w-[400px] overflow-y-auto rounded-md border border-line-strong bg-bg-1 p-2 shadow-lg">
          <Suspense fallback={null}>
            <Pins run={(what) => void run(what)} onRows={() => rows()[0]?.focus()} />
          </Suspense>
        </div>
      )}
    </div>
  );
}
