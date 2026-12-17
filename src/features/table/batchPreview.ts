// What Batch edit would change, asked before Apply (session/batch.rs). In the dialog's own chunk.
import { invoke } from "@tauri-apps/api/core";
import type { Step } from "../../lib/api";
import { formatCount } from "../../lib/format.ts";

/** How many of `rows` get another value, and the first 20 of them as the list shows them. */
export type BatchPreview = { rows: number; changes: number; sample: { row: number; old: string; new: string }[] };

export const previewApi = (tableId: number, list: Step[], rows: number[], column: string, op: string) =>
  invoke<BatchPreview>("table_batch_preview", { tableId, list, rows, column, op });

/** The choices a preview is of: Apply waits for the preview of the ones on screen. */
export const previewKey = (column: string, op: string) => JSON.stringify([column, op]);

export function previewLine(p: BatchPreview): string {
  if (p.changes === 0) return `No value changes: all ${formatCount(p.rows)} rows hold it already.`;
  const first = p.sample.length < p.changes ? ` The first ${p.sample.length}:` : "";
  return `${formatCount(p.changes)} of ${formatCount(p.rows)} values change.${first}`;
}
