// "Create new …": what the add button calls a new row of a list (views.ts `viewKey`), and an NPC's kinds. A new NPC's
// kind is its group in NpcQuest, given as a key of that group (`group << 16`, session/npcs.rs). Pure; in the startup chunk,
// so the kinds' names stay in forms.ts (NewNpc.tsx loads them).

import type { Step } from "../../lib/api";
import { viewKey } from "./views.ts";

const THINGS: Record<string, string> = {
  "ITEM:items": "Item",
  "SKIL:skills": "Skill",
  "SKIL:npc_skills": "NPC skill",
  "MONS:monsters": "Monster",
  "MONX:monsters": "Monster",
  "NPCQ:npcs": "NPC",
  "NPCQ:quests": "Quest",
  "CASH:products": "Product",
};

/** The button's words: "Create new Item", or "New row" for a list of no known thing. */
export const createWords = (schemaId: string, path: Step[]): string => {
  const thing = THINGS[viewKey(schemaId, path)];
  return thing ? `Create new ${thing}` : "New row";
};

/** Whether a new row of this list asks for its NPC kind first. */
export const asksKind = (schemaId: string, path: Step[]): boolean => viewKey(schemaId, path) === "NPCQ:npcs";

/** The key that gives a new NPC role `role` (1 Merchant, 2 Gate keeper, … 13): its group. */
export const kindKey = (role: number): number => role * 65536;

const FORMS: Record<string, "item" | "skill" | "monster"> = { "ITEM:items": "item", "SKIL:skills": "skill", "SKIL:npc_skills": "skill", "MONS:monsters": "monster", "MONX:monsters": "monster" };
/** The lists "Create new" opens a form for (NewThing.tsx, session/create.rs). */
export const formOf = (schemaId: string, path: Step[]): "item" | "skill" | "monster" | null => FORMS[viewKey(schemaId, path)] ?? null;
