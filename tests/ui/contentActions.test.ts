// What the Content Browser does to the open map, and what it keeps: the rows a file is named by and the replacing of
// rows by a file's name (library/replace.ts), the missing-dependency report (library/missing.ts), the ghost of a
// placement (library/ghost.ts), a moving model kept in the preview's view (library/previewFrames.ts), the models
// imported in a run (library/imported.ts) and the copy the studio keeps for a paste after it starts again
// (tools/clipStore.ts). The rules are run; the panels reach Tauri and WebGL, so their wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import * as THREE from "three";
import { readMapValue, type V3, type WorldDoc } from "../../src/features/world/mapModel.ts";
import { fileNames, namedHere } from "../../src/features/servermap/library/browse.ts";
import { GHOST_OPACITY, GHOST_TINT, ghostly, ghostMatrix, marker, standAt } from "../../src/features/servermap/library/ghost.ts";
import { importedBeside, noteImported } from "../../src/features/servermap/library/imported.ts";
import { KINDS, type Kind } from "../../src/features/servermap/library/library.ts";
import { lineWords, modelsAsked, reportOf, reportText, sequencesAsked, terrainWords } from "../../src/features/servermap/library/missing.ts";
import { keptAt, middleOf } from "../../src/features/servermap/library/previewFrames.ts";
import { replaceOps, withOps, withReplaced, withReplacedSound } from "../../src/features/servermap/library/replace.ts";
import { keptBody, keptWords, MOST_KEPT_ROWS } from "../../src/features/servermap/tools/clipStore.ts";
import { fileWord } from "../../src/features/servermap/inspect.ts";
import { undoStep, type MapDraft, type MapOp } from "../../src/lib/legacy/mapEditApi.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const v = (x: number, y: number, z: number): V3 => ({ x, y, z });
const kind = (id: string): Kind => KINDS.find((k) => k.id === id)!;
const place = { position: v(1, 2, 3), forward: v(0, 0, 1), up: v(0, 1, 0) };

function doc(): WorldDoc {
  const d = readMapValue("world", {}) as WorldDoc;
  return {
    ...d,
    effectFile: "field.eft",
    placements: [
      { names: ["house.smod", "Town\\Tower.smod", "barn.smod"], rows: [{ index: 0, placement: place }, { index: 1, placement: place }, { index: 0, placement: place }, { index: 9, placement: place }] },
      ...Array.from({ length: 6 }, () => ({ names: [], rows: [] })),
    ],
    objects: [{ model: "Ladder.smod", placement: place }, { model: "rope.smod", placement: place }],
    effects: [{ ...place, sequence: 3 }, { ...place, sequence: 3 }, { ...place, sequence: 5 }],
    musicAssets: ["field.wav", "town.wav"],
    musicZones: [{ minimum: v(0, 0, 0), maximum: v(10, 10, 10), angle: 0.5, asset: 0, originalValue: 7 }],
    soundAssets: ["bird.wav"],
    sounds: [{ asset: 0, center: v(6, 0, 6), radius: 3 }, { asset: 4, center: v(6, 0, 6), radius: 3 }],
  };
}
const buildings = kind(KINDS[0]!.id);

test("the file each row names is the name its number stands for in this map's own list; a number outside it names none", () => {
  const d = doc();
  assert.deepEqual(fileNames(d, buildings), ["house.smod", "Town\\Tower.smod", "house.smod", undefined]);
  assert.deepEqual(fileNames(d, kind("objects")), ["Ladder.smod", "rope.smod"]);
  assert.deepEqual(fileNames(d, kind("effects")), ["3", "3", "5"]);
  assert.deepEqual(fileNames(d, kind("music")), ["field.wav"]);
  assert.deepEqual(fileNames(d, kind("sounds")), ["bird.wav", undefined]);
  // The files the map names, the most rows first: what a batch replacement picks from.
  assert.deepEqual(namedHere(d, buildings), [{ name: "house.smod", rows: 2 }, { name: "Town\\Tower.smod", rows: 1 }]);
  assert.deepEqual(namedHere(d, kind("effects")), [{ name: "3", rows: 2 }, { name: "5", rows: 1 }]);
});

test("replacing rows is one edit for each file they name now, by name, and never touches a row that names it already", () => {
  const d = doc();
  const made = replaceOps(d, buildings, [2, 0, 1, 1, 3, 77], "BARN.smod");
  // Rows 0 and 2 name house, row 1 the tower; row 3 names no file and row 77 is not there: neither is touched.
  assert.deepEqual(made.ops, [
    { op: "replace", list: "place0", rows: [0, 2], from: "house.smod", name: "BARN.smod" },
    { op: "replace", list: "place0", rows: [1], from: "Town\\Tower.smod", name: "BARN.smod" },
  ]);
  assert.deepEqual([made.rows, made.same], [3, 0]);
  // What names it already is counted, and no edit is made for it.
  assert.deepEqual(replaceOps(d, buildings, [0, 2], "HOUSE.SMOD"), { ops: [], rows: 0, same: 2 });
  // An effect is replaced by its sequence number.
  assert.deepEqual(replaceOps(d, kind("effects"), [0, 1, 2], "5").ops, [{ op: "replace", list: "effects", rows: [0, 1], from: "3", name: "5" }]);
  // The edits go after the tab's own, on the reading it has, or on this one when it has none.
  const ops: MapOp[] = [{ op: "delete", list: "place0", row: 0 }];
  // The two edits are one step: the second is joined to the first, so one Undo takes both back and leaves the tab's own.
  const stepped = withOps("read", made.ops)({ base: null, ops });
  assert.deepEqual(stepped, { base: "read", ops: [...ops, ...made.ops], joined: [2] });
  assert.deepEqual(undoStep(stepped as MapDraft).ops, ops);
  assert.equal(withOps("read", made.ops)({ base: "first", ops: [] }).base, "first");
  // One edit joins nothing, and what was joined before stays.
  assert.equal("joined" in withOps("read", made.ops.slice(0, 1))({ base: null, ops }), false);
  assert.deepEqual(withOps("read", made.ops)({ base: null, ops: [...ops, ...ops, ...ops], joined: [1] }).joined, [1, 4]);
});

test("a replace is drawn as the file is written: a name the map holds is taken by its own number, another is added after the last", () => {
  const d = doc();
  // A name this map holds, in any case: its number in this map's list, which grows by nothing.
  const held = withReplaced(d, { op: "replace", list: "place0", rows: [0, 2], from: "house.smod", name: "BARN.SMOD" });
  assert.deepEqual(held.placements[0]!.names, d.placements[0]!.names);
  assert.deepEqual(held.placements[0]!.rows.map((r) => r.index), [2, 1, 2, 9]);
  // A name it does not hold: added after the last, and the rows take that number. The old name stays in the list.
  const added = withReplaced(d, { op: "replace", list: "place0", rows: [1], from: "town\\tower.smod", name: "mill.smod" });
  assert.deepEqual(added.placements[0]!.names, ["house.smod", "Town\\Tower.smod", "barn.smod", "mill.smod"]);
  assert.deepEqual(added.placements[0]!.rows.map((r) => r.index), [0, 3, 0, 9]);
  assert.deepEqual(added.placements[0]!.rows[1]!.placement, place, "where it stands and how it is turned stay");
  // Rows that do not name `from` any more (added or taken out since): nothing is drawn, as nothing is written.
  assert.equal(withReplaced(d, { op: "replace", list: "place0", rows: [0, 1], from: "house.smod", name: "mill.smod" }), d);
  assert.equal(withReplaced(d, { op: "replace", list: "place0", rows: [3], from: "house.smod", name: "mill.smod" }), d);
  assert.equal(withReplaced(d, { op: "replace", list: "place0", rows: [], from: "house.smod", name: "mill.smod" }), d);
  // A list that holds the name in two spellings: rows of either number name the file, as the writer reads them.
  const two = { ...d, placements: [{ names: ["house.smod", "tower.smod", "HOUSE.SMOD"], rows: [{ index: 2, placement: place }, { index: 0, placement: place }] }, ...d.placements.slice(1)] };
  assert.deepEqual(withReplaced(two, { op: "replace", list: "place0", rows: [0, 1], from: "House.smod", name: "tower.smod" }).placements[0]!.rows.map((r) => r.index), [1, 1]);
  // Objects by their model, effects by their sequence.
  assert.deepEqual(withReplaced(d, { op: "replace", list: "objects", rows: [0], from: "ladder.smod", name: "ROPE.smod" }).objects.map((o) => o.model), ["rope.smod", "rope.smod"]);
  assert.deepEqual(withReplaced(d, { op: "replace", list: "effects", rows: [0, 1], from: "3", name: "8" }).effects.map((e) => e.sequence), [8, 8, 5]);
  assert.equal(withReplaced(d, { op: "replace", list: "effects", rows: [0], from: "3", name: "eight" }), d);
  // Any other edit is not this one's to draw.
  assert.equal(withReplaced(d, { op: "delete", list: "place0", row: 0 }), d);
});

test("music and sounds are replaced the same way, in their own lists of names", () => {
  const d = doc();
  const music = withReplacedSound(d, { op: "replace", list: "music", rows: [0], from: "FIELD.wav", name: "town.wav" });
  assert.deepEqual([music.musicAssets, music.musicZones[0]!.asset, music.musicZones[0]!.originalValue], [["field.wav", "town.wav"], 1, 7]);
  const sound = withReplacedSound(d, { op: "replace", list: "sounds", rows: [0], from: "bird.wav", name: "wind.wav" });
  assert.deepEqual([sound.soundAssets, sound.sounds.map((s) => s.asset)], [["bird.wav", "wind.wav"], [1, 4]]);
  // A row whose number is outside the names names nothing: it is not `from`, and nothing is drawn.
  assert.equal(withReplacedSound(d, { op: "replace", list: "sounds", rows: [1], from: "bird.wav", name: "wind.wav" }), d);
  assert.equal(withReplacedSound(d, { op: "replace", list: "place0", rows: [0], from: "house.smod", name: "barn.smod" }), d);
});

test("the missing-dependency report: the files not in the client, the rows that name none, then the textures, each with its rows", () => {
  const d = doc();
  const missing = new Set([fileWord("pl:0", "house.smod"), fileWord("music", "field.wav")]);
  const textures = new Map<string, string[]>([["place0|town\\tower.smod", ["stone.dds", "roof.dds"]], ["place0|house.smod", ["wall.dds"]], ["effects|5", ["spark.dds"]]]);
  const lines = reportOf(d, missing, fileWord, textures);
  assert.deepEqual(lines.map((l) => [l.what, l.kind.id, l.name, l.rows]), [
    ["file", buildings.id, "house.smod", [0, 2]],
    ["file", "music", "field.wav", [0]],
    ["no name", buildings.id, "", [3]],
    ["no name", "sounds", "", [1]],
    // With as many rows each, by name.
    ["textures", "effects", "5", [2]],
    ["textures", buildings.id, "Town\\Tower.smod", [1]],
  ]);
  // A file that is not there is said once, as the file: not again for the textures it would draw with.
  assert.equal(lines.filter((l) => l.name === "house.smod").length, 1);
  assert.equal(lineWords(lines[0]!, d.effectFile), `${buildings.label}: ${buildings.folder}\\house.smod is not in the client (2 rows)`);
  assert.equal(lineWords(lines[2]!, d.effectFile), `${buildings.label}: 1 row name no file (a number outside the list's names)`);
  assert.equal(lineWords(lines[5]!, d.effectFile), `${buildings.label}: ${buildings.folder}\\Town\\Tower.smod draws with 2 textures not in the client: stone.dds, roof.dds (1 row)`);
  assert.equal(lineWords(lines[4]!, d.effectFile), "Effects: Effect\\field.eft, sequence 5 draws with a texture not in the client: spark.dds (1 row)");
  const text = reportText("Map 18", lines, d.effectFile, "the textures of 2 models");
  assert.match(text, /^Map 18: 6 missing dependencies\./);
  assert.ok(text.includes("house.smod is not in the client (2 rows)") && text.includes("the textures of 2 models"));
  assert.match(reportText("Map 18", [], d.effectFile, null), /nothing the map names is missing/);
  // The terrain's textures the terrain detail folder lacks are lines of their own, by slot: no row names them.
  const rock = { slots: [1, 3], name: "rock.tga", path: "Terrain\\Detail\\rock.dds", elsewhere: ["Etc\\rock.dds", "a\\rock.dds", "b\\rock.dds", "c\\rock.dds"] };
  assert.equal(terrainWords(rock), "Terrain: Terrain\\Detail\\rock.dds is not in the client (slots 1, 3; a file of that name stands at Etc\\rock.dds, a\\rock.dds, b\\rock.dds and 1 more, where the game does not read a terrain texture)");
  assert.equal(terrainWords({ ...rock, slots: [0], elsewhere: [] }), "Terrain: Terrain\\Detail\\rock.dds is not in the client (slot 0)");
  const withTerrain = reportText("Map 18", lines, d.effectFile, null, [rock]);
  assert.match(withTerrain, /^Map 18: 7 missing dependencies\./);
  assert.ok(withTerrain.endsWith(`- ${terrainWords(rock)}`));
  assert.match(reportText("Map 18", [], d.effectFile, null, [rock]), /^Map 18: 1 missing dependency\./);
  // Nothing missing, nothing said; and the report takes nothing out of the map.
  assert.deepEqual(reportOf({ ...d, placements: d.placements.map((p) => ({ ...p, rows: p.rows.filter((r) => r.index < 3) })), sounds: [d.sounds[0]!] }, new Set(), fileWord, new Map()), []);
  assert.equal(d.placements[0]!.rows.length, 4);
});

test("the client is asked about each model and each effect sequence once", () => {
  const d = doc();
  assert.deepEqual(modelsAsked(d).map((m) => `${m.list}|${m.name}`), ["place0|house.smod", "place0|Town\\Tower.smod", "objects|Ladder.smod", "objects|rope.smod"]);
  assert.deepEqual(sequencesAsked(d), [3, 5]);
});

test("the ghost stands where a placement would be written, see-through, and is hidden where there is no ground", () => {
  // Facing +z and standing up, with the scene's z negated (clientModels `placed`).
  const m = ghostMatrix({ x: 10, y: 2, z: 30 })!;
  assert.deepEqual(m.slice(12, 15), [10, 2, -30]);
  const ghost = new THREE.Group();
  assert.equal(standAt(ghost, { x: 10, y: 2, z: 30 }), true);
  assert.deepEqual([ghost.visible, ghost.matrixAutoUpdate, ghost.matrix.elements[12], ghost.matrix.elements[14]], [true, false, 10, -30]);
  assert.equal(standAt(ghost, null), false);
  assert.equal(ghost.visible, false);
  assert.equal(standAt(ghost, { x: NaN, y: 0, z: 0 }), false);
  // A copy of the model's material: the one the map draws with is left as it is.
  const real = new THREE.MeshLambertMaterial({ color: 0xffffff });
  const seeThrough = ghostly(real);
  assert.notEqual(seeThrough, real);
  assert.deepEqual([seeThrough.transparent, seeThrough.opacity, seeThrough.depthWrite, seeThrough.color.getHex()], [true, GHOST_OPACITY, false, GHOST_TINT]);
  assert.deepEqual([real.transparent, real.opacity, real.color.getHex()], [false, 1, 0xffffff]);
  // What has no model is a marker, and what it is made of is handed over to be freed.
  const owned: unknown[] = [];
  const pin = marker((x) => (owned.push(x), x)) as THREE.Mesh;
  assert.equal(owned.length, 2);
  assert.equal((pin.material as THREE.MeshBasicMaterial).opacity, GHOST_OPACITY);
});

test("a moving model's frame is shown where its first frame was, and its own points are not changed", () => {
  const first = [{ positions: new Float32Array([0, 0, 0, 2, 4, 6]) }], later = [{ positions: new Float32Array([100, 10, 50, 102, 14, 56]), name: "wing" }];
  const home = middleOf(first)!;
  assert.deepEqual(home, [1, 2, 3]);
  const kept = keptAt(later, home);
  assert.deepEqual([...kept[0]!.positions], [0, 0, 0, 2, 4, 6]);
  assert.equal(kept[0]!.name, "wing");
  assert.deepEqual([...later[0]!.positions], [100, 10, 50, 102, 14, 56], "the frame as the file has it is left as it is");
  // There already, or with no point: the same meshes.
  assert.equal(keptAt(first, home), first);
  const empty = [{ positions: new Float32Array(0) }];
  assert.equal(middleOf(empty), null);
  assert.equal(keptAt(empty, home), empty);
  assert.deepEqual(middleOf([{ positions: new Float32Array([NaN, 1, 1, 3, 3, 3]) }]), [3, 2, 2]);
});

test("a model imported in a run is listed beside the client's files once, until they list it themselves", () => {
  noteImported(7, "buildings", "Crate.smod");
  noteImported(7, "buildings", "crate.SMOD");
  noteImported(7, "trees", "oak.smod");
  assert.deepEqual(importedBeside(7, "buildings", [{ name: "house.smod" }]), ["Crate.smod"]);
  assert.deepEqual(importedBeside(7, "buildings", [{ name: "CRATE.smod" }]), []);
  assert.deepEqual(importedBeside(8, "buildings", []), []);
});

test("a kept copy is pasted only when every row of it is whole; what it is is said with where and when it was copied", () => {
  const server = { list: "npcs", fields: { id: "69", type: "1" }, nested: { key: "points", rows: [{ x: "0", y: "0", z: "0", angle: "2.1" }] }, group: "npcs:0" };
  const area = { list: "monster_areas", fields: { x0: "-4" }, nested: null, group: "server:monster_areas:0", anyMonster: true };
  const client = { layer: "place", list: 2, name: "tree.smod", values: { x: "5.3", forwardZ: "1" }, group: "client:pl:2:142" };
  const npc = { layer: "npcs", list: -1, name: "", values: { id: "69" }, group: "npcs:0" };
  const body = keptBody({ server: [server, area], client: [client, npc] })!;
  assert.deepEqual([body.server.length, body.client.length], [2, 2]);
  assert.equal(keptWords({ from: "map 18", at: 1_000_000 }, body, 1_000_000 + 5 * 60_000), "3 things copied on map 18, 5 min ago");
  assert.equal(keptWords({ from: "", at: 0 }, keptBody({ server: [], client: [client] })!, 3 * 86_400_000), "1 thing copied on another map, 3 days ago");
  // Anything else is not a copy: another program's file, a damaged one, an empty one.
  for (const bad of [
    null, [], "rows", { server: [] }, { server: [], client: [] }, { server: {}, client: [client] },
    { server: [{ ...server, list: "items" }], client: [] }, { server: [{ ...server, fields: { id: 69 } }], client: [] },
    { server: [{ ...server, nested: { key: "points", rows: [{ x: 1 }] } }], client: [] }, { server: [{ ...server, group: 3 }], client: [] },
    { server: [{ ...area, anyMonster: "yes" }], client: [] }, { server: [], client: [{ ...client, layer: "terrain" }] },
    { server: [], client: [{ ...client, list: 1.5 }] }, { server: [], client: [{ ...client, name: null }] }, { server: [], client: [{ ...client, values: { x: 5 } }] },
  ])
    assert.equal(keptBody(bad), null, JSON.stringify(bad));
  // More rows than any copy made on a map page: not pasted as one edit of everything.
  assert.equal(keptBody({ server: [], client: Array.from({ length: MOST_KEPT_ROWS }, () => client) })?.client.length, MOST_KEPT_ROWS);
  assert.equal(keptBody({ server: [area], client: Array.from({ length: MOST_KEPT_ROWS }, () => client) }), null);
});

test("the wiring: the side's actions, the report, the ghost, the import and the kept copy are the ones the page uses", () => {
  const panel = read("src/features/servermap/library/PlacePanel.tsx"), side = read("src/features/servermap/library/ItemSide.tsx");
  const page = read("src/features/servermap/MapPage.tsx"), tools = read("src/features/servermap/tools/useMapTools.ts");
  // Find all references, replace selected, batch replacement and the maps that name a file are the side's buttons.
  assert.match(side, /acts\.take\(mine\)/);
  assert.match(side, /replaceOps\(doc, kind, rows, item\.name\)/);
  assert.match(side, /acts\.write\(withOps\(read, made\.ops\), about\(made\.rows\)\)/);
  assert.match(side, /libraryApi\.maps\(archiveId, kind\.list, item\.name\)/);
  // The page hands the side the rows chosen, the choosing and one undo step, and gives the keys back to the map.
  assert.match(page, /acts=\{\{ picks: libraryPicks, take: \(rows\) => \(focusMap\(\), void t\.take\(rows\.map\(clientPick\)\)\), write: \(next, about\) => \(focusMap\(\), t\.write\(\[\], next, about\)\) \}\}/);
  // The replace is drawn where every other edit of the client's map is.
  assert.match(read("src/features/legacy/move3d.ts"), /if \(op\.op === "replace"\) \{[^}]*out = withReplaced\(out, op\);/);
  assert.match(read("src/features/servermap/atmosphere/atmosphere.ts"), /op\.op === "replace"\) out = withReplacedSound\(out, op\)/);
  // The report takes the list's place, and is the same reading the outliner's missing-file marks use.
  assert.match(panel, /docked && report && p\.doc \? \(/);
  assert.match(read("src/features/servermap/library/MissingReport.tsx"), /useMissingFiles\(archiveId, doc\)/);
  // The ghost is drawn for what is chosen and for what is dragged, where a placement would be written.
  const place = read("src/features/servermap/library/usePlace.ts"), ghost = read("src/features/servermap/library/useGhost.ts");
  assert.match(place, /useGhost\(\{/);
  assert.ok(/host\.addEventListener\("pointermove", move\)/.test(ghost) && /host\.addEventListener\("dragover", over\)/.test(ghost) && /stage\.scene\.add\(ghost\)/.test(ghost));
  assert.match(ghost, /if \(s\.ghost && s\.scene\) s\.scene\.remove\(s\.ghost\);\s*s\.free\?\.\(\);/);
  // Only the reading asked for last is shown: one that comes late is freed, also when the same item was chosen again.
  assert.match(ghost, /if \(state\.current\.asked !== asked \|\| !stage\) return free\(\);/);
  // The import is the Stamps panel's own, and what it made is listed at once.
  assert.match(panel, /pickAndImport\(p\.map, importList\)/);
  assert.match(read("src/features/servermap/stamps/useStamps.ts"), /pickAndImport\(l\.map, list\)/);
  // A copy is kept by the studio, read back whole, and pasted by its names as a copy of another map is.
  assert.match(tools, /clipApi\.set\(from, body, left\)/);
  assert.match(tools, /const body = c && keptBody\(c\.rows\);/);
  assert.match(tools, /pasteOther\(Promise\.resolve\(\{ body: keptClip\.body, left: keptClip\.left \}\), ground\)/);
  assert.match(tools, /canPaste: \(\) => clip !== null \|\| keptClip !== null/);
});
