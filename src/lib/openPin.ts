// What a pin of an open table or record is, and how a pin finds its table and row again.
import { openClient, openExtractedFolder } from "../features/legacy/actions";
import type { OpenStart } from "../features/table/autoSave";
import { inFront } from "../features/table/usePlace";
import { openStart, samePath, showTable, tableTitle, useApp } from "../stores/app";
import { api, errorMessage, type GridView, type RowView, type TableInfo } from "./api";
import { askFor, dropPin, pinnedRow, putPin, savedPins, savePins, samePin, type Pin } from "./pins";
import { isFile } from "./quickEdit";
import { keyOf } from "./rowKey";

/** The rows with one key or name looked through: the most a page holds. */
const ALIKE = 2000;

type Shown = { list: string; head: GridView; row: RowView };

/** The record selected in the table's tab, or open in its record editor. A row inside a record is none, nor is one of a
 *  table that closed meanwhile. */
export async function selectedIn(tableId: number): Promise<Shown | null> {
  const at = inFront.get(tableId)?.();
  const list = at?.list[0];
  if (!at || at.index === null || at.list.length !== 1 || typeof list !== "string") return null;
  const head = await api.tableView(tableId, [list], at.index, 1, "", []).catch(() => null);
  return head?.rows[0] ? { list, head, row: head.rows[0] } : null;
}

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
}

export async function openPin(pin: Pin): Promise<void> {
  const { toast } = useApp.getState();
  let problem: string | undefined;
  try {
    problem = await tryPin(pin);
  } catch (e) {
    toast("error", errorMessage(e));
    problem = "Did not open";
  }
  const now = savedPins(); // the pin as it is now: an edit made meanwhile can have given it another name
  if (now.some((p) => samePin(p, pin) && p.problem !== problem)) savePins(now.map((p) => (samePin(p, pin) ? { ...p, problem } : p)));
}

/** Opens it, or says why not and gives that in short. */
async function tryPin(pin: Pin): Promise<string | undefined> {
  const { toast } = useApp.getState();
  if (pin.kind === "archive" && !(await openHome(pin.home))) return "Did not open"; // it said why
  const start = openStart(); // after its client came to the front: the user did not go there
  const info = await tableOf(pin, start);
  if (typeof info === "string") return info;
  if (!pin.record) return undefined;
  const { list, key } = pin.record;
  const row = pinnedRow(pin.record, pin.name, await api.tableView(info.tableId, [list], 0, ALIKE, askFor(pin.record, pin.name), []));
  if (row === "unsure") {
    showTable(info, start, true, list);
    toast("warn", `Several rows of this table can be ${pin.name}, so none was chosen. Pick yours and pin it again`);
    return "More than one row like it";
  }
  if (row !== "gone") return void showTable(info, start, true, undefined, undefined, { path: [list], key, row: row.index });
  toast("warn", `${pin.name} is no longer in this table`);
  return "No longer in its table";
}

async function tableOf(pin: Pin, start: OpenStart): Promise<TableInfo | string> {
  const { openTableFile, toast } = useApp.getState();
  if (pin.kind === "disk") {
    await openTableFile(pin.file); // it says what went wrong
    return Object.values(useApp.getState().tables).find((t) => t.file && samePath(t.file, pin.file)) ?? "Did not open";
  }
  const at = await inArchive(pin);
  if (!at) {
    toast("warn", `${pin.file} is not in ${pin.home}`);
    return "Not found";
  }
  const id = await useApp.getState().openTable(at.archiveId, at.entry, undefined, undefined, undefined, start);
  return (id === null ? undefined : useApp.getState().tables[id]) ?? "Did not open";
}

const openAt = (home: string) => Object.values(useApp.getState().archives).find((a) => samePath(a.path, home));

/** Opens the client or extracted folder a pin is in, when it is not open; whether it is open now. */
async function openHome(home: string): Promise<boolean> {
  if (openAt(home)) return true;
  if (/\.sah$/i.test(home)) await openClient(home);
  else await openExtractedFolder(home);
  return openAt(home) !== undefined;
}

async function inArchive(pin: Pin): Promise<{ archiveId: number; entry: number } | null> {
  const id = openAt(pin.home)!.id;
  const { rows } = await api.archiveEntries(id, { text: pin.file, offset: 0, limit: 200, sort: "match" });
  const row = rows.find((r) => isFile(r.name, pin.file));
  return row ? { archiveId: id, entry: row.index } : null;
}

export const unpin = (pin: Pin): void => savePins(dropPin(savedPins(), pin));
export const pin = (p: Pin): void => savePins(putPin(savedPins(), p));
