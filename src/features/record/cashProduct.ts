// An item mall product in its record editor (Storefront.tsx): what is to be said of its items, its name, its code and its
// goods id. The file is `Cash.SData` (sdata/cash.rs): a name the client cuts at 50 bytes, a code the client sends to the
// server (at most 21 bytes can match; the first product with a code is the one found, tables/rules.rs), a goods id, a
// tab, an icon, a price and 24 items with a count each. The file has no discount and no duration: a product's time is its
// items' own. Pure.

import { cutWords, hasItem, isCut, keyOf, type Slot } from "./goods.ts";

/** `CashProductNameCapacity` (sdata/cash.rs). */
export const NAME_BYTES = 50;
/** What of a code can match (tables/rules.rs, the CASH rules). */
export const CODE_BYTES = 21;

/** What is to be said under an item of the product, or nothing. */
export function bundleNote(s: Slot, at: number, slots: Slot[]): string | undefined {
  const count = Number(s.along?.[0] ?? 0);
  if (!hasItem(s)) return count !== 0 ? `A count of ${count} without an item` : undefined;
  if (count === 0) return "A count of 0";
  const first = slots.findIndex((o) => hasItem(o) && keyOf(o) === keyOf(s));
  if (first < at) return `The same item as place ${first + 1}`;
  return isCut(s) ? cutWords(s) : undefined;
}

/** How many different items the product gives, and how many in all. */
export function bundleTotal(slots: Slot[]): { items: number; pieces: number } {
  const held = slots.filter(hasItem);
  return { items: new Set(held.map(keyOf)).size, pieces: held.reduce((n, s) => n + Number(s.along?.[0] ?? 0), 0) };
}

/** Letters outside ASCII take more than a byte in some code pages: a name is surely cut only past this many letters. */
export const nameNote = (name: string): string | undefined =>
  name.length > NAME_BYTES ? `The client shows the first ${NAME_BYTES} bytes of a name: this one has ${name.length} letters` : undefined;

/** Another product of the table: its place, name and code. */
export type Other = { row: number; name: string; code: string };

/** What is to be said of a product's code, beside the products `others` (this one left out). */
export function codeNotes(code: string, others: Other[], more = false): string[] {
  if (code === "") return ["No code: the client can never ask for this product"];
  const notes: string[] = [];
  if (code.length > CODE_BYTES) notes.push(`At most ${CODE_BYTES} bytes of a code can match: this one has ${code.length} letters`);
  const named = (o: Other) => `row ${o.row}${o.name ? ` (${o.name})` : ""}`;
  const same = others.filter((o) => o.code === code);
  if (same.length > 0) notes.push(`The same code as ${same.map(named).join(", ")}${more ? " and more" : ""}: only the first of them in the file is found`);
  else if (more) notes.push("More products than were read have a code like this one: look at them in the table");
  const folded = others.filter((o) => o.code !== code && o.code.toLowerCase() === code.toLowerCase());
  if (folded.length > 0) {
    notes.push(`Differs only in capitals from ${folded.map((o) => `"${o.code}" of ${named(o)}`).join(", ")}: a server whose database does not tell capitals apart takes them for one product`);
  }
  return notes;
}

/** The lowest goods id from 1 that no product has. */
export function freeGoodsId(used: Iterable<number>): number {
  const taken = new Set(used);
  let id = 1;
  while (taken.has(id)) id++;
  return id;
}

/** What is to be said of a goods id that `same` other products have too, in a table of `count` products. Episode 8 lists
 *  only the ids 1 to the number of products, each once (forms.ts); for another client nothing is known of the number. */
export function goodsIdNotes(id: number, same: Other[], count: number, episode8: boolean): string[] {
  const notes: string[] = [];
  if (same.length > 0 && (episode8 || id !== 0)) {
    const rows = same.slice(0, 5).map((o) => `row ${o.row}`).join(", ");
    notes.push(`${same.length === 1 ? "Another product has" : `${same.length} other products have`} goods id ${id} (${rows}${same.length > 5 ? ", …" : ""})`);
  }
  if (episode8 && (id < 1 || id > count)) notes.push(`Episode 8 lists only the goods ids 1 to ${count}, the number of products`);
  return notes;
}
