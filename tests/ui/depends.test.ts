// What a map needs and what needs each thing: the model files its rows name, their textures, and the picture of one.
import assert from "node:assert/strict";
import { test } from "node:test";
import { factsOf, factsWords, graphOf, layoutOf, mapLines, mapWords, modelKey, modelsShown, namedModels, pictureOf, texturesShown } from "../../src/features/servermap/proof/depends.ts";
import { KINDS } from "../../src/features/servermap/library/library.ts";

const placed = (names: string[], rows: number[]) => ({ names, rows: rows.map((index) => ({ index })) });
const doc = {
  placements: [placed(["House.smod", "Tower.smod"], [0, 0, 1, 0]), placed(["rock.smod"], [0]), placed([], []), placed([], []), placed([], []), placed([], []), placed([], [])],
  objects: [{ model: "ladder.smod" }, { model: "HOUSE.SMOD" }],
  musicZones: [], musicAssets: [], sounds: [], soundAssets: [], effects: [],
} as never;
const tex = (path: string, there = true) => ({ name: path.split("\\").pop() ?? path, path, there });
const buildings = KINDS[0], shapes = KINDS[1], objects = KINDS.find((k) => k.id === "objects")!;

test("the model files a map names, by kind, each with its rows", () => {
  const named = namedModels(doc);
  assert.deepEqual(named.map((n) => [n.kind.id, n.name, n.rows]), [
    ["buildings", "House.smod", [0, 1, 3]],
    ["objects", "HOUSE.SMOD", [1]],
    ["objects", "ladder.smod", [0]],
    ["shapes", "rock.smod", [0]],
    ["buildings", "Tower.smod", [2]],
  ]);
  // The same name in another kind's list is another file: each kind has its own folder.
  assert.notEqual(modelKey(buildings, "house.smod"), modelKey(objects, "house.smod"));
  assert.equal(modelKey(buildings, "House.smod"), modelKey(buildings, "HOUSE.SMOD"));
});

const answers = new Map([
  [modelKey(buildings, "house.smod"), { file: "Entity\\Building\\House.smod", there: true, problem: null, textures: [tex("Entity\\Texture\\wall.dds"), tex("Entity\\Texture\\roof.dds", false)] }],
  [modelKey(buildings, "tower.smod"), { file: "Entity\\Building\\Tower.smod", there: true, problem: null, textures: [tex("Entity\\Texture\\WALL.DDS")] }],
  [modelKey(shapes, "rock.smod"), { file: "Entity\\Shape\\rock.smod", there: false, problem: null, textures: [] }],
  [modelKey(objects, "ladder.smod"), { file: "Entity\\Object\\ladder.smod", there: true, problem: "the file ends early", textures: [] }],
]);

test("textures are shared by the models that name them, and what is missing or unread is counted", () => {
  const g = graphOf(namedModels(doc), answers);
  assert.deepEqual([...g.textures.values()].map((t) => [t.label, t.there, t.models.length]), [["Entity\\Texture\\wall.dds", true, 2], ["Entity\\Texture\\roof.dds", false, 1]]);
  const f = factsOf(g);
  assert.deepEqual(f, { models: 5, asked: 4, rows: 7, textures: 2, missingModels: 1, unread: 1, missingTextures: 1, unnamed: 0, shared: 1 });
  // One model is not answered yet: nothing is claimed of the whole.
  assert.match(factsWords(f), /^7 rows of this map name 5 model files\. Reading what they need: 4 of 5…$/);
  const all = new Map(answers).set(modelKey(objects, "house.smod"), { file: "Entity\\Object\\HOUSE.SMOD", there: true, problem: null, textures: [] });
  assert.equal(
    factsWords(factsOf(graphOf(namedModels(doc), all))),
    "7 rows of this map name 5 model files, which name 2 textures; 1 texture is named by more than one model. Not in the client: 1 model file is and 1 texture is not there. 1 model file was not read or not looked for, so their textures are not known.",
  );
  assert.equal(factsWords(factsOf(graphOf([], new Map()))), "This map names no model file.");
});

test("the lists are filtered by name, by what is missing, and by what is shared", () => {
  const g = graphOf(namedModels(doc), answers);
  assert.deepEqual(modelsShown(g, "", "missing").map((m) => m.name), ["House.smod", "ladder.smod", "rock.smod"]);
  assert.deepEqual(modelsShown(g, "", "shared").map((m) => m.name), ["House.smod", "Tower.smod"]);
  assert.deepEqual(modelsShown(g, "TOW", "all").map((m) => m.name), ["Tower.smod"]);
  assert.deepEqual(texturesShown(g, "", "all").map((t) => t.label), ["Entity\\Texture\\wall.dds", "Entity\\Texture\\roof.dds"]);
  assert.deepEqual(texturesShown(g, "", "missing").map((t) => t.label), ["Entity\\Texture\\roof.dds"]);
  assert.deepEqual(texturesShown(g, "roof", "shared"), []);
});

test("the picture of a model has what names it on the left and its textures on the right; a texture's has its models", () => {
  const g = graphOf(namedModels(doc), answers);
  const house = pictureOf(g, { kind: "model", key: modelKey(buildings, "house.smod") }, ["world\\1.wld", "world\\18.wld"])!;
  assert.equal(house.centre.text, "House.smod");
  assert.deepEqual(house.neededBy.map((b) => b.text), ["This map: 3 rows", "world\\1.wld", "world\\18.wld"]);
  assert.deepEqual(house.needs.map((b) => [b.text, b.tone, b.to?.kind]), [["wall.dds", "plain", "texture"], ["roof.dds", "missing", "texture"]]);
  const wall = pictureOf(g, house.needs[0].to!, null)!;
  assert.deepEqual(wall.neededBy.map((b) => b.text), ["House.smod (3 rows)", "Tower.smod (1 row)"]);
  assert.equal(wall.needs.length, 0);
  assert.equal(pictureOf(g, { kind: "model", key: "no|such" }, null), null);
  // More than are drawn: the count says the rest.
  const maps = Array.from({ length: 30 }, (_, i) => `world\\${i}.wld`);
  const crowded = pictureOf(g, { kind: "model", key: modelKey(buildings, "house.smod") }, maps, 5)!;
  assert.equal(crowded.neededBy.length, 5);
  assert.equal(crowded.moreNeededBy, 26);

  const l = layoutOf(house, 600);
  assert.equal(l.height, 3 * 22);
  assert.deepEqual(l.left.map((b) => b.y), [0, 22, 44]);
  assert.deepEqual(l.right.map((b) => b.y), [11, 33]);
  assert.equal(l.centre.y, 22);
  assert.ok(l.left[0].x + l.boxW < l.centre.x && l.centre.x + l.boxW < l.right[0].x);
});

test("the Build menu opens the dependencies, as a window of the proof tools", async () => {
  const { readFileSync } = await import("node:fs");
  assert.match(readFileSync("src/features/servermap/MapPage.tsx", "utf8"), /win\("Dependencies of the models", "proof", "depends"\)/);
  const tools = readFileSync("src/features/servermap/proof/ProofTools.tsx", "utf8");
  assert.match(tools, /open === "depends" \? DependsPanel/);
  assert.match(readFileSync("src-tauri/src/lib.rs", "utf8"), /legacy_art_textures::legacy_art_depends,/);
});

test("what the map itself names beside its models: terrain textures by slot, the effect file and what its rows draw with, music and sounds", () => {
  const used = (name: string, path: string, there = true) => ({ name, path, there });
  const needs = {
    terrain: [{ slots: [0, 2], name: "grass.tga", path: "Terrain\\Detail\\grass.dds", there: true }, { slots: [1], name: "rock.tga", path: "Terrain\\Detail\\rock.dds", there: false }],
    effect: { file: used("0.eft", "Effect\\0.eft"), problem: null, noSequence: [5], textures: [used("fog.dds", "Effect\\DDS\\fog.dds")], meshes: [used("ring.3DE", "Effect\\3DE\\ring.3DE", false)] },
    music: [used("town.wav", "Sound\\Back\\town.wav")],
    sounds: [used("step.wav", "Sound\\step.wav")],
  };
  assert.deepEqual(mapLines(needs).map((l) => [l.what, l.path, l.by, l.there]), [
    ["Terrain", "Terrain\\Detail\\grass.dds", "slots 0, 2", true],
    ["Terrain", "Terrain\\Detail\\rock.dds", "slot 1", false],
    ["Effect", "Effect\\0.eft", "the map's effect file", true],
    ["Effect", "Effect\\DDS\\fog.dds", "a texture its effect rows draw with", true],
    ["Effect", "Effect\\3DE\\ring.3DE", "a mesh its effect rows draw with", false],
    ["Music", "Sound\\Back\\town.wav", "a music name", true],
    ["Sound", "Sound\\step.wav", "a sound name", true],
  ]);
  assert.equal(mapWords(needs), "Beside its models this map names 7 files: 2 terrain textures, its effect file with 1 texture and 1 mesh, 1 music file and 1 sound file. 2 are not in the client. The effect file has no sequence 5, which the map's effect rows name.");
  const none = { terrain: [], effect: null, music: [], sounds: [] };
  assert.equal(mapWords(none), "Beside its models this map names no file.");
  assert.equal(mapWords({ ...none, terrain: [needs.terrain[0]!] }), "Beside its models this map names 1 file: 1 terrain texture, no effect file, 0 music files and 0 sound files. The client has every one of them.");
  assert.equal(mapWords({ ...none, effect: { ...needs.effect, problem: "it is cut short", noSequence: [], textures: [], meshes: [] } }).endsWith("The effect file does not read (it is cut short), so what its rows draw with is not known."), true);
});
