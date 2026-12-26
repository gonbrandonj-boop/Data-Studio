// The sidebar's Quick edit (Ctrl+E): find any table of the client in front, or open a pin or a most edited table.

import { lazy, Suspense, useEffect, useRef, useState, type KeyboardEvent } from "react";
import { useShellAsked } from "./shellAsk";
import { Zap } from "lucide-react";
import { errorMessage } from "../lib/api";
import { FORMS, useApp } from "../stores/app";
import { askReview } from "../features/review/ask";
import { cx } from "./ui/primitives";
import type { QuickAt } from "./QuickRecord";

const QuickTables = lazy(() => import("./QuickTables"));

export const ROW = "flex min-h-8 w-full min-w-0 items-center gap-2 rounded-sm px-2.5 py-1 text-left text-sm text-text-1 hover:bg-bg-3 hover:text-text-0 focus:bg-bg-3 focus:text-text-0 focus:outline-none";

export function QuickEdit() {
  const [open, setOpen] = useState(false);
  const [busy, setBusy] = useState(false);
  const toast = useApp((s) => s.toast);
  const box = useRef<HTMLDivElement>(null);
  // The record a review was opened from: Quick edit comes back at it when the review closes.
  const [from, setFrom] = useState<{ at: QuickAt; query: string } | null>(null);
  const button = useRef<HTMLButtonElement>(null);
  const rows = () => [...(box.current?.querySelectorAll<HTMLElement>("[role=dialog] :is(input, button)") ?? [])];

  useEffect(() => {
    const onKey = (e: globalThis.KeyboardEvent) => {
      if (!e.ctrlKey || e.altKey || e.shiftKey || e.key.toLowerCase() !== "e" || document.querySelector(FORMS)) return;
      e.preventDefault();
      setFrom(null);
      setOpen(true);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  useShellAsked("quick", () => {
    if (document.querySelector(FORMS)) return;
    setFrom(null);
    setOpen(true);
  });
  useEffect(() => {
    if (!open) return;
    if (!from) rows()[0]?.focus();
    const away = (e: MouseEvent) => !box.current?.contains(e.target as Node) && setOpen(false);
    window.addEventListener("mousedown", away, true);
    return () => window.removeEventListener("mousedown", away, true);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- once as it opens
  }, [open]);

  const run = async (what: () => Promise<unknown>) => {
    setOpen(false);
    setBusy(true);
    await what().catch((e) => toast("error", errorMessage(e)));
    setBusy(false);
  };
  const review = (tableId: number, at: QuickAt, query: string) => {
    setOpen(false);
    // Quick edit is over whatever tab is in front: Review stays beside that tab (and beside its table's own).
    askReview(tableId, () => (setFrom({ at, query }), setOpen(true)), useApp.getState().activeTab);
  };
  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape") return setOpen(false), button.current?.focus();
    const step = { ArrowDown: 1, ArrowUp: -1, ArrowRight: 1, ArrowLeft: -1 }[e.key];
    // Left and right move the caret in the search box.
    if (!step || (e.target instanceof HTMLInputElement && (e.key === "ArrowRight" || e.key === "ArrowLeft"))) return;
    e.preventDefault();
    const all = rows();
    const now = document.activeElement as HTMLElement;
    const beside = all[all.indexOf(now) + step];
    if (e.key === "ArrowRight" || e.key === "ArrowLeft") return beside?.focus();
    // Rows hold one button or two: the nearest row that way, then its button nearest to this one.
    const from = now.getBoundingClientRect();
    const far = (b: Element) => [(b.getBoundingClientRect().top - from.top) * step, Math.abs(b.getBoundingClientRect().left - from.left)] as const;
    const [to] = all.filter((b) => far(b)[0] > from.height / 2).sort((x, y) => far(x)[0] - far(y)[0] || far(x)[1] - far(y)[1]);
    to?.focus();
  };
  return (
    <div ref={box} className="studio-quick relative flex h-full shrink-0 items-center" onBlur={(e) => e.relatedTarget && !box.current?.contains(e.relatedTarget) && setOpen(false)}>
      <button
        ref={button}
        type="button"
        aria-haspopup="dialog"
        aria-expanded={open}
        aria-busy={busy}
        title="Find any table of the client in front, and the tables and records you pinned (Ctrl+E)"
        onClick={() => (setFrom(null), setOpen(!open))}
        aria-label="Quick edit"
        className="title-button title-quick"
      >
        <Zap size={16} strokeWidth={1.65} className={cx("shrink-0 text-gold", busy && "animate-pulse")} />
        <span className="title-word">{busy ? "Opening…" : "Quick Edit"}</span>
      </button>
      {open && (
        <div role="dialog" aria-label="Quick edit" onKeyDown={onKeyDown} className="studio-pop absolute top-full right-0 z-50 -mt-1 max-h-[calc(100vh-5rem)] w-[440px] overflow-y-auto rounded-md border border-line-strong bg-bg-0 p-2">
          <Suspense fallback={null}>
            <QuickTables from={from} review={review} run={(what) => void run(what)} onRows={() => rows()[0]?.focus()} />
          </Suspense>
        </div>
      )}
    </div>
  );
}
