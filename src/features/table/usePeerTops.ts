// The rows of the selected row's kind, read for "Try a loadout" (LoadoutDock.tsx) when its dock is open: how high
// each of its numbers reaches among them (record/loadout.ts `peerTops`), so a bar can say where this row stands.
// The same rows the strip's Balance reads (record/balanceRules.ts: an item's own type, up to BALANCE_ROWS of them),
// as the table holds them now. Reads only.

import { useEffect, useState } from "react";
import { api, errorMessage, type ColumnView, type RowView, type Step, type TableInfo } from "../../lib/api";
import { BALANCE_ROWS, groupFilter, typeOfRow } from "../record/balanceRules.ts";
import { peerTops } from "../record/loadout.ts";

export interface Peers { info: TableInfo; list: Step[]; row: RowView; columns: ColumnView[]; revision: number }
/** `tops`: the highest of each measured number, by its label. `read` of `matched`: how many rows of the kind were read. */
export interface PeerTops { tops: ReadonlyMap<string, number>; read: number; matched: number }

/** A row walked past with the arrows asks nothing. */
const SETTLE = 140;
type Got = { key: string; stamp: string; value: PeerTops | { failed: string } };
/** The last read, kept outside the dock: an item's form is read anew for each row and the dock leaves the page
 *  meanwhile, so without it every step along a list of swords would read the same 2,000 rows again. */
let last: Got | null = null;

/** Null while `on` is off and while it is read; `failed`: why the rows could not be read (the dock says it, and draws no bars). */
export function usePeerTops(on: boolean, p: Peers | undefined): PeerTops | { failed: string } | null {
  const info = p?.info;
  const type = p ? typeOfRow(p.row, p.columns) : null;
  const filter = info ? groupFilter(info.schemaId, type, false) : "";
  const key = on && info ? JSON.stringify([info.tableId, p.list, filter]) : null;
  const [got, setGot] = useState<Got | null>(last);
  // The table's own revision moves with every edit, undo and redo: the bars follow them.
  const edited = info?.state.revision;
  const stamp = `${edited}|${p?.revision}`;
  useEffect(() => {
    if (key === null || !info || !p) return;
    if (last?.key === key && last.stamp === stamp) return setGot(last); // the same rows as they still are: no second read
    let live = true;
    const keep = (value: Got["value"]) => {
      last = { key, stamp, value };
      if (live) setGot(last);
    };
    const t = setTimeout(() => {
      api.tableView(info.tableId, p.list, 0, BALANCE_ROWS, filter, []).then(
        (view) => keep({ tops: peerTops(info.schemaId, view.rows, view.columns), read: view.rows.length, matched: view.matched }),
        (e: unknown) => live && setGot({ key, stamp, value: { failed: errorMessage(e) } }), // a failure is not kept: the next row asks again
      );
    }, SETTLE);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [key, edited, p?.revision]); // eslint-disable-line react-hooks/exhaustive-deps
  return got && got.key === key ? got.value : null;
}
