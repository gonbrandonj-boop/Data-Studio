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

test("Quick edit is in the title line: a table search first, then the pins, then the most edited tables", () => {
  assert.match(read("src/components/TitleLine.tsx"), /^ {6}<QuickEdit \/>$/m);
  assert.match(read("src/components/QuickEdit.tsx"), /<QuickTables /);
  const body = read("src/components/QuickTables.tsx");
  const [search, pins, most] = ['aria-label="Find a table or a record"', "<Pins ", ">Most edited</h2>"].map((s) => body.indexOf(s));
  assert.ok(search > 0 && search < pins && pins < most, "in that order");
  assert.match(body, /<input\s+autoFocus/, "the search has the keys on open");
});

test("Quick edit reads the tables the Tables page reads and opens them as it does, in the language chosen there", () => {
  const body = read("src/components/QuickTables.tsx");
  assert.match(body, /invoke<ClientTables>\("legacy_client_tables", \{ id: archiveId \}\)/);
  assert.match(body, /openClientTable\(archiveId, table, storedLanguage\(\)\)/);
  assert.match(body, /if \(found\[0\] && \(labels\.has\(found\[0\]\.entry\) \|\| !record\)\) return open\(found\[0\]\);\s+if \(record\) show\(record\);/, "a most edited table the text names, then the first record, then any other file");
  assert.match(body, /if \(looking && query\.trim\(\) && !\(found\[0\] && labels\.has\(found\[0\]\.entry\)\)\) setEntered\(true\);/, "Enter waits for the records it may open");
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
  // Each open client has them under its own row (components/ClientList.tsx), in the Clients list beside the rail.
  assert.match(read("src/components/Shell.tsx"), /<div className=\{cx\("studio-list min-h-0 flex-col", list \? "flex" : "hidden"\)\}>[^]*?<ClientList wide \/>/, "hidden, never removed: what it remembers stays");
  const list = read("src/components/ClientList.tsx");
  assert.match(list, /s\.activate\(tab\.key\);\s*if \(to === "server" \|\| to === "databases"\) useRootAsk\.setState\(\{ asked: \{ id, root: to \} \}\);/);
  assert.match(list, /else usePageAsk\.setState\(\{ asked: \{ id, to \} \}\);/);
  // A client's name brings it back where it was last; already in front, it opens its own page.
  assert.match(list, /if \(!front && last && s\.tabs\.some\(\(t\) => t\.key === last\)\) return s\.activate\(last\);/);
  assert.match(list, /if \(front && pages\) usePageAsk\.setState\(\{ asked: \{ id, to: null \} \}\);/);
  assert.match(list, /root === "client" && beside === to/);
  // The client's view shows it as its own buttons do, and clears the ask.
  const home = read("src/features/legacy/LegacyHome.tsx");
  assert.match(home, /usePageAsk\.setState\(\{ asked: null \}\);\s*show\("client", page\);/);
});

test("the Tables page keeps its Quick edit cards, as Ctrl+E holds them too", () => {
  const page = read("src/features/legacy/ClientTables.tsx");
  assert.match(page, /quickTables\(list\)\.map/);
  assert.match(page, />Quick edit</);
});

test("Quick edit finds the records of the client in front by the search Find uses, and opens nothing on a highlight", () => {
  const body = read("src/components/QuickTables.tsx");
  assert.match(body, /m\.clientRecords\(scope, text, false, archiveId\)/, "the same search, of this client alone");
  assert.match(body, /if \(!now\.late \|\| !live\) return;\s+const read = await m\.clientRecords\(scope, text, true, archiveId\);/, "kept names first, read once behind it");
  assert.match(body, /const named = records\?\.for === query\.trim\(\) \? records : null;/, "never the records of text typed over");
  assert.doesNotMatch(body, /onMouseEnter|onFocus=\{\(\) => .*open/, "a row opens on a press or Enter only");
  assert.match(read("src/features/findMore.ts"), /filter\(\(a\) => a\.client && \(only === undefined \|\| a\.id === only\)\)/);
});
