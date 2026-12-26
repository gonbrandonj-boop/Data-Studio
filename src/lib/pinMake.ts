// What a pin of an open table or record is, and making one or letting it go. Apart from how a pin opens (openPin.ts),
// which loads the code that opens clients: the star beside a row's name needs none of that.
import { inFront } from "../features/table/usePlace";
import { tableTitle, useApp } from "../stores/app";
import { api, type GridView, type RowView, type TableInfo } from "./api";
import { dropPin, isPinnedRow, pinsOfList, putPin, savedPins, savePins, samePin, type Pin } from "./pins";
import { keyOf } from "./rowKey";

export type Shown = { list: string; head: GridView; row: RowView };

/** The pin of an open table. */
export function tablePin(info: TableInfo): Pin | null {
  const pin = { record: null, name: tableTitle(info), sub: "" };
  if (info.file) return { ...pin, kind: "disk", home: "", file: info.file, sub: info.file };
  const path = useApp.getState().archives[info.archiveId]?.path;
  return path === undefined ? null : { ...pin, kind: "archive", home: path, file: info.title.replaceAll("/", "\\").toLowerCase(), sub: path };
}

/** The pin of a record of that table; null when nothing finds its row again. */
export function recordPin(table: Pin, at: Shown): Pin | null {
  const key = keyOf(at.head, at.row);
  return key && { ...table, record: { list: at.list, ...key }, name: at.row.name || `${table.name} ${at.row.label}`, sub: [table.name, table.sub].filter(Boolean).join(", ") };
}

/** The pinned record `before` has the values of `after` now: a row without a key is found by its name. */
export function pinChanged(before: Pin, after: Pin | null): void {
  if (!after || !savedPins().some((p) => samePin(p, before))) return;
  try {
    savePins(savedPins().map((p) => (samePin(p, before) ? after : p)));
  } catch {
    return; // a full store: the pin keeps the old name, the edit itself is in the table
  }
  said();
}

export const unpin = (pin: Pin): void => (savePins(dropPin(savedPins(), pin)), said());
export const pin = (p: Pin): void => (savePins(putPin(savedPins(), p)), said());

// Who shows pins hears of every change to them: one made here, or in another window of the studio.
const heard = new Set<() => void>();
let rev = 0;
function said(): void {
  rev++;
  for (const hear of [...heard]) hear();
}
if (typeof window !== "undefined") window.addEventListener("storage", (e) => (e.key === null || e.key === "studio.pins") && said());
/** For `useSyncExternalStore`: `rev` is another number after every change. */
export const pinsHeard = { subscribe: (hear: () => void) => (heard.add(hear), () => void heard.delete(hear)), rev: () => rev };

/** Pins the record, or lets its pin go (`pinned`: it is pinned now): whether it is pinned after. Throws when the store
 *  cannot keep it. */
export function toggleRecordPin(record: Pin, pinned: boolean): boolean {
  if (pinned) unpin(record);
  else pin(record);
  return !pinned;
}

/** The same for the row at `index` of the list at `path`: its name and whether it is pinned now. Null: a row inside a
 *  record, a row that is gone, or one nothing finds again. `shown`: the row as the menu saw it; "moved" when another
 *  row stands at its place now (rows were added or removed meanwhile): nothing is pinned then. */
export async function toggleRowPin(info: TableInfo, path: readonly (string | number)[], index: number, shown?: RowView): Promise<{ name: string; on: boolean } | "moved" | null> {
  const [list] = path;
  const table = tablePin(info);
  if (!table || path.length !== 1 || typeof list !== "string") return null;
  const head = await api.tableView(info.tableId, [list], index, 1, "", []).catch(() => null);
  const row = head?.rows[0];
  if (!head || !row || row.index !== index) return null;
  if (shown && (shown.name !== row.name || shown.label !== row.label || keyOf(head, shown)?.key !== keyOf(head, row)?.key)) return "moved";
  const record = recordPin(table, { list, head, row });
  if (!record) return null;
  return { name: record.name, on: toggleRecordPin(record, isPinnedRow(pinsOfList(savedPins(), table, list), head, row)) };
}

/** What a press says after `toggleRowPin`. */
export const pinSaid = (r: { name: string; on: boolean } | "moved" | null): ["ok" | "info", string] =>
  r === "moved" ? ["info", "The rows moved since the menu opened, so nothing was pinned: open the row's menu again"] : r ? ["ok", r.on ? `${r.name} is pinned: it is in Quick Edit (Ctrl+E) and under the toolbar's star` : `${r.name} is no longer pinned`] : ["info", "This row has no number or name of its own that finds it again, so it cannot be pinned"];

/** The row selected in the table's tab, pinned or let go. */
export async function toggleSelectedPin(info: TableInfo): Promise<["ok" | "info", string]> {
  const at = inFront.get(info.tableId)?.();
  if (!at || at.index === null) return ["info", "Select a row of a table first: the selected row is pinned"];
  return pinSaid(await toggleRowPin(info, at.list, at.index));
}
