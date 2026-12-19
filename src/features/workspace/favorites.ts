// The assets the user starred in the world editor's library: kept in the browser's store under one key, for every
// client and map, and shared by every panel that shows them (a star set in one shows in the others at once). Pure, but
// for the store at the end.

import { useSyncExternalStore } from "react";

export const FAVORITES_KEY = "studio.world.favorites";
/** The most stars kept, and how long one may be: the store may hold anything. */
export const MOST_FAVORITES = 500;
export const MOST_LENGTH = 300;

/** What a starred asset is known by: its kind and its name as the library gives them (library.ts `Kind.id`,
 *  `Item.name`), in lower case, as the client reads names. */
export const favoriteKey = (kind: string, name: string): string => `${kind}:${name}`.toLowerCase();

const fits = (key: unknown): key is string => typeof key === "string" && key.length <= MOST_LENGTH && /^[^:]+:./.test(key);

/** The stars in `text`, which may hold anything: what is a kind and a name, each once, and no more than are kept. */
export function parseFavorites(text: string | null): string[] {
  let value: unknown = null;
  try {
    value = text === null ? null : JSON.parse(text);
  } catch {
    // Not a list: no stars, then.
  }
  if (!Array.isArray(value)) return [];
  const keys = new Set<string>();
  for (const v of value) if (fits(v)) keys.add(v.toLowerCase());
  return [...keys].slice(0, MOST_FAVORITES);
}

/** `all` with `key` starred, or without it when it was; null when it cannot be kept (no key, or no room for one more):
 *  nothing changes then. */
export function toggleFavorite(all: readonly string[], key: string): string[] | null {
  if (all.includes(key)) return all.filter((k) => k !== key);
  return fits(key) && key === key.toLowerCase() && all.length < MOST_FAVORITES ? [...all, key] : null;
}

/** How many of `all` are of `kind`. */
export const starredIn = (all: readonly string[], kind: string): number => all.filter((k) => k.startsWith(`${kind.toLowerCase()}:`)).length;

// Read when first asked for; the same list until a star changes, as useSyncExternalStore needs.
let kept: readonly string[] | null = null;
const heard = new Set<() => void>();
const listen = (f: () => void) => (heard.add(f), () => void heard.delete(f));
function favorites(): readonly string[] {
  if (kept) return kept;
  try {
    kept = parseFavorites(localStorage.getItem(FAVORITES_KEY));
  } catch {
    kept = [];
  }
  return kept;
}
// Another window of the studio starred something: read again, so a star set here does not write over it.
if (typeof window !== "undefined")
  window.addEventListener("storage", (e) => {
    if (e.key !== FAVORITES_KEY && e.key !== null) return;
    kept = null;
    heard.forEach((f) => f());
  });

/** Stars `key`, or takes its star away, in every panel. What to tell the user, or null when it is done and kept. */
export function starToggled(key: string): string | null {
  const next = toggleFavorite(favorites(), key);
  if (!next) return `No more than ${MOST_FAVORITES} favorites are kept: take the star off one first.`;
  kept = next;
  heard.forEach((f) => f());
  try {
    localStorage.setItem(FAVORITES_KEY, JSON.stringify(next));
    return null;
  } catch {
    return "The favorite holds until the studio closes only: the browser's store cannot be written.";
  }
}

/** The starred assets' keys (`favoriteKey`), drawn again when one changes. */
export const useFavorites = (): readonly string[] => useSyncExternalStore(listen, favorites);
