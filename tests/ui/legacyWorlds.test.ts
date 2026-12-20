// An old client's world files: a .wld, .zon, .wtr, .mani or .env opens in the map inspector's own
// layers by its own kind, loaded on first use, and the commands take what the UI sends. The view reaches React
// and Tauri, so its source is read, not run; the layers themselves are checked in the app.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { isLegacyWorld } from "../../src/features/legacy/meshNames.ts";
import { failureTitle } from "../../src/lib/legacy/mapsApi.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("an old world file goes to the legacy reader by its own extension, and no compiled world does", () => {
  for (const name of ["data\\world\\0.WLD", "world\\TacticsZone.zon", "Entity\\Water\\a.Wtr", "Entity\\MAni\\door.MANI", "world\\env\\1.env"])
    assert.ok(isLegacyWorld(name), name);
  for (const name of ["world\\1.SData", "world", "readme.txt"]) assert.ok(!isLegacyWorld(name), name);
  const world = /^\s*world: \[([^\]]*)\]/m.exec(read("src/features/assets.ts"))?.[1] ?? "";
  for (const id of ["legacy-wld", "legacy-zon", "legacy-wtr", "legacy-mani", "legacy-env"]) assert.ok(world.includes(`"${id}"`), `${id} opens as a world file`);
  // A world tab is the legacy reader's whatever its name: a map kept under another name is known by its first bytes,
  // which the Rust side reads, and only a file whose name opens no viewer is asked that way.
  assert.match(read("src/features/AssetTab.tsx"), /if \(type === "world"\)\s+return \(\s+<Suspense fallback=\{<Loading \/>\}>\s+<LegacyMap /);
  const open = read("src/features/legacy/openFile.ts");
  assert.match(open, /if \(none\) void openByBytes\(archiveId, row, none\);/);
  assert.match(open, /if \(format === "legacy-wld"\) openEntryEditor\(archiveId, row\.index, format, row\.name\);\s+else useApp\.getState\(\)\.toast\("info", none\);/);
});

test("the world view loads on first use, draws with the map inspector's layers, and sends what the Rust commands take", () => {
  assert.match(read("src/features/legacy/route.ts"), /export const LegacyMap = lazy\(\(\) => import\("\.\/LegacyMap"\)\);/);
  const view = read("src/features/legacy/LegacyMap.tsx");
  for (const layer of [/from "\.\.\/world\/map2d"/, /import\("\.\/LegacyMap3D"\)/, /from "\.\.\/world\/mapEnvironment"/, /from "\.\.\/world\/mapModel"/])
    assert.match(view, layer, "no second map viewer");
  // Its 3D view, loaded on first use, is the map inspector's, with the game view in it.
  assert.match(read("src/features/legacy/LegacyMap3D.tsx"), /import \{ Map3DView \} from "\.\.\/world\/map3d";/);
  assert.doesNotMatch(view, /tableSet|TableEditor|PropertiesPanel/, "read only: no table session");
  const api = read("src/lib/legacy/mapsApi.ts");
  assert.match(api, /invoke<LegacyMap>\("legacy_map_open", \{ archiveId, entry \}\)/);
  assert.match(api, /invoke<ArrayBuffer>\("legacy_map_terrain", \{ archiveId, entry \}\)/);
  const rust = read("src-tauri/src/commands/legacy_maps.rs");
  for (const command of ["legacy_map_open", "legacy_map_terrain"]) {
    const params = new RegExp(`pub async fn ${command}\\(([^)]*)\\)`).exec(rust)?.[1] ?? "";
    for (const key of ["archive_id: u64", "entry: usize"]) assert.ok(params.includes(key), `${command} takes ${key}`);
    assert.match(read("src-tauri/src/lib.rs"), new RegExp(`commands::legacy_maps::${command},`));
  }
});

test("a failed open is titled by who refused it: the client's reader, the studio, or neither", () => {
  assert.equal(failureTitle("Environment timeline lacks the V2 header", "invalid_data"), "The client does not read this file");
  assert.match(read("src/features/legacy/LegacyMap.tsx"), /failureTitle\(message, isCommandError\(e\) \? e\.code : undefined\)/);
  for (const message of [
    "The studio does not read FL2, an Episode 8 field whose counts and names are scrambled",
    "a.txt is not a world file the client reads: .wld, .zon, .wtr, .mani or .env",
  ])
    assert.equal(failureTitle(message, message.startsWith("a.txt") ? "unsupported" : "invalid_data"), "The studio does not read this file", message);
  for (const [message, code] of [["entry 9 is not in this archive", "not_found"], ["The device is not ready.", "io"], ["lost", undefined]] as const)
    assert.equal(failureTitle(message, code), "The file could not be read", message);
  assert.match(read("src/features/legacy/LegacyMap.tsx"), /import \{ ViewTabs \} from "\.\.\/world\/ui";/, "the map inspector's own tab row");
});
