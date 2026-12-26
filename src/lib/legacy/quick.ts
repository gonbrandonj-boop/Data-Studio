// An old client's tables page: Episode 8's two sets (BinarySData's tables, which the game
// reads, and the older .SData files shipped beside them), its damaged quests, the language its tables open in
// (Episode 8 has six), and Quick edit's most edited tables per episode. Pure: no React, no Tauri.

/** The set a table is in (`legacy/tables.rs` `TableSet`). */
type TableSet = "game" | "shipped" | "other" | "cloak";

/** A text file of an Episode 8 table: its language as its name ends (`USA`, `GER`, `GERMANY`); `misfit` says why it
 *  does not fit its quests. */
interface TextFile {
  language: string;
  entry: number;
  misfit: string | null;
}

/** A table of an old client, the copy the game reads. */
export interface ClientTable {
  path: string;
  entry: number;
  set: TableSet;
  texts: TextFile[];
  damaged: string | null;
}

export interface ClientTables {
  ep8: boolean;
  tables: ClientTable[];
  /** The entry of the client's message file (`sysmsg-uni.txt`), when it has one. */
  messages?: number | null;
}

interface Language {
  /** How DB*Text files name it. */
  code: string;
  name: string;
  /** How NpcQuestTrans files name it. */
  trans: string;
}

/** Episode 8's six text languages, English first. */
export const LANGUAGES: readonly Language[] = [
  { code: "USA", name: "English", trans: "USA" },
  { code: "GER", name: "German", trans: "GERMANY" },
  { code: "FRC", name: "French", trans: "FRANCE" },
  { code: "ITA", name: "Italian", trans: "ITALY" },
  { code: "SPN", name: "Spanish", trans: "SPAIN" },
  { code: "BRZ", name: "Portuguese (Brazil)", trans: "BRAZIL" },
];

/** Where the language chosen is kept between runs. */
export const LANGUAGE_KEY = "data-studio.legacy.textLanguage";

/** The language a text file's name ends with, by either name. */
export function languageOf(suffix: string): Language | undefined {
  const s = suffix.toUpperCase();
  return LANGUAGES.find((l) => l.code === s || l.trans === s);
}

/** The language kept (`stored`), else English. */
export function savedLanguage(stored: string | null): string {
  return languageOf(stored ?? "")?.code ?? "USA";
}

/** The entry that opens `table` in the language `code`: its text file in that language, else the table itself (which
 *  opens with English, else its first text file). */
export function entryFor(table: ClientTable, code: string): number {
  return table.texts.find((t) => languageOf(t.language)?.code === code)?.entry ?? table.entry;
}

/** The languages `table` has no text file in, by name; none for a table without texts. */
export function missingLanguages(table: ClientTable): string[] {
  if (!table.texts.length) return [];
  const has = new Set(table.texts.map((t) => languageOf(t.language)?.code));
  return LANGUAGES.filter((l) => !has.has(l.code)).map((l) => l.name);
}

/** A set's heading on the page. */
export function setTitle(set: TableSet, ep8: boolean): string {
  if (set === "shipped") return "Also shipped: the older .SData files, still editable";
  if (set === "other") return "Character and model lists";
  if (set === "cloak") return "Cloak lists: profiles, cloth textures, emblems";
  return ep8 ? "The game's tables: BinarySData, with the quests and the guild house in Npc" : "Tables";
}

/** The order of the sets on the page. */
export const SETS: readonly TableSet[] = ["game", "shipped", "other", "cloak"];

/** Quick edit's most edited tables: an older client's ten `.SData` files, Episode 8's seven `DB*` files, its
 *  live quests (README:178), blessing table and guild house, and the raw model lists of both. */
const OLDER: [string, string][] = [
  ["Items", "Item\\Item.SData"],
  ["Monsters", "Monster\\Monster.SData"],
  ["Skills", "Character\\Skill.SData"],
  ["NPC skills", "Monster\\NpcSkill.SData"],
  ["Item mall", "Cash.SData"],
  ["Item sets", "Item\\SetItem.SData"],
  ["Costumes", "Item\\DualLayerClothes.SData"],
  ["NPCs and quests", "Npc\\NpcQuest.SData"],
  ["Blessing bonuses", "Character\\KillStatus.SData"],
  ["Guild house", "Npc\\GuildHouse.SData"],
];
const EP8: [string, string][] = [
  ["Items", "BinarySData\\DBItemData.SData"],
  ["Monsters", "BinarySData\\DBMonsterData.SData"],
  ["Skills", "BinarySData\\DBSkillData.SData"],
  ["NPC skills", "BinarySData\\DBNpcSkillData.SData"],
  ["Item mall", "BinarySData\\DBItemSellData.SData"],
  ["Item sets", "BinarySData\\DBSetItemData.SData"],
  ["Costumes", "BinarySData\\DBDualLayerClothesData.SData"],
  ["NPCs and quests", "Npc\\NpcQuest.SData"],
  ["Blessing bonuses", "BinarySData\\KillStatus.SData"],
  ["Guild house", "Npc\\GuildHouse.SData"],
];
const MODELS: [string, string][] = [
  ["Monster models", "Monster\\Monster.MON"],
  ["NPC models", "Npc\\NPC.MON"],
];

/** Quick edit's tables found in the client `list`, each with its label, in that order. */
export function quickTables(list: ClientTables): { label: string; table: ClientTable }[] {
  const byPath = new Map(list.tables.map((t) => [t.path.toLowerCase(), t]));
  return [...(list.ep8 ? EP8 : OLDER), ...MODELS].flatMap(([label, path]) => {
    const table = byPath.get(`data\\${path}`.toLowerCase());
    return table ? [{ label, table }] : [];
  });
}

/** Quick edit's name for a table by its file's name, as a table's title holds it, in either episode's set; null for
 *  any other table. */
export function quickLabelOf(title: string): string | null {
  const file = title.split(/[\\/]/).at(-1)?.trim().toLowerCase();
  return [...OLDER, ...EP8].find(([, path]) => path.split(/[\\/]/).at(-1)!.toLowerCase() === file)?.[0] ?? null;
}

/** Quick edit's label of each of its tables in `list`, by entry. */
export const quickLabels = (list: ClientTables): Map<number, string> => new Map(quickTables(list).map(({ table, label }) => [table.entry, label]));

/** The tables of `list` whose path below `Data\` or Quick edit label holds `query`, in any case and with `/` or `\`;
 *  all of them for an empty query. */
export function matchTables(list: ClientTables, query: string, labels = quickLabels(list)): ClientTable[] {
  const needle = query.trim().toLowerCase().replaceAll("/", "\\");
  return needle ? list.tables.filter((t) => [shortPath(t.path), labels.get(t.entry)].some((s) => s?.toLowerCase().includes(needle))) : list.tables;
}

/** A table's path below `Data\`. */
export function shortPath(path: string): string {
  return path.replace(/^data\\/i, "");
}
