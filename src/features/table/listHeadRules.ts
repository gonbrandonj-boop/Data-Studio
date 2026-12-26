// The head over the record view's list (Direction D v31's "Items" with its count and its "Level" order): what the
// list is called, how many rows it shows, the order by level, and how many rows hold unsaved changes. Pure.

import type { SortKey, Step } from "../../lib/api";
import { viewKey } from "./views.ts";

const LISTS: Record<string, string> = {
  "ITEM:items": "Items",
  "SKIL:skills": "Skills",
  "SKIL:npc_skills": "NPC skills",
  "MONS:monsters": "Monsters",
  "MONX:monsters": "Monsters",
  "NPCQ:npcs": "NPCs",
  "NPCQ:quests": "Quests",
  "CASH:products": "Products",
};
/** What the list is called: "Items"; "Rows" for a list of no known thing. */
export const listName = (schemaId: string, path: Step[]): string => LISTS[viewKey(schemaId, path)] ?? "Rows";

const n = (x: number) => x.toLocaleString("en-US");
/** The count beside the name: every row, or those the filter finds of all. `all` unknown: the shown alone. */
export function countWords(shown: number, all: number | undefined): { text: string; title: string } {
  if (all === undefined || shown === all) return { text: n(shown), title: `${n(shown)} ${shown === 1 ? "row" : "rows"} in this list` };
  return { text: `${n(shown)} of ${n(all)}`, title: `${n(shown)} of the list's ${n(all)} rows match the filter` };
}

/** The column a list is ordered by level with: an item's required level, a monster's level. Null: it has none. */
export const levelKey = (columns: readonly { key: string }[]): string | null => columns.find((c) => c.key === "required_level" || c.key === "level")?.key ?? null;

export type LevelOrder = "off" | "up" | "down" | "other";
/** How the list stands to the order by level: not ordered, lowest first, highest first, or ordered by something else. */
export function levelOrder(sort: readonly SortKey[], key: string): LevelOrder {
  if (sort.length === 0) return "off";
  if (sort.length === 1 && sort[0]!.key === key) return sort[0]!.descending ? "down" : "up";
  return "other";
}
/** What a press makes of it: lowest first, then highest first, then the file's own order again. */
export function nextLevel(sort: readonly SortKey[], key: string): SortKey[] {
  const now = levelOrder(sort, key);
  return now === "up" ? [{ key, descending: true }] : now === "down" ? [] : [{ key, descending: false }];
}
/** The button's explanation. `other`: the name of the column the list is ordered by now, where it is another. */
export function levelWords(order: LevelOrder, other: string): string {
  if (order === "up") return "Ordered by level, lowest first. Press for highest first.";
  if (order === "down") return "Ordered by level, highest first. Press for the file's own order.";
  if (order === "other") return `Ordered by ${other}. Press to order by level, lowest first.`;
  return "In the file's own order. Press to order by level, lowest first.";
}

/** What the switch for the rows with unsaved changes alone says: what a press does, and why a list may be empty. */
export function onlyWords(on: boolean, rows: number): string {
  if (on) return "Only the rows with unsaved changes are shown. Press for every row again.";
  return rows === 0 ? "Show only the rows with unsaved changes. No row of this list holds one now." : "Show only the rows with unsaved changes.";
}
/** Under an empty list: why no row is shown. `only`: the switch for the rows with unsaved changes is on. */
export const emptyWords = (only: boolean): string => (only ? "No rows with unsaved changes here." : "No rows match the filter.");

/** The rows of the list that hold unsaved changes; null: none. `partial`: more changes than were read. */
export function editedWords(rows: number, partial: boolean): { text: string; title: string } | null {
  if (rows === 0) return null;
  const more = partial ? "+" : "";
  return { text: `${n(rows)}${more} edited`, title: `${partial ? "At least " : ""}${n(rows)} ${rows === 1 ? "row of this list holds" : "rows of this list hold"} unsaved changes; each has a dot. Press to see them one by one.` };
}
