// The words of a map's history, versions, problems and notes (WorldTools and its dialogs). Pure, so the UI tests read it.

import type { Change, Entry, Half, HalfSave, Problem } from "../../lib/legacy/worldApi.ts";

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
