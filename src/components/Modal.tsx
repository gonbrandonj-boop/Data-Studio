import { useEffect, type ReactNode } from "react";
import { X } from "lucide-react";
import { useApp } from "../stores/app";
import { Button, cx } from "./ui/primitives";

/** Kept free left of a window, over the sidebar: the messages go there and must lie over none of its controls. */
const BESIDE = 228;

export function Modal({ title, onClose, children, footer, width = 520 }: { title: string; onClose: () => void; children: ReactNode; footer?: ReactNode; width?: number }) {
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => e.key === "Escape" && onClose();
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [onClose]);
  return (
    <div className="studio-scrim fixed inset-0 z-40 flex items-center bg-black/60 text-left" onMouseDown={(e) => e.target === e.currentTarget && onClose()}>
      <div role="dialog" aria-modal="true" aria-label={title} className="studio-modal flex max-h-[85vh] flex-col rounded-md border border-line-strong bg-bg-0" style={{ width, marginLeft: `max(${BESIDE}px, calc(50vw - ${width / 2}px))`, maxWidth: `calc(100vw - ${BESIDE + 8}px)` }}>
        <header className="flex min-h-12 shrink-0 items-center justify-between gap-3 border-b border-line py-2 pr-2.5 pl-4">
          <span className="text-sm font-semibold text-text-0">{title}</span>
          <button type="button" aria-label="Close" className="flex h-7 w-7 items-center justify-center rounded-sm text-text-2 hover:bg-bg-3 hover:text-text-0" onClick={onClose}>
            <X size={14} />
          </button>
        </header>
        <div className="overflow-y-auto p-4">{children}</div>
        {footer && <footer className="flex shrink-0 items-end justify-end gap-2 border-t border-line px-4 py-3">{footer}</footer>}
      </div>
    </div>
  );
}

/** What a window's buttons wait for or ask, beside them: a long page can hide it anywhere else. */
export function FooterNote({ children, alert = false, tone }: { children: ReactNode; alert?: boolean; tone: string }) {
  return (
    <p role={alert ? "alert" : "status"} className={cx("mr-auto max-h-32 min-w-0 flex-1 self-center overflow-y-auto text-xs break-words whitespace-pre-line", tone)} data-selectable>
      {children}
    </p>
  );
}

export function ConfirmDialog() {
  const confirm = useApp((s) => s.confirm);
  const askConfirm = useApp((s) => s.askConfirm);
  if (!confirm) return null;
  const close = () => askConfirm(null);
  return (
    <Modal
      title={confirm.title}
      onClose={close}
      width={460}
      footer={
        <>
          <Button tone="ghost" onClick={close}>
            Cancel
          </Button>
          {confirm.also && (
            <Button
              onClick={() => {
                close();
                confirm.also!.onClick();
              }}
            >
              {confirm.also.label}
            </Button>
          )}
          <Button
            tone="danger"
            onClick={() => {
              useApp.setState({ confirm: null }); // not `close`, which is a no
              confirm.onYes();
            }}
          >
            {confirm.yes}
          </Button>
        </>
      }
    >
      <p className="text-sm leading-relaxed text-text-1">{confirm.text}</p>
    </Modal>
  );
}
