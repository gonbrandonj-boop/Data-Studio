// The History of a table (src-tauri table_history.rs): snapshots of it kept in the studio's own folder of this PC,
// there after a restart, and put back as one change of the table.
import { invoke } from "@tauri-apps/api/core";
import type { TableState } from "../../lib/api";

export interface Kept { file: string; name: string; at: number; size: number; unsaved: number; auto: boolean; problem: string | null }
export interface SnapshotDiff { field: string; now: number | null; then: number | null }
export interface Look { kept: Kept; differs: SnapshotDiff[]; revision: number }
export interface Restored { state: TableState; changed: number; before: Kept | null }

export const historyApi = {
  list: (tableId: number) => invoke<Kept[]>("table_history", { tableId }),
  keep: (tableId: number, name: string) => invoke<Kept>("table_history_keep", { tableId, name }),
  look: (tableId: number, file: string) => invoke<Look>("table_history_look", { tableId, file }),
  restore: (tableId: number, file: string, revision: number) => invoke<Restored>("table_history_restore", { tableId, file, revision }),
  remove: (tableId: number, file: string) => invoke<void>("table_history_remove", { tableId, file }),
};
