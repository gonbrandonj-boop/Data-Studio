// "Scale several columns" asked of the backend (commands/scale.rs). In the dialog's own chunk.
import { invoke } from "@tauri-apps/api/core";
import type { Step, TableState } from "../../lib/api";
import type { Scale, ScalePreview, Within } from "./scale.ts";
import type { Seen } from "./seen";

export const scaleApi = {
  /** Those of `rows` a scale with this range takes; changes nothing. */
  rows: (tableId: number, list: Step[], rows: number[], within: Within | null) => invoke<number[]>("table_scale_rows", { tableId, list, rows, within }),
  /** What it would change; changes nothing. */
  preview: (tableId: number, list: Step[], rows: number[], scale: Scale) => invoke<ScalePreview>("table_scale_preview", { tableId, list, rows, scale }),
  /** One undo step, or nothing. `value`: how many values changed. */
  apply: (tableId: number, list: Step[], rows: number[], scale: Scale, seen: Seen) => invoke<{ state: TableState; value: number }>("table_scale", { tableId, list, rows, scale, seen }),
};
