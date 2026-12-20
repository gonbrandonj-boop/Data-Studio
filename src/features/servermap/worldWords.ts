// The words of a map's history, versions, problems and notes (WorldTools and its dialogs). Pure, so the UI tests read it.

import { formatBytes } from "../../lib/format.ts";
import type { Change, Entry, Half, HalfSave, Kept, Problem } from "../../lib/legacy/worldApi.ts";

export const HALF_NAMES: Record<Half, string> = { server: "Server map", client: "Client's map" };
/** What a record of a half means: the client's map is kept when it goes in the change list, not when its file is written. */
export const HALF_SAVED: Record<Half, string> = { server: "Server map saved", client: "Client's map saved (in the change list)" };

/** When a record or a note was made, in this PC's own time. */
export const whenText = (ms: number): string => new Date(ms).toLocaleString();

/** The halves a record kept, in words: "Server map", "Client's map", or both. */
export function halvesOf(e: Entry): Half[] {
  return (["server", "client"] as const).filter((h) => e[h] !== null);
}

/** What a half of a record says: its first copy, or its changes. */
export function halfLines(h: HalfSave): string[] {
  if (h.first) return ["The first copy kept: nothing to compare it with."];
  return changeLines(h.changes, h.more);
}

export function changeLines(changes: Change[], more: number): string[] {
  const lines = changes.map((c) => c.words);
  if (more > 0) lines.push(`and ${more} more change${more === 1 ? "" : "s"}`);
  return lines.length ? lines : ["The same as now."];
}

/** Why a record cannot be taken back, or null: the first look at a map has nothing before it. */
export function takeBackWhy(e: Entry): string | null {
  if (e.name) return "A snapshot is not a save: there is nothing to take back. Versions brings a snapshot back";
  const halves = halvesOf(e).map((h) => e[h]!);
  return halves.some((h) => h.first) ? "This is the first copy kept: there is nothing before it to go back to" : null;
}

/** The client page's layer a client problem's row is on: named boxes are hover labels (type 0) or other boxes. */
export function clientLayer(p: Problem, namedTypes: readonly number[]): string | null {
  if (p.half !== "client" || !p.list) return null;
  if (p.list !== "namedBoxes") return p.list;
  const type = namedTypes[p.row];
  return type === undefined ? null : type === 0 ? "labels" : "boxes";
}

/** How many problems there are, in words. */
export function problemCount(found: readonly Problem[]): string {
  const errors = found.filter((p) => p.error).length, rest = found.length - errors;
  if (!found.length) return "No problems found.";
  const part = (n: number, word: string) => `${n} ${word}${n === 1 ? "" : "s"}`;
  return [errors && part(errors, "error"), rest && part(rest, "warning")].filter(Boolean).join(" and ") + ".";
}

/** The fewest saves a trim leaves (studio-world store.rs `LEAST_KEPT`). */
export const LEAST_KEPT = 5;

const counted = (n: number, one: string, more: string) => `${n.toLocaleString("en-US")} ${n === 1 ? one : more}`;

/** What the map's history holds on the disk, and what goes by itself. */
export const keptWords = (k: Kept): string =>
  `Kept for this map: ${counted(k.records, "save", "saves")} and ${counted(k.snapshots, "snapshot", "snapshots")}, in ${counted(k.copies, "copy", "copies")} of ${formatBytes(k.bytes)} on the disk. ` +
  `Past ${k.mostRecords.toLocaleString("en-US")} saves the oldest go by themselves; a snapshot stays until it is made no snapshot.`;

/** Why the history is not trimmed to its newest `keep` saves; null when it can be. */
export function trimWhy(keep: number, k: Kept | null): string | null {
  if (!k) return "What is kept is not read yet";
  if (!Number.isInteger(keep) || keep < LEAST_KEPT) return `A map keeps at least its last ${LEAST_KEPT} saves`;
  if (keep >= k.records) return `The map has ${counted(k.records, "save", "saves")} kept: none is older than the last ${keep}`;
  return null;
}

/** The question before the older saves go. */
export const trimQuestion = (keep: number, k: Kept): { title: string; text: string; yes: string } => ({
  title: `Keep only the last ${keep} saves of this map?`,
  text: `The ${counted(k.records - keep, "older save", "older saves")} and the copies only they name are removed from the studio's own folder: those versions cannot be compared or brought back afterwards. Every snapshot stays, and the game's files are not touched.`,
  yes: "Remove the older saves",
});
