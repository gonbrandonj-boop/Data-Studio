// Direction D v31's star: the star beside a row's name pins the row (Quick Edit's "Pinned", lib/pins.ts), and the
// star in the toolbar shows the list's pinned rows alone.

import { useEffect, useMemo } from "react";
import { Star } from "lucide-react";
import { errorMessage, type GridView, type RowView, type TableInfo } from "../../lib/api";
import { pinnedFilter } from "../../lib/pins";
import { cx } from "../../components/ui/primitives";
import { useApp } from "../../stores/app";
import type { Chip } from "../table/filters";
import { PINNED, withPinned } from "./pinnedRows.ts";
import { usePinnedRows } from "./usePinnedRows";

const SHARED = ["firstMatchId", "lastMatchId", "firstMatchText"];
const STAR = "flex size-7 shrink-0 items-center justify-center rounded-sm outline-none hover:bg-bg-3 focus-visible:shadow-[0_0_0_2px_var(--color-gold)]";

/** The star beside the selected row's name. */
export function RowStar({ info, head, row }: { info: TableInfo; head: GridView | null | undefined; row: RowView }) {
  const pinned = usePinnedRows(info, head);
  const toast = useApp((s) => s.toast);
  if (!pinned.can) return null;
  const on = pinned.has(row);
  const can = on || pinned.findable(row);
  const name = row.name || row.label;
  // A pin is of the row's number: where the game takes the first or last row with a number, several rows can have it.
  const shared = head?.identity ? SHARED.includes(head.identity.by) : false;
  return (
    <button
      type="button" data-row-star aria-pressed={on} aria-disabled={can ? undefined : true} aria-label={`Pin ${name}`}
      title={!can ? "This row has no number or name of its own that finds it again, so it cannot be pinned" : `${on ? `${name} is pinned: it is in Quick Edit (Ctrl+E) and under the toolbar's star. Press to let the pin go` : `Pin ${name}: it stays in Quick Edit (Ctrl+E) and under the toolbar's star`}${shared ? ". Rows of this list may share a number: those that do share the pin" : ""}`}
      className={cx(STAR, on ? "text-gold" : can ? "text-text-3 hover:text-text-0" : "text-text-3/50")}
      onClick={() => {
        if (!can) return;
        try {
          pinned.toggle(row);
        } catch (e) {
          toast("error", `The pin was not kept: ${errorMessage(e)}`);
        }
      }}
    >
      <Star size={15} aria-hidden fill={on ? "currentColor" : "none"} />
    </button>
  );
}

/** The mark of a pinned row in a list. */
export const PinnedMark = () => <Star size={10} role="img" aria-label="pinned" data-row-pinned className="inline shrink-0 text-gold" fill="currentColor" />;

/** The toolbar's star: the list's pinned rows alone, as one more condition of the filter. */
export function PinnedOnly({ info, head, chips, setChips }: { info: TableInfo; head: GridView | null; chips: Chip[]; setChips: (c: Chip[]) => void }) {
  const pinned = usePinnedRows(info, head);
  const filter = useMemo(() => pinnedFilter(pinned.pins), [pinned.pins]);
  const on = chips.some((c) => c.quick === PINNED);
  // The condition follows the pins: a row pinned or let go while it is on joins or leaves the list.
  useEffect(() => {
    if (!pinned.can) return;
    const next = withPinned(chips, filter, null);
    if (next !== chips) setChips(next);
  });
  if (!pinned.can) return null;
  const why = "why" in filter ? filter.why : null;
  const count = pinned.pins.length;
  return (
    <button
      type="button" data-pinned-only aria-pressed={on} aria-disabled={!on && why ? true : undefined} aria-label={count > 0 ? `Pinned rows only, ${count} pinned` : "Pinned rows only"}
      title={on ? "The pinned rows alone are shown. Press for every row again" : (why ?? `Show the ${count === 1 ? "pinned row" : `${count} pinned rows`} of this list alone`)}
      className={cx("flex h-7 shrink-0 items-center gap-1 rounded-sm px-1.5 text-xs outline-none hover:bg-bg-3 focus-visible:shadow-[0_0_0_2px_var(--color-gold)]", on ? "bg-bg-3 text-gold" : why ? "text-text-3/60" : "text-text-2 hover:text-text-0")}
      onClick={() => (on ? setChips(withPinned(chips, filter, false)) : !why && setChips(withPinned(chips, filter, true)))}
    >
      <Star size={14} aria-hidden fill={on ? "currentColor" : "none"} />
      {count > 0 && <span className="font-mono tabular">{count}</span>}
    </button>
  );
}
