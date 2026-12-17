import type { ReactNode } from "react";
import { CircleAlert, CircleCheck, Info, TriangleAlert, X } from "lucide-react";
import { cx } from "./primitives";

/** A notice in a tone: its icon, an optional title, the text (backend messages verbatim) and an optional dismiss. */
export function Banner({
  tone,
  title,
  children,
  onDismiss,
}: {
  tone: "err" | "warn" | "info" | "ok";
  title?: ReactNode;
  children?: ReactNode;
  onDismiss?: () => void;
}) {
  const Icon = tone === "err" ? CircleAlert : tone === "warn" ? TriangleAlert : tone === "ok" ? CircleCheck : Info;
  const tones = {
    err: "border-err/40 bg-err/5",
    warn: "border-warn/30 bg-warn/5",
    info: "border-info/30 bg-info/5",
    ok: "border-ok/30 bg-ok/5",
  };
  const text = { err: "text-err", warn: "text-warn", info: "text-info", ok: "text-ok" };
  return (
    <div className={cx("flex gap-2.5 rounded-sm border px-3.5 py-2.5 text-xs leading-relaxed text-text-1", tones[tone])} role={tone === "err" ? "alert" : undefined}>
      <Icon size={16} className={cx("mt-0.5 shrink-0", text[tone])} />
      <div className="min-w-0 flex-1">
        {title && <div className={cx("font-semibold", !!children && "mb-0.5", text[tone])}>{title}</div>}
        {/* Backend messages are shown verbatim: their line breaks (lists of problems) are kept. */}
        {children && (
          <div className="break-words whitespace-pre-wrap" data-selectable>
            {children}
          </div>
        )}
      </div>
      {onDismiss && (
        <button type="button" aria-label="Dismiss" className="self-start text-text-3 hover:text-text-0" onClick={onDismiss}>
          <X size={12} />
        </button>
      )}
    </div>
  );
}
