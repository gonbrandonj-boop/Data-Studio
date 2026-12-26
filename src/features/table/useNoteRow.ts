// Says which row is in front in a table, for Go back (lib/back.ts): the place to return to is that row, not only its tab.
import { useEffect } from "react";
import type { GridView, RowView, Step } from "../../lib/api";
import { noteRow } from "../../lib/back";
import { focusOn } from "../../lib/recordRules";
import type { Selection } from "./selection";

export function useNoteRow(a: { tableId: number; isList: boolean; sel: Selection | null; head: GridView | null; path: Step[]; row: (position: number) => RowView | undefined }): void {
  const { tableId, isList, sel, head, path, row } = a;
  useEffect(() => {
    const [list] = path;
    const shown = isList && sel && head && path.length === 1 && typeof list === "string" ? row(sel.active.row) : undefined;
    noteRow(tableId, shown && head && typeof list === "string" ? focusOn(list, head, shown) : null);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- `row` is new each render: the selection and the list say when
  }, [tableId, sel, head, path, isList]);
  useEffect(() => () => noteRow(tableId, null), [tableId]);
}
