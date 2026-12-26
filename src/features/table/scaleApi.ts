// "Scale several columns" asked of the backend (commands/scale.rs). In the dialog's own chunk.
import { invoke } from "@tauri-apps/api/core";
import type { Step, TableState } from "../../lib/api";
import type { MapMonsters, Scale, ScalePreview, Within } from "./scale.ts";
import type { Seen } from "./seen";

export const scaleApi = {
  /** Those of `rows` a scale with this range takes; changes nothing. */
  rows: (tableId: number, list: Step[], rows: number[], within: Within | null) => invoke<number[]>("table_scale_rows", { tableId, list, rows, within }),
  /** The monsters of every map of the old client `archiveId` and of its linked server, as last saved; changes nothing. */
  mapMonsters: (archiveId: number) => invoke<MapMonsters[]>("scale_map_monsters", { archiveId }),
  /** The number of the first row of the open monster list `tableId`: as the database of connection `index` proves it
   *  when one is open, else 0 when the first row is the empty monster 0; null when nothing proves it. */
  firstMonster: (tableId: number, index: number | null) => invoke<number | null>("scale_first_monster", { tableId, index }),
  /** What it would change; changes nothing. */
  preview: (tableId: number, list: Step[], rows: number[], scale: Scale) => invoke<ScalePreview>("table_scale_preview", { tableId, list, rows, scale }),
  /** One undo step, or nothing. `value`: how many values changed. */
  apply: (tableId: number, list: Step[], rows: number[], scale: Scale, seen: Seen) => invoke<{ state: TableState; value: number }>("table_scale", { tableId, list, rows, scale, seen }),
};
