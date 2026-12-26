// The repair of references (src-tauri checks/repair.rs): the plan from the client's index, the dry run in one open
// table, and the write, which is every table or none and one undo step.
import { invoke } from "@tauri-apps/api/core";
import type { LabelTarget, Step, TableState } from "../../lib/api";
import type { LinkTable } from "../../lib/links";
import type { Answer, Line, Seen, Unread } from "../../lib/legacy/graph";

/** `blocked`: for each of `lines`, why that reference cannot be made to name `to` though others can, or null. */
export interface Planned { from: Seen; to: Seen | null; refused: string | null; found: number; lines: Line[]; blocked: (string | null)[] }
export interface Plan { tables: LinkTable[]; moves: Planned[]; cut: boolean; unread: Unread[] }
export interface MissingOf { to: Seen; refs: number; tables: string[] }
export interface Missing { records: MissingOf[]; more: boolean; unread: Unread[] }

/** One reference to write anew: its place, the key it names now and the key it shall name (null: nothing). */
export interface Repoint { path: Step[]; target: LabelTarget; from: number; to: number | null }
export interface Rewritten { field: string; before: string; after: string }
export interface Checked { would: { fields: Rewritten[] } | null; problem: string | null }
export interface DryRun { revision: number; lines: Checked[] }
export interface RepairTable { tableId: number; revision: number; changes: Repoint[] }
export interface RepairDone { tableId: number; state: TableState; written: number }

type Node = [LabelTarget, number];

export const repairApi = {
  plan: (id: number, moves: { from: Node; to: Node | null }[]) => invoke<Answer<Plan>>("legacy_repair_plan", { id, moves }),
  missing: (id: number) => invoke<Answer<Missing>>("legacy_repair_missing", { id }),
  check: (tableId: number, changes: Repoint[]) => invoke<DryRun>("table_repoint_plan", { tableId, changes }),
  /** `serial`: the index the plan was listed from. The write is refused once the client's tables are not as that
   *  index read them, and looks the record each reference shall name up again, where that reference looks. */
  write: (id: number, serial: number, tables: RepairTable[]) => invoke<RepairDone[]>("table_repoint_many", { id, serial, tables }),
};
