// One line of "Shown in the map", on both map pages (out of servermap/MapPage): its colour, its name and how many it has.

import { cx } from "../../components/ui/primitives";

export function MapSwitch({ on, name, more, title, colour = "var(--color-gold)", turn }: { on: boolean; name: string; more?: string | null; title: string; colour?: string; turn: () => void }) {
  return (
    <button type="button" role="switch" aria-checked={on} title={title} onClick={turn} className="flex h-8 items-center gap-2.5 rounded-sm px-2 text-xs hover:bg-bg-3 focus-visible:outline-offset-[-2px]">
      <span aria-hidden className="size-2.5 shrink-0 rounded-[3px] border border-line-strong" style={{ backgroundColor: colour }} />
      <span className={cx("min-w-0 flex-1 truncate text-left", on ? "text-text-0" : "text-text-3")}>{name}</span>
      <span className="font-mono text-2xs text-text-2 tabular">{more}</span>
      <span aria-hidden className={cx("relative h-3.5 w-6 shrink-0 rounded-full border", on ? "border-gold/40 bg-gold/15" : "border-line-strong bg-bg-1")}>
        <span className={cx("absolute top-px left-px size-2.5 rounded-full transition-transform", on ? "translate-x-2.5 bg-gold" : "bg-text-3")} />
      </span>
    </button>
  );
}
