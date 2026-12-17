// The words and numbers of the user's own type names and categories (ownShown.ts). Pure; not part of the start.
import { typeWords } from "../record/item.ts";
import type { Category, OwnNames } from "./ownShown.ts";

/** The item types of the game. */
export const TYPES = Array.from({ length: 255 }, (_, i) => i + 1);

type Inside = Pick<Category, "types" | "items">;

/** The keys of what a category holds, as a filter's ranges; -1 (no item) for an empty one. */
export function keysIn({ types, items }: Inside): string {
  const all = [...types.map((t) => [t * 256, t * 256 + 255] as const), ...items.map((k) => [k, k] as const)].sort((a, b) => a[0] - b[0]);
  const out: [number, number][] = [];
  for (const [lo, hi] of all) {
    const last = out.at(-1);
    if (last && lo <= last[1] + 1) last[1] = Math.max(last[1], hi);
    else out.push([lo, hi]);
  }
  return out.map(([lo, hi]) => (lo === hi ? String(lo) : `${lo}..${hi}`)).join("|") || "-1";
}

/** Every type a category has an item of. */
export const typesIn = ({ types, items }: Inside): number[] => [...new Set([...types, ...items.map((k) => k >> 8)])];

/** How many of the items are in the category, how many of them with their whole type, and which are not in it. */
export function insideOf(c: Inside, keys: number[]): { inside: number; byType: number; out: number[] } {
  const items = new Set(c.items), types = new Set(c.types);
  const alone = keys.filter((k) => !types.has(k >> 8)), out = alone.filter((k) => !items.has(k));
  return { inside: keys.length - out.length, byType: keys.length - alone.length, out };
}

/** What a kind of several types is called: their own name when all have the same, else its own with up to three of theirs. */
export function slotName(name: string, types: number[], own: OwnNames): string {
  const named = types.flatMap((t) => (own.types[t]?.name ? [[t, own.types[t].name] as const] : []));
  const first = named[0];
  if (!first) return name;
  if (named.length === types.length && named.every(([, n]) => n === first[1])) return first[1];
  return `${name} (${named.slice(0, 3).map(([t, n]) => `${t} ${n}`).join(", ")}${named.length > 3 ? ", …" : ""})`;
}

/** The id of a new category: never one used before, so a saved view of a deleted one finds no other. */
export const newCategoryId = (): string => `c${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 8)}`;

/** Where category `id` goes one step up or down: the one it is then before (null: the end), or undefined at the end. */
export function stepBefore(ids: string[], id: string, by: 1 | -1): string | null | undefined {
  const at = ids.indexOf(id);
  if (at < 0 || at + by < 0 || at + by >= ids.length) return undefined;
  return by < 0 ? ids[at - 1] : (ids[at + 2] ?? null);
}

/** Dropped on `over`: it takes that one's place. */
export const dropBefore = (ids: string[], id: string, over: string): string | null | undefined =>
  id === over ? undefined : ids.indexOf(id) < ids.indexOf(over) ? (ids[ids.indexOf(over) + 1] ?? null) : over;

const count = (n: number, what: string) => `${n} ${what}${n === 1 ? "" : "s"}`;
/** "2 types, 1 item". */
export const insideWords = ({ types, items }: Inside): string => [types.length && count(types.length, "type"), items.length && count(items.length, "item")].filter(Boolean).join(", ") || "empty";

/** The types with an own name that have `word` in that or in their built-in name, as conditions after a word. */
export const ownTypesOf = (word: string, own: OwnNames): string =>
  word.length < 2 ? "" : Object.entries(own.types).filter(([t, { name }]) => name && `${name}\n${typeWords(Number(t))}`.toLowerCase().includes(word.toLowerCase())).map(([t]) => ` || key@${Number(t) * 256}..${Number(t) * 256 + 255}`).join("");

/** The typed filter; a plain word finds the items of those types too. */
export function withOwnTypes(expression: string, own: OwnNames): string {
  const word = expression.trim();
  const types = /[~=<>@,|"]/.test(word) ? "" : ownTypesOf(word, own);
  return types ? `*~"${word}"${types}` : expression;
}
