// "Clone" in Quick edit: what a copy of the record shown would be, from the table's own plan for a new row
// (session/create.rs). Pure.
import type { NewRowPlan, NewRowSample } from "../lib/api";
import { idText, type Thing } from "../features/table/newRowWords.ts";

/** A row that looks unused: not named, or named with question marks and digits only. The official clients fill every
 *  item type with 255 rows and name the unused ones "???007". It is a look, not a proof: the user chooses the row. */
export const looksUnused = (name: string | null): boolean => /^(\?+\d*)?$/.test((name ?? "").trim());

/** How a copy can be made. `new`: as a new row with the number `id`; `over`: the list has no number left for it, and
 *  these rows of its type look unused; `none`: not at all, and why. */
export type CloneWay = { way: "new"; id: string } | { way: "over"; rows: NewRowSample[] } | { way: "none"; why: string };

/** `like`: the key of the item shown (its type is the copy's). */
export function cloneOf(thing: Thing, plan: NewRowPlan, row: number, like?: number): CloneWay {
  if (!plan.samples.some((s) => s.row === row)) return { way: "none", why: "This row cannot be copied into a new one." };
  if (plan.free > 0) return { way: "new", id: idText(thing, plan.id) };
  if (thing !== "item" || like === undefined) return { way: "none", why: `This list is full: no ${thing} can be added.` };
  const rows = plan.samples.filter((s) => s.row !== row && s.key >> 8 === like >> 8 && looksUnused(s.name));
  if (rows.length) return { way: "over", rows };
  return { way: "none", why: "Every id of this item type (1 to 255) has a row, and none of them looks unused. In the table, Copy records and Paste records put this item over a row you choose." };
}

/** A row to write over, as the game numbers it and as it is named now. */
export const overWords = (s: NewRowSample): string => `${s.key >> 8}:${s.key & 255} · ${(s.name ?? "").trim() || "(no name)"}`;

/** Where the copy goes, in words: an item stands in key order, a skill or monster is the last. */
export const cloneWhere = (thing: Thing): string =>
  thing === "item" ? "It takes the next free id of the same type, so no other item's number moves." : `A ${thing}'s number is its place in the list, so the copy is the last one and no other number moves.`;

/** What is said of a copy written over a row. */
export const OVER_WORDS = "Every id of this item type has a row already. A copy can be written over a row that looks unused (no name, or named ???): that row keeps its number, and its other values are replaced.";

/** What the server knows of the copy. */
export const SERVER_WORDS = "The copy is in the client's table only. Review changes can add its row to the server's database.";

/** The name a copy starts with. */
export const cloneName = (name: string): string => name.trim();
