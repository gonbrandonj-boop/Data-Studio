// The strip's two ways of reading an item's game stats against others (Direction D v31's "Pin stats" and "Show
// saved"): which lines of two tooltips differ, how that is said, and the words and key of the pin. Pure: no React.
import type { Tooltip } from "./tooltip.ts";

/** The stats held to read others against: the tooltip as it was when pinned, and whose it was. */
export interface Pinned { tableId: number; list: string; index: number; name: string; tip: Tooltip }

/** Which parts of a tooltip are not in the other one. */
export interface TipMarks { name: boolean; lines: boolean[]; description: boolean; slots: boolean }

/** A line without its numbers: "attack-power 23 - 26" and "attack-power 99 - 102" are one kind of line. */
export const lineKind = (text: string): string => text.replace(/[0-9][0-9,]*/g, "#").replace(/\s+/g, " ").trim();

function unmatched(own: Tooltip, other: Tooltip): boolean[] {
  const left = new Map<string, number>();
  for (const l of other.lines) left.set(l.text, (left.get(l.text) ?? 0) + 1);
  return own.lines.map((l) => {
    const n = left.get(l.text) ?? 0;
    if (n > 0) left.set(l.text, n - 1);
    return n === 0;
  });
}

/**
 * What differs between two tooltips. A line differs when the other has no line of the same words; `count` is how
 * many kinds of line differ, with the description and the slots each one more. `names`: the name counts too (the
 * same row then and now); two different items always differ by name, and that is no finding.
 */
export function tipDiff(a: Tooltip, b: Tooltip, names: boolean): { a: TipMarks; b: TipMarks; count: number } {
  const la = unmatched(a, b), lb = unmatched(b, a);
  const kinds = new Set([...a.lines.filter((_, i) => la[i]), ...b.lines.filter((_, i) => lb[i])].map((l) => lineKind(l.text)));
  const name = names && (a.name !== b.name || a.color !== b.color);
  const description = a.description !== b.description, slots = a.slots !== b.slots;
  const marks = (lines: boolean[]): TipMarks => ({ name, lines, description, slots });
  return { a: marks(la), b: marks(lb), count: kinds.size + Number(name) + Number(description) + Number(slots) };
}

export const diffSaid = (count: number): string => (count === 0 ? "No line differs" : count === 1 ? "1 line differs" : `${count} lines differ`);

/** Whether the pin is of this row: its list, its place there and its name. */
export const pinnedHere = (pin: Pinned | null | undefined, list: string, index: number, name: string): boolean => !!pin && pin.list === list && pin.index === index && pin.name === name;

/** The pin button's word: v31's "Pin stats", "Unpin" on the pinned row, "Repin" on another. */
export const pinWord = (pin: Pinned | null | undefined, here: boolean): string => (here ? "Unpin" : pin ? "Repin" : "Pin stats");

interface Key { key: string; code: string; altKey: boolean; ctrlKey: boolean; shiftKey: boolean; metaKey: boolean; isComposing: boolean; repeat: boolean }
/** Alt+R, by the key's place too (a layout whose R is another letter). */
export const isPinKey = (e: Key): boolean => e.altKey && !e.ctrlKey && !e.shiftKey && !e.metaKey && !e.isComposing && !e.repeat && (e.key.toLowerCase() === "r" || e.code === "KeyR");

/** Where a key is typing or choosing: a shortcut stays out of it. */
export const typesInto = (tag: string, editable: boolean): boolean => editable || ["INPUT", "TEXTAREA", "SELECT"].includes(tag.toUpperCase());
