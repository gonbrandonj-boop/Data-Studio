// The Records list of Direction D v31 (its `records21`): the editors of a client's records under one heading, and
// the studio's own pages of work under another. Each line leads to what this studio already has: a client's table in
// its record view, a tool of that table, or one of the studio's commands. Nothing is edited from the list itself, so
// there is one editor of a table and one place where it is saved. Pure: no React, no store.

export type EditorGroup = "game" | "workflow";

export interface Editor {
  id: string;
  label: string;
  group: EditorGroup;
  /** Said under the pointer, and found by: what a press opens. */
  what: string;
  /** A client's table by the name Quick edit lists it under (lib/legacy/quick.ts), and the list of it to show. */
  table?: { label: string; list?: string };
  /** What is asked once the table is found: its Grades tool, or its texts on the client's Tables page. */
  then?: "grades" | "texts";
  /** One of the studio's commands (features/commandRules.ts). */
  command?: string;
}

/** In the design's order. */
export const EDITORS: readonly Editor[] = [
  { id: "quests", label: "Quests", group: "game", what: "The quests of the client: who gives one, what it asks for and what it pays", table: { label: "NPCs and quests", list: "quests" } },
  { id: "skills", label: "Skills", group: "game", what: "The players' skills, each with its levels side by side", table: { label: "Skills" } },
  { id: "shops", label: "NPC shops", group: "game", what: "The NPCs: a merchant's goods are in its record (Type 1 sells)", table: { label: "NPCs and quests", list: "npcs" } },
  { id: "grades", label: "Drop grades", group: "game", what: "The items of each drop grade, in the item table's Grades tool", table: { label: "Items" }, then: "grades" },
  { id: "mall", label: "Item mall", group: "game", what: "The item mall's products and what each holds", table: { label: "Item mall" } },
  { id: "sets", label: "Equipment sets", group: "game", what: "The equipment sets: their pieces and what wearing them gives", table: { label: "Item sets" } },
  { id: "blessings", label: "Blessings", group: "game", what: "The blessing bonuses a faction earns by kills", table: { label: "Blessing bonuses" } },
  { id: "guild", label: "Guild houses", group: "game", what: "The guild house: its NPCs and what they cost", table: { label: "Guild house" } },
  { id: "languages", label: "Languages", group: "game", what: "The texts of Items, every name and description, to translate or correct; another table's texts open from its line in Tables", table: { label: "Items" }, then: "texts" },
  { id: "repair", label: "Repair references", group: "workflow", what: "Rows that name a record or a file the client does not have, and what would mend them", command: "client.repair" },
  { id: "snapshots", label: "Snapshots", group: "workflow", what: "Checkpoints: the open tables kept under a name, and put back", command: "review.checkpoints" },
  { id: "review", label: "Review all", group: "workflow", what: "Every unsaved change and every change list, in one place", command: "review.all" },
  { id: "settings", label: "Settings", group: "workflow", what: "The studio's settings", command: "go.settings" },
  { id: "notifications", label: "Notifications", group: "workflow", what: "What the studio said: its messages, newest first", command: "view.messages" },
  { id: "commands", label: "Command map", group: "workflow", what: "Every key of the studio; Ctrl+K finds any command by its name", command: "help.keys" },
];

export const GROUP_TITLE: Record<EditorGroup, string> = { game: "Game data", workflow: "Workflow" };

/** The editors a typed word finds, in their order: by name, by what they open, by their table's name. */
export function editorsFound(typed: string, all: readonly Editor[] = EDITORS): Editor[] {
  const words = typed.trim().toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return [...all];
  return all.filter((e) => {
    const text = `${e.label} ${e.what} ${e.table?.label ?? ""}`.toLowerCase();
    return words.every((w) => text.includes(w));
  });
}

/** Why a line is off, in words; null when a press does something. `client`: the name of the client the list speaks
 *  of, null with none open. `has`: whether that client has the table (null while its tables are being read).
 *  `commandWhy`: the command's own reason, as its menu line says it. */
export function editorWhy(e: Editor, client: string | null, has: boolean | null, commandWhy: string | null): string | null {
  if (e.command) return commandWhy;
  if (client === null) return `${e.label} are of a client: open one first (Home, or File in the menu)`;
  if (has === false) return `${client} has no ${e.table!.label} table`;
  return null;
}

/** A table in front, as the list tells one editor from another. */
export interface FrontTable {
  /** The name Quick edit lists it under, when it is one of those. */
  label: string | null;
}

/** The line lit for the table in front: the one pressed last when it leads to that table; else the first editor that
 *  is that table's own (a tool of a table, such as Drop grades, is not the table). Null when no line speaks of it. */
export function editorCurrent(front: FrontTable | null, pressed: string | null, all: readonly Editor[] = EDITORS): string | null {
  if (!front?.label) return null;
  const of = all.filter((e) => e.table?.label === front.label);
  return (of.find((e) => e.id === pressed) ?? of.find((e) => !e.then))?.id ?? null;
}
