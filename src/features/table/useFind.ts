// Find next (F3 / Shift+F3, Ctrl+G): Rust scans the filtered, sorted view for a cell holding a word of the filter.

import { useEffect, useRef, type RefObject } from "react";
import { api, errorMessage, type GridView, type SortKey, type Step } from "../../lib/api";
import { findStillValid } from "./findValid";
import { namesChanged } from "./ownNames";
import { select, selectRows, type Selection } from "./selection";

interface FindArgs {
  tableId: number;
  path: Step[];
  filter: string;
  sort: SortKey[];
  /** Schema index of each displayed column. */
  display: number[];
  head: GridView | null;
  /** The names the rows shown were found by. */
  names: () => string | undefined;
  tiles: boolean;
  selRef: RefObject<Selection | null>;
  setSel: (s: Selection | null) => void;
  scrollToCell: (row: number, col: number) => void;
  toast: (kind: "ok" | "info" | "warn" | "error", text: string) => void;
  announce: (text: string) => void;
  /** The typed filter has not yet reached `filter` (its 200 ms pause); `commitNow` applies it at once. */
  uncommitted: boolean;
  commitNow: () => void;
}

export function useFind(a: FindArgs) {
  const latest = useRef(a);
  latest.current = a;
  const waiting = useRef<boolean | null>(null); // a find asked for while the typed filter was still uncommitted
  const now = () => ({ tableId: latest.current.tableId, path: latest.current.path, filter: latest.current.filter, sort: latest.current.sort, sel: latest.current.selRef.current });
  const scan = async (back: boolean) => {
    const a = latest.current;
    const req = now();
    const at = req.sel?.active;
    // A tile is a whole row: step from its far edge so the next hit is on another row.
    const col = a.tiles ? (back ? 0 : a.display.length - 1) : at?.col;
    let hit: [number, number] | null;
    try {
      hit = await api.tableFind(a.tableId, a.path, a.filter, a.sort, a.display, at && col !== undefined ? [at.row, col] : null, back, a.names());
    } catch (e) {
      namesChanged(e);
      return findStillValid(req, now()) ? a.toast("warn", errorMessage(e)) : undefined;
    }
    // A reply is dropped when the path, filter, sort or selection changed since the request (a key press, a click, a newer find).
    if (!findStillValid(req, now())) return;
    const b = latest.current;
    if (!hit) return b.toast("info", `No other cell holds “${b.head?.search.join(" ") ?? b.filter}”`);
    const [row, c] = hit;
    b.setSel(b.tiles ? selectRows(row, row) : select({ row, col: c }));
    if (!b.tiles) b.scrollToCell(row, c); // the tile view scrolls to its active tile itself
    const column = b.head?.columns[b.display[c] ?? -1]?.key ?? "";
    b.announce(`Found in row ${b.head?.rows[row]?.label ?? row + 1}, ${column}`);
  };
  // Inside the filter's pause the typed text is committed first and the scan runs once the grid's filter has caught up.
  useEffect(() => {
    if (a.uncommitted || waiting.current === null) return;
    const back = waiting.current;
    waiting.current = null;
    void scan(back);
  });
  const findNext = (back: boolean) => {
    if (latest.current.uncommitted) {
      waiting.current = back;
      latest.current.commitNow();
    } else void scan(back);
  };
  return { findNext };
}
