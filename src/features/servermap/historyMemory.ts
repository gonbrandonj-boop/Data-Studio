// The history memory: how many megabytes the saves of maps may hold so Undo can step back over them
// (src-tauri/src/legacy/map_edit_steps.rs). What a typed size means, and what is held, in words. Pure.

import { formatCount } from "../../lib/format.ts";

/** The most the studio takes (map_edit_steps.rs `MOST_MB`), and its own when the user set none (`DEFAULT_MB`). */
export const MOST_MB = 16384;
export const DEFAULT_MB = 256;

/** What a typed history memory means: its megabytes, or why it is not taken. */
export function typedMb(text: string): { mb: number } | { why: string } {
  const t = text.trim();
  if (!/^\d+$/.test(t)) return { why: "Type a whole number of megabytes, 0 or more." };
  const mb = Number(t);
  return mb > MOST_MB ? { why: `The most is ${formatCount(MOST_MB)} MB.` } : { mb };
}

/** What the history memory holds, as `legacy_map_history_held` answers. */
export interface Held { saves: number; bytes: number; budgetMb: number }

const megabytes = (bytes: number) => (bytes === 0 ? "0" : bytes < 104858 ? "under 0.1" : (bytes / 1048576).toFixed(1));

/** What the history memory holds, in a sentence. A save holds bytes only of the copy it took the place of in the
 *  change list (the client's own file is never copied), so several saves may hold none. */
export function heldWords(h: Held): string {
  if (h.budgetMb === 0) return "The history memory is set to 0 MB: no save is kept, so Undo stops at each save.";
  return `The history memory holds ${formatCount(h.saves)} save${h.saves === 1 ? "" : "s"} of the open clients' maps: ${megabytes(h.bytes)} MB of ${formatCount(h.budgetMb)} MB. When it is full the oldest save goes first, and Undo stops there.`;
}
