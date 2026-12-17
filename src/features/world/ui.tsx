// Small pieces shared by the world inspector's views.

import { cx } from "../../components/ui/primitives";

/** A row of sub-view buttons (a tab list). */
export function ViewTabs<T extends string>({
  value,
  options,
  onChange,
  label,
}: {
  value: T;
  options: { value: T; label: string; count?: number; tone?: "warn" | "err" }[];
  onChange: (v: T) => void;
  label: string;
}) {
  return (
    <div className="flex items-center gap-0.5" role="tablist" aria-label={label}>
      {options.map((o) => (
        <button
          key={o.value}
          type="button"
          role="tab"
          aria-selected={o.value === value}
          onClick={() => onChange(o.value)}
          className={cx(
            "inline-flex h-7 items-center gap-1.5 rounded-sm px-2.5 text-sm transition-colors",
            o.value === value ? "bg-bg-4 text-gold" : "text-text-2 hover:bg-bg-3 hover:text-text-0",
          )}
        >
          {o.label}
          {o.count !== undefined && o.count > 0 && (
            <span className={cx("rounded-xs px-1 font-mono text-2xs tabular", o.tone === "err" ? "bg-err/15 text-err" : o.tone === "warn" ? "bg-warn/15 text-warn" : "bg-bg-3 text-text-2")}>
              {o.count}
            </span>
          )}
        </button>
      ))}
    </div>
  );
}
