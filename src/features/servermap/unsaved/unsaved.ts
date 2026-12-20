// The rules of a map's edits that were not saved when the studio stopped (world_unsaved.rs keeps them on the disk as
// they are made): what is kept of a tab's edits, how what was kept reads back as the tab's edits, and the words of the
// offer. Pure: keeping.ts runs them against the store, UnsavedOffer.tsx shows them.

import type { MapDraft, MapOp } from "../../../lib/legacy/mapEditApi.ts";
import type { Change, ClientLeft, ServerLeft } from "../../../lib/legacy/worldApi.ts";

/** How many edits `d` holds: the applied ones, and those kept listed, not applied. None: nothing is kept for it. */
export const editsOf = (d: MapDraft | undefined): number => (d ? d.ops.length + (d.refused?.length ?? 0) : 0);

const isOp = (o: unknown): o is MapOp => typeof o === "object" && o !== null && typeof (o as { op?: unknown }).op === "string";
const text = (v: unknown): string | null => (typeof v === "string" ? v : null);

/** What was kept as the tab's edits again; null when it is not a record of edits (nothing made up is brought back).
 *  What Redo could make again is not brought back: it was never in the file. */
export function draftOf(kept: unknown): MapDraft | null {
  if (typeof kept !== "object" || kept === null) return null;
  const k = kept as Record<string, unknown>;
  if (!Array.isArray(k.ops) || !k.ops.every(isOp)) return null;
  const refused = Array.isArray(k.refused) ? k.refused.filter((r): r is { op: MapOp; why: string } => typeof r === "object" && r !== null && isOp((r as { op?: unknown }).op) && typeof (r as { why?: unknown }).why === "string") : [];
  const joined = Array.isArray(k.joined) ? k.joined.filter((n): n is number => Number.isInteger(n) && n > 0 && n < (k.ops as unknown[]).length) : [];
  const d: MapDraft = { base: text(k.base), seen: text(k.seen), ops: k.ops, list: text(k.list) };
  const name = text(k.name);
  if (name) d.name = name;
  if (refused.length) d.refused = refused;
  if (joined.length) d.joined = joined;
  return d.ops.length || refused.length ? d : null;
}

/** How long to wait after an edit before it is kept, by how long the last keeping took: a big record of edits is not
 *  written after every stroke. */
export const waitFor = (tookMs: number): number => Math.max(1_500, Math.min(30_000, Math.round(tookMs * 20)));

const many = (n: number, one: string, more: string) => `${n.toLocaleString("en-US")} ${n === 1 ? one : more}`;
export const whenText = (at: number): string => new Date(at).toLocaleString("en-US");

/** The offer of the client half's edits. `shaNow`: the client's map as it is read now, null while it is not. */
export function clientWords(left: ClientLeft, shaNow: string | null): string {
  const base = `The client's map had ${many(left.count, "edit", "edits")} that ${left.count === 1 ? "was" : "were"} not saved when the studio stopped (kept ${whenText(left.at)}).`;
  const moved = left.base !== "" && shaNow !== null && left.base !== shaNow;
  return moved ? `${base} The client's map is not the file they were made on any more: brought back, they are not drawn, and the map's Edit view offers to apply them to the file as it is now.` : base;
}

/** The offer of the server half: what bringing it back changes, the first few by name. */
export function serverWords(left: ServerLeft): string {
  const total = left.changes.length + left.more;
  const head = `The server map had edits that were not saved when the studio stopped (kept ${whenText(left.at)}).`;
  if (!total) return `${head} What they changed cannot be listed.`;
  // A change's words name its list and row themselves (studio-world changes.rs).
  const shown = left.changes.slice(0, 3).map((c: Change) => c.words).join("; ");
  const rest = total - Math.min(3, left.changes.length);
  return `${head} Bringing them back changes ${many(total, "row", "rows")}: ${shown}${rest > 0 ? `; and ${many(rest, "more", "more")}` : ""}.`;
}

/** Why the client half's kept edits are not brought back into a tab holding `own`; null when they are. */
export const whyNotBack = (own: MapDraft | undefined): string | null =>
  editsOf(own) ? "This tab has edits of the client's map of its own: save them or undo them first. Nothing was brought back." : null;

/** The question before what was kept of a half is dropped. */
export const dropQuestion = (half: "server" | "client"): { title: string; text: string; yes: string } => ({
  title: half === "client" ? "Drop the client's map edits that were not saved?" : "Drop the server map's edits that were not saved?",
  text: "They are removed from the disk and cannot be brought back. The map's files stay as they are.",
  yes: "Drop them",
});
