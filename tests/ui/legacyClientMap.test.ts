// An old client's .svmap opens in the Server maps editor from its Client folder, is saved into
// that client's change list, and stands on the client's own ground in 3D. The words are run; the screens reach React,
// three.js and Tauri, so their wiring is read, not run.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { savedIntoClient } from "../../src/lib/legacy/clientSaved.ts";
import { groundId } from "../../src/lib/legacy/mapsApi.ts";
import { CELL, fieldNormals, PATCH } from "../../src/features/servermap/place.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

test("a client's server map, saved, says it is in that client's change list", () => {
  const map = "world\\0.svmap";
  assert.equal(
    savedIntoClient(map, "1 KB"),
    "Saved 0.svmap in the client's change list (1 KB, verified by decoding it again). data.sah and data.saf get it when you save the list.",
  );
  // One the client holds already is not said to be added; the warning tells it.
  const same = [{ message: "0.svmap holds these values already: nothing was added to the change list." }];
  assert.equal(savedIntoClient(map, "1 KB", [], same), "0.svmap was not added.");
  assert.match(savedIntoClient(map, "1 KB", [], [{ message: "a value is odd" }]), /^Saved 0\.svmap/);
});

test("a .svmap of the Client folder opens in the Server maps editor, and in 3D with no project", () => {
  assert.match(read("src/features/legacy/ClientTree.tsx"), /openClientFile\(archiveId, item\.row\);/);
  const opener = read("src/features/legacy/openFile.ts");
  assert.match(opener, /if \(\/\\\.svmap\$\/i\.test\(row\.name\)\) return void openClientMap\(archiveId, row\.index, row\.name\);/);
  // Map n's editor: the linked server's map n first, else this entry (openMap, mapSources.test.ts).
  assert.match(opener, /else void openMapEditor\(archiveId, number, entry\);/);
  assert.ok(opener.indexOf(".svmap$/i") < opener.indexOf("noViewer(row.name"), "before the No viewer words");
  const tab = read("src/features/servermap/MapTab.tsx");
  assert.match(tab, /const wanted = picked \?\? \(drawn \? first : "Table"\);/);
  // An old client opens without a project: Studio and Game are offered without one, or the studio view is never reached.
  assert.match(tab, /const noGame = useNoGameView\(on\), game = gameChosen && noGame === null;/);
  assert.match(tab, /\{on && <GameViewSwitch game=\{game\}/);
  assert.doesNotMatch(tab, /project/);
});

test("its 3D ground is the client's own world\\<n>.wld, and the map says what is not drawn", () => {
  const page = read("src/features/servermap/MapPage.tsx");
  assert.match(page, /legacyGround\(archiveId, number, size, stop\)/);
  assert.match(page, /<MapStage number=\{number\} handle=\{handle\} onMap=\{onMap\} source=\{source\}[^>]*\/>/);
  const stage = read("src/features/servermap/MapStage.tsx");
  assert.match(stage, /mine\.show\(await source\.load\(stop\.signal\)\);/);
  assert.match(stage, /\{note && <p /);
  const ground = read("src/features/servermap/legacyGround.ts");
  assert.match(ground, /await mapsApi\.world\(archiveId, number\)/);
  assert.match(ground, /await mapsApi\.terrain\(archiveId, entry\)/);
  for (const words of [/The client has no \$\{file\}/, /has no whole height grid \(a dungeon has none\)/, /could not be read/, /its effects and moving parts are not drawn for an old client/]) assert.match(ground, words);
  assert.doesNotMatch(ground, /its textures, water, buildings and trees are not drawn/);
  // Its textures, water and models are drawn now; the models load behind the ground, and the stage says what is missing.
  assert.match(ground, /mapsApi\.groundTextures\(archiveId, entry\)/);
  assert.match(ground, /groundMaterial\(textures, field\.materials, field\.side, true, own\)/);
  assert.match(ground, /if \(doc\?\.water\) groupOf\("water"\)\.add\(waterPlane\(field\.extent, own\)\);/);
  assert.match(ground, /void placeModels\(archiveId, doc, groupOf, own, miss, quit\.signal, on\)/);
  assert.match(stage, /Loading the models: \$\{models\.done\} of \$\{models\.total\}/);
  assert.match(stage, /<summary className="cursor-pointer text-warn">\{missingText\(missing\)\}<\/summary>/);
  assert.match(page, /name="Grass"/);
  assert.match(page, /name="Monster models"/);
  // Found by the command the backend registers (legacy/client_map.rs `world_file`).
  assert.match(read("src/lib/legacy/mapsApi.ts"), /invoke<number \| null>\("legacy_map_world", \{ archiveId, number \}\)/);
  assert.match(read("src-tauri/src/lib.rs"), /commands::legacy_svmap::legacy_map_world,/);
});
test("a map's tab opened again keeps its ground; a save, a refresh or a change of its client reads it anew", () => {
  const archive = {}, list = {};
  assert.equal(groundId(1, archive, list), groundId(1, archive, list), "the same client and list: the same ground");
  assert.notEqual(groundId(1, {}, list), groundId(1, archive, list), "the client saved or read again");
  assert.notEqual(groundId(1, archive, {}), groundId(1, archive, list), "its change list changed");
  assert.notEqual(groundId(2, archive, list), groundId(1, archive, list), "another client");
  assert.equal(groundId(null, undefined, undefined), groundId(null, undefined, undefined), "no client open");
});

test("the ground is lit from the whole field, so two patches light their shared edge alike", () => {
  const side = 2 * PATCH + 1, row = PATCH + 1;
  const hilly = new Float32Array(side * side).map((_, i) => Math.sin((i % side) / 7) * 9 + Math.cos(Math.floor(i / side) / 5) * 4);
  const at = (n: Float32Array, k: number) => [n[k * 3], n[k * 3 + 1], n[k * 3 + 2]];
  const [first, east, south] = [fieldNormals({ side, heights: hilly }, 0, 0), fieldNormals({ side, heights: hilly }, 1, 0), fieldNormals({ side, heights: hilly }, 0, 1)];
  for (let i = 0; i < row; i++) {
    assert.deepEqual(at(first, i * row + PATCH), at(east, i * row), `the east edge, row ${i}`);
    assert.deepEqual(at(first, PATCH * row + i), at(south, i), `the south edge, column ${i}`);
  }
  assert.deepEqual(at(fieldNormals({ side, heights: new Float32Array(side * side) }, 0, 0), row + 1), [0, 1, 0], "flat ground faces up");
  // Rising toward +x by one per cell, the ground leans toward -x: the normal is (-1, CELL, 0), made one long.
  const [x, y, z] = at(fieldNormals({ side, heights: new Float32Array(side * side).map((_, i) => i % side) }, 0, 0), row + 1);
  assert.ok(Math.abs(x! + 1 / Math.hypot(1, CELL)) < 1e-6 && Math.abs(y! - CELL / Math.hypot(1, CELL)) < 1e-6 && z === 0, `${x} ${y} ${z}`);
});
