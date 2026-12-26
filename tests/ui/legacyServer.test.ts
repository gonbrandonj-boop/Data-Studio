// The old server's Data folder under a client's Server root. Its rows, a server file's tab key and
// what holds the client's Save back are run; the screens reach React and Tauri, so their wiring is read, not run.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { allRows, extensionsOf, parentOf, rowsOf } from "../../src/features/legacy/serverList.ts";
import { legacyFileKey, parseLegacyFileKey, sameLegacyFile } from "../../src/features/legacy/text.ts";
import type { ServerFiles } from "../../src/lib/legacy/serverApi.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

const DATA: ServerFiles = {
  folder: "C:\\Copy\\Data",
  folders: ["AI", "Lua", "Map"],
  files: [
    { path: "AI\\Wolf.ai", size: 21, opens: "text" },
    { path: "AI\\vssver.scc", size: 4, opens: "hex" },
    { path: "KillStatus.SData", size: 1504, opens: "table" },
    { path: "Lua\\111.lua", size: 11, opens: "text" },
    { path: "Map.ini", size: 900, opens: "text" },
    { path: "Map\\10.svmap", size: 300, opens: "map" },
    { path: "Map\\2.svmap", size: 200, opens: "map" },
    { path: "Map\\0.svmap", size: 100, opens: "map" },
  ],
  leftovers: [],
  unread: [],
};
const ROWS = allRows(DATA);
const paths = (at: string, find = "", type: string | null = null, sort: "name" | "size" | "type" = "name", descending = false) =>
  rowsOf(ROWS, at, find, type, sort, descending).map((r) => r.path);

test("a folder shows its folders first, then its files, maps in number order, in any letter case", () => {
  assert.deepEqual(paths(""), ["AI", "Lua", "Map", "KillStatus.SData", "Map.ini"]);
  assert.deepEqual(paths("map"), ["Map\\0.svmap", "Map\\2.svmap", "Map\\10.svmap"]);
  assert.deepEqual(paths("Map", "", null, "name", true), ["Map\\10.svmap", "Map\\2.svmap", "Map\\0.svmap"]);
  assert.deepEqual(paths("", "", null, "size", true), ["Map", "Lua", "AI", "KillStatus.SData", "Map.ini"]);
  assert.equal(parentOf("Map\\0.svmap"), "Map");
  assert.equal(parentOf("Map.ini"), "");
});

test("a name or a type asked for finds it in every folder, each with its folder", () => {
  assert.deepEqual(paths("", "wolf"), ["AI\\Wolf.ai"]);
  assert.deepEqual(paths("Lua", "map"), ["Map", "Map\\0.svmap", "Map\\2.svmap", "Map\\10.svmap", "Map.ini"]);
  assert.deepEqual(paths("", "", "svmap"), ["Map\\0.svmap", "Map\\2.svmap", "Map\\10.svmap"]);
  assert.deepEqual(paths("", "1", "svmap"), ["Map\\10.svmap"]);
  assert.equal(rowsOf(ROWS, "", "wolf", null, "name", false)[0]?.folder, "AI");
  assert.deepEqual(extensionsOf(DATA).slice(0, 2), [["svmap", 3], ["ai", 1]]);
});

test("a server file's tab names the client, its full path and the view, in any letter case", () => {
  const at = { server: "C:\\Copy\\Data\\Map.ini" };
  for (const hex of [false, true]) assert.deepEqual(parseLegacyFileKey(legacyFileKey(7, at, hex)), { archiveId: 7, at, hex });
  assert.ok(sameLegacyFile(legacyFileKey(7, at, false), legacyFileKey(7, { server: "c:\\copy\\data\\MAP.INI" }, false)));
  assert.ok(!sameLegacyFile(legacyFileKey(7, at, false), legacyFileKey(7, { root: "Map.ini" }, false)));
  assert.deepEqual(parseLegacyFileKey(legacyFileKey(7, { root: "Map.ini" }, false))?.at, { root: "Map.ini" });
});

test("a server file's tab does not hold the client's Save back", () => {
  const changes = read("src/features/legacy/ClientChanges.tsx");
  const line = changes.match(/!\/(\^legacy.+?)\/\.test\(t\.key\)/);
  assert.ok(line, "the open files leave out tabs of files outside data.saf");
  const outside = new RegExp(line[1]!);
  for (const hex of [false, true]) {
    assert.ok(outside.test(legacyFileKey(3, { server: "C:\\Copy\\Data\\Map.ini" }, hex)), `server, hex ${hex}`);
    assert.ok(outside.test(legacyFileKey(3, { root: "CONFIG.INI" }, hex)), `root, hex ${hex}`);
    assert.ok(!outside.test(legacyFileKey(3, { entry: 4 }, hex)), `entry, hex ${hex}`);
  }
});

test("the Server root lists the linked folder, and each kind opens in the editor the studio has", () => {
  const home = read("src/features/legacy/LegacyHome.tsx");
  assert.match(home, /<ServerTree key=\{s\.path\} archiveId=\{archiveId\} \/>/);
  assert.match(read("src/features/legacy/route.ts"), /export const ServerTree = lazy\(\(\) => import\("\.\/ServerTree"\)\);/);
  const tree = read("src/features/legacy/ServerTree.tsx");
  assert.match(tree, /const shown = await serverApi\.table\(archiveId, full\);/);
  assert.match(tree, /await useApp\.getState\(\)\.openTable\(0, 0, undefined, shown\);/);
  // What a studio save left when it did not finish is named, never removed.
  assert.match(tree, /\{list\.leftovers\.length > 0 && \(/);
  assert.match(tree, /openLegacyFile\(archiveId, \{ server: full \}, row\.path, row\.opens === "hex"\)/);
  // The find, type and sort of the Client folder's lists.
  assert.match(tree, /import \{ FilterBox, SortHeader, TypeFilter \} from "\.\.\/\.\.\/components\/ListControls";/);
  assert.match(read("src/lib/legacy/textApi.ts"), /export type TextAt = \{ entry: number \} \| \{ root: string \} \| \{ server: string \};/);
});

test("a server save says the server reads it at its start, names where the old file is kept, and is refused on a live PC", () => {
  const route = read("src/features/legacy/route.ts");
  assert.match(route, /export const SERVER_AT_START =\s*"The server reads these files at its start: it takes a saved file when it starts again\.";/);
  assert.ok(read("src-tauri/src/legacy/server.rs").includes('"The server reads these files at its start: it takes a saved file when it starts again."'), "the same words as the backend");
  const save = read("src/features/table/savedWords.ts");
  assert.doesNotMatch(read("src/features/legacy/route.ts"), /serverTables/);
  assert.match(save, /oldServer \|\| isServerMap\(info\.schemaId\) \? b : b\.split\(\/\[\\\\\/\]\/\)\.pop\(\)/);
  const editor = read("src/features/legacy/TextEditor.tsx");
  assert.match(editor, /\$\{server \? ` \$\{SERVER_AT_START\}` : ""\}/);
  assert.match(editor, /server \? "Server folder" : "Client folder"/);
  assert.match(read("src/lib/api.ts"), /prefsSetLiveGamePc: \(on: boolean\) => invoke<Prefs>\("prefs_set_live_game_pc", \{ on \}\)/);
  assert.match(read("src/features/legacy/ServerTree.tsx"), /api\s*\.prefsSetLiveGamePc\(on\)/);
  const lib = read("src-tauri/src/lib.rs");
  for (const command of ["legacy_server::legacy_server_files", "legacy_server::legacy_server_table", "prefs_cmd::prefs_set_live_game_pc"]) assert.ok(lib.includes(command), command);
});
