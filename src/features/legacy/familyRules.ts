// Which family a client's folder or file belongs to, and so which colours and which sign its drawn mark carries
// (FamilyMark.tsx). The rule is Direction D v31's: a name says the family, and four families cover a client: records
// that live in the world (monsters, NPCs, quests) are warm, what moves or sounds (effects, sound, skills, textures) is
// violet, places and the game's own windows (maps, world, interface, cash) are teal, everything else is blue.

import type { FormatCategory } from "../../lib/api";
import { formatCount } from "../../lib/format.ts";

export type Family = "living" | "motion" | "place" | "plain";

/** A family's three tones: light, middle, deep. They are a drawing's own colours, the same in both themes. */
export const FAMILY_TONES: Record<Family, [string, string, string]> = {
  living: ["#ffe2b6", "#f2ad61", "#995529"],
  motion: ["#e2d8ff", "#ac9bff", "#634dc9"],
  place: ["#c6fff3", "#67dcca", "#147685"],
  plain: ["#def4ff", "#73baff", "#225bb5"],
};

/** A name without its folder and without what follows its first dot. */
const stem = (name: string) => (name.split(/[\\/]/).pop() ?? "").split(".")[0]!.toLowerCase();

/** The family a folder's or a table's name says. */
export function familyOfName(name: string): Family {
  const k = stem(name);
  if (/monster|quest|npc/.test(k)) return "living";
  if (/^effect|sound|audio|animation|skill|texture/.test(k)) return "motion";
  if (/cash|world|map|environment|interface/.test(k)) return "place";
  return "plain";
}

/** The family of a file that is not a table: what kind of file it is says it, since its name is anyone's. */
export function familyOfFile(category: FormatCategory, name: string): Family {
  if (category === "table") return familyOfName(name);
  if (category === "texture" || category === "audio" || category === "effect" || category === "animation") return "motion";
  if (category === "world" || category === "config") return "place";
  return "plain";
}

export type FolderSign =
  | "data" | "client" | "item" | "monster" | "character" | "interface" | "map" | "model" | "image" | "texture"
  | "sound" | "effect" | "ambient" | "skill" | "weapon" | "quest" | "guild" | "npc" | "table" | "motion" | "folder";

const FOLDER_SIGNS: [RegExp, FolderSign][] = [
  [/^data$/i, "data"], [/^client/i, "client"], [/^item/i, "item"], [/^monster/i, "monster"], [/^character/i, "character"],
  [/^interface/i, "interface"], [/^map|world/i, "map"], [/3d|model/i, "model"], [/icon|image/i, "image"],
  [/texture/i, "texture"], [/sound|audio/i, "sound"], [/effect/i, "effect"], [/ambient/i, "ambient"], [/skill/i, "skill"],
  [/weapon/i, "weapon"], [/quest/i, "quest"], [/guild/i, "guild"], [/npc/i, "npc"], [/text|data/i, "table"],
  [/motion|anim/i, "motion"],
];

/** The sign on a folder's face, by its name; a name that says nothing gets the open folder. */
export function folderSign(name: string): FolderSign {
  return FOLDER_SIGNS.find(([re]) => re.test(name))?.[1] ?? "folder";
}

export type SheetSign =
  | "item" | "monster" | "cash" | "character" | "skill" | "npcquest" | "npc" | "quest" | "enchant" | "table"
  | "text" | "model" | "motion" | "effect" | "map" | "image" | "sound" | "config" | "archive" | "file";

const TABLE_SIGNS: Record<string, SheetSign> = {
  item: "item", monster: "monster", cash: "cash", character: "character", skill: "skill", npcskill: "skill",
  npcquest: "npcquest", npc: "npc", quest: "quest", itemenchant: "enchant",
};
const KIND_SIGNS: Record<FormatCategory, SheetSign> = {
  archive: "archive", table: "table", text: "text", model: "model", animation: "motion", effect: "effect", world: "map",
  texture: "image", audio: "sound", config: "config", other: "file",
};

/** The sign on a file's sheet: a table the studio knows by name gets its own, any other file its kind's. */
export function sheetSign(category: FormatCategory, name: string): SheetSign {
  return (category === "table" && TABLE_SIGNS[stem(name)]) || KIND_SIGNS[category] || "file";
}

const KIND_WORDS: Record<FormatCategory, string> = {
  archive: "Archive", table: "Table", text: "Text", model: "Model", animation: "Animation", effect: "Effect",
  world: "World", texture: "Texture", audio: "Sound", config: "Settings", other: "File",
};

/** The second line under a file's name on its tile: what kind of file it is, and its ending when it has one. */
export function kindWords(category: FormatCategory, extension: string): string {
  const ext = extension.replace(/^\./, "").toLowerCase();
  return ext ? `${KIND_WORDS[category] ?? "File"} · .${ext}` : (KIND_WORDS[category] ?? "File");
}

/** The second line under a folder's name on its tile: how many things stand in it, itself only. */
export function entryWords(folders: number, files: number): string {
  const n = folders + files;
  return n === 0 ? "Empty" : n === 1 ? "1 entry" : `${formatCount(n)} entries`;
}
