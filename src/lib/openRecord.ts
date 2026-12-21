// Opens the record a kind and a key name: in a table given, or in the client's own table of such records, opened in the
// language tables open in. Find's records and the drawer's "Go to" both end here. Nothing is written.
import { invoke } from "@tauri-apps/api/core";
import { api, type LabelTarget } from "./api";
import { LANGUAGE_KEY, entryFor, quickTables, savedLanguage, type ClientTables } from "./legacy/quick";
import { TABLE_NAMED, focusOn } from "./recordRules";
import { openTableBehind, tableTitle, useApp } from "../stores/app";

export type Named = { target: LabelTarget; key: number };

/** Selects the row `named` names in the open table, when it has one. */
export async function showNamed(tableId: number, named: Named): Promise<boolean> {
  const at = await api.tableRowNamed(tableId, named.target, named.key);
  if (!at) return false;
  const head = await api.tableView(tableId, [at.list], at.row, 1, "", []);
  const row = head.rows[0];
  const focus = row && focusOn(at.list, head, row);
  if (!focus) return false;
  useApp.getState().focusTable(tableId, focus);
  return true;
}

function language(): string {
  try {
    return savedLanguage(localStorage.getItem(LANGUAGE_KEY));
  } catch {
    return savedLanguage(null);
  }
}

/** The entry of the client's table of `named`'s kind, in the language tables open in; else why there is none. */
async function tableOf(archiveId: number, named: Named, what: string): Promise<{ entry: number; label: string } | { why: string; odd: boolean }> {
  const label = TABLE_NAMED[named.target];
  if (!label) return { why: `No table lists ${what} by this number`, odd: false };
  const list = await invoke<ClientTables>("legacy_client_tables", { id: archiveId });
  const table = quickTables(list).find((t) => t.label === label)?.table;
  return table ? { entry: entryFor(table, language()), label } : { why: `This client has no ${label} table to look ${what} up in`, odd: true };
}

/** Opens the client's table of `named`'s kind behind the tab in front, and says where the record is in it (Quick edit's
 *  own fields). `added`: the table had no tab before. Refused in words when it has none, or no such row. */
export async function openRecordBehind(archiveId: number, named: Named): Promise<{ tableId: number; list: string; row: number; added: boolean }> {
  const at = await tableOf(archiveId, named, "this record");
  if ("why" in at) throw new Error(at.why);
  const { info, added } = await openTableBehind(archiveId, at.entry);
  const row = await api.tableRowNamed(info.tableId, named.target, named.key);
  if (row) return { tableId: info.tableId, list: row.list, row: row.row, added };
  if (added) useApp.getState().closeTab(`table:${info.tableId}`);
  throw new Error(`${at.label} has no row for this record`);
}

/** Opens the client's table that lists records of the kind `target` behind the tab in front; its file's name too.
 *  Refused in words when the client has none. */
export async function openTableOf(archiveId: number, target: LabelTarget): Promise<{ tableId: number; table: string }> {
  const at = await tableOf(archiveId, { target, key: 0 }, "these records");
  if ("why" in at) throw new Error(at.why);
  const { info } = await openTableBehind(archiveId, at.entry);
  if (!info.editable) throw new Error(`${at.label} is read only${info.readOnlyReason ? `: ${info.readOnlyReason}` : ""}`);
  return { tableId: info.tableId, table: tableTitle(info) };
}

/** Opens the client's table Quick edit lists as `label` (legacy/quick.ts) behind the tab in front; its file's name too.
 *  For a table whose rows no number finds (the item mall's products). Refused in words when the client has none, or
 *  it is read only. */
export async function openQuickTable(archiveId: number, label: string): Promise<{ tableId: number; table: string }> {
  const list = await invoke<ClientTables>("legacy_client_tables", { id: archiveId });
  const table = quickTables(list).find((t) => t.label === label)?.table;
  if (!table) throw new Error(`This client has no ${label} table`);
  const { info } = await openTableBehind(archiveId, entryFor(table, language()));
  if (!info.editable) throw new Error(`${label} is read only${info.readOnlyReason ? `: ${info.readOnlyReason}` : ""}`);
  return { tableId: info.tableId, table: tableTitle(info) };
}

/** Opens the client's table of `named`'s kind and selects the record there. `what`: the record in words, for the
 *  message when it is not shown. True when it is. */
export async function openRecord(archiveId: number, named: Named, what: string): Promise<boolean> {
  const { toast, openTable } = useApp.getState();
  const at = await tableOf(archiveId, named, what);
  if ("why" in at) return toast(at.odd ? "warn" : "info", at.why), false;
  const opened = await openTable(archiveId, at.entry);
  if (opened === null) return false; // it said why
  if (await showNamed(opened, named)) return true;
  toast("warn", `${at.label} has no row for ${what}`);
  return false;
}
