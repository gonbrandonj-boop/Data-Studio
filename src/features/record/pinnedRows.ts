// The filter that leaves a list's pinned rows alone (Direction D v31's "Favorites only"): one chip of the filter
// grammar (table/filters.ts, "in": `id@5|9`), kept in step with the pins. Pure.

import type { Chip } from "../table/filters.ts";

/** The chip's mark: the quick bar shows it by its label, to be taken away. */
export const PINNED = "pinned:on";

export type PinnedFilter = { key: string; value: string } | { why: string };

/** The chips with the pinned-rows chip set (`on` true), taken away (false), or kept as the pins are now (null: its
 *  value follows them, and it goes where no filter finds them). The same array when nothing changes. */
export function withPinned(chips: Chip[], filter: PinnedFilter, on: boolean | null): Chip[] {
  const has = chips.find((c) => c.quick === PINNED);
  if (on === false || (on === null && !has)) return has ? chips.filter((c) => c !== has) : chips;
  if ("why" in filter) return has ? chips.filter((c) => c !== has) : chips;
  if (has && has.key === filter.key && has.value === filter.value) return chips;
  const chip: Chip = { key: filter.key, op: "in", value: filter.value, label: "Pinned rows", quick: PINNED };
  // First: the last condition on an item's key stays the kind's, which names the columns (record/names.ts `typesAsked`).
  return has ? chips.map((c) => (c === has ? chip : c)) : [chip, ...chips];
}
