// Enchant material names in item descriptions (session/name_text.rs). In the dialog's own chunk.
import { invoke } from "@tauri-apps/api/core";
import type { EditResult, ImportPlan, Step } from "../../lib/api";
import type { BatchPreview } from "./batchPreview.ts";
import type { Seen } from "./seen.ts";

export type NamePlan = BatchPreview & Pick<ImportPlan, "skipped">;

/** What shStudio writes: `{c5}…{/c}` is the client's colour code. On a line of its own, as it starts with no space (name_text.rs). */
export const START = "{c5}[Enhancement: {name}]{/c}";
/** The pattern last used, kept while the studio runs: for many items and for one. */
export const pattern = { last: START };

export const nameApi = {
  plan: (tableId: number, list: Step[], rows: number[], pattern: string) => invoke<NamePlan>("table_name_in_text_plan", { tableId, list, rows, pattern }),
  /** A description being typed, for an item with this enchant material; writes nothing, and says why it cannot be. */
  draft: (tableId: number, list: Step[], material: number, text: string, pattern: string) => invoke<string>("table_name_in_draft", { tableId, list, material, text, pattern }),
  write: (tableId: number, list: Step[], rows: number[], pattern: string, seen: Seen) => invoke<EditResult>("table_name_in_text", { tableId, list, rows, pattern, seen }),
};

/** What the pattern makes of a name, so its line and spaces are seen. */
export const example = (pattern: string): string => `A sharp blade.${/^\s/.test(pattern) ? "" : "\n"}${pattern.replaceAll("{name}", "Lapisia")}`;
