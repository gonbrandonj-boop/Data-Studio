import type { ReactNode } from "react";
import { CheckCircle2, CircleAlert, CircleSlash, LoaderCircle, type LucideIcon } from "lucide-react";
import type { Job } from "../../stores/app";
import { cx } from "../../components/ui/primitives";

/** Active, disabled and keyboard focus remain distinct even for a long, wrapped choice. */
export const CHOICE_ROW =
  "flex min-w-0 cursor-pointer items-center gap-2.5 rounded-sm border border-line bg-bg-1 px-3 py-2 text-sm text-text-1 transition-colors hover:border-line-strong has-checked:border-gold/50 has-checked:bg-[var(--tint)] has-checked:text-text-0 has-disabled:cursor-not-allowed has-disabled:text-text-3 has-focus-visible:outline-2 has-focus-visible:outline-gold";

/** A part of a report that folds (`<details>`); an open one is lifted off the window. */
export const FOLD = "rounded-sm border border-line bg-bg-1 px-3 py-2.5 open:bg-[var(--raised)]";
/** The chosen line of a list in a window, marked as the file lists mark theirs. */
export const CHOSEN = "bg-[var(--tint)] text-text-0 shadow-[inset_3px_0_var(--background-color-gold)]";

export function OperationNote({ icon: Icon, title, children }: { icon: LucideIcon; title: string; children: ReactNode }) {
  return (
    <div className="flex items-start gap-3 border-b border-line pb-3 last:border-0 last:pb-0">
      <Icon size={18} strokeWidth={1.7} className="mt-0.5 shrink-0 text-gold" aria-hidden />
      <div className="min-w-0">
        <p className="text-sm font-semibold text-text-0">{title}</p>
        <div className="mt-1 text-xs leading-relaxed text-text-2">{children}</div>
      </div>
    </div>
  );
}

/** Only successful completion can override a missing or partial byte count. */
export function OperationProgress({ job, label, children }: { job: Job | undefined; label: string; children: ReactNode }) {
  const end = job?.finished;
  const status = !end ? "running" : !end.ok ? "failed" : end.cancelled ? "cancelled" : "done";
  const percent = status === "done" ? 100 : job?.total ? Math.min(100, Math.max(0, 100 * job.done / job.total)) : undefined;
  const [Icon, tone] = ({
    running: [LoaderCircle, "text-gold"],
    done: [CheckCircle2, "text-ok"],
    cancelled: [CircleSlash, "text-warn"],
    failed: [CircleAlert, "text-err"],
  } as const)[status];
  return (
    <div className={cx("flex flex-col gap-2 rounded-sm border border-line bg-bg-1 p-3", tone)}>
      <p className="flex items-center gap-2 text-sm font-medium">
        <Icon aria-hidden size={16} className={cx(!end && "motion-safe:animate-spin")} />
        {label}
      </p>
      <div role="progressbar" aria-label={label} aria-valuenow={percent} className="h-1 overflow-hidden rounded-full bg-bg-3">
        <div
          className={cx("h-full rounded-full bg-current transition-[width] duration-(--motion)", percent === undefined && !end && "motion-safe:animate-pulse")}
          style={{ width: percent === undefined ? (end ? 0 : "25%") : `${percent}%` }}
        />
      </div>
      <div className="text-xs break-words whitespace-pre-wrap text-text-1 tabular" aria-live="polite" data-selectable>{children}</div>
    </div>
  );
}
