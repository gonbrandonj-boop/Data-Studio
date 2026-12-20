// The studio view of an old client's map: where its models stand, how much grass is drawn and how the missing files are told.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { GRASS_MOST, missingText, modelsOf, placed, standing, stretched } from "../../src/features/servermap/clientModels.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const v = (x: number, y: number, z: number) => ({ x, y, z });
const at = (x: number, z: number) => ({ position: v(x, 0, z), forward: v(0, 0, 1), up: v(0, 1, 0) });
const doc = (lists: { names: string[]; rows: { index: number; placement: ReturnType<typeof at> }[] }[]) => ({ placements: lists, objects: [], field: true, layout: "" });

test("a placement is the game's basis with z negated; one with no direction is not drawn", () => {
  assert.deepEqual(placed(at(10, 20)), [1, 0, -0, 0, 0, 1, -0, 0, -0, -0, 1, 0, 10, 0, -20, 1]);
  assert.equal(placed({ position: v(0, 0, 0), forward: v(0, 0, 0), up: v(0, 1, 0) }), null);
  assert.equal(placed({ position: v(NaN, 0, 0), forward: v(0, 0, 1), up: v(0, 1, 0) }), null);
  // A body looks along (sin, cos) of its angle; its own z points out of its back.
  assert.deepEqual(standing([1, 2, 3], 0).slice(8, 11).map((n) => n + 0), [0, 0, -1]);
});

test("each file is read once for all its places, by its list's folder; grass is thinned to the most drawn", () => {
  const trees = { names: ["oak.3DO"], rows: [{ index: 0, placement: at(0, 0) }, { index: 0, placement: at(5, 5) }, { index: 3, placement: at(1, 1) }] };
  const grass = { names: ["g.3DO"], rows: Array.from({ length: GRASS_MOST * 2 + 1 }, () => ({ index: 0, placement: at(1, 1) })) };
  const models = modelsOf(doc([{ names: [], rows: [] }, { names: [], rows: [] }, trees, grass]));
  assert.deepEqual([...models.keys()], ["entity\\tree\\oak.3do", "entity\\grass\\g.3do"]);
  assert.equal(models.get("entity\\tree\\oak.3do")!.get("tree")!.length, 2 * 16, "the name out of range is left out");
  assert.ok(models.get("entity\\grass\\g.3do")!.get("grass")!.length / 16 <= GRASS_MOST);
});

test("a ground texture is stretched to one size and drawn solid; the missing files are counted by kind", () => {
  const out = stretched(new Uint8Array([10, 20, 30, 0]), 1, 1);
  assert.equal(out.length, 256 * 256 * 4);
  assert.deepEqual([...out.slice(-4)], [10, 20, 30, 255]);
  assert.equal(missingText(["Entity\\Tree\\oak.3DO", "Terrain\\detail\\rock.dds is not in this client", "a.dds: bad"]), "1 model and 2 textures are missing");
  assert.equal(missingText(["Entity\\Tree\\oak.3DO"]), "1 model is missing");
  // A motion file is not a model, and a model whose frames did not read is drawn: neither is called a missing model.
  assert.equal(missingText(["entity\\mani\\wheel.mani", "entity\\mani\\lift.mani: it is not a motion the client reads", "Entity\\Tree\\oak.3DO", "a.dds: bad"]), "1 model, 2 motions and 1 texture are missing");
  assert.equal(missingText(["entity\\vani\\flag.vani: its frames: its 9000 frames are more than a picture plays"]), "1 vertex model stands on its first frame");
  assert.equal(missingText(["Entity\\Tree\\oak.3DO", "a.vani: its frames: x", "b.vani: its frames: y"]), "1 model is missing; 2 vertex models stand on their first frame");
  assert.equal(missingText(["the coverage textures of 1.wld: bad", "Entity\\Tree\\oak.3DO"]), "1 model and 1 other thing are missing");
  // A reason that names a picture does not make a model a texture.
  assert.equal(missingText(["Entity\\Tree\\oak.3DO: its skin oak.dds is cut short", "entity\\mani\\a.mani: not like b.png"]), "1 model and 1 motion are missing");
});

test("the .wld page's 3D view draws an old client's textures, models and NPCs, Textures first", () => {
  const view = read("src/features/world/map3d.tsx");
  assert.match(view, /useState<"textures" \| "materials" \| "heights">\(client \? "textures" : "materials"\)/);
  assert.match(view, /groundLook=\{colorMode === "textures" \? drawn\.look : null\}/);
  assert.match(read("src/features/legacy/LegacyMap3D.tsx"), /client=\{\{ archiveId, entry \}\}/);
  const draw = read("src/features/world/clientDraw.ts");
  assert.match(draw, /mapsApi\.groundTextures\(client\.archiveId, client\.entry\)/);
  assert.match(draw, /placeModels\(client\.archiveId, latest\.current, groupOf, own, miss, stop\.signal,/);
  assert.match(draw, /\.load\(client\.archiveId, \[\], npcs, own, stop\.signal, draw\)/);
  // The NPCs are drawn again when their rows change, the placed models not.
  assert.match(draw, /\[client\?\.archiveId, client\?\.entry, extra, handle, again, npcRows\]\);/);
  assert.match(draw, /\[client\?\.archiveId, client\?\.entry, placed, groupOf, handle, again\]\);/);
  // What a reading hands over after the drawing was freed is freed at once.
  assert.match(read("src/features/servermap/clientScene.ts"), /own: \(x\) => \(freed \? x\.dispose\(\) : made\.add\(x\), x\)/);
  for (const command of ["legacy_map_ground_textures", "legacy_map_files", "legacy_map_creatures"]) assert.match(read("src-tauri/src/lib.rs"), new RegExp(`commands::legacy_map_draw::${command},`));
});
