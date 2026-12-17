// Which choice Enter picks in the icon and id-reference pickers, and the reference picker's words. Pure: no imports, no React.

/** Where the key landed: the search box, the icon grid, or anything else (a page button, the close button). */
export type PickTarget = "input" | "grid" | "other";

/** The index Enter picks, or null: only from the search box or the grid, only a choice that exists, and with a
 *  search typed only one of its matches (so "No match" never writes the old highlight). */
export function enterPicks(target: PickTarget, query: string, found: number[], at: number, count: number): number | null {
  if (target === "other" || at < 0 || at >= count) return null;
  if (query.trim() !== "" && !found.includes(at)) return null;
  return at;
}

/** [`enterPicks`] for the reference picker, whose hits are all matches: hits found for older text (`hitsFor` is not what
 *  the box says now) pick nothing, so Enter right after typing never writes a hit of the old text. */
export function refEnterPicks(target: PickTarget, query: string, hitsFor: string | null, at: number, count: number): number | null {
  if (hitsFor !== query) return null;
  return enterPicks(target, query, Array.from({ length: count }, (_, k) => k), at, count);
}

/** The reference picker's words for what it finds: "an item", "an NPC", "a monster". */
export function refWords(noun: string): { pick: string; placeholder: string; empty: string } {
  const a = `${/^(?:[aeiou]|NPC)/.test(noun) ? "an" : "a"} ${noun}`;
  return { pick: `Pick ${a}`, placeholder: `${a.charAt(0).toUpperCase()}${a.slice(1)} name`, empty: `Type part of ${a} name` };
}
