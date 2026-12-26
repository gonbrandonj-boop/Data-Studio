// The frame of Review changes: a pane docked at the right of the workspace (the table beside it stays in sight and
// in use), or the window over everything. Same title, body and footer either way.
import { useEffect, useRef, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { PanelRight, SquareArrowOutUpRight, X } from "lucide-react";
import { Modal } from "../../components/Modal";
import { setReviewAs, type ReviewAs } from "./frame";

const HEAD_BUTTON = "flex h-7 w-7 items-center justify-center rounded-sm text-text-2 hover:bg-bg-3 hover:text-text-0";

/** `hidden`: the window gives way to a dialog over it. `away`: its tab is not on screen, so it waits, kept whole. */
export function ReviewFrame({ as, title, onClose, footer, hidden, away, children }: { as: ReviewAs; title: string; onClose: () => void; footer: ReactNode; hidden: boolean; away: boolean; children: ReactNode }) {
  const pane = useRef<HTMLElement>(null);
  const win = useRef<HTMLDivElement>(null);
  // Review takes the keys once, when it opens (as a pane or as a window): what was typed in the table before stays
  // where it was. When it closes they go back to what had them, unless something else took them meanwhile.
  useEffect(() => {
    const before = document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const frame = as === "pane" ? pane.current : win.current;
    frame?.focus();
    return () => {
      const at = document.activeElement;
      if ((!at || at === document.body || frame?.contains(at)) && before?.isConnected) before.focus();
    };
  }, [as]);
  if (as === "window") {
    return createPortal(
      <div ref={win} tabIndex={-1} data-review-frame className={hidden || away ? "hidden" : "contents"}>
        <Modal title={title} width={980} onClose={onClose} footer={footer}>
          <div className="mb-3 flex justify-end">
            <button type="button" className="flex items-center gap-1.5 rounded-sm px-1.5 py-1 text-xs text-text-2 hover:bg-bg-3 hover:text-text-0" onClick={() => setReviewAs("pane")}>
              <PanelRight size={13} /> Show beside the table
            </button>
          </div>
          {children}
        </Modal>
      </div>,
      document.body,
    );
  }
  return (
    <section
      ref={pane}
      tabIndex={-1}
      role="region"
      aria-label={title}
      data-review-frame
      className={away ? "hidden" : "flex w-[clamp(440px,44vw,860px)] shrink-0 flex-col border-l border-line bg-bg-0 outline-none"}
      // Escape closes the pane only from inside it: in the table it still drops what is being typed there.
      onKeyDown={(e) => e.key === "Escape" && !e.defaultPrevented && (e.stopPropagation(), onClose())}
    >
      <header className="flex min-h-12 shrink-0 items-center justify-between gap-2 border-b border-line py-2 pr-2.5 pl-4">
        <h2 className="min-w-0 truncate text-sm font-semibold text-text-0">{title}</h2>
        <span className="flex shrink-0 items-center gap-1">
          <button type="button" aria-label="Show as a window" title="Show as a window over the table" className={HEAD_BUTTON} onClick={() => setReviewAs("window")}>
            <SquareArrowOutUpRight size={14} />
          </button>
          <button type="button" aria-label="Close" className={HEAD_BUTTON} onClick={onClose}>
            <X size={14} />
          </button>
        </span>
      </header>
      <div className="min-h-0 flex-1 overflow-y-auto p-4">{children}</div>
      {/* The note takes a line of its own: beside long buttons, in a narrow pane, it would be squeezed out of sight. */}
      <footer className="flex shrink-0 flex-wrap items-end justify-end gap-2 border-t border-line px-4 py-3 [&>p]:basis-full">{footer}</footer>
    </section>
  );
}
