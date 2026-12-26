// An old client's tables page. Episode 8's two sets with their labels, the
// damaged quests named and read only, the six text languages and the table each opens, and Quick edit's tables
// per episode. The screen reaches React and Tauri, so its source is read, not run.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { rootItems } from "../../src/features/legacy/setup.ts";
import { LANGUAGES, SETS, entryFor, languageOf, matchTables, missingLanguages, quickTables, savedLanguage, setTitle, shortPath, type ClientTable, type ClientTables } from "../../src/lib/legacy/quick.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

const table = (path: string, set: ClientTable["set"], texts: [string, number][] = [], damaged: string | null = null): ClientTable => ({
  path: `Data\\${path}`,
  entry: texts.length ? 100 : 1,
  set,
  texts: texts.map(([language, entry]) => ({ language, entry, misfit: null })),
  damaged,
});

const EP8: ClientTables = {
  ep8: true,
  tables: [
    table("BinarySData\\DBItemData.SData", "game", [["USA", 11], ["BRZ", 12], ["FRC", 13], ["GER", 14], ["ITA", 15], ["SPN", 16]]),
    table("BinarySData\\DBMonsterData.SData", "game", [["USA", 21]]),
    table("BinarySData\\NpcQuest.SData", "game", [["USA", 31], ["FRANCE", 32]], "These quests' text files do not all fit them"),
    table("Npc\\NpcQuest.SData", "game", [["USA", 41], ["GERMANY", 42]]),
    table("Item\\Item.SData", "shipped"),
    table("Monster\\Monster.MON", "other"),
  ],
};

test("Episode 8 has six text languages, named either way its files name them", () => {
  assert.deepEqual(LANGUAGES.map((l) => l.code), ["USA", "GER", "FRC", "ITA", "SPN", "BRZ"]);
  assert.equal(languageOf("GERMANY")?.code, "GER");
  assert.equal(languageOf("ger")?.name, "German");
  assert.equal(languageOf("BRAZIL")?.code, "BRZ");
  assert.equal(languageOf(""), undefined);
  assert.equal(savedLanguage(null), "USA");
  assert.equal(savedLanguage("SPN"), "SPN");
  assert.equal(savedLanguage("Klingon"), "USA");
});

test("a table opens by its text file in the language chosen, else by its own entry", () => {
  const [items, monsters, , quests] = EP8.tables;
  assert.equal(entryFor(items, "GER"), 14);
  assert.equal(entryFor(quests, "GER"), 42, "NpcQuestTrans_GERMANY is German");
  assert.equal(entryFor(monsters, "GER"), 100, "no German names: the table, in English");
  assert.deepEqual(missingLanguages(monsters), ["German", "French", "Italian", "Spanish", "Portuguese (Brazil)"]);
  assert.deepEqual(missingLanguages(items), []);
  assert.deepEqual(missingLanguages(EP8.tables[4]), [], "a table with no texts misses none");
});

test("EP8's list and labels: the game's set, the older files also shipped, the lists", () => {
  assert.deepEqual(SETS, ["game", "shipped", "other", "cloak"]);
  // The cloak lists are a set of their own, so the character lists' heading is true.
  assert.equal(setTitle("other", true), "Character and model lists");
  assert.match(setTitle("cloak", false), /^Cloak lists/);
  assert.match(setTitle("game", true), /BinarySData/);
  assert.match(setTitle("game", true), /Npc/);
  assert.match(setTitle("shipped", true), /^Also shipped/);
  assert.equal(setTitle("game", false), "Tables");
  assert.equal(shortPath("Data\\BinarySData\\DBItemData.SData"), "BinarySData\\DBItemData.SData");
  for (const set of SETS) for (const ep8 of [true, false]) assert.doesNotMatch(setTitle(set, ep8), /Task \d/);
});

test("Quick edit per episode: EP8's DB files and live quests, an older client's .SData, the raw .MON of both", () => {
  const labels = (list: ClientTables) => quickTables(list).map(({ label, table }) => `${label}: ${shortPath(table.path)}`);
  assert.deepEqual(labels(EP8), ["Items: BinarySData\\DBItemData.SData", "Monsters: BinarySData\\DBMonsterData.SData", "NPCs and quests: Npc\\NpcQuest.SData", "Monster models: Monster\\Monster.MON"]);
  const more: ClientTables = { ep8: true, tables: [table("BinarySData\\KillStatus.SData", "game"), table("Npc\\GuildHouse.SData", "game")] };
  assert.deepEqual(labels(more), ["Blessing bonuses: BinarySData\\KillStatus.SData", "Guild house: Npc\\GuildHouse.SData"]);
  const older: ClientTables = { ep8: false, tables: [table("ITEM\\item.sdata", "game"), table("Monster\\Monster.MON", "other"), table("Npc\\NPC.MON", "other")] };
  assert.deepEqual(labels(older), ["Items: ITEM\\item.sdata", "Monster models: Monster\\Monster.MON", "NPC models: Npc\\NPC.MON"]);
});

test("a table is found by part of its path or its Quick edit label, in any case and with either slash", () => {
  const list: ClientTables = { ...EP8, tables: EP8.tables.map((t, i) => ({ ...t, entry: i })) };
  const paths = (q: string) => matchTables(list, q).map((t) => shortPath(t.path));
  assert.deepEqual(paths(""), EP8.tables.map((t) => shortPath(t.path)), "no query: all");
  assert.deepEqual(paths("dbitem"), ["BinarySData\\DBItemData.SData"]);
  assert.deepEqual(paths("binarysdata/dbmon"), ["BinarySData\\DBMonsterData.SData"]);
  assert.deepEqual(paths("  ITEMS "), ["BinarySData\\DBItemData.SData"], "by its label");
  assert.deepEqual(paths("no such table"), []);
});

test("the tables page lists the sets, names the damaged quests read only, and opens in the language chosen", () => {
  const page = read("src/features/legacy/ClientTables.tsx");
  assert.match(page, /invoke<ClientTables>\("legacy_client_tables", \{ id: archiveId \}\)/);
  assert.match(page, /localStorage\.setItem\(LANGUAGE_KEY, code\)/);
  assert.match(page, /useApp\.getState\(\)\.openTable\(archiveId, entryFor\(table, language\)\)/);
  assert.match(page, /\{table\.damaged && <Badge tone="err" title=\{table\.damaged\}>Damaged, read only<\/Badge>\}/);
  // What it shows names no task (its comments may).
  assert.doesNotMatch(page.replace(/^\s*\/\/.*$/gm, ""), /Task \d/);
  // The command is the client's, registered beside its setup's.
  const lib = read("src-tauri/src/lib.rs");
  assert.match(lib, /legacy::setup::legacy_setup_unlink,\s*legacy::tables::legacy_client_tables,/);
  // A Tables leaf under the client opens the page, in LegacyHome's own chunk.
  const home = read("src/features/legacy/LegacyHome.tsx");
  assert.match(home, /import ClientTables from "\.\/ClientTables";/);
  assert.match(home, /<ClientTables archiveId=\{archiveId\} \/>/);
});

// The pages of a client are listed once, in the rail (docs/REDESIGN.md, D2): the client's own line says where it is
// and holds the three menus, and the Client menu still opens Tables at any width.
test("the Client menu opens Tables; the client's line says where it is and lists no page a second time", () => {
  const tables = rootItems("client", { server: null, connections: [] }).find((i) => i.action === "tables");
  assert.deepEqual(tables, { action: "tables", label: "Tables", why: null });
  const home = read("src/features/legacy/LegacyHome.tsx");
  assert.match(home, /else if \(action === "tables"\) show\("client", "tables"\);/);
  assert.match(home, /<ol aria-label="Where you are"/);
  assert.match(home, /\? \[\{ text: PAGE_NAME\[beside \?\? "files"\] \}\]/);
  assert.match(home, /aria-haspopup="menu" aria-expanded=\{menu\?\.root === r\} title=\{`\$\{label\} menu`\} onClick=\{openMenu\(r\)\} onContextMenu=\{openMenu\(r\)\}/);
  assert.doesNotMatch(home, /function Leaf\(|leaves\[root\]/);
  // The rail is where a page is chosen: it asks this page, which shows it.
  assert.match(read("src/components/ClientList.tsx"), /else usePageAsk\.setState\(\{ asked: \{ id, to \} \}\);/);
});
