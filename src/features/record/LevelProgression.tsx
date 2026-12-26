// One value of a skill drawn over its levels (Direction D v31's "Level progression"): a bar a level, as tall as the
// value beside the largest. It draws the record's draft, so a typed number moves its bar; a press on a bar goes to
// that level's box in the table below. It changes nothing itself.
import { cx } from "../../components/ui/primitives";
import { barsOf, spanSaid } from "./levelRows.ts";

export interface Drawn { row: number; name: string; group: string; numbers: (number | null)[] }

export function LevelProgression(p: {
  rows: Drawn[]; at: number; choose: (name: string) => void;
  levels: { number: string; exists: boolean; changed: boolean }[];
  picked: number | null; pick: (row: number, level: number) => void;
}) {
  const drawn = p.rows[p.at];
  if (!drawn) return <p data-progression className="mb-2 text-xs text-text-2">No value of this skill is a number that changes: there is no progression to draw.</p>;
  const bars = barsOf(drawn.numbers);
  const groups = [...new Set(p.rows.map((r) => r.group))];
  return (
    <section data-progression aria-label="Level progression" className="mb-3 shrink-0 rounded-sm border border-line bg-bg-1">
      <header className="flex min-h-9 flex-wrap items-center gap-x-3 gap-y-1 border-b border-line px-3 py-1">
        <h3 className="text-sm font-semibold text-text-0">Level progression</h3>
        <span role="status" className="text-2xs text-text-2 tabular">{spanSaid(drawn.numbers, p.levels.map((l) => l.exists))}</span>
        <select aria-label="Which value is drawn over the levels" value={drawn.name} onChange={(e) => p.choose(e.target.value)} className="ml-auto h-7 max-w-[240px] rounded-sm border border-line-strong bg-bg-2 px-2 text-xs">
          {groups.map((g) => (
            <optgroup key={g} label={g}>{p.rows.filter((r) => r.group === g).map((r) => <option key={r.name} value={r.name}>{r.name}</option>)}</optgroup>
          ))}
        </select>
      </header>
      <ol className="flex gap-1 overflow-x-auto px-3 pt-2 pb-1.5">
        {p.levels.map((l, i) => {
          const value = drawn.numbers[i] ?? null;
          return (
            <li key={i} className="flex min-w-[52px] flex-1">
              <button
                type="button" data-bar={i} aria-pressed={p.picked === i} disabled={value === null}
                aria-label={`Level ${l.number}: ${drawn.name} ${value === null ? "has no value" : value.toLocaleString("en-US")}${l.exists ? "" : ", a level that does not exist"}${l.changed ? ", changed" : ""}`}
                title={value === null ? "This level has no such value" : `Go to ${drawn.name} of level ${l.number} in the table below`}
                onClick={() => p.pick(drawn.row, i)}
                className={cx("flex w-full flex-col items-center rounded-sm px-1 pt-1 pb-1", p.picked === i ? "bg-bg-4" : "enabled:hover:bg-bg-2", !l.exists && "opacity-50")}
              >
                <span className="flex h-[88px] w-full flex-col items-center justify-end gap-1">
                  <span className={cx("text-xs tabular", l.changed ? "font-semibold text-gold" : "text-text-0")}>{value === null ? "–" : value.toLocaleString("en-US")}</span>
                  <span aria-hidden className="w-full max-w-[96px] rounded-t-sm bg-[linear-gradient(180deg,var(--text-color-gold),color-mix(in_srgb,var(--text-color-gold)_38%,transparent))]" style={{ height: `${Math.round(bars[i]! * 0.66)}px` }} />
                </span>
                <span className={cx("mt-1 w-full truncate border-t border-line pt-1 text-center text-2xs", p.picked === i ? "text-gold" : "text-text-2")}>Level {l.number}</span>
              </button>
            </li>
          );
        })}
      </ol>
    </section>
  );
}
