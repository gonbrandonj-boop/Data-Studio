// The head over the record view's list: its name and count, the rows that hold unsaved changes and a switch that
// leaves them alone in the list, the order by level (listHeadRules.ts). It stays while the list scrolls; nothing
// here edits.

import { ArrowDown, ArrowUp, ArrowUpDown, PencilLine } from "lucide-react";
import { cx } from "../../components/ui/primitives";
import type { LevelOrder } from "./listHeadRules.ts";
import { countWords, editedWords, levelWords, onlyWords } from "./listHeadRules.ts";

const CHIP = "inline-flex h-6 shrink-0 items-center gap-1 rounded-sm border px-1.5 text-2xs outline-none focus-visible:border-gold";

export function ListHead(p: {
  name: string;
  shown: number;
  all: number | undefined;
  edited: { rows: number; partial: boolean };
  onEdited?: () => void;
  /** The rows with unsaved changes alone (filters.ts `withEdited`). Null: a table that cannot be changed has none. */
  only: { on: boolean; press: () => void } | null;
  /** Null: the list has no level to order by. */
  level: { order: LevelOrder; other: string; press: () => void } | null;
}) {
  const count = countWords(p.shown, p.all);
  const edited = editedWords(p.edited.rows, p.edited.partial);
  const Arrow = p.level?.order === "up" ? ArrowUp : p.level?.order === "down" ? ArrowDown : ArrowUpDown;
  return (
    <div data-list-head className="flex h-9 shrink-0 items-center gap-1.5 border-b border-line px-[11px]">
      <h2 className="min-w-0 truncate text-xs font-semibold text-text-0">{p.name}</h2>
      <span data-list-count title={count.title} className="shrink-0 font-mono text-2xs text-text-2 tabular">{count.text}</span>
      <span className="flex-1" />
      {/* While the switch is on the count beside the name is the edited rows': the chip would say it twice, and push
          the name out of the head. */}
      {edited && !p.only?.on && (
        <button type="button" data-list-edited title={edited.title} onClick={p.onEdited} disabled={!p.onEdited} className={cx(CHIP, "border-gold/40 bg-gold/5 text-gold hover:bg-gold/10")}>
          <span aria-hidden className="size-[6px] rounded-full bg-gold" />
          {edited.text}
        </button>
      )}
      {p.only && (
        <button type="button" data-list-only-edited aria-pressed={p.only.on} aria-label="Only rows with unsaved changes" title={onlyWords(p.only.on, p.edited.rows)} onClick={p.only.press}
          className={cx(CHIP, "w-6 justify-center px-0", p.only.on ? "border-gold/50 bg-gold/10 text-gold" : "border-line text-text-1 hover:bg-bg-3 hover:text-text-0")}>
          <PencilLine size={12} aria-hidden />
        </button>
      )}
      {p.level && (
        <button type="button" data-list-level={p.level.order} title={levelWords(p.level.order, p.level.other)} aria-label={`Level. ${levelWords(p.level.order, p.level.other)}`} onClick={p.level.press}
          className={cx(CHIP, p.level.order === "up" || p.level.order === "down" ? "border-gold/50 bg-gold/10 text-text-0" : "border-line text-text-1 hover:bg-bg-3 hover:text-text-0")}>
          <Arrow size={11} aria-hidden />
          Level
        </button>
      )}
    </div>
  );
}
