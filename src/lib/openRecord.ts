// Opens the record a kind and a key name: in a table given, or in the client's own table of such records, opened in the
// language tables open in. Find's records and the drawer's "Go to" both end here. Nothing is written.
import { invoke } from "@tauri-apps/api/core";
import { api, type LabelTarget } from "./api";
import { LANGUAGE_KEY, entryFor, quickTables, savedLanguage, type ClientTables } from "./legacy/quick";
import { TABLE_NAMED, focusOn } from "./recordRules";
import { useApp } from "../stores/app";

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

/** Opens the client's table of `named`'s kind and selects the record there. `what`: the record in words, for the
 *  message when it is not shown. True when it is. */
export async function openRecord(archiveId: number, named: Named, what: string): Promise<boolean> {
  const { toast, openTable } = useApp.getState();
  const label = TABLE_NAMED[named.target];
  if (!label) return toast("info", `No table lists ${what} by this number`), false;
  const list = await invoke<ClientTables>("legacy_client_tables", { id: archiveId });
  const table = quickTables(list).find((t) => t.label === label)?.table;
  if (!table) return toast("warn", `This client has no ${label} table to look ${what} up in`), false;
  const opened = await openTable(archiveId, entryFor(table, language()));
  if (opened === null) return false; // it said why
  if (await showNamed(opened, named)) return true;
  toast("warn", `${label} has no row for ${what}`);
  return false;
}
