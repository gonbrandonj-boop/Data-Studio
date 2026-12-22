import type { ButtonHTMLAttributes, ReactNode } from "react";
import { FolderOpen, type LucideIcon } from "lucide-react";
import type { SupportLevel } from "../../lib/api";
import { SUPPORT_HINT, SUPPORT_LABEL } from "../../lib/format";

export function cx(...parts: (string | false | null | undefined)[]): string {
  return parts.filter(Boolean).join(" ");
}

type ButtonTone = "primary" | "default" | "ghost" | "danger";

export function Button({
  tone = "default",
  icon: Icon,
  children,
  className,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { tone?: ButtonTone; icon?: LucideIcon }) {
  const tones: Record<ButtonTone, string> = {
    primary:
      "bg-gold text-gold-ink border-gold hover:bg-gold-strong hover:border-gold-strong disabled:bg-bg-3 disabled:text-text-3 disabled:border-line",
    default: "bg-bg-2 text-text-0 border-line-strong hover:bg-bg-3 hover:border-text-3 disabled:text-text-3",
    ghost: "bg-transparent text-text-1 border-transparent hover:bg-bg-3 hover:text-text-0 disabled:text-text-3",
    danger: "bg-bg-2 text-err border-line-strong hover:bg-err/10 hover:border-err/60",
  };
  return (
    <button
      type="button"
      className={cx(
        "studio-button inline-flex h-7 items-center justify-center gap-1.5 rounded-sm border px-2.5 text-sm font-medium whitespace-nowrap",
        "transition-colors duration-100 disabled:cursor-not-allowed",
        tone !== "ghost" && "studio-raised",
        tones[tone],
        className,
      )}
      {...rest}
    >
      {Icon && <Icon size={15} strokeWidth={1.75} className="shrink-0" />}
      {children}
    </button>
  );
}

/**
 * A control disabled for a reason, shown on hover by a `<span title>` around it (a disabled button gets no pointer
 * events of its own in every browser). Without a reason the control is shown as it is.
 */
export function WithReason({ reason, children }: { reason: string | null | undefined; children: ReactNode }) {
  if (!reason) return <>{children}</>;
  return (
    <span title={reason} className="inline-flex">
      {children}
    </span>
  );
}

export function IconButton({
  icon: Icon,
  label,
  className,
  active,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { icon: LucideIcon; label: string; active?: boolean }) {
  return (
    <button
      type="button"
      aria-label={label}
      title={label}
      className={cx(
        "inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-sm text-text-2 transition-colors duration-100",
        "hover:bg-bg-3 hover:text-text-0 disabled:cursor-not-allowed disabled:text-text-3 disabled:hover:bg-transparent",
        active && "bg-bg-4 text-gold",
        className,
      )}
      {...rest}
    >
      <Icon size={15} strokeWidth={1.75} />
    </button>
  );
}

export function SectionLabel({ children, className }: { children: ReactNode; className?: string }) {
  return (
    <div className={cx("text-2xs font-semibold text-text-3", className)}>{children}</div>
  );
}

/** An on/off switch (`role="switch"`), its label beside it. */
export function Switch({
  on,
  onChange,
  children,
  title,
  disabled,
  label,
}: {
  on: boolean;
  onChange: (on: boolean) => void;
  children: ReactNode;
  title?: string;
  disabled?: boolean;
  /** What it switches, where its words ("Yes", "No") do not say. */
  label?: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-label={label}
      title={title}
      disabled={disabled}
      onClick={() => onChange(!on)}
      className="inline-flex h-7 items-center gap-2 rounded-sm px-1.5 text-sm whitespace-nowrap text-text-1 hover:bg-bg-3 hover:text-text-0 disabled:cursor-not-allowed disabled:text-text-3 disabled:hover:bg-transparent disabled:hover:text-text-3"
    >
      <span aria-hidden className={cx("relative h-4 w-7 shrink-0 rounded-full border transition-colors", on ? "border-gold bg-gold" : "border-line-strong bg-bg-3")}>
        <span className={cx("absolute top-px left-px h-3 w-3 rounded-full transition-transform", on ? "translate-x-3 bg-gold-ink" : "bg-text-2")} />
      </span>
      {children}
    </button>
  );
}

export function Badge({
  children,
  tone = "neutral",
  title,
}: {
  children: ReactNode;
  tone?: "neutral" | "gold" | "ok" | "warn" | "err" | "info";
  title?: string;
}) {
  const tones = {
    neutral: "border-line-strong/70 bg-bg-2 text-text-1",
    gold: "border-gold/35 bg-gold/5 text-gold",
    ok: "border-ok/35 bg-ok/5 text-ok",
    warn: "border-warn/35 bg-warn/5 text-warn",
    err: "border-err/35 bg-err/5 text-err",
    info: "border-info/35 bg-info/5 text-info",
  };
  return (
    <span
      title={title}
      className={cx(
        "inline-flex h-[20px] items-center rounded-xs border px-1.5 text-2xs font-medium whitespace-nowrap",
        tones[tone],
      )}
    >
      {children}
    </span>
  );
}

export function SupportBadge({ level }: { level: SupportLevel }) {
  const tone = ({
    editable: "ok",
    read_only: "gold",
    recognized: "neutral",
  } as const)[level];
  return (
    <Badge tone={tone} title={SUPPORT_HINT[level]}>
      {SUPPORT_LABEL[level]}
    </Badge>
  );
}

export function Field({ label, children, hint }: { label: string; children: ReactNode; hint?: ReactNode }) {
  return (
    <label className="flex flex-col gap-1">
      <span className="text-xs font-medium text-text-1">{label}</span>
      {children}
      {hint && <span className="text-2xs text-text-3">{hint}</span>}
    </label>
  );
}

export function TextInput(props: React.ComponentProps<"input">) {
  return (
    <input
      {...props}
      className={cx(
        "studio-input h-7 rounded-sm border border-line-strong bg-bg-2 px-2 text-sm text-text-0 placeholder:text-text-3",
        "focus:border-gold/70 focus:outline-none",
        props.className,
      )}
    />
  );
}

export function PathRow({
  label,
  value,
  onPick,
  hint,
}: {
  label: string;
  value: string | null;
  onPick: () => void;
  hint?: ReactNode;
}) {
  return (
    <div className="studio-path grid grid-cols-[minmax(80px,150px)_minmax(0,1fr)_auto] items-center gap-3 border-b border-line py-3 last:border-b-0">
      <div className="text-sm text-text-1">{label}</div>
      <div className="min-w-0">
        <div className={cx("truncate font-mono text-xs", value ? "text-text-0" : "text-text-3")} data-selectable title={value ?? ""}>
          {value ?? "Not set"}
        </div>
        {hint && <div className="mt-0.5 text-2xs text-text-3">{hint}</div>}
      </div>
      <div className="flex items-center gap-1.5">
        <Button icon={FolderOpen} onClick={onPick}>Browse…</Button>
      </div>
    </div>
  );
}

export function EmptyState({
  icon: Icon,
  title,
  children,
  action,
}: {
  icon: LucideIcon;
  title: string;
  children?: ReactNode;
  action?: ReactNode;
}) {
  return (
    <div className="studio-empty flex h-full flex-col items-center justify-center gap-3 overflow-auto px-8 py-4 text-center">
      <div className="flex h-14 w-14 shrink-0 items-center justify-center rounded-md border border-line bg-bg-2 text-gold">
        <Icon size={25} strokeWidth={1.5} />
      </div>
      <div className="text-[18px] font-semibold tracking-tight text-text-0">{title}</div>
      {children && <div className="max-w-md text-sm text-text-2">{children}</div>}
      {action}
    </div>
  );
}

export function KeyValue({ rows }: { rows: [string, ReactNode][] }) {
  return (
    <dl className="grid grid-cols-[auto_1fr] gap-x-4 gap-y-1.5 text-xs">
      {rows.map(([k, v]) => (
        <div key={k} className="contents">
          <dt className="text-text-2">{k}</dt>
          <dd className="min-w-0 truncate text-right font-mono text-text-0" data-selectable title={typeof v === "string" ? v : undefined}>
            {v}
          </dd>
        </div>
      ))}
    </dl>
  );
}

export function Panel({ title, children }: { title?: ReactNode; children: ReactNode }) {
  return (
    <section data-panel={typeof title === "string" ? title : undefined} className="studio-panel rounded-md border border-line">
      {title && (
        <header className="flex min-h-10 items-center justify-between gap-3 border-b border-line px-3.5 py-1.5">
          <div className="text-sm font-semibold text-text-0">{title}</div>
        </header>
      )}
      <div className="studio-panel-content p-3.5">{children}</div>
    </section>
  );
}
