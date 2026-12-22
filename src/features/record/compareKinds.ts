// What Compare lays beside each other, by the kind of row its table holds (CompareItems.tsx): how a row is found again
// after an edit, how the same one is found in another open client, and the words for it. Pure: no React, no Tauri.

import type { Identity, Step } from "../../lib/api";
import { MOST_COMPARED } from "../table/menu.ts";

/** `by`: what a column holds on to. An item's key stays its own through every edit; any other row is held by its place
 *  in its list. `levels`: the row is a skill, whose values are those of one of its levels. */
export interface Kind { type: string; one: string; many: string; by: "key" | "index"; levels: boolean }

const NOUNS: Record<string, readonly [one: string, many: string]> = {
  Item: ["item", "items"], Monster: ["monster", "monsters"], MonsterEx: ["monster", "monsters"], SkillGroup: ["skill", "skills"], Skill: ["skill level", "skill levels"],
  Npc: ["NPC", "NPCs"], Quest: ["quest", "quests"], CashProduct: ["product", "products"], SetItem: ["set", "sets"],
};

export function kindOf(typeName: string): Kind {
  const [one, many] = NOUNS[typeName] ?? ["row", "rows"];
  return { type: typeName, one, many, by: typeName === "Item" ? "key" : "index", levels: typeName === "SkillGroup" };
}
export const ITEMS = kindOf("Item");

/** "an item", "a monster", "an NPC". */
export const a = (noun: string): string => `${/^[aeiou]|^NPC/i.test(noun) ? "an" : "a"} ${noun}`;
export const titleOf = (k: Kind): string => `Compare ${k.many}`;
/** What is said when one more column is asked for. */
export const mostSaid = (k: Kind): string => `${MOST_COMPARED} ${k.many} at most: the one the others are compared with, and ${MOST_COMPARED - 1} others`;

/** A skill's levels, from its row. */
export const LEVELS: Step[] = ["levels"];

/** The place of a row is what the game finds it by (a monster's ID is its row): a row added or removed elsewhere never
 *  puts another row there. */
export const placeIsIdentity = (identity: Pick<Identity, "by"> | null | undefined): boolean => identity?.by === "position" || identity?.by === "idIsPosition";

/** Whether the row at a place may be another one than the column was added for: rows were added or removed since
 *  (`shape` is the list's count of such changes), in a list whose places are not what its rows are found by. */
export const mayBeAnother = (k: Kind, identity: Pick<Identity, "by"> | null | undefined, added: number | undefined, now: number): boolean =>
  k.by === "index" && !placeIsIdentity(identity) && added !== undefined && added !== now;

/** How the same row is found in another client's table of the same file: by its key, or by its place when both tables
 *  find their rows by it. Else why it is not looked for. */
export function elsewhere(k: Kind, own: Pick<Identity, "by"> | null | undefined, theirs: Pick<Identity, "by"> | null | undefined): "key" | "place" | { why: string } {
  if (k.by === "key") return "key";
  if (placeIsIdentity(own) && placeIsIdentity(theirs)) return "place";
  return { why: `${k.many} here are not numbered by their place, so the same one cannot be told in another client` };
}

const spelled = (name: string): string => name.replaceAll("/", "\\").toLowerCase().replace(/^data\\/, "");
/** Another client's file of the same name and folder as `name`, among the entries a search for its name found. Else why
 *  none is taken: a file of that name somewhere else is another table. */
export function sameEntry(rows: readonly { name: string; index: number }[], name: string): { entry: number } | { why: string } {
  const all = rows.filter((r) => spelled(r.name) === spelled(name));
  if (all.length === 1) return { entry: all[0]!.index };
  return { why: all.length ? `it has ${all.length} files named ${name}` : `it has no ${name}` };
}

/** A file's name without its folders: what a search of a client's files is asked for. */
export const fileName = (name: string): string => name.split(/[\\/]/).pop() ?? name;
