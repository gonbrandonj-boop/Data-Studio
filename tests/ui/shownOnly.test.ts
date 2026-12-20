// The things a server map's 3D page lists and shows but does not edit (a zone of TacticsZone.zon, a dungeon's piece),
// and the changed values of a server row that the Details panel can put back. The rules are run; the hooks and the
// panels reach React, three and Tauri, so their wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { TableChange } from "../../src/lib/api";
import type { DungeonPiece } from "../../src/lib/legacy/dungeonApi";
import { PIECES, pieceName, piecesLayer, pieceValues, ZONES, zoneLook } from "../../src/features/servermap/shownOnly.ts";
import { changesOf, pathKey } from "../../src/features/servermap/rowChanges.ts";
import { placeKinds, thingKey } from "../../src/features/servermap/placeLines.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const piece = (node: number, object: number, min: [number, number, number], max: [number, number, number], texture = "wall.tga"): DungeonPiece => ({ node, object, texture, meshes: 1, vertices: 39, triangles: 19, lightmap: 3, min, max });

test("a zone is looked at over its middle, as wide as it is; one with no corner of numbers is not looked at", () => {
  const v = (x: number, z: number) => ({ x, y: 0, z });
  assert.deepEqual(zoneLook([v(0, 0), v(2048, 0), v(2048, 2048), v(0, 2048)]), { at: { x: 1024, y: 0, z: 1024 }, size: 2048 });
  assert.deepEqual(zoneLook([v(10, 10), v(12, 11)]), { at: { x: 11, y: 0, z: 10.5 }, size: 8 }, "never closer than a few steps");
  assert.deepEqual(zoneLook([v(NaN, 1), v(4, 6)]), { at: { x: 4, y: 0, z: 6 }, size: 8 }, "a corner that is no number is left out");
  assert.equal(zoneLook([]), null);
  assert.equal(zoneLook([v(NaN, NaN)]), null);
});

test("a dungeon's pieces are a kind of the list under Dungeon geometry, each at the middle of its box, with no eye", () => {
  const pieces = [piece(1, 0, [0, 0, 0], [10, 4, 20]), piece(1, 1, [0, 0, NaN], [1, 1, 1]), piece(2, 5, [-4, 2, -8], [4, 6, 8], "")];
  const layer = piecesLayer(pieces);
  assert.deepEqual([layer.id, layer.rows, layer.total], [PIECES, [0, 2], 3], "a piece whose box is no box of numbers is in the file and is not listed");
  assert.deepEqual(layer.shapes, [{ kind: "point", x: 5, z: 10, label: "node 1, object 0: wall.tga" }, { kind: "point", x: 0, z: 0, label: "node 2, object 5: no texture" }]);
  assert.equal(pieceName(pieces[0]!), "node 1, object 0: wall.tga");
  const [kind] = placeKinds([layer], [], (l) => l, () => "#fff");
  assert.deepEqual([kind!.category, kind!.fixed, kind!.rows, kind!.at(1)], ["Dungeon geometry", true, [0, 2], [0, 0]]);
  assert.equal(thingKey(kind!, 2), `c:${PIECES}:2`);
  // A zone's layer is a kind too, and can be hidden.
  const zones = placeKinds([{ ...layer, id: ZONES, label: "Tactics zones" }], [], (l) => l, () => "#fff")[0]!;
  assert.deepEqual([zones.category, zones.fixed], ["Restricted zones", false]);
  assert.deepEqual(pieceValues(pieces[2]!), [
    ["Node", "2"], ["Object", "5"], ["Texture", "none"], ["Lightmap", "3"], ["Meshes", "1"], ["Vertices", "39"], ["Triangles", "19"], ["Box, low corner", "-4, 2, -8"], ["Box, high corner", "4, 6, 8"],
  ]);
  assert.deepEqual(pieceValues({ ...pieces[0]!, lightmap: null })[3], ["Lightmap", "none the client uses"]);
});

test("the changed values of a server row are found by their path; a row added or taken out has none to put back", () => {
  const change = (kind: TableChange["kind"], path: (string | number)[], was = "1"): TableChange => ({ kind, path, list: [path[0]!], row: path[1] as number, id: null, idWas: null, key: null, name: null, typeName: "", field: "", partOf: null, itemType: null, was, now: "2" });
  const all = [change("cell", ["npcs", 0, "points", 0, "x"], "736.3095"), change("cell", ["npcs", 1, "type"]), change("cell", ["portals", 0, "x"]), change("added", ["npcs", 0]), change("removed", ["npcs", 0]), change("cell", ["npcs", 0, "id"], "69")];
  const by = changesOf(all, "npcs", 0);
  assert.deepEqual([...by.keys()], [pathKey(["npcs", 0, "points", 0, "x"]), pathKey(["npcs", 0, "id"])]);
  assert.equal(by.get(pathKey(["npcs", 0, "points", 0, "x"]))?.was, "736.3095");
  assert.equal(changesOf(all, "npcs", 2).size, 0);
  assert.notEqual(pathKey(["npcs", 1, "x"]), pathKey(["npcs", "1", "x"]), "a row's number is not a field of that name");
});

test("the page lists, shows and never writes them; a server row's value goes back by the table's own revert", () => {
  const page = read("src/features/servermap/MapPage.tsx"), zones = read("src/features/servermap/useTacticsZones.ts"), pieces = read("src/features/servermap/useDungeonPieces.ts");
  assert.match(page, /placeKinds\(\[\.\.\.allClient, \.\.\.pieceLayers, \.\.\.zoneLayers\], allServer,/, "both are kinds of the list");
  assert.match(page, /things\.filter\(\(p\) => !\(p\.kind\.client && \(p\.kind\.id === ZONES \|\| p\.kind\.id === PIECES\)\)\)/, "neither is given to the tools that change rows");
  assert.match(page, /if \(!p\.kind\.fixed\) \(hide \? next\.add/, "a part of one model is not hidden alone");
  for (const hook of [zones, pieces]) assert.doesNotMatch(hook, /mapEditApi|dungeonApi\.save|dungeonApi\.putDraft|tableSet|outlineSet/, "a read only");
  assert.match(zones, /mapsApi\.files\(archiveId, \[FILE\]\)/);
  assert.match(pieces, /dungeonDraftOf\(\(await dungeonApi\.draft\(archiveId, dg\)\)\.draft\)/, "with the builder's kept edits");
  assert.match(pieces, /window\.addEventListener\(DUNGEON_KEPT, again\)/);
  assert.match(read("src/features/servermap/dungeon/DungeonPanel.tsx"), /window\.dispatchEvent\(new Event\(DUNGEON_KEPT\)\)/, "the builder says when it kept its edits");
  const list = read("src/features/servermap/PlaceList.tsx");
  assert.match(list, /\{!t\.kind\.fixed && \(/, "no eye where none would do anything");
  // A folder's eye is its own, kept with the folder (a layer); any other group's only where something can be hidden.
  assert.match(list, /\{can > 0 && !layer && \(/);
  const panel = read("src/features/servermap/MapPanel.tsx");
  assert.match(panel, /api\.tableRevert\(tableId, changed\.seen, \{ kind: c\.kind, path: c\.path \}\)/);
  assert.match(panel, /disabled=\{!fresh \|\| changed\.seen !== e\.revision\}/, "only while the list of changes read is the table's newest");
  assert.match(panel, /if \(!\(await settled\(\)\)\) return;\n      if \(await e\.run\(/, "after every typed value");
});
