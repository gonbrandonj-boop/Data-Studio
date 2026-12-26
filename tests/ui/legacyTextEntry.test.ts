// A double-click on a text file of an old client opens it in a tab. The tab list's change is run;
// the screens and the store reach React and Tauri, so their wiring is read, not run.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { legacyFileKey, withFileTab } from "../../src/features/legacy/text.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const tab = (key: string) => ({ key, kind: "legacyfile", title: key, archiveId: 3 });

test("opening a file adds its tab and fronts it, and opening it again fronts the tab it has", () => {
  const home = { key: "archive:3", kind: "archive", title: "EP8", archiveId: 3 };
  const text = tab(legacyFileKey(3, { entry: 12 }, false));
  const opened = withFileTab([home], text);
  assert.deepEqual(opened, { tabs: [home, text], activeTab: text.key });
  assert.deepEqual(withFileTab(opened.tabs ?? [], tab(text.key)), { activeTab: text.key });
  // A root file by any case of its name is the same file; its hex view is another tab.
  const config = tab(legacyFileKey(3, { root: "CONFIG.INI" }, false));
  assert.deepEqual(withFileTab([home, config], tab(legacyFileKey(3, { root: "config.ini" }, false))), { activeTab: config.key });
  const hex = tab(legacyFileKey(3, { entry: 12 }, true));
  assert.equal(withFileTab([home, text], hex).activeTab, hex.key);
});

test("a double-click on a text file in the client tree opens it in a tab, and the tab shows the file", () => {
  const tree = read("src/features/legacy/ClientTree.tsx");
  assert.match(tree, /onDoubleClick=\{\(\) => onOpen\(item\)\}/);
  assert.match(tree, /openClientFile\(archiveId, item\.row\);/);
  const opener = read("src/features/legacy/openFile.ts");
  assert.match(opener, /if \(isTextName\(row\.name\)\) return openLegacyFile\(archiveId, \{ entry: row\.index \}, row\.name, false\);/);
  assert.match(opener, /useApp\.setState\(\(s\) => withFileTab\(s\.tabs, \{ key, kind: "legacyfile", title, archiveId \}, keyNow\)\)/);
  assert.match(read("src/stores/app.ts"), /\| "legacyfile"/);
  assert.match(read("src/App.tsx"), /case "legacyfile":\s*return \(\s*<Suspense fallback=\{<Loading \/>\}>\s*<LegacyFile key=\{tab\.key\} tabKey=\{tab\.key\} \/>/);
  // The files beside data.sah open from the "Client folder" leaf.
  assert.match(read("src/features/legacy/LegacyHome.tsx"), /<ClientFolder archiveId=\{archiveId\} onOpen=\{\(name, hex\) => openLegacyFile\(archiveId, \{ root: name \}, name, hex\)\} \/>/);
});

test("an import, a drop or a save from the Client root leaves the Client folder view, so the tree's dialog shows", () => {
  // The tree's dialogs render inside the tree, which the folder view hides.
  const home = read("src/features/legacy/LegacyHome.tsx");
  assert.match(home, /const asked = useEditAsk\(\(s\) => s\.asked\?\.id === archiveId\);/);
  assert.match(home, /useEffect\(\(\) => void \(asked && setBeside\(null\)\), \[asked\]\);/);
});

test("the files beside data.sah do not hold the client's Save back; its files in data.saf do", () => {
  // A save numbers data.saf's files anew, which only an entry's tab depends on.
  const changes = read("src/features/legacy/ClientChanges.tsx");
  const line = changes.match(/const openFiles = useApp\(\(s\) => s\.tabs\.filter\(\(t\) => t\.kind !== "archive" && t\.tableId === undefined && t\.archiveId === archiveId && !\/(.+?)\/\.test\(t\.key\)\)/);
  assert.ok(line, "the open files leave out the tabs of files beside data.sah");
  const beside = new RegExp(line[1]);
  for (const hex of [false, true]) {
    assert.ok(beside.test(legacyFileKey(3, { root: "CONFIG.INI" }, hex)), `root, hex ${hex}`);
    assert.ok(!beside.test(legacyFileKey(3, { entry: 4 }, hex)), `entry, hex ${hex}`);
  }
  assert.ok(!beside.test("archive:3") && !beside.test("asset:3:4"));
});
