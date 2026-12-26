// The pinned rows of the list a table shows (lib/pins.ts: Quick Edit's "Pinned"), read again whenever a pin is made or
// let go anywhere in the studio.

import { useMemo, useSyncExternalStore } from "react";
import type { GridView, RowView, TableInfo } from "../../lib/api";
import { pinsHeard, recordPin, tablePin, toggleRecordPin } from "../../lib/pinMake";
import { isPinnedRow, pinsOfList, savedPins, type Pin } from "../../lib/pins";
import { keyOf } from "../../lib/rowKey";
import { useApp } from "../../stores/app";

export interface PinnedRows {
  /** The list's rows can be pinned: it is a table's own list (not one inside a row) of a client or file that is open. */
  can: boolean;
  pins: Pin[];
  has: (row: RowView) => boolean;
  /** Whether anything finds the row again: one without a number or a name of its own cannot be pinned. */
  findable: (row: RowView) => boolean;
  /** Pins the row or lets its pin go: whether it is pinned now; null when it cannot be. Throws when the store cannot keep it. */
  toggle: (row: RowView) => boolean | null;
}

const NONE: PinnedRows = { can: false, pins: [], has: () => false, findable: () => false, toggle: () => null };

export function usePinnedRows(info: TableInfo, head: GridView | null | undefined): PinnedRows {
  const rev = useSyncExternalStore(pinsHeard.subscribe, pinsHeard.rev);
  const home = useApp((s) => s.archives[info.archiveId]?.path); // a pin names its client by its path
  return useMemo(() => {
    const [list] = head?.path ?? [];
    const table = head && head.path.length === 1 && typeof list === "string" ? tablePin(info) : null;
    if (!head || !table || typeof list !== "string") return NONE;
    const pins = pinsOfList(savedPins(), table, list);
    return {
      can: true,
      pins,
      has: (row) => isPinnedRow(pins, head, row),
      findable: (row) => keyOf(head, row) !== null,
      toggle: (row) => {
        const pin = recordPin(table, { list, head, row });
        return pin && toggleRecordPin(pin, isPinnedRow(pins, head, row));
      },
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [rev, info, head, home]);
}
