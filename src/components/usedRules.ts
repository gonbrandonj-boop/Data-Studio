// "Where it is used" in Quick edit: the places of a client's tables that name the item shown (checks/used.rs), in
// words, and what can be done at each: go to its record, or take the item out of a merchant's goods. Pure.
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

/** The row of the place in its table, and the writes that empty the merchant's slot: type 0 and id 0, the slot kept, as
 *  the merchant's own editor empties one (record/goods.ts). Null: not a merchant's slot. */
export function takeOut(p: UsedPlace): { list: string; row: number; edits: FieldEdit[] } | null {
  const { kind, slot } = useWords(p);
  const [list, row] = p.path;
  if (kind !== "merchant" || slot === null || typeof list !== "string" || typeof row !== "number") return null;
  return { list, row, edits: [{ path: ["shop_items", slot, "type"], text: "0" }, { path: ["shop_items", slot, "type_id"], text: "0" }] };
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
