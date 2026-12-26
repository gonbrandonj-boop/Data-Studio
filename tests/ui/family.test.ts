// The drawn marks of a client's folders and files (Direction D v31's archive family symbols): which family a name
// belongs to, which sign its mark carries, what its tile says under its name, and that the Files tiles draw them.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { entryWords, FAMILY_TONES, familyOfFile, familyOfName, folderSign, kindWords, sheetSign } from "../../src/features/legacy/familyRules.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("a name says its family: living records warm, what moves violet, places teal, the rest blue", () => {
  assert.equal(familyOfName("Monster"), "living");
  assert.equal(familyOfName("NpcQuest.SData"), "living");
  assert.equal(familyOfName("Effect"), "motion");
  assert.equal(familyOfName("Sound"), "motion");
  assert.equal(familyOfName("Skill.SData"), "motion");
  assert.equal(familyOfName("World"), "place");
  assert.equal(familyOfName("interface"), "place");
  assert.equal(familyOfName("Cash.SData"), "place");
  assert.equal(familyOfName("Character"), "plain");
  assert.equal(familyOfName("Item.SData"), "plain");
  assert.equal(familyOfName("Data/Monster/Texture"), "motion", "the last part of a path is the name");
});

test("a file that is not a table takes its family from its kind, never from its name", () => {
  assert.equal(familyOfFile("texture", "monster_wolf.dds"), "motion");
  assert.equal(familyOfFile("audio", "npc_hello.wav"), "motion");
  assert.equal(familyOfFile("world", "0.wld"), "place");
  assert.equal(familyOfFile("model", "quest_box.3dc"), "plain");
  assert.equal(familyOfFile("table", "Monster.SData"), "living");
});

test("each family has three tones, and no two families share one", () => {
  const all = Object.values(FAMILY_TONES);
  assert.equal(all.length, 4);
  for (const tones of all) {
    assert.equal(tones.length, 3);
    for (const t of tones) assert.match(t, /^#[0-9a-f]{6}$/);
  }
  assert.equal(new Set(all.flat()).size, 12);
});

test("a folder's sign follows its name, and a name that says nothing gets the open folder", () => {
  assert.equal(folderSign("Data"), "data");
  assert.equal(folderSign("Item"), "item");
  assert.equal(folderSign("Monster"), "monster");
  assert.equal(folderSign("interface"), "interface");
  assert.equal(folderSign("world"), "map");
  assert.equal(folderSign("Sound"), "sound");
  assert.equal(folderSign("Npc"), "npc");
  assert.equal(folderSign("Lensflare"), "folder");
  assert.equal(folderSign("Strip"), "folder");
});

test("a table the studio knows by name has its own sign; any other file has its kind's", () => {
  assert.equal(sheetSign("table", "Item.SData"), "item");
  assert.equal(sheetSign("table", "NpcQuest.SData"), "npcquest");
  assert.equal(sheetSign("table", "ItemEnchant.SData"), "enchant");
  assert.equal(sheetSign("table", "SetItem.SData"), "table");
  assert.equal(sheetSign("texture", "item.dds"), "image", "a texture named like a table is still a texture");
  assert.equal(sheetSign("other", "readme"), "file");
});

test("a tile's second line: how many things a folder holds, what kind a file is", () => {
  assert.equal(entryWords(0, 0), "Empty");
  assert.equal(entryWords(1, 0), "1 entry");
  assert.equal(entryWords(3, 2), "5 entries");
  assert.equal(entryWords(0, 5023), "5,023 entries");
  assert.equal(kindWords("texture", "dds"), "Texture · .dds");
  assert.equal(kindWords("table", ".SData"), "Table · .sdata");
  assert.equal(kindWords("other", ""), "File");
});

test("the Files tiles draw the marks, in v31's cell", () => {
  const tree = read("src/features/legacy/ClientTree.tsx");
  assert.match(tree, /const TILE_WIDTH = 128, TILE_HEIGHT = 164, GAP = 9;/);
  assert.match(tree, /<FolderMark family=\{familyOfName\(name\)\} sign=\{folderSign\(name\)\} \/>/);
  assert.match(tree, /<SheetMark family=\{familyOfFile\(item\.row\.category, name\)\} sign=\{sheetSign\(item\.row\.category, name\)\} \/>/);
  const css = read("src/styles/studio.css");
  assert.match(css, /\.files-tile-art \{[^}]*height: 104px;/);
  const mark = read("src/features/legacy/FamilyMark.tsx");
  assert.equal((mark.match(/aria-hidden="true"/g) ?? []).length, 2, "the marks say nothing the name beside them does not");
});
