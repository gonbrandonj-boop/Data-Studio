// "My fields" (Direction D v31's personal field set in Properties): the fields of a row's form a person uses most,
// chosen and put in order once, shown alone on a press. Every other field stays where it was: this is a way of
// reading the form, and it writes nothing to any table. Kept by the kind of row (an item, a monster), as the names
// of its form's fields: a row whose form lacks one of them leaves it out, and keeps it for the rows that have it.
// Pure: no React.

import type { Item, ShownGroup } from "./recordForm.ts";

/** What stands for a field among the chosen: its name, or its set's (the six classes are one). */
export const keyOf = (item: Item): string => (item.kind === "flags" ? `set:${item.set}` : `field:${item.field.set ?? ""}:${item.field.label}`);
const nameOf = (item: Item): string => (item.kind === "flags" ? item.set : item.field.label);

/** The set a row starts with where none was chosen: the reference's own six, by the names this form has for them. */
export const FIRST = ["Required level", "Min attack", "Max attack", "Lapis slots", "Purchasing price", "Selling price"];
/** No more than this are kept: a list past it is not one a person made here. */
export const MOST = 200;

export interface Choice { key: string; label: string; group: string }
/** Every field of the row's form that can be chosen, in the form's order, under its group's name. */
export const choices = (groups: readonly ShownGroup[]): Choice[] => groups.flatMap((g) => g.items.map((i) => ({ key: keyOf(i), label: nameOf(i), group: g.name })));

/** The kept list read from its text: null when there is none, or it is not a list of this kind. */
export function parseKept(text: string | null): string[] | null {
  if (text === null) return null;
  try {
    const list: unknown = JSON.parse(text);
    if (!Array.isArray(list) || list.length > MOST || !list.every((k): k is string => typeof k === "string" && /^(set|field):/.test(k) && k.length <= 200)) return null;
    return [...new Set(list)];
  } catch {
    return null;
  }
}

/** The chosen fields: the kept list, or the first set where nothing was kept. By its names, whatever the row shown
 *  has of them: a list first kept from a row that lacks some (an armor has no attack) keeps them for the rows that do. */
export const chosenOf = (kept: readonly string[] | null): string[] => (kept ? [...kept] : FIRST.map((label) => `field::${label}`));

/** The chosen fields this row's form has, in their chosen order, as one group; how many of the chosen it lacks. */
export function mine(chosen: readonly string[], groups: readonly ShownGroup[]): { group: ShownGroup; missing: number } {
  const by = new Map(groups.flatMap((g) => g.items.map((i) => [keyOf(i), i] as const)));
  const items = chosen.flatMap((k) => (by.has(k) ? [by.get(k)!] : []));
  const count = items.reduce((n, i) => n + (i.kind === "flags" ? i.fields.length : 1), 0);
  return { group: { name: "My fields", folded: false, items, count }, missing: chosen.length - items.length };
}

/** With `key` in or out: a new one goes last. */
export const toggled = (chosen: readonly string[], key: string): string[] => (chosen.includes(key) ? chosen.filter((k) => k !== key) : [...chosen, key]);
/** `key` moved `by` places among those `shown` (the ones this row has): the others keep their places. */
export function moved(chosen: readonly string[], key: string, by: number, shown: readonly string[]): string[] {
  const here = shown.filter((k) => chosen.includes(k));
  const order = chosen.filter((k) => here.includes(k));
  const at = order.indexOf(key), to = at + by;
  if (at < 0 || to < 0 || to >= order.length) return [...chosen];
  order.splice(to, 0, ...order.splice(at, 1));
  let n = 0;
  return chosen.map((k) => (here.includes(k) ? order[n++]! : k));
}

/** Where the list of a kind of row is kept. */
export const keptAt = (typeName: string): string => `studio.myFields.${typeName}`;
