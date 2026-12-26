// The rows a tried value is read against ("Closest values" in TryEdit.tsx): one number of every row of the selected
// row's kind, as the table holds them now, unsaved edits included. Reads only, as Balance reads its bars: the same
// rows (an item's own type, BALANCE_ROWS at most), asked for again when the table changes.

import { useEffect, useMemo, useState } from "react";
import { api, type ColumnView, type GridView, type IconCell, type RowView, type Step, type TableInfo } from "../../lib/api";
import { numberOf, pagesOf } from "../lineup/rules.ts";
import { BALANCE_ROWS, groupFilter, typeOfRow } from "./balanceRules.ts";
import { cellAt, readField, type Field, type Get } from "./form.ts";
import type { Near } from "./trialRules.ts";

const NO_VIEWS: ReadonlyMap<string, GridView> = new Map();
const SETTLE = 150;

/** `like`: whose names and episode a row is read with. Null while the rows are read or when they could not be;
 *  empty where the field is stored only inside a row's bytes, which a list of rows does not carry. */
export function useNear(info: TableInfo, list: Step[], row: RowView, columns: ColumnView[], field: Field | null, like: Get, on: boolean): Near<IconCell>[] | null {
  const filter = groupFilter(info.schemaId, typeOfRow(row, columns), false);
  const key = JSON.stringify([info.tableId, list, filter]);
  const [read, setRead] = useState<{ key: string; view: GridView } | null>(null);
  const edited = info.state.revision;
  useEffect(() => {
    if (!on) return;
    let live = true;
    const t = setTimeout(() => {
      api.tableView(info.tableId, list, 0, BALANCE_ROWS, filter, []).then((view) => live && setRead({ key, view }), () => live && setRead(null));
    }, SETTLE);
    return () => {
      live = false;
      clearTimeout(t);
    };
  }, [key, edited, on]); // eslint-disable-line react-hooks/exhaustive-deps
  const view = read?.key === key ? read.view : null;
  return useMemo(() => {
    if (!view || !field) return null;
    // A number kept only in the row's bytes (an item's attack) is in the list under a column of its own: the Lineup's
    // number of the same name reads it there.
    const stat = pagesOf(info.schemaId).flatMap((p) => p.stats).find((s) => s.label === field.label);
    return view.rows.flatMap((r): Near<IconCell>[] => {
      if (r.namePlaceholder) return []; // a row the client has no name for is no record to compare with (as Balance)
      const get: Get = Object.assign((path: Step[]) => cellAt(view.columns, r.cells, NO_VIEWS, path)?.text, { own: like.own, episode8: like.episode8 });
      const text = readField(field, get);
      const value = text === undefined || text.trim() === "" ? (stat?.of((k) => numberOf(r, view.columns, k)) ?? NaN) : Number(text);
      return Number.isFinite(value) ? [{ index: r.index, name: r.name || r.label, value, icon: r.icon ?? null }] : [];
    });
  }, [view, field, like.own, like.episode8, info.schemaId]);
}
