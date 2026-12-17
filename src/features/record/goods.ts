// A merchant's goods in its record editor (MerchantGoods.tsx): the items it sells, slot by slot, and the items of an item
// table to add, by the item grid's own kinds and classes (quick.ts). A purchase sends the slot's number:
// an item goes only into an empty slot, an emptied slot is 0, 0, and no other
// slot is ever written. What a gesture does is `goodsEvent`; the component keeps its words and selection and puts its
// writes in the draft. Pure.

import type { GridView, SortKey, Step, TableInfo } from "../../lib/api";
import { fieldMatches, otherFields, type Field, type Get, type Write } from "./form.ts";
import { formOf } from "./forms.ts";
import { FACTIONS, itemKind } from "./item.ts";
import { choose, chosen, isOwnKind, notLapis, quickFilters, refreshed, strays, type Quick } from "../table/quick.ts";
import { NO_OWN } from "../table/ownShown.ts";
import { ownTypesOf } from "../table/ownWords.ts";
import { combineFilter, quote, type Chip } from "../table/filters.ts";

/** A slot as the draft has it: its step in the list, the item's type and its id in that type, and whether text is still
 *  being typed in one of its boxes (it is then taken: nothing is put over it). */
export type Slot = { step: Step; type: number; id: number; typed: boolean };
export type Item = { type: number; id: number };
export const hasItem = (s: Item): boolean => s.type !== 0 || s.id !== 0;
export const isEmpty = (s: Slot): boolean => !s.typed && !hasItem(s);
/** An item's key, `(type << 8) | id`. */
export const keyOf = (item: Item): number => item.type * 256 + item.id;

/** The slots of the list at `path`, rows `steps`, as the editor's draft (`get`) and its typed text (`typed`) hold them. */
export const slotsOf = (path: Step[], steps: Step[], get: Get, typed: (path: Step[]) => boolean): Slot[] =>
  steps.map((step) => {
    const at = (field: string): Step[] => [...path, step, field];
    return { step, type: Number(get(at("type")) ?? 0), id: Number(get(at("type_id")) ?? 0), typed: typed(at("type")) || typed(at("type_id")) };
  });

const put = (path: Step[], s: Slot, item: Item): Write[] => [
  { path: [...path, s.step, "type"], text: String(item.type) },
  { path: [...path, s.step, "type_id"], text: String(item.id) },
];
const taken = (s: Slot, at: number): string =>
  s.typed ? `Slot ${at + 1} has text typed in it: finish it first, or pick an empty slot` : `Slot ${at + 1} holds an item: empty it first, or pick an empty slot`;

/** "<<", a double click or a drop: `item` goes into slot `target`, or with none into the first empty one. A slot that holds
 *  an item or typed text is refused. `hidden`: slots past those shown, which are not looked at. */
export function putItem(path: Step[], slots: Slot[], target: number | null, item: Item, hidden = 0): { slot: number; writes: Write[] } | { why: string } {
  const at = target ?? slots.findIndex(isEmpty);
  const s = slots[at];
  if (!s) {
    if (target !== null) return { why: `There is no slot ${target + 1}` };
    const more = hidden > 0 ? `; ${hidden} more slots are only in the table` : "";
    return { why: `Every slot holds an item: empty one${hidden > 0 ? "" : `, or remove one: the original client keeps ${MOST_SLOTS} goods`}${more}` };
  }
  return isEmpty(s) ? { slot: at, writes: put(path, s, item) } : { why: taken(s, at) };
}

/** Removing a sold item: its slot becomes 0, 0. */
export const emptySlot = (path: Step[], slots: Slot[], at: number): Write[] => (slots[at] ? put(path, slots[at], { type: 0, id: 0 }) : []);

/** Moving a sold item to slot `to`, which must be empty: the slot it leaves becomes 0, 0. */
export function moveItem(path: Step[], slots: Slot[], from: number, to: number): Write[] | { why: string } {
  const a = slots[from], b = slots[to];
  if (!a || !hasItem(a)) return { why: `Slot ${from + 1} holds no item` };
  if (a.typed) return { why: `Slot ${from + 1} has text that is not a number yet: finish it first` };
  if (!b) return { why: `There is no slot ${to + 1}` };
  if (!isEmpty(b)) return { why: taken(b, to) };
  return [...put(path, b, a), ...emptySlot(path, slots, from)];
}

/** A merchant's goods as shown: the list's path, its slots, and how many more it has than are shown. */
export type Goods = { path: Step[]; slots: Slot[]; hidden: number };
/** `held`: the item a drag picked up in slot `from`. "<<" and a double click add into the selected slot (`at`: the selection), a drop into the row dropped on. */
export type GoodsEvent = { kind: "add"; item: Item; at: number | null } | { kind: "move"; from: number; to: number; held?: Item } | { kind: "empty"; at: number };
/** What a gesture does: the writes for the draft, the slot selected after it, and why nothing was written. */
export type Done = { writes: Write[]; selected: number | null; words: string | null };

/** One gesture of the goods. After an add the selection goes, so the next add goes to the next empty slot. */
export function goodsEvent(g: Goods, selected: number | null, e: GoodsEvent): Done {
  const refused = (words: string): Done => ({ writes: [], selected, words });
  switch (e.kind) {
    case "add": {
      const p = putItem(g.path, g.slots, e.at, e.item, g.hidden);
      return "why" in p ? refused(p.why) : { writes: p.writes, selected: null, words: null };
    }
    case "move": {
      if (e.from === e.to) return { writes: [], selected, words: null };
      const now = g.slots[e.from];
      if (e.held && (!now || keyOf(now) !== keyOf(e.held))) return refused(`Slot ${e.from + 1} changed while it was dragged: nothing was moved`);
      const m = moveItem(g.path, g.slots, e.from, e.to);
      return Array.isArray(m) ? { writes: m, selected: e.to, words: null } : refused(m.why);
    }
    case "empty":
      return { writes: emptySlot(g.path, g.slots, e.at), selected, words: null };
  }
}

/** What is dragged: an available item, or the item of a slot. */
export type Dragged = { item: Item } | { slot: number; held: Item };
/** A drop over `place` (the `data-slot` under the mouse): a slot's place, "" beside the slots, undefined outside the goods. */
export function dropEvent(from: Dragged, place: string | undefined): GoodsEvent | null {
  if (place === undefined) return null;
  if ("item" in from) return { kind: "add", item: from.item, at: place === "" ? null : Number(place) };
  return place === "" ? null : { kind: "move", from: from.slot, to: Number(place), held: from.held };
}

const PAGE_ROWS = 10;
/** The row of `count` an arrow key, Page Up or Down, Home or End goes to from row `at`; null for another key. */
export function stepTo(count: number, at: number | null, key: string): number | null {
  const now = at ?? -1;
  const to = { ArrowDown: now + 1, ArrowUp: now - 1, PageDown: now + PAGE_ROWS, PageUp: now - PAGE_ROWS, Home: 0, End: count - 1 }[key];
  return to === undefined || count === 0 ? null : Math.max(0, Math.min(to, count - 1));
}

/** The original client keeps 100 goods a merchant: more overwrite what follows them. */
export const MOST_SLOTS = 100;
/** Whether an add goes into a new slot: none is chosen, none is empty, every slot is shown and there is room. */
export const growsSlot = (g: Goods, e: GoodsEvent): boolean =>
  e.kind === "add" && e.at === null && g.hidden === 0 && !g.slots.some(isEmpty) && g.slots.length < MOST_SLOTS;
/** A new slot's values, from the slot (a row of `shop_items`). */
export const newSlot = (item: Item): Write[] => [
  { path: ["type"], text: String(item.type) },
  { path: ["type_id"], text: String(item.id) },
];
/** A merchant: NpcQuest's group 1 (goods are read for it only), by its key `group << 16 | place`. */
export const isMerchant = (key: string | undefined): boolean => Math.floor(Number(key ?? 0) / 65536) === 1;

/** Whether the record's search finds the goods: by the list's own field, or a field of its rows, as FormFields' lists. */
export function goodsShown(f: Field, view: GridView | undefined, query: string): boolean {
  if (!query || fieldMatches(f, query)) return true;
  if (!view) return false;
  const groups = formOf(view.typeName, () => undefined);
  return [...groups.flatMap((g) => g.fields), ...otherFields(groups, view.columns)].some((x) => fieldMatches(x, query));
}

/** Where a merchant's items are listed and named from: the client's own `Item\Item.SData`, or, for an NpcQuest.SData of a
 *  data folder, that folder's; or why there is none (no other is taken). */
type ItemSource = { file: string } | { archive: number } | { why: string };

/** `info`: the NPC table's `TableInfo.file` and archive. */
export function itemSource(info: Pick<TableInfo, "file" | "archiveId">): ItemSource {
  if (info.file === null) return { archive: info.archiveId };
  const parts = info.file.split(/([\\/])/);
  // [..., folder, separator, file]: the file is in a folder named Npc, beside the data folder's Item folder.
  if (parts.length >= 5 && parts.at(-3)!.toLowerCase() === "npc") return { file: [...parts.slice(0, -3), "Item", parts.at(-2)!, "Item.SData"].join("") };
  return { why: "No items are listed: this NpcQuest.SData is in no Npc folder of a data folder, so its own Item\\Item.SData is not known, and no other item table is used. Type the numbers." };
}

/** What the Available items say their items are. */
export const sourceWords = (s: ItemSource): string =>
  "file" in s ? `Items of ${s.file}` : "archive" in s ? "Items of the Item\\Item.SData of the same client" : s.why;

/** A choice of the Type list: a kind of the item grid's quick filter, or one of its slots, with that filter's chips. */
export type Kind = { id: string; group: string; name: string; chips: Chip[] };
/** The item grid's quick filters, with class and faction for every kind (quick.ts). */
const LIST = "ITEM:goods";

/** "All" of the Type list: every item, of no group. */
const ALL_KINDS: Kind = { id: "all", group: "", name: "All", chips: [] };

/** The Type list: All, then every kind of the item grid's Kind tabs; a kind with several slots (weapons, armor) whole, then by each slot; the user's own
 *  categories (`own`) in a group of their own. */
export function goodsKinds(own = NO_OWN): Kind[] {
  const kind = quickFilters(LIST, [], own).find((q) => q.id === "kind")!;
  return [ALL_KINDS, ...kind.choices.flatMap((k): Kind[] => {
    const chips = choose(LIST, [], kind, k.id, own);
    if (isOwnKind(k.id)) return [{ id: k.id, group: "Your categories", name: k.name, chips }];
    const slot = quickFilters(LIST, chips, own).find((q) => q.id === "slot");
    const whole = { id: k.id, group: k.name, name: slot ? `All ${k.name.toLowerCase()}` : k.name, chips };
    return slot ? [whole, ...slot.choices.map((s) => ({ id: `${k.id}:${s.id}`, group: k.name, name: s.name, chips: choose(LIST, chips, slot, s.id, own) }))] : [whole];
  })];
}

/** The colors of an item's name, in the order of item.ts `NAME_COLORS`. `stroke` is the color alone; `record18` has it in
 *  its low byte, beside another one. */
export const COLORS = ["White", "Light blue", "Blue", "Green", "Yellow", "Orange", "Lavender", "Magenta", "Purple", "Pink"];

/** What an item list is filtered by: the quick filters' chips, the name's color (a place in [`COLORS`]), the levels and
 *  the text as typed. */
export type Find = { chips: Chip[]; color: number | null; from: string; to: string; words: string };
export const NO_FIND: Find = { chips: [], color: null, from: "", to: "", words: "" };
export const isSet = (f: Find): boolean => f.chips.length > 0 || f.color !== null || [f.from, f.to, f.words].some((t) => t.trim() !== "");

/** A search kept from another item table as this one's: its types are this table's, and a kind this table lacks is off. */
export function searchIn(f: Find, own = NO_OWN): Find {
  const chips = refreshed(LIST, f.chips, own);
  const gone = strays(LIST, chips, own);
  return { ...f, chips: gone.length ? chips.filter((c) => !gone.includes(c)) : chips };
}
/** A lapis or lapisia: its level, faction and class columns say what it fits. */
export const isLapis = (type: number): boolean => ["Lapis", "Lapisia"].includes(itemKind(type));
/** Whether the table has every column a filter asks about. */
export const asksOnly = (q: Quick, has: (key: string) => boolean): boolean => q.choices.every((c) => has(c.key.split("[")[0]!));

/** The id of the Type list's choice a search is on. */
export const kindOf = (f: Find): string => [chosen(f.chips, "kind") ?? ALL_KINDS.id, chosen(f.chips, "slot")].filter(Boolean).join(":");
/** The search on another type: what else is set stays, but for what the type does not have (a lapis has no class). */
export function withKind(f: Find, kind: Kind, own = NO_OWN): Find {
  const chips = [...kind.chips, ...f.chips.filter((c) => !/^(kind|slot):/.test(c.quick ?? ""))];
  const gone = strays(LIST, chips, own);
  return { ...f, chips: chips.filter((c) => !gone.includes(c)) };
}
/** The other filters the item grid offers for the type: class and faction, or what a lapis fits, and the names. */
export const menusOf = (f: Find, own = NO_OWN): Quick[] => quickFilters(LIST, f.chips, own).filter((q) => q.id !== "kind" && q.id !== "slot");
export const withChoice = (f: Find, q: Quick, choice: string | null, own = NO_OWN): Find => ({ ...f, chips: choose(LIST, f.chips, q, choice, own) });
/** A lapis has no level of its own. */
export const hasLevels = (f: Find): boolean => chosen(f.chips, "kind") !== "lapis";

/** A part of the name shown: an item's two names say the same, and a table may have one of them. */
const named = (text: string) => `name_text~${quote(text)} || name~${quote(text)}`;
/** Typed text as a filter: "type 1" and "1 11" (type and id) find by number, a number alone by type, by id, by both in one
 *  ("1011") and by name, the rest by name, also the user's name of a type. */
export function wordsFilter(words: string, own = NO_OWN): string {
  const text = words.trim();
  const type = /^type\s*(\d+)$/i.exec(text);
  if (type) return `type=${type[1]}`;
  const both = /^(?:type\s*)?(\d+)(?:\s*[,:/]\s*|\s+(?:id\s*)?)(\d+)$/i.exec(text);
  if (both) return `type=${both[1]}, type_id=${both[2]}`;
  if (!text) return "";
  const n = /^\d{1,6}$/.test(text) ? Number(text) : null;
  if (n === null) return named(text) + ownTypesOf(text, own);
  return [named(text), ...(n <= 255 ? [`type=${n}`, `type_id=${n}`] : []), ...(n >= 1000 ? [`item_id=${n}`] : [])].join(" || ");
}

/** The search as one filter of the table. */
export function goodsFilter(f: Find, own = NO_OWN): string {
  const level = (op: string, text: string) => (hasLevels(f) && /^\d+$/.test(text.trim()) ? [`required_level${op}${text.trim()}`] : []);
  const levels = [...level(">=", f.from), ...level("<=", f.to)];
  const chips: Chip[] = f.color === null ? f.chips : [...f.chips, { key: "stroke", op: "eq", value: String(f.color) }];
  const who = levels.length > 0 || chosen(f.chips, "class") !== null || chosen(f.chips, "faction") !== null;
  return [combineFilter(wordsFilter(f.words, own), chips, null), ...levels, ...(who && (chosen(f.chips, "kind") === null || isOwnKind(chosen(f.chips, "kind"))) ? [`key@${notLapis()}`] : [])].filter(Boolean).join(", ");
}

/** The item table a list or a comparison shows. */
export type ItemsOf = Pick<TableInfo, "tableId" | "archiveId" | "entry" | "file">;
/** Whose filters a list keeps: its own, for one item table of one client, also when that is opened again. */
export const listKey = (id: string, t: ItemsOf): string => JSON.stringify([id, t.archiveId, t.entry, t.file]);

/** The headers' sorts as the table's: the name as it is shown, the factions by their names, and the lapis after the rest
 *  where the column says what they fit. Ties go by type and id. */
export function sortOf(sort: SortKey[]): SortKey[] {
  const first = (key: string): SortKey => ({ key, descending: false });
  const keys = sort.flatMap((s): SortKey[] => {
    if (s.key === "name") return [{ ...s, key: "name_text" }, s];
    if (s.key !== "family" && s.key !== "required_level") return [s];
    const names = s.key === "family" ? [...FACTIONS].sort(([, a], [, b]) => (a < b ? -1 : 1)) : [];
    return [first(`key@${notLapis()}`), ...(s.descending ? names.reverse() : names).map(([n]) => first(`family=${n}`)), s];
  });
  return [...keys, first("key")];
}

/** The row chosen in a list: its place, and the key of its item (null: its page is still read). */
export type Choice = { at: number; key: number | null };
/** The choice once the row at its place is `there` (undefined: not read yet): another item there is not the one chosen. */
export const settled = (c: Choice | null, there: number | undefined): Choice | null =>
  !c || there === undefined || c.key === there ? c : c.key === null ? { ...c, key: there } : null;
