// "Compare models", one side from another client (Direction D v31 `Pair9`'s "Client for A" and "Client for B"): the
// same record, by its number, as another open client has it. That client's table of the same kind is opened behind
// what is in front, as the client's own page opens it, and the row is looked for by its key. Nothing is written.
import { invoke } from "@tauri-apps/api/core";
import { api, type GridView, type RowView, type Step } from "../../lib/api";
import { entryFor, quickLabelOf, quickTables, type ClientTables } from "../../lib/legacy/quick";
import { keyOf } from "../../lib/rowKey.ts";
import { openTableBehind, useApp } from "../../stores/app";
import { language } from "../../components/frame/railGo";

/** One side of the pair: a row of a list of an open table, by its place in that list. */
export interface Side { tableId: number; list: Step[]; index: number }

/** The same record in client `archiveId`: `row` of `head` is the side as it stands now, `title` its table's. A
 *  string says why that client has none. */
export async function sideIn(archiveId: number, title: string, head: GridView, row: RowView): Promise<Side | string> {
  const client = useApp.getState().archives[archiveId]?.client?.name ?? "That client";
  const label = quickLabelOf(title);
  if (!label) return "Only the items, monsters and NPCs of a client are compared across clients";
  const id = head.identity, key = keyOf(head, row);
  if (!id || !("field" in id) || !key) return "This row has no number to find it by in another client";
  const all = await invoke<ClientTables>("legacy_client_tables", { id: archiveId });
  const found = quickTables(all).find((t) => t.label === label)?.table;
  if (!found) return `${client} has no ${label} table`;
  const { info } = await openTableBehind(archiveId, entryFor(found, language()));
  const there = await api.tableView(info.tableId, info.mainPath, 0, 1, `${id.field}=${key.key}`, []);
  const same = there.rows[0];
  return same ? { tableId: info.tableId, list: info.mainPath, index: same.index } : `${client} has no row ${key.key} in ${label}`;
}
