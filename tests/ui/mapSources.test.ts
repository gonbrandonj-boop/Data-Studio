// Map n of an old client opens in one editor: the server map, with the client's world\<n>.wld drawn in its 3D view and
// its places moved there. With a server Data folder linked, that folder's map n comes first (legacy/map_sources.rs,
// tested in Rust). The rules are run; the screens reach React, three.js and Tauri, so their wiring is read, not run.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { mapNumberOf, mapOpens } from "../../src/features/legacy/mapSources.ts";
import { clientKey, heldHalves } from "../../src/lib/drafts.ts";
import { pairsOf, offerOf } from "../../src/features/servermap/halves.ts";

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

test("the client half's edits are kept in the map tab itself, under its own key", () => {
  assert.equal(clientKey(7), "map-client:7");
  assert.deepEqual(heldHalves([7, 8], { "map-client:8": "1 move" }), ["map-client:8"]);
  assert.doesNotMatch(clientKey(7), /^table:/, "not a value being edited");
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

test("the server map's page draws the client's places, and keeps their moves in its own tab", () => {
  const page = read("src/features/servermap/MapPage.tsx");
  assert.match(page, /useClientPlaces\(\{ tableId, archiveId, number, ground, handle, ready: !!map && !refused, floor: map\?\.floor, snap, hidden, locked: lockedKeys, handles: placeHandles \}\)/);
  assert.match(page, /const server = serverUnder\(x\), mark = !!shapeAt\(server\)\?\.at;\s+if \(x\.detail <= 1 && cp\.pick\(x, down\.current, !server, !mark\)\)/, "client boxes only where no server shape is under the pointer; a model's body gives way to a server's mark");
  assert.match(page, /onPointerDownCapture=\{\(x\) => orbit\(x\) \|\| \(cp\.mv\.pointer\.onPointerDownCapture\(x\), x\.isPropagationStopped\(\) \|\| t\.onPointerDownCapture\(x\)\)\}/, "the camera's orbit first, then the .wld page's handles, then the tool row's");
  assert.match(page, /name="Client's places"/, "switched on and off");
  assert.match(page, /cp\.switches\.map\(/, "a switch per kind");
  assert.match(page, /<ClientCard card=\{cp\.card\}/);
  assert.doesNotMatch(page, /showWorldTab|Save in its tab/, "no hidden second tab");
  assert.match(read("src/features/servermap/MapTab.tsx"), /const MapPage = lazy\(\(\) => import\("\.\/MapPage"\)\);/, "loaded on first use");
  assert.match(read("src/features/servermap/MapTab.tsx"), /<LegacyMap archiveId=\{archiveId\} entry=\{wld\} tabKey=\{clientKey\(tableId\)\} \/>/, "the .wld's own views on the same edits");
  assert.match(read("src/features/servermap/useClientPlaces.ts"), /const tabKey = read && archiveId !== null \? clientKey\(tableId\) : undefined;/);
  assert.match(read("src/stores/app.ts"), /clientKey\(t\.tableId\) === key/, "setDraft keeps a map tab's client half");
  // One Save covers both halves; closing and Save all count the client half too.
  assert.match(read("src/features/table/useSave.ts"), /const half = !!useApp\.getState\(\)\.pending\[clientKey\(tableId\)\]/);
  assert.match(read("src/features/saveAll/documents.ts"), /pending\[clientKey\(/);
  assert.match(read("src/stores/app.ts"), /const halves = heldHalves\(ids, get\(\)\.pending\);/);
  // Save all saves a tab behind another: its .wld is named in the store, not by the mounted tab.
  const half = read("src/features/servermap/clientHalf.ts");
  assert.match(half, /halfNow = \(\) => useApp\.getState\(\)\.halves\[tableId\]/);
  // Asked in the tab's turn, so an edit still on its way is saved and the tab's .wld is the one known then.
  assert.match(half, /await inTurn\(key, async \(\) => \{\s*const d = halfDraft\(tableId\);\s*if \(!d\.ops\.length\) return null;\s*const half = halfNow\(\);/);
  assert.doesNotMatch(half, /return \(\) =>/, "unmounting the tab does not forget its .wld");
  // A reload of the page asks as closing does.
  assert.match(read("src/App.tsx"), /window\.addEventListener\("beforeunload", reload\)/);
  // A map's .wld opens on its map's tab when the map has a server map.
  assert.match(read("src/features/legacy/openFile.ts"), /sources\?\.wld === row\.index && \(await openMapEditor\(archiveId, number\)\)/);
});

test("both halves: a portal pairs by row, an NPC by its type and id, and a move of one offers the other", () => {
  const view = { portals: [{ x: 10, y: 0, z: 10 }, { x: 50, y: 0, z: 50 }], npcs: [{ x: 5, y: 0, z: 5, kind: 1, id: 3 }, { x: 9, y: 0, z: 9, kind: 1, id: 3 }] };
  const box = (x: number, z: number) => ({ minimum: { x: x - 1, y: 0, z: z - 1 }, maximum: { x: x + 1, y: 2, z: z + 1 } });
  const doc = { portals: [box(10, 10), box(50, 50)], npcs: [{ position: { x: 5, y: 0, z: 5 }, type: 1, id: 3 }] };
  const pairs = pairsOf(view as any, doc as any);
  assert.deepEqual(pairs.map((p) => [p.kind, p.server, p.client]), [["portals", 0, 0], ["portals", 1, 1], ["npcs", 0, 0]]);
  // The server's portal 0 moved 4 east: the client's portal 0 is offered the same step.
  const moved = { ...view, portals: [{ x: 14, y: 0, z: 10 }, view.portals[1]] };
  const o = offerOf(pairs, moved as any, doc as any, "server", "portals", 0);
  assert.equal(o?.pair.client, 0);
  assert.equal(o?.by.x, 4);
  assert.equal(o?.by.z, 0);
  assert.equal(offerOf(pairs, view as any, doc as any, "server", "portals", 0), null, "nothing moved, nothing offered");
});

test("both halves: a copied NPC two steps beside its original pairs with its own client row, each to the nearest", () => {
  const npc = (x: number) => ({ x, y: 0, z: 5, kind: 1, id: 3 }), row = (x: number) => ({ position: { x, y: 0, z: 5 }, type: 1, id: 3 });
  const pairs = (server: number[], client: number[]) => pairsOf({ portals: [], npcs: server.map(npc) } as any, { portals: [], npcs: client.map(row) } as any).map((p) => [p.server, p.client]);
  // The copy stands 2 steps east, inside NPC_NEAR of the original's client row too.
  assert.deepEqual(pairs([5, 7], [5, 7]), [[0, 0], [1, 1]]);
  // Two client rows as near as one another: no pair, as before.
  assert.deepEqual(pairs([5, 20], [4.9, 5.1, 20]), [[1, 2]]);
  // None within reach: no pair.
  assert.deepEqual(pairs([5, 20], [9, 30]), []);
  // A copy whose client row is not there does not take its original's: a client row is one server row's only.
  assert.deepEqual(pairs([5, 7], [5]), [[0, 0]]);
  assert.deepEqual(pairs([7, 5], [5]), [[1, 0]]);
  // Two on the same spot: the first has the row.
  assert.deepEqual(pairs([5, 5], [5]), [[0, 0]]);
});

test("the map page: the layers stand under the file they come from, and marks and models have a switch each", () => {
  const page = read("src/features/servermap/MapPage.tsx");
  // The two files are named over their layers, by the map's own number.
  assert.match(page, />Client's map · \{[^<]+\}\.wld<\/h4>/);
  assert.match(page, />Server's map · \{[^<]+\}\.svmap<\/h4>/);
  for (const key of ["server-maps:spawn-markers", "server-maps:creature-models", "server-maps:npc-models"]) assert.ok(page.includes(`useKept("${key}", true)`), key);
  for (const name of ["Spawn marks", "Monster models", "NPC models"]) assert.ok(page.includes(`name="${name}"`), name);
  // Only the kinds whose models are wanted are read from the client.
  assert.match(page, /modelsOn \? crowd\.filter\(\(c\) => !c\.npc\) : \[\]/);
  assert.match(page, /npcModelsOn \? crowd\.filter\(\(c\) => c\.npc\) : \[\]/);
  // A monster drawn with its model has no dot over it.
  assert.match(page, /drawn\.onModels = \(places\) =>[^;]*monsterDots\.current\?\.leaveOut\(places\)/);
});

test("a spawn's panel: another monster for an entry is written by the picker itself, a new one by the panel", () => {
  const panel = read("src/features/servermap/MapPanel.tsx");
  assert.match(panel, /label=\{`Choose another monster in place of \$\{monster\}`\}/);
  assert.match(panel, /rowPath=\{\[\.\.\.innerPath, picking\.entry \? picking\.entry\.step : inner\.count\]\}/);
  assert.match(panel, /onPick=\{picking\.entry \? undefined : \(hit\) => void addMonster\(hit\)\}/);
});
