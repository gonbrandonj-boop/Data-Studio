// "Clone" in Quick edit: the places that hold the original and can hold the copy too (a merchant's goods, a quest's
// rewards and the items it hands out, a cash shop product), and where in each the copy goes. A place is a row of a
// list of slots; the copy takes an empty slot of the same list, or a new one where the list may grow (a merchant's
// goods), with the count the original has there. Nothing else of the place is written. Pure.
import type { FieldEdit, Step } from "../lib/api";
import { cashId, useWords, type Used, type UsedPlace, type UsedTable } from "./usedRules.ts";

export type FollowKind = "merchant" | "reward" | "start" | "cash";

/** A place of the original the copy can follow: `list` is its list of slots from the table's root, `slot` the
 *  original's place in it (from 0), `at` its place in `Used.places`. */
export interface Follow { at: number; place: UsedPlace; table: UsedTable; kind: FollowKind; list: Step[]; slot: number; words: string }

/** One slot as its table shows it: the step to it, and its values by column. */
export interface Slot { step: Step; values: Record<string, string> }

/** The original client keeps 100 goods a merchant (record/goods.ts `MOST_SLOTS`). */
export const MOST_GOODS = 100;

const number = (slot: Slot, column: string): number => Number(slot.values[column] ?? 0);

/** The list of slots each kind of place is in, by its field's name. */
const LISTS: [FollowKind, string][] = [["merchant", "shop_items"], ["reward", "reward_items"], ["start", "start_items"], ["cash", "items"]];

/** What kind of followable place `p` is and where its list of slots ends in its path, or null: a set, a quest's
 *  requirement or a quest link is not followed. */
function kindOf(p: UsedPlace): { kind: FollowKind; end: number } | null {
  const { kind } = useWords(p);
  const found = LISTS.flatMap(([of, field]) => {
    const at = p.path.lastIndexOf(field);
    return at >= 0 ? [{ kind: of, end: at + 1 }] : [];
  })[0];
  if (!found) return null;
  const fits = kind === "merchant" ? found.kind === "merchant" : kind === "quest" ? found.kind === "reward" || found.kind === "start" : kind === "cash" && found.kind === "cash";
  return fits ? found : null;
}

/** A place in words, as "Where it is used" names one. */
function wordsOf(p: UsedPlace, kind: FollowKind, slot: number): string {
  const who = p.name?.trim() || (kind === "merchant" ? "a merchant" : kind === "cash" ? "a product" : "a quest");
  if (kind === "merchant") return `${who}'s goods (slot ${slot + 1})`;
  if (kind === "cash") return `${who} (item ${slot + 1})`;
  // Quests share names: its number tells one from another, and a quest has several rewards.
  const quest = p.key ? `quest ${p.key}, ` : "";
  const at = p.path.indexOf("results");
  const reward = typeof p.path[at + 1] === "number" && at >= 0 ? `reward ${(p.path[at + 1] as number) + 1}, ` : "";
  return kind === "reward" ? `a reward of ${who} (${quest}${reward}item ${slot + 1})` : `what ${who} hands out when it starts (${quest}item ${slot + 1})`;
}

/** The places of the original a copy can follow, in the order they were found. */
export function follows(used: Used): Follow[] {
  return used.places.flatMap((place, at): Follow[] => {
    const of = kindOf(place);
    const table = used.tables[place.table];
    // The step after the list is the slot the original is in.
    const slot = of ? place.path[of.end] : undefined;
    if (!of || !table || typeof slot !== "number") return [];
    return [{ at, place, table, kind: of.kind, list: place.path.slice(0, of.end), slot, words: wordsOf(place, of.kind, slot) }];
  });
}

/** How many of the listed places name the original without being followed (a set, a quest that asks for it…). */
export const notFollowed = (used: Used): number => used.places.length - follows(used).length;

/** How many places were found beyond those listed: the list is cut at a limit (checks/used.rs). */
export const notListed = (used: Used): number => Math.max(0, used.found - used.places.length);

/** Whether the slot holds the item `key` (`type << 8 | id`). */
export const holds = (kind: FollowKind, slot: Slot, key: number): boolean =>
  kind === "cash" ? number(slot, "item_id") === cashId(key) : number(slot, "type") === key >> 8 && number(slot, "type_id") === (key & 255);

/** Whether the slot holds nothing, as its own editor empties one (usedRules.ts `takeOut`). */
export const isEmpty = (kind: FollowKind, slot: Slot): boolean => (kind === "cash" ? number(slot, "item_id") === 0 : number(slot, "type") === 0 && number(slot, "type_id") === 0);

/** The values that put the item `key` into a slot: with the count the original has in `like`, where a slot has one. */
export function slotEdits(kind: FollowKind, key: number, like: Slot): FieldEdit[] {
  const count = (): FieldEdit => ({ path: ["count"], text: String(Math.max(1, number(like, "count"))) });
  if (kind === "cash") return [{ path: ["item_id"], text: String(cashId(key)) }, count()];
  const item: FieldEdit[] = [{ path: ["type"], text: String(key >> 8) }, { path: ["type_id"], text: String(key & 255) }];
  return kind === "merchant" ? item : [...item, count()];
}

/** One part of the copy (session/rows_edit.rs `RowsEdit`): values set in a slot, or a new slot at the end of a list. */
export type Part = { kind: "set"; row: Step[]; edits: FieldEdit[] } | { kind: "add"; list: Step[]; duplicate: null; edits: FieldEdit[] };

/** The slots of one list taken by copies planned before this one: their places, and how many new slots were added. */
export interface Taken { slots: Set<number>; added: number }
export const noneTaken = (): Taken => ({ slots: new Set(), added: 0 });

/** Where the copy `copy` goes in the slots of a place of the original `original`: an empty slot, else a new one in a
 *  merchant's goods while there is room; `text` says which. `shown`: every slot of the list (`count` of them). A place
 *  that no longer holds the original, or has no room, is said and gets no part. `taken` is filled in. */
export function partFor(f: Follow, shown: Slot[], count: number, taken: Taken, original: number, copy: number): { part: Part; text: string } | { why: string } {
  const like = shown[f.slot];
  if (!like || !holds(f.kind, like, original)) return { why: "This place no longer holds the original: the places are read again when you open this once more." };
  if (shown.some((s) => holds(f.kind, s, copy))) return { why: "This list holds an item with the copy's number already." };
  // The original can be in a list twice; the copy goes into it once, as "Put it into" puts an item (QuickUsed.tsx).
  if (taken.slots.size + taken.added > 0) return { why: "The copy goes into this list already, by the place ticked above it: once is enough." };
  const free = shown.findIndex((s, i) => isEmpty(f.kind, s) && !taken.slots.has(i));
  if (free >= 0) {
    taken.slots.add(free);
    // Written as the place's own editor writes a slot (QuickUsed.tsx): values of the record, named from it.
    const inside = [...f.list.slice(2), shown[free]!.step];
    const edits = slotEdits(f.kind, copy, like).map((e) => ({ ...e, path: [...inside, ...e.path] }));
    return { part: { kind: "set", row: f.list.slice(0, 2), edits }, text: `into the empty ${f.kind === "merchant" ? "slot" : "place"} ${free + 1}` };
  }
  const all = shown.length === count;
  if (f.kind === "merchant" && all && count + taken.added < MOST_GOODS) {
    taken.added += 1;
    return { part: { kind: "add", list: f.list, duplicate: null, edits: slotEdits(f.kind, copy, like) }, text: `into a new slot ${count + taken.added}` };
  }
  if (f.kind === "merchant") return { why: all ? `The merchant has ${count} goods already: the game keeps ${MOST_GOODS}.` : "Not every slot of this merchant could be read." };
  return { why: `All ${count} places of this list are taken: the game reads a fixed number of them.` };
}

/** What is said of the places a copy is not put into from here; null: there are none. */
export function othersLine(used: Used): string | null {
  const n = notFollowed(used);
  const cut = notListed(used);
  const others = n <= 0 ? "" : `${n.toLocaleString("en-US")} other ${n === 1 ? "place names" : "places name"} the original (a set, a quest that asks for it, a quest link): the copy is not put into ${n === 1 ? "it" : "those"} here.`;
  const more = cut <= 0 ? "" : `${cut.toLocaleString("en-US")} more ${cut === 1 ? "place was" : "places were"} found than are listed here: what ${cut === 1 ? "it is" : "they are"} is not shown, and the copy is not put into ${cut === 1 ? "it" : "them"}.`;
  return [others, more].filter(Boolean).join(" ") || null;
}
