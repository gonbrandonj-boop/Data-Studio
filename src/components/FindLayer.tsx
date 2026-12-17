// Find (Ctrl+K), over any screen: its button, its key and its window. What is in the window loads on first use
// (features/Find); the window itself does not, so no key typed meanwhile reaches the screen behind.

import { lazy, Suspense, useEffect, useRef } from "react";
import { flushSync } from "react-dom";
import { Search } from "lucide-react";
import { FORMS, useApp } from "../stores/app";
import { ErrorBoundary } from "./ErrorBoundary";
import { cx } from "./ui/primitives";

const Find = lazy(() => import("../features/Find"));

export const FIND_INPUT = "h-14 w-full shrink-0 bg-transparent pr-4 pl-12 text-base text-text-0 placeholder:text-text-2 focus:outline-none";
export const FIND_HINT = "Type a command, a file, or a record's number";

/** Where the keyboard was when Find opened. */
let from: HTMLElement | null = null;
/** A table's right-click menu counts too: it acts on the row it was opened on. */
const blocked = () => !!document.querySelector(`${FORMS}, [role="menu"]`);

function showFind(): void {
  if (blocked()) return void useApp.getState().toast("warn", "Finish or close the open form, then use Find");
  from = document.activeElement as HTMLElement | null;
  useApp.setState({ finding: "open" });
}

/** Closes Find. `open`, the choice made in it, runs once Find is off the page: an open dialog keeps a table behind. The
 *  keyboard goes back where it was, but not after a choice: a second Enter would act there. */
async function leave(open?: () => unknown): Promise<void> {
  flushSync(() => useApp.setState({ finding: open ? "busy" : null }));
  if (!open) return from?.focus({ preventScroll: true });
  await open();
  if (useApp.getState().finding === "busy") useApp.setState({ finding: null });
}

export function FindButton() {
  const busy = useApp((s) => s.finding === "busy");
  return (
    <button
      type="button"
      aria-haspopup="dialog"
      aria-busy={busy}
      title={`${FIND_HINT} (Ctrl+K)`}
      onClick={showFind}
      className="studio-find mb-1 flex h-9 w-full shrink-0 items-center gap-2.5 rounded-sm border border-line-strong bg-bg-0 px-2.5 text-sm text-text-2 hover:border-text-0 hover:text-text-0"
    >
      <Search size={16} className={cx(busy && "animate-pulse text-gold")} /> {busy ? "Opening…" : "Find"}
      <kbd aria-hidden="true" className="ml-auto font-mono text-2xs">
        Ctrl K
      </kbd>
    </button>
  );
}

export function FindLayer() {
  const open = useApp((s) => s.finding === "open");
  const early = useRef("");
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !e.isComposing && useApp.getState().finding === "open") return void leave();
      if (!e.ctrlKey || e.altKey || e.shiftKey || e.key.toLowerCase() !== "k" || blocked()) return;
      e.preventDefault();
      showFind();
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, []);
  useEffect(() => {
    if (!open) early.current = "";
  }, [open]);
  if (!open) return null;
  return (
    <div
      className="studio-scrim fixed inset-0 z-40 flex items-start justify-center bg-black/60 pt-[12vh]"
      onMouseDown={(e) => {
        if (e.target !== e.currentTarget) return;
        e.preventDefault(); // the press would take the keyboard from where it goes back to
        if (e.detail < 2) void leave(); // not the second click on the Find button
      }}
    >
      {/* The screen behind has keys of its own (Ctrl+S in a config file): only Escape goes on, to the listener above. */}
      <div
        role="dialog"
        aria-modal="true"
        aria-label="Find"
        onKeyDown={(e) => e.key !== "Escape" && e.stopPropagation()}
        className="studio-modal relative flex max-h-[70vh] w-[min(680px,90vw)] flex-col overflow-hidden rounded-md border border-line-strong bg-bg-0 shadow-[0_20px_60px_rgba(0,0,0,0.6)]"
      >
        <Search aria-hidden size={18} className="pointer-events-none absolute top-[19px] left-4 text-gold" />
        <ErrorBoundary>
          <Suspense fallback={<input autoFocus aria-busy="true" aria-label="Loading Find" placeholder={FIND_HINT} className={FIND_INPUT} onChange={(e) => (early.current = e.target.value)} />}>
            <Find early={early} onClose={leave} />
          </Suspense>
        </ErrorBoundary>
      </div>
    </div>
  );
}
