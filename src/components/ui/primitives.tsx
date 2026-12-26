import type { ButtonHTMLAttributes, ReactNode } from "react";
import { FolderOpen, type LucideIcon } from "lucide-react";
import type { SupportLevel } from "../../lib/api";
import { SUPPORT_HINT, SUPPORT_LABEL } from "../../lib/format";

export function cx(...parts: (string | false | null | undefined)[]): string {
  return parts.filter(Boolean).join(" ");
}

type ButtonTone = "primary" | "tinted" | "default" | "ghost" | "danger";

export function Button({
  tone = "default",
  icon: Icon,
  children,
  className,
  ...rest
}: ButtonHTMLAttributes<HTMLButtonElement> & { tone?: ButtonTone; icon?: LucideIcon }) {
  // Direction D v31's buttons: the main one is the lit blue (studio.css, .studio-main), one to a place; the ordinary
  // one a line round the surface's own plane; the quiet one words alone. Under the pointer each takes the hover plane,
  // pressed it darkens a little, and off it is drawn at 43% (studio.css, .studio-button).
  const tones: Record<ButtonTone, string> = {
    primary: "studio-main border-transparent",
    // A document's own save, which keeps its work where the window's review then takes it from: the design's
    // tinted button (its "Stage" and "Browse files"), so the lit main button stays the one in the title line.
    tinted: "bg-bg-4 text-gold border-[var(--home-tint-edge)] hover:border-gold",
    default: "bg-bg-0 text-text-0 border-line-strong hover:bg-bg-3",
    ghost: "bg-transparent text-text-1 border-transparent hover:bg-bg-3 hover:text-text-0",
    danger: "bg-bg-0 text-err border-line-strong hover:bg-err/10 hover:border-err/60",
  };
  return (
    <button
      type="button"
      className={cx(
        "studio-button inline-flex h-7 items-center justify-center gap-1.5 rounded-sm border px-2.5 text-sm font-medium whitespace-nowrap",
        "transition-colors",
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
        "inline-flex h-7 w-7 shrink-0 items-center justify-center rounded-sm text-text-2 transition-colors",
        "hover:bg-bg-3 hover:text-text-0 disabled:cursor-not-allowed disabled:text-text-3 disabled:hover:bg-transparent disabled:[&>svg]:opacity-45",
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
      {/* The design's switch: 32 by 18, a knob of 14. Off, its track keeps the field's 3:1 edge (index.css). */}
      <span aria-hidden className={cx("relative h-[18px] w-8 shrink-0 rounded-full border transition-colors", on ? "border-gold bg-gold" : "border-line-strong bg-bg-3")}>
        <span className={cx("absolute top-px left-px h-3.5 w-3.5 rounded-full transition-transform", on ? "translate-x-3.5 bg-gold-ink" : "bg-text-1")} />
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
        "studio-input h-7 rounded-xs border border-line-strong bg-bg-2 px-2 text-sm text-text-0 placeholder:text-text-3",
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
    // Set where reading starts, at the pane's upper left, in the pane's own type: a name, what fills it, the one step.
    // Not a centred picture: an empty pane of a tool says what to do and gets out of the way.
    <div className="studio-empty flex h-full flex-col items-start gap-2 overflow-auto px-6 pt-8 pb-4 text-left">
      <div className="flex items-center gap-2 text-md font-semibold text-text-0">
        <Icon size={16} strokeWidth={1.6} className="shrink-0 text-text-2" aria-hidden />
        {title}
      </div>
      {children && <div className="max-w-[68ch] text-sm text-text-2">{children}</div>}
      {action && <div className="mt-1.5">{action}</div>}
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
