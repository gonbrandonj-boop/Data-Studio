// The one call that changes several rows of a server map as one undo step (src-tauri commands/map_rows.rs).

import { invoke } from "@tauri-apps/api/core";
import type { EditResult } from "../../../lib/api";
import type { RowsEdit } from "./serverRows";

/** `value`: the row the last added row got. `seen`: the table's revision the rows were numbered at; refused when it
 *  changed since. */
export const editRows = (tableId: number, parts: RowsEdit[], seen: number | undefined) => invoke<EditResult>("table_edit_rows", { tableId, parts, seen: seen ?? null });

/** Which of `keys` (monster ids, NPC `type << 16 | id`) the game of map `tableId` names; null when it cannot tell. */
export const keysNamed = (tableId: number, target: "monster" | "npc", keys: number[]) => invoke<boolean[] | null>("table_keys_named", { tableId, target, keys });
