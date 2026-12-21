// "Where it is used" in Quick edit: the places of a client's tables that name the item shown (checks/used.rs), in
// words, and what can be done at each: go to its record, or take the item out of a merchant's goods, a quest's
// rewards or a cash shop product; and where an item put into one of those goes. Pure.
import type { FieldEdit, LabelTarget, Step } from "../lib/api";

/** A table that names the item (checks/links.rs `Place`). */
export interface UsedTable { title: string; tableId: number | null; archiveId: number | null; entry: number; found: number }
/** One place (checks/links.rs `BrokenLink`): the field that names the item, and the row it is in. */
export interface UsedPlace { table: number; path: Step[]; key: string | null; held: string | null; name: string | null }
/** checks/used.rs `Used`. */
export interface Used { tables: UsedTable[]; found: number; places: UsedPlace[]; unread: { title: string; why: string }[] }

export type UseKind = "merchant" | "quest" | "cash" | "link" | "set" | "other";

const text = (path: Step[]): string => path.join(" / ");
const numberAfter = (path: Step[], field: string): number | null => {
  const at = path.indexOf(field);
  const next = at < 0 ? undefined : path[at + 1];
  return typeof next === "number" ? next : null;
};

/** What a quest does with the item, by the field that names it. */
function questWords(path: Step[]): string {
  const fields = path.filter((s): s is string => typeof s === "string").map((s) => s.toLowerCase());
  if (fields.some((f) => f.includes("reward"))) return "gives it as a reward";
  if (fields.some((f) => f.startsWith("start_item"))) return "is started with it";
  if (fields.some((f) => f.includes("required") || f.includes("need") || f.includes("farm"))) return "asks for it";
  return `names it (${text(path.slice(2))})`;
}

/** A place in words: its kind, what the row does with the item, and a merchant's slot (from 0). */
export function useWords(p: Pick<UsedPlace, "path">): { kind: UseKind; what: string; slot: number | null } {
  const [list] = p.path;
  if (list === "npcs" && p.path.includes("shop_items")) {
    const slot = numberAfter(p.path, "shop_items");
    return { kind: "merchant", what: slot === null ? "sells it" : `sells it, slot ${slot + 1}`, slot };
  }
  if (list === "quests") return { kind: "quest", what: questWords(p.path), slot: null };
  if (list === "products") {
    const at = numberAfter(p.path, "items");
    return { kind: "cash", what: at === null ? "holds it" : `holds it, place ${at + 1}`, slot: null };
  }
  if (list === "item_links") return { kind: "link", what: "links quests to it", slot: null };
  if (list === "sets") return { kind: "set", what: "has it as a piece", slot: null };
  return { kind: "other", what: `names it (${text(p.path.slice(2))})`, slot: null };
}

/** The record a place is in, for Quick edit to go to: an NPC or a quest, which are found by a number. */
export function recordOf(p: UsedPlace): { target: LabelTarget; key: number } | null {
  const { kind } = useWords(p);
  const key = p.key === null ? NaN : Number(p.key);
  if (!Number.isSafeInteger(key)) return null;
  return kind === "merchant" ? { target: "npc", key } : kind === "quest" ? { target: "quest", key } : null;
}

/** The row of the place in its table, the writes that empty the place, and the place in words. The place stays, empty,
 *  as its own editor empties one: a merchant's slot is type 0 and id 0 (record/goods.ts); a quest's reward or
 *  received item is type, id and count 0; a product's item is id and count 0. No other place is written. Null: not a
 *  place the item is taken out of here (see `whyKept`). */
export function takeOut(p: UsedPlace): { list: string; row: number; edits: FieldEdit[]; where: string } | null {
  const { kind, slot } = useWords(p);
  const [list, row] = p.path;
  if (typeof list !== "string" || typeof row !== "number") return null;
  const zero = (at: Step[], fields: string[]): FieldEdit[] => fields.map((f) => ({ path: [...at, f], text: "0" }));
  if (kind === "merchant") {
    if (slot === null) return null;
    return { list, row, edits: zero(["shop_items", slot], ["type", "type_id"]), where: `${p.name || "the merchant"}'s goods (slot ${slot + 1}; the slot stays, empty)` };
  }
  // The field that names the item is in a row of a list of the record: that row is the place.
  const inner = p.path.slice(2, -1);
  const [of, at] = [inner.at(-2), inner.at(-1)];
  if (typeof at !== "number") return null;
  if (kind === "quest" && of === "reward_items") {
    const reward = numberAfter(p.path, "results");
    return { list, row, edits: zero(inner, ["type", "type_id", "count"]), where: `the rewards of ${p.name || "the quest"} (reward ${(reward ?? 0) + 1}, item ${at + 1}; the place stays, empty)` };
  }
  if (kind === "quest" && of === "start_items") return { list, row, edits: zero(inner, ["type", "type_id", "count"]), where: `the items ${p.name || "the quest"} hands out when it starts (item ${at + 1}; the place stays, empty)` };
  if (kind === "cash" && of === "items") return { list, row, edits: zero(inner, ["item_id", "count"]), where: `${p.name || "the product"} (place ${at + 1} of its items; the place stays, empty)` };
  return null;
}

/** Why a quest's place is not emptied from here, where it is not: more of the quest hangs on it than the place. */
export function whyKept(p: UsedPlace): string | null {
  if (useWords(p).kind !== "quest" || takeOut(p)) return null;
  if (p.path.includes("required_items")) return "The quest's rewards count this item by its place among the items to farm: change it in the quest";
  if (p.path.some((s) => typeof s === "string" && s.startsWith("start_item_type"))) return "This item starts the quest: change how the quest starts in the quest";
  return null;
}

/** The cash shop's number of an item: its type times 1000 plus its id (rules.rs `CashItemId`). */
export const cashId = (key: number): number => (key >> 8) * 1000 + (key & 255);

/** The most of an item a quest or a product holds: a count is one byte in the file. */
export const MOST_COUNT = 255;
/** A count as typed: a whole number from 1 to `MOST_COUNT`, else null. */
export function countOf(text: string): number | null {
  const t = text.trim();
  if (!/^\d{1,3}$/.test(t)) return null;
  const n = Number(t);
  return n >= 1 && n <= MOST_COUNT ? n : null;
}

/** A place of a list of fixed length: its step, whether it holds nothing, and whether it holds the item asked about. */
export interface Fixed { step: Step; empty: boolean; same: boolean }
/** Where an item goes among `places`: the first empty one. `has`: it is there already, at that place (from 0), and is not
 *  put twice. `full`: no place is empty; the list is not made longer, as the game reads a fixed number of them. */
export function freePlace(places: Fixed[]): { step: Step; at: number } | { has: number } | { full: number } {
  const has = places.findIndex((s) => s.same);
  if (has >= 0) return { has };
  const at = places.findIndex((s) => s.empty);
  return at >= 0 ? { step: places[at]!.step, at } : { full: places.length };
}

/** Whether `b` is the place `a` was: the same field of the same row of the same table's file. */
export const samePlace = (a: UsedPlace, at: UsedTable, b: UsedPlace, bt: UsedTable): boolean =>
  at.entry === bt.entry && a.key === b.key && a.held === b.held && a.path.length === b.path.length && a.path.every((s, i) => s === b.path[i]);

const KINDS: [UseKind, string, string][] = [
  ["merchant", "merchant's slot", "merchants' slots"],
  ["quest", "quest", "quest places"],
  ["cash", "cash shop product", "cash shop places"],
  ["set", "set", "set places"],
  ["link", "quest link", "quest links"],
  ["other", "other place", "other places"],
];

/** One line for what was found. */
export function usedLine(u: Used): string {
  if (u.found === 0) return "No table of this client names this item.";
  const counts = KINDS.map(([kind, one, many]) => {
    const n = u.places.filter((p) => useWords(p).kind === kind).length;
    return n ? `${n.toLocaleString("en-US")} ${n === 1 ? one : many}` : "";
  }).filter(Boolean);
  const more = u.found > u.places.length ? ` The first ${u.places.length.toLocaleString("en-US")} of ${u.found.toLocaleString("en-US")} are shown.` : "";
  return `Named in ${counts.join(", ")}.${more}`;
}

/** The file's own name of a table's path in the client. */
export const tableName = (title: string): string => title.split(/[\\/]/).at(-1) || title;
