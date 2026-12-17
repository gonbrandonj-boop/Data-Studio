// Keeps a pinned row's name up to date.
import { api, type GridView, type RowView, type Step, type TableInfo } from "../../lib/api";
import { pinChanged, recordPin, tablePin } from "../../lib/openPin";
import { savedPins } from "../../lib/pins";

type Loaded = { head: GridView; row: RowView };

/** What to call once values were applied to the row `rec`. It runs on after the editor closed. */
export function useRemember(info: TableInfo, list: Step[], rec: Loaded | null): () => Promise<void> {
  const [name] = list;
  const pinOf = ({ head, row }: Loaded) => {
    const table = tablePin(info);
    return table && list.length === 1 && typeof name === "string" ? recordPin(table, { list: name, head, row }) : null;
  };
  return async () => {
    const pinned = rec && savedPins().length > 0 ? pinOf(rec) : null;
    if (!rec || !pinned) return;
    const head = await api.tableView(info.tableId, list, rec.row.index, 1, "", []).catch(() => null);
    const row = head?.rows[0];
    if (head && row) pinChanged(pinned, pinOf({ head, row }));
  };
}
