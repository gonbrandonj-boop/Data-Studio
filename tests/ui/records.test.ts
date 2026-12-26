// The Records list (src/features/records): the design's editors in its order, each leading to something this studio
// has (a table Quick edit names, a list of that table, a command), found by a word, off with a reason, and lit for
// the table in front. The list stands in the Clients list's place, switched by the rail's Records and Ctrl+Alt+D.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { EDITORS, GROUP_TITLE, editorCurrent, editorWhy, editorsFound } from "../../src/features/records/rules.ts";
import { COMMANDS } from "../../src/features/commandRules.ts";
import { quickLabelOf, quickTables, type ClientTables } from "../../src/lib/legacy/quick.ts";
import { QUICK_LISTS } from "../../src/features/table/views.ts";
import { isRecordsKey } from "../../src/components/railRules.ts";

const read = (path: string) => readFileSync(path, "utf8");
const table = (path: string, entry: number) => ({ path, entry, set: "game" as const, texts: [], damaged: null });
const OLDER: ClientTables = { ep8: false, tables: ["Item\\Item.SData", "Character\\Skill.SData", "Cash.SData", "Item\\SetItem.SData", "Npc\\NpcQuest.SData", "Character\\KillStatus.SData", "Npc\\GuildHouse.SData"].map((p, i) => table(`Data\\${p}`, i + 1)) };
const EP8: ClientTables = { ep8: true, tables: ["BinarySData\\DBItemData.SData", "BinarySData\\DBSkillData.SData", "BinarySData\\DBItemSellData.SData", "BinarySData\\DBSetItemData.SData", "Npc\\NpcQuest.SData", "BinarySData\\KillStatus.SData", "Npc\\GuildHouse.SData"].map((p, i) => table(`Data\\${p}`, i + 1)) };

test("the list is the design's: nine editors of game data, six pages of work, in its order", () => {
  assert.deepEqual(EDITORS.filter((e) => e.group === "game").map((e) => e.label), ["Quests", "Skills", "NPC shops", "Drop grades", "Item mall", "Equipment sets", "Blessings", "Guild houses", "Languages"]);
  assert.deepEqual(EDITORS.filter((e) => e.group === "workflow").map((e) => e.label), ["Repair references", "Snapshots", "Review all", "Settings", "Notifications", "Command map"]);
  assert.deepEqual(GROUP_TITLE, { game: "Game data", workflow: "Workflow" });
  assert.equal(new Set(EDITORS.map((e) => e.id)).size, EDITORS.length);
  for (const e of EDITORS) assert.ok(e.what.length > 12, `${e.id} says what a press opens`);
  // Each has its icon in the list.
  const nav = read("src/features/records/RecordsNav.tsx");
  for (const e of EDITORS) assert.match(nav, new RegExp(`\\b${e.id}: [A-Z]`), e.id);
});

test("no line is a dead end: each leads to a table Quick edit names in both episodes' sets, or to a command", () => {
  const older = new Set(quickTables(OLDER).map((t) => t.label)), ep8 = new Set(quickTables(EP8).map((t) => t.label));
  for (const e of EDITORS) {
    assert.equal(!!e.table !== !!e.command, true, `${e.id} is a table's or a command's, not both`);
    if (e.command) assert.ok(COMMANDS.some((c) => c.id === e.command), `${e.id}: ${e.command} is a command`);
    if (e.table) {
      assert.ok(older.has(e.table.label), `${e.id}: Episodes 4 to 7 have ${e.table.label}`);
      assert.ok(ep8.has(e.table.label), `${e.id}: Episode 8 has ${e.table.label}`);
    }
    assert.equal(e.group, e.command ? "workflow" : "game", e.id);
  }
  // The lists asked for are lists a table has a view for.
  assert.deepEqual(EDITORS.flatMap((e) => (e.table?.list ? [`NPCQ:${e.table.list}`] : [])), ["NPCQ:quests", "NPCQ:npcs"]);
  for (const l of ["NPCQ:quests", "NPCQ:npcs", "ITEM:items"]) assert.ok(QUICK_LISTS.includes(l), l);
  // A tool of a table is asked of it once it is open: Drop grades of the items, Languages of their texts.
  assert.deepEqual(EDITORS.filter((e) => e.then).map((e) => [e.id, e.table!.label, e.then]), [["grades", "Items", "grades"], ["languages", "Items", "texts"]]);
});

test("a word finds an editor by its name, by what it opens and by its table", () => {
  assert.equal(editorsFound("").length, EDITORS.length);
  assert.equal(editorsFound("   ").length, EDITORS.length);
  assert.deepEqual(editorsFound("quest").map((e) => e.id), ["quests", "shops"], "the NPC list is in the quest table");
  assert.deepEqual(editorsFound("MALL").map((e) => e.id), ["mall"]);
  assert.deepEqual(editorsFound("checkpoint").map((e) => e.id), ["snapshots"]);
  assert.deepEqual(editorsFound("merchant goods").map((e) => e.id), ["shops"]);
  assert.deepEqual(editorsFound("zzz"), []);
});

test("a line that cannot run says why: no client, a table the client has not, or the command's own reason", () => {
  const quests = EDITORS.find((e) => e.id === "quests")!, review = EDITORS.find((e) => e.id === "review")!;
  assert.match(editorWhy(quests, null, null, null)!, /Quests are of a client: open one first/);
  assert.equal(editorWhy(quests, "Aurora", null, null), null, "while the client's tables are read, nothing is off for them");
  assert.equal(editorWhy(quests, "Aurora", true, null), null);
  assert.equal(editorWhy(quests, "Aurora", false, null), "Aurora has no NPCs and quests table");
  assert.equal(editorWhy(review, null, null, null), null, "a command needs no client unless it says so");
  assert.equal(editorWhy(review, "Aurora", true, "Nothing is changed"), "Nothing is changed");
});

test("the lit line is the table in front: the one pressed for it, else the table's own editor, never a tool", () => {
  assert.equal(editorCurrent(null, null), null);
  assert.equal(editorCurrent({ label: null }, "quests"), null);
  assert.equal(editorCurrent({ label: "Skills" }, null), "skills");
  assert.equal(editorCurrent({ label: "NPCs and quests" }, null), "quests");
  assert.equal(editorCurrent({ label: "NPCs and quests" }, "shops"), "shops");
  assert.equal(editorCurrent({ label: "NPCs and quests" }, "mall"), "quests", "a press for another table does not count");
  assert.equal(editorCurrent({ label: "Items" }, null), null, "Drop grades and Languages are tools of the item table, not the table");
  assert.equal(editorCurrent({ label: "Items" }, "grades"), "grades");
  assert.equal(editorCurrent({ label: "Monsters" }, null), null);
});

test("a table's title names it for the list in either episode's set", () => {
  assert.equal(quickLabelOf("Item.SData"), "Items");
  assert.equal(quickLabelOf("Data\\BinarySData\\DBItemData.SData"), "Items");
  assert.equal(quickLabelOf("data/npc/NPCQUEST.SDATA"), "NPCs and quests");
  assert.equal(quickLabelOf("KillStatus.SData"), "Blessing bonuses");
  assert.equal(quickLabelOf("Cash.SData"), "Item mall");
  assert.equal(quickLabelOf("Other.SData"), null);
  assert.equal(quickLabelOf(""), null);
});

test("Ctrl+Alt+D alone switches the list, once a press", () => {
  const key = (more = {}) => ({ ctrlKey: true, altKey: true, shiftKey: false, metaKey: false, isComposing: false, repeat: false, key: "d", code: "KeyD", ...more });
  assert.equal(isRecordsKey(key()), true);
  assert.equal(isRecordsKey(key({ altKey: false })), false, "Ctrl+D is the table's");
  assert.equal(isRecordsKey(key({ shiftKey: true })), false);
  assert.equal(isRecordsKey(key({ repeat: true })), false);
  assert.equal(isRecordsKey(key({ isComposing: true })), false);
  assert.equal(isRecordsKey(key({ key: "b", code: "KeyB" })), false);
});

test("the list is switched by one command, the rail's entry and the key; it stands in the Clients list's place", () => {
  const c = COMMANDS.find((x) => x.id === "go.records")!;
  assert.equal(c.menu, "Go");
  assert.equal(c.keys, "Ctrl+Alt+D");
  assert.equal(c.why({} as never), null);
  assert.match(read("src/features/commands.ts"), /"go\.records": \(\) => railGo\("records"\),/);
  assert.match(read("src/features/commandState.ts"), /"go\.records": \(\) => useFrame\.getState\(\)\.records,/);
  const go = read("src/components/frame/railGo.ts");
  assert.match(go, /if \(id === "records"\) return useFrame\.setState\(\(f\) => \(\{ records: !f\.records \}\)\);/);
  // Clients takes its place back.
  assert.match(go, /if \(useFrame\.getState\(\)\.records\) \{\n      useFrame\.setState\(\{ records: false \}\);/);
  const shell = read("src/components/Shell.tsx");
  assert.match(shell, /const list = clients && !records;/);
  assert.match(shell, /\{records && \(\n        <div className="studio-list studio-records flex min-h-0 flex-col">/);
  assert.match(shell, /if \(!isRecordsKey\(e\) \|\| e\.defaultPrevented \|\| e\.getModifierState\("AltGraph"\) \|\| document\.querySelector\('\[role="dialog"\], \[aria-modal\]'\)\) return;/);
  assert.match(shell, /aria-pressed=\{item\.id === "records" \? records : item\.id === "shelf" \? shelf : undefined\}/);
  // The rail's Layout is the layouts command, not a second dialog.
  assert.match(shell, /onClick=\{\(\) => void runCommand\("view\.layouts"\)\} className="rail-tool">/);
});

test("a line opens what the studio already has, and what it asks of a table is taken once", () => {
  const go = read("src/features/records/go.ts");
  assert.match(go, /openTable\(client, entryFor\(table, language\(\)\), undefined, undefined, e\.table\.list\)/);
  assert.match(go, /if \(!open\.has\(String\(tableId\)\)\) askMode\(tableId, "record"\);/);
  assert.match(go, /if \(e\.then === "grades"\) askGrades\(tableId\);/);
  assert.match(go, /goClientPage\(client, "tables"\);\n      return askTexts\(client, e\.table\.label\);/);
  assert.match(go, /return runCommand\(e\.command\);/);
  // The item list's own bar opens the Grades tool, as its button does; an old ask opens nothing later.
  assert.match(read("src/features/table/QuickBar.tsx"), /useGradesAsk\(tableId, list === "ITEM:items" \? onGrades : null\);/);
  const grades = read("src/features/table/gradesAsk.ts");
  assert.match(grades, /const fresh = Date\.now\(\) - useGradesAsked\.getState\(\)\.at < WAIT_MS;/);
  assert.match(grades, /if \(!fresh\) return;\n    if \(open\) return open\(\);/);
  // The Tables page opens the texts, as the button on the table's line does; a damaged table's are not edited.
  assert.match(read("src/features/legacy/ClientTables.tsx"), /if \(table && !table\.damaged\) setTexts\(\{ table, label: textsAsked \}\);/);
});

test("a client's page has its pages as tabs, the archive's files first; Items and Monsters are pages of it too", async () => {
  const { PAGE_TABS, CLIENT_PAGES } = await import("../../src/features/legacy/shownRoots.ts");
  assert.deepEqual(PAGE_TABS.map((p) => `${p.to}: ${p.label}`), ["null: Files & folders", "folder: Client folder", "tables: Tables", "maps: Maps", "effects: Effects"]);
  // Every page the Clients list names under a client is a tab too: none is reachable from one place only.
  for (const p of CLIENT_PAGES) assert.ok(PAGE_TABS.some((t) => t.to === p.to && t.label === p.label), p.label);
  for (const p of PAGE_TABS) assert.ok(p.title.length > 12, p.label);
  const home = read("src/features/legacy/LegacyHome.tsx");
  assert.match(home, /\{root === "client" && <ClientPageTabs archiveId=\{archiveId\} shown=\{beside\} show=\{\(to\) => show\("client", to\)\} \/>\}/, "a tab asks the page as its menus do: an open form keeps the page");
  const tabs = read("src/features/legacy/ClientPageTabs.tsx");
  assert.match(tabs, /role="tab" aria-selected=\{on\} tabIndex=\{on \? 0 : -1\}/);
  assert.match(tabs, /role="tab" data-page-records=\{id\} aria-selected=\{on\} tabIndex=\{on \? 0 : -1\}[^\n]*onClick=\{\(\) => show\(id\)\}/, "Items and Monsters are pages of the client: the page asks for them as for the others");
  assert.doesNotMatch(tabs, /railGo/, "a tab of the page does not lead out of it");
  assert.match(home, /\{root === "client" && isRecordsPage\(beside\) && \(/);
});

test("the rail's Assets is a row's model in its editor: the table's own F6, asked once, or the model already open", () => {
  const go = read("src/components/frame/railGo.ts");
  assert.match(go, /if \(front\?\.asset\?\.type === "model"\) return;\n    if \(front\?\.kind === "table" && front\.tableId !== undefined\) return askModel\(front\.tableId\);/);
  assert.match(go, /const open = s\.tabs\.findLast\(\(t\) => t\.asset\?\.type === "model"\);\n    if \(open\) return s\.activate\(open\.key\);/);
  assert.match(read("src/features/table/usePick.ts"), /useModelAsk\(info\.tableId, openModel\);/, "no second way to a model: the table's own");
  assert.match(read("src/features/table/modelAsk.ts"), /if \(fresh\) open\(\);/, "an old ask opens nothing later");
});
