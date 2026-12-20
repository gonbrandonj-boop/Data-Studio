// The assets the user placed last in the world editor, the newest first: kept in the browser's store under one key,
// for every client and map, and shared by every panel that shows them (one placed from any panel is first in the
// Recent panel at once). The same keys as the favorites (favorites.ts `favoriteKey`). Pure, but for the store at the end.

import { useSyncExternalStore } from "react";
import { MOST_LENGTH } from "./favorites.ts";

export const RECENT_KEY = "studio.world.recent";
/** The most assets remembered: the one used longest ago goes when another comes. */
export const MOST_RECENT = 60;

const fits = (key: unknown): key is string => typeof key === "string" && key.length <= MOST_LENGTH && /^[^:]+:./.test(key);

/** The assets in `text`, which may hold anything: what is a kind and a name, each once, the newest first, and no more
 *  than are kept. */
export function parseRecent(text: string | null): string[] {
  let value: unknown = null;
  try {
    value = text === null ? null : JSON.parse(text);
  } catch {
    // Not a list: none used, then.
  }
  if (!Array.isArray(value)) return [];
  const keys = new Set<string>();
  for (const v of value) if (fits(v)) keys.add(v.toLowerCase());
  return [...keys].slice(0, MOST_RECENT);
}

/** `all` with `key` used now: first, once, and the oldest let go when there are too many. A key that is none changes
 *  nothing. */
export function usedFirst(all: readonly string[], key: string): readonly string[] {
  if (!fits(key) || key !== key.toLowerCase()) return all;
  return all[0] === key ? all : [key, ...all.filter((k) => k !== key)].slice(0, MOST_RECENT);
}

/** Those of `all` that are of `kind`, as names, the newest first. */
export const recentOf = (all: readonly string[], kind: string): string[] => {
  const start = `${kind.toLowerCase()}:`;
  return all.filter((k) => k.startsWith(start)).map((k) => k.slice(start.length));
};

// Read when first asked for; the same list until one is used, as useSyncExternalStore needs.
let kept: readonly string[] | null = null;
const heard = new Set<() => void>();
const listen = (f: () => void) => (heard.add(f), () => void heard.delete(f));
function recents(): readonly string[] {
  if (kept) return kept;
  try {
    kept = parseRecent(localStorage.getItem(RECENT_KEY));
  } catch {
    kept = [];
  }
  return kept;
}
// Another window of the studio placed something: read again, so one used here does not write over it.
if (typeof window !== "undefined")
  window.addEventListener("storage", (e) => {
    if (e.key !== RECENT_KEY && e.key !== null) return;
    kept = null;
    heard.forEach((f) => f());
  });

/** `key` was placed just now: it is first in every panel. A store that cannot be written keeps it until the studio
 *  closes; nothing is said, as nothing of the user's is lost. */
export function usedNow(key: string): void {
  const next = usedFirst(recents(), key);
  if (next === kept) return;
  kept = next;
  heard.forEach((f) => f());
  try {
    localStorage.setItem(RECENT_KEY, JSON.stringify(next));
  } catch {
    // Held in memory only.
  }
}

/** The assets placed last (`favoriteKey`s), the newest first, drawn again when one is placed. */
export const useRecents = (): readonly string[] => useSyncExternalStore(listen, recents);
