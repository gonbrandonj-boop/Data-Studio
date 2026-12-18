// The studio's commands for a server map's walls and the values its rows take from other tables.
import { invoke } from "@tauri-apps/api/core";
import type { TableState } from "../../../lib/api";
import type { Cell } from "./cells.ts";

/** Whether one at a cell sees, chases or walks to another (`server_maps::walls::Reach`). */
export interface Reach { sees: boolean; last: Cell; chases: boolean; path: Cell[] | null }
export interface Pocket { cells: number; low: Cell; high: Cell; at: Cell }
export interface Pockets { pieces: number; main: number; pockets: Pocket[] }
/** What the tables say of a monster; each value null when none read gives it. */
export interface MonsterValues { level: number | null; hp: number | null; exp: number | null; chase: number | null; respawnMs: number | null; drops: [number, number][] }
export interface PortalValues { minLevel: number; maxLevel: number; storedMax: number; map: number; to: [number, number, number]; faction: number }
export interface RowValues { monsters: Record<string, MonsterValues>; portals: PortalValues[]; from: string[] }

export const wallsApi = {
  paint: (tableId: number, wall: number[], open: number[]) => invoke<TableState>("server_map_paint", { tableId, wall, open }),
  playerWalls: (tableId: number) => invoke<ArrayBuffer>("server_map_player_walls", { tableId }),
  reach: (tableId: number, from: Cell, to: Cell) => invoke<Reach>("server_map_reach", { tableId, from, to }),
  pockets: (tableId: number) => invoke<Pockets>("server_map_pockets", { tableId }),
  values: (tableId: number, archiveId: number | null) => invoke<RowValues>("server_map_values", { tableId, archiveId }),
};
