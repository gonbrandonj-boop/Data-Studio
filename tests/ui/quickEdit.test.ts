import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";
import { isFile } from "../../src/lib/quickEdit.ts";
test("a file is matched by its whole file name and folder", () => {
  assert.ok(isFile("tables\\item.sdata", "tables\\item.sdata"));
  assert.ok(isFile("data/Monster/Monster.MON", "monster\\monster.mon"));
  assert.ok(!isFile("tables\\setitem.sdata", "item.sdata"));
  assert.ok(!isFile("Monster\\Wolf\\monster.MON", "monster\\monster.mon"));
});
const read = (p: string) => readFileSync(new URL(`../../${p}`, import.meta.url), "utf8");

test("Quick edit is in the sidebar: a table search first, then the pins, then the most edited tables", () => {
  assert.match(read("src/components/Shell.tsx"), /^ {6}<QuickEdit \/>$/m);
  assert.match(read("src/components/QuickEdit.tsx"), /<QuickTables /);
  const body = read("src/components/QuickTables.tsx");
  const [search, pins, most] = ['aria-label="Find a table"', "<Pins ", ">Most edited</h2>"].map((s) => body.indexOf(s));
  assert.ok(search > 0 && search < pins && pins < most, "in that order");
  assert.match(body, /<input\s+autoFocus/, "the search has the keys on open");
});

test("Quick edit reads the tables the Tables page reads and opens them as it does, in the language chosen there", () => {
  const body = read("src/components/QuickTables.tsx");
  assert.match(body, /invoke<ClientTables>\("legacy_client_tables", \{ id: archiveId \}\)/);
  assert.match(body, /openClientTable\(archiveId, table, storedLanguage\(\)\)/);
  assert.match(body, /if \(e\.key !== "Enter" \|\| e\.nativeEvent\.isComposing \|\| !found\[0\]\) return;[\s\S]{0,60}open\(found\[0\]\)/);
  const page = read("src/features/legacy/ClientTables.tsx");
  assert.match(page, /const open = \(\) => void openClientTable\(archiveId, table, language\);/);
  // Its keys: the search box keeps left and right for its caret, and is a row the arrows reach.
  const quick = read("src/components/QuickEdit.tsx");
  assert.match(quick, /"\[role=dialog\] :is\(input, button\)"/);
  assert.match(quick, /e\.target instanceof HTMLInputElement && \(e\.key === "ArrowRight" \|\| e\.key === "ArrowLeft"\)/);
});

test("the client in front is the old client of the tab in front", async () => {
  const { frontClient } = await import("../../src/features/legacy/shownRoots.ts");
  const archives = { 1: { client: {} }, 2: {} };
  const tabs = [{ key: "dashboard" }, { key: "a1", archiveId: 1 }, { key: "t1", archiveId: 1 }, { key: "f2", archiveId: 2 }];
  assert.equal(frontClient({ tabs, archives, activeTab: "a1" }), 1);
  assert.equal(frontClient({ tabs, archives, activeTab: "t1" }), 1, "also from one of its tables");
  assert.equal(frontClient({ tabs, archives, activeTab: "f2" }), null, "a folder is no client");
  assert.equal(frontClient({ tabs, archives, activeTab: "dashboard" }), null);
});

test("the sidebar lists Tables, Client folder and Maps under the client in front; each asks its tab for that page", async () => {
  const { CLIENT_PAGES } = await import("../../src/features/legacy/shownRoots.ts");
  assert.deepEqual(CLIENT_PAGES.map((p) => `${p.to}: ${p.label}`), ["tables: Tables", "folder: Client folder", "maps: Maps", "effects: Effects"]);
  const shell = read("src/components/Shell.tsx");
  assert.match(shell, /\{t\.archiveId === front && <ClientPages tabKey=\{t\.key\} archiveId=\{front\} \/>\}/);
  assert.match(shell, /activate\(tabKey\);\s*usePageAsk\.setState\(\{ asked: \{ id: archiveId, to \} \}\);/);
  // The client's own name opens its root, as the button with its name above its tab does.
  assert.match(shell, /activate\(t\.key\), t\.archiveId !== undefined && usePageAsk\.setState\(\{ asked: \{ id: t\.archiveId, to: null \} \}\)/);
  assert.match(shell, /const on = shown && root === "client" && beside === to;/);
  // The client's view shows it as its own buttons do, and clears the ask.
  const home = read("src/features/legacy/LegacyHome.tsx");
  assert.match(home, /usePageAsk\.setState\(\{ asked: null \}\);\s*show\("client", page\);/);
});

test("the Tables page keeps its Quick edit cards, as Ctrl+E holds them too", () => {
  const page = read("src/features/legacy/ClientTables.tsx");
  assert.match(page, /quickTables\(list\)\.map/);
  assert.match(page, />Quick edit</);
});
