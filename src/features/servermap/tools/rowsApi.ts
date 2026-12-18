// The one call that changes several rows of a server map as one undo step (src-tauri commands/map_rows.rs).

import { invoke } from "@tauri-apps/api/core";
import type { EditResult } from "../../../lib/api";
import type { RowsEdit } from "./serverRows";

/** `value`: the row the last added row got. */
export const editRows = (tableId: number, parts: RowsEdit[]) => invoke<EditResult>("table_edit_rows", { tableId, parts });
