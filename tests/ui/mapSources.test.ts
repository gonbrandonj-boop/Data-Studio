// Map n of an old client opens in one editor: the server map, with the client's world\<n>.wld drawn in its 3D view and
// its places moved there. With a server Data folder linked, that folder's map n comes first (legacy/map_sources.rs,
// tested in Rust). The rules are run; the screens reach React, three.js and Tauri, so their wiring is read, not run.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { mapNumberOf, mapOpens, worldTabKey } from "../../src/features/legacy/mapSources.ts";
import type { Tab } from "../../src/stores/app.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("a map's number is the one its file's name starts with, as the backend reads it", () => {
  assert.equal(mapNumberOf("world\\0.wld"), 0);
  assert.equal(mapNumberOf("Map/12.svmap"), 12);
  assert.equal(mapNumberOf("7 copy.svmap"), 7);
  assert.equal(mapNumberOf("2nd.svmap"), null, "2nd is not map 2");
  assert.equal(mapNumberOf("town.svmap"), null);
});

test("the server's map opens first, then the client's own .svmap, else none", () => {
  assert.deepEqual(mapOpens({ server: "D:\\S\\Data\\Map\\0.svmap", clientSvmap: 3, wld: 4 }), { server: "D:\\S\\Data\\Map\\0.svmap" });
  assert.deepEqual(mapOpens({ server: null, clientSvmap: 0, wld: 4 }), { entry: 0 }, "entry 0 is an entry");
  assert.equal(mapOpens({ server: null, clientSvmap: null, wld: 4 }), null);
  assert.equal(mapOpens(null), null);
});

test("the client edits are kept in the .wld's own tab: the one open on it, else the key it would get", () => {
  const tab = (key: string, entry: number, gone = false): Tab => ({ key, kind: "asset", title: "0.wld", archiveId: 1, asset: { type: "world", entry }, ...(gone && { gone }) }) as Tab;
  assert.equal(worldTabKey([], 1, 5), "asset:1:5");
  assert.equal(worldTabKey([tab("asset:1:5", 5)], 1, 5), "asset:1:5");
  // Refresh moved its file: the tab keeps its key and is still found.
  assert.equal(worldTabKey([tab("asset:1:9", 5)], 1, 5), "asset:1:9");
  // A gone tab's key is not taken.
  assert.equal(worldTabKey([tab("asset:1:5", 5, true)], 1, 5), "asset:1:5|2");
});

test("a client's .svmap and the .wld page open map n's editor by the backend's choice", () => {
  const opener = read("src/features/legacy/openMap.ts");
  assert.match(opener, /mapsApi\.sources\(archiveId, number\)/);
  assert.match(opener, /openTable\(0, 0, undefined, to\.server\)/, "a server map opens as the server's file list opens it");
  assert.match(read("src/lib/legacy/mapsApi.ts"), /invoke<MapSources>\("legacy_map_sources", \{ archiveId, number \}\)/);
  assert.match(read("src-tauri/src/lib.rs"), /commands::legacy_svmap::legacy_map_sources,/);
  const page = read("src/features/legacy/LegacyMap.tsx");
  assert.match(page, /Open with the server map/);
  assert.match(page, /<WithReason reason=\{noServerMap\}>/, "disabled with its reason when there is no server map");
  assert.match(page, /There is no server map \$\{number\}/);
});

test("the server map's page draws the client's places, and moves them into the .wld tab's edit list", () => {
  const page = read("src/features/servermap/MapPage.tsx");
  assert.match(page, /useClientPlaces\(\{ archiveId, number, ground, handle, ready: !!map && !refused \}\)/);
  assert.match(page, /if \(x\.detail <= 1 && cp\.pick\(x, down\.current\)\)/, "a click selects a client place or a server row");
  assert.match(page, /onPointerDownCapture=\{cp\.mv\.pointer\.onPointerDownCapture\}/, "the .wld page's handles");
  assert.match(page, /name="Client's places"/, "switched on and off");
  assert.match(read("src/features/servermap/MapTab.tsx"), /const MapPage = lazy\(\(\) => import\("\.\/MapPage"\)\);/, "loaded on first use");
  const half = read("src/features/servermap/useClientPlaces.ts");
  assert.match(half, /useMove3D\(\{/);
  assert.match(half, /onEdit: \(\) => read && archiveId !== null && keepWorldTab\(archiveId, read\.entry, read\.file\.title\)/);
  // The tab is there before the edit is kept: setDraft keeps nothing for a tab that is not open.
  assert.match(read("src/features/legacy/useMove3D.ts"), /tabKey \? \(onEdit\?\.\(\), run\(editInTurn\(tabKey, store,/);
  assert.match(read("src/stores/app.ts"), /setDraft: \(key, draft, what\) => \{\n    if \(!get\(\)\.tabs\.some\(\(t\) => t\.key === key\)\) return;/);
});
