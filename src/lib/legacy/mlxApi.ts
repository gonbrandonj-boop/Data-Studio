// An old client's .MLX sets, a mesh saved as a new file in the other layout or scaled,
// what names a file ("The model is used by"), and a row's files renamed with the row.

import { invoke } from "@tauri-apps/api/core";
import type { LookBody } from "../api";
import type { ClientChanges } from "./editApi";
import type { Reshape } from "../../features/legacy/mlxRules";
import type { MeshReader } from "./modelsApi";
import type { ClientTarget } from "./stageApi";

/** One part of a set: its texture and mesh file names, and (MLX2 only) the number after it. */
export interface SetPart { texture: string; mesh: string; number: number | null }
/** A set: its id, its name, and its four parts (upper, lower, foot, hand). */
export interface MlxSet { id: number; name: string; parts: SetPart[] }

/** An .MLX as its page shows it; `form` null: 0 bytes, no set and no form. */
export interface MlxView { title: string; form: string | null; second: boolean; words: string; sets: MlxSet[]; bodies: LookBody[]; sha256: string }

/** A file of the client naming another: its rows (an .MLX: its sets), each with its place in the name list (a set: the part). */
interface FileUsers { file: string; sets: boolean; rows: [number, number][]; words: string }

/** A file a row names (`what`: "Mesh", "Clip: walk"): the file, whether the client has it, the rows of its list that follow a rename, and the
 *  other rows and sets naming it. */
export interface RowFile { named: { at: number; what: string; name: string; path: string }; held: boolean; follow: number[]; others: FileUsers[]; mask: FileMask | null }
/** The colour mask a body part's texture has beside it (`x.dds`: `x_M.dds`), renamed with it, and the rows that would lose it. */
interface FileMask { path: string; others: FileUsers[] }
export interface RowFiles { table: string; files: RowFile[] }
/** `asked`: what still names an old file; nothing was changed. */
interface RowRenamed { asked: string | null; changes: ClientChanges | null }

/** What a new mesh file is of the one it is made from: another layout (333 or 444), scaled by three factors, or an
 *  item mesh moved, turned and its UVs changed. */
export type MeshChange = { to: 333 | 444 } | { factors: [number, number, number] } | { reshape: Reshape };

export const mlxApi = {
  open: (archiveId: number, entry: number) => invoke<MlxView>("legacy_mlx_open", { archiveId, entry }),
  /** Set `set` drawn on `body` (null: the profile's first body); `sets`: the page's, not saved, instead of the file's. */
  target: (archiveId: number, entry: number, set: number, body: LookBody | null, sets: MlxSet[] | null) =>
    invoke<ClientTarget>("legacy_mlx_target", { archiveId, entry, set, body, sets }),
  /** Every set (changed or not, then new ones), as one Replace of the client's change list. */
  save: (archiveId: number, seen: string, entry: number, base: string, sets: MlxSet[]) => invoke<ClientChanges>("legacy_mlx_save", { archiveId, seen, entry, base, sets }),
  users: (archiveId: number, path: string) => invoke<FileUsers[]>("legacy_file_users", { archiveId, path }),
  /** A new mesh file: in layout `to` (333 or 444), else scaled by `factors`. */
  meshSaveAs: (archiveId: number, entry: number, reader: MeshReader, target: string, change: MeshChange) =>
    invoke<{ notes: string[]; changed: number }>("legacy_mesh_save_as", { archiveId, entry, reader, target, to: "to" in change ? change.to : null, factors: "factors" in change ? change.factors : null, reshape: "reshape" in change ? change.reshape : null }),
  rowFiles: (tableId: number, row: number) => invoke<RowFiles>("legacy_row_files", { tableId, row }),
  renameRowFiles: (tableId: number, row: number, seen: string, names: [string, string][], confirm: boolean) =>
    invoke<RowRenamed>("legacy_rename_row_files", { tableId, row, seen, names, confirm }),
};
