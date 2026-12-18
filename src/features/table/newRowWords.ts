// "Create new Item / Skill / Monster" (NewThing.tsx): the words of its choices. Pure; loaded with the form.

import type { NewRowSample, NextNumber, TakenNumber } from "../../lib/api";
import { itemCategory, typeWords } from "../record/item.ts";
import { NO_OWN, type OwnNames } from "./ownShown.ts";
import { KINDS } from "./quick.ts";

export type Thing = "item" | "skill" | "monster";

/** The kind of item a type is: its weapon kind (categories 1 to 15), else its slot's name (item.ts). */
export const typeName = typeWords;

/** A kind a new item is chosen by: the item grid's Kind tabs (quick.ts), and the item types that count as it. */
export type ItemKind = { id: string; name: string; types: number[] };

/** Kinds Episode 4's and 5's 81-byte items do not have (episode_item.rs): pets, wings, costumes, and the newer Episode 8 sigils and weapon skins. */
const NEWER = ["pets", "wings", "costumes", "sigils", "skins"];
const TYPES = Array.from({ length: 255 }, (_, i) => i + 1);
const typesOf = (categories: number[]) => TYPES.filter((t) => categories.includes(itemCategory(t)));

/** The kinds a new item may be in this client: `newer`, Episode 6 or later. "Other": the types of no kind, so every type
 *  1 to 255 stays reachable. Then the user's categories. */
export function itemKinds(newer: boolean, own = NO_OWN): ItemKind[] {
  const kinds = KINDS.map(([id, name, slots]): ItemKind => ({ id, name, types: typesOf(slots.flatMap(([, of]) => of)) }));
  // An older client's hidden kinds stay hidden, not "Other".
  const known = new Set(kinds.flatMap((k) => k.types));
  const other = { id: "other", name: "Other types", types: TYPES.filter((t) => !known.has(t)) };
  return [...kinds.filter((k) => newer || !NEWER.includes(k.id)), other, ...ownKinds(own)];
}

/** The user's categories that have whole types. */
const ownKinds = (own: OwnNames): ItemKind[] => own.categories.filter((c) => c.types.length).map(({ id, name, types }) => ({ id: `own-${id}`, name, types }));

/** How many items of the list are of the kind (`counts`: the plan's items by type). */
export const kindCount = (kind: ItemKind, counts: { kind: number; count: number }[]): number =>
  counts.reduce((n, c) => n + (kind.types.includes(c.kind) ? c.count : 0), 0);

/** The types of the kind to choose from, with how many items each has. */
export const typeChoices = (kind: ItemKind, counts: { kind: number; count: number }[], own = NO_OWN): { type: number; text: string }[] =>
  kind.types.map((type) => {
    const count = counts.find((k) => k.kind === type)?.count ?? 0;
    return { type, text: `${type} · ${typeName(type, own)} (${count ? `${count} items` : "none yet"})` };
  });

/** An item type has the ids 1 to 255. */
const IDS = 255;
/** The next type of the kind after `type` (from the start again past the last) with an id free; none: every one is full. */
export const freeType = (kind: ItemKind, counts: { kind: number; count: number }[], type: number): number | null => {
  const at = kind.types.indexOf(type) + 1;
  const free = (t: number) => (counts.find((c) => c.kind === t)?.count ?? 0) < IDS;
  return [...kind.types.slice(at), ...kind.types.slice(0, at)].find(free) ?? null;
};

/** Where a form that starts at `type` starts: there, or when it is full at the next type of its kind with room. */
export const startType = (kind: ItemKind, counts: { kind: number; count: number }[], type: number): number =>
  (counts.find((c) => c.kind === type)?.count ?? 0) < IDS ? type : (freeType(kind, counts, type) ?? type);

/** What is wrong with the number typed for a new row, or null: out of the range, or another row's. */
export const numberWhy = (typed: string, least: number, most: number, taken: TakenNumber[]): string | null => {
  const n = Number(typed);
  if (typed.trim() === "" || !Number.isInteger(n) || n < least || n > most) return `A number from ${least} to ${most}`;
  const by = taken.find((t) => Number(t.key) === n);
  return by ? `${n} is taken by ${by.name || `row ${by.row}`}` : null;
};
/** The same for a product's code; two that differ only in their case are one. */
export const codeWhy = (typed: string, most: number, taken: TakenNumber[]): string | null => {
  const code = typed.trim();
  if (code === "" || code.length > most) return `A code of 1 to ${most} letters`;
  const by = taken.find((t) => String(t.key).toLowerCase() === code.toLowerCase());
  return by ? `${code} is taken by ${by.name || `row ${by.row}`}` : null;
};

/** An item type's ids that are taken, of the rows its form may copy. */
export const takenIds = (type: number, samples: NewRowSample[]): TakenNumber[] => samples.filter((s) => s.key >> 8 === type).map((s) => ({ ...s, key: s.key & 255 }));

const FIELDS: Record<string, string> = { id: "ID", type_id: "Type ID", row: "Row" };
/** What the number's column is called. */
export const numberLabel = (field: string): string => FIELDS[field] ?? field[0]!.toUpperCase() + field.slice(1);
/** What is said under it: whose numbers it is one of, and why it cannot be chosen. `near`: the selected row. */
export const numberHint = (next: NextNumber, near: number | null): string =>
  [
    next.within && `In ${next.within}${next.place ? "" : next.follows === null ? ", the next one with room" : `, as ${next.follows === near ? "the selected row" : `row ${next.follows}`}`}`,
    next.place && "It is the place in the list, so it cannot be chosen",
    next.why,
  ].filter(Boolean).join(". ");

/** An item's key. */
export const itemKey = (type: number, id: number): number => (type << 8) | id;

/** A new row's number as the game knows it: an item's type and id, a skill's or monster's id. */
export const idText = (thing: Thing, id: number): string => (thing === "item" ? `${id >> 8}:${id & 255} (key ${id})` : String(id));

const number = (thing: Thing, key: number) => (thing === "item" ? `${key >> 8}:${key & 255}` : String(key));
export const sampleText = (thing: Thing, s: NewRowSample): string => `${s.name ?? "(no name)"} · ${number(thing, s.key)}`;

/** The rows to copy whose name or number has `query` in it. */
export const samplesFor = (thing: Thing, samples: NewRowSample[], query: string): NewRowSample[] => {
  const q = query.trim().toLowerCase();
  return q ? samples.filter((s) => (s.name ?? "").toLowerCase().includes(q) || number(thing, s.key).includes(q)) : samples;
};

/** The row that will be copied: the one chosen while the search shows it, else the first shown; "nothing" (-1) stays
 *  when it may be chosen (an item or monster may start empty, a skill not). */
export const copyShown = (copy: number, shown: NewRowSample[], noneAllowed: boolean): number =>
  (copy === -1 && noneAllowed) || shown.some((s) => s.row === copy) ? copy : (shown[0]?.row ?? -1);
