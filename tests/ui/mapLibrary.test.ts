// The Place panel (servermap/library): the client's art by kind, searched and filtered by "on this map" and "in N
// maps"; the edit that places one on the ground and the row it makes; effects, music zones and sounds drawn as the
// backend adds them, so the tools take them at once. The rules are run; the panel reaches Tauri and WebGL, so its
// wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { readMapValue, type V3, type WorldDoc } from "../../src/features/world/mapModel.ts";
import { withMoves } from "../../src/features/legacy/move3d.ts";
import { atmosphereOf } from "../../src/features/servermap/atmosphere/atmosphere.ts";
import { withEffect, withSound } from "../../src/features/servermap/library/added.ts";
import { fileFits, fileItems, filtered, KINDS, mapsWords, namesHere, placedAt, rowsIn, sequenceItems, withOp, type Kind } from "../../src/features/servermap/library/library.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const v = (x: number, y: number, z: number): V3 => ({ x, y, z });
const kind = (id: string): Kind => KINDS.find((k) => k.id === id)!;
const place = { position: v(1, 2, 3), forward: v(0, 0, 1), up: v(0, 1, 0) };

function doc(): WorldDoc {
  const d = readMapValue("world", {}) as WorldDoc;
  return {
    ...d,
    placements: [{ names: ["house.smod", "Tower.smod"], rows: [{ index: 0, placement: place }] }, ...Array.from({ length: 6 }, () => ({ names: [], rows: [] }))],
    objects: [{ model: "ladder.smod", placement: place }],
    effects: [{ ...place, sequence: 3 }],
    musicAssets: ["field.wav"],
    musicZones: [{ minimum: v(0, 0, 0), maximum: v(10, 10, 10), angle: 0.5, asset: 0, originalValue: 7 }],
    soundAssets: ["bird.wav"],
    sounds: [{ asset: 0, center: v(6, 0, 6), radius: 3 }],
  };
}

test("every placement list, the objects, effects, music and sounds have a kind, each list once but VAni's two", () => {
  const lists = KINDS.map((k) => k.list);
  assert.deepEqual(lists, ["place0", "place1", "place2", "place3", "place4", "place5", "place6", "objects", "effects", "music", "sounds"]);
  assert.equal(kind("vani3").folder, kind("vani0").folder);
  // Music and sounds are offered from the folders the clients keep their maps' music and sound files in.
  assert.deepEqual([kind("music").folder, kind("sounds").folder], ["Sound\\Music", "Sound\\Back"]);
  assert.ok(fileFits({ category: "model", extension: "smod" }, "models"));
  assert.ok(fileFits({ category: "animation", extension: "VANI" }, "models"));
  assert.ok(!fileFits({ category: "texture", extension: "dds" }, "models"));
  assert.ok(fileFits({ category: "audio", extension: "wav" }, "audio") && !fileFits({ category: "model", extension: "smod" }, "audio"));
});

test("items say whether this map names them and in how many maps; search, filters and order", () => {
  const d = doc();
  const here = namesHere(d, kind("buildings"));
  assert.deepEqual([...here], ["house.smod", "tower.smod"]);
  assert.deepEqual([...namesHere(d, kind("effects"))], ["3"]);
  const items = fileItems([{ name: "House.smod", entry: 1 }, { name: "barn.smod", entry: 2 }, { name: "sub\\tower.smod", entry: 3 }], here, { "house.smod": 4, "barn.smod": 1 });
  assert.deepEqual(items.map((i) => [i.here, i.maps]), [[true, 4], [false, 1], [false, 0]]);
  // Not counted yet: no number.
  assert.equal(fileItems([{ name: "a.smod", entry: 1 }], here, undefined)[0]!.maps, null);
  assert.deepEqual(filtered(items, { text: "", here: false, least: 0 }).map((i) => i.name), ["House.smod", "barn.smod", "sub\\tower.smod"]);
  assert.deepEqual(filtered(items, { text: "", here: true, least: 0 }).map((i) => i.name), ["House.smod"]);
  assert.deepEqual(filtered(items, { text: "", here: false, least: 1 }).map((i) => i.name), ["House.smod", "barn.smod"]);
  assert.deepEqual(filtered(items, { text: "SUB tow", here: false, least: 0 }).map((i) => i.name), ["sub\\tower.smod"]);
  assert.deepEqual(sequenceItems(["fire", ""], new Set(["1"])).map((i) => [i.name, i.label, i.here]), [["0", "0: fire", false], ["1", "Sequence 1", true]]);
  assert.deepEqual([mapsWords(null), mapsWords(0), mapsWords(1), mapsWords(5)], [null, "in no map", "in 1 map", "in 5 maps"]);
});

test("a model placed on the ground is one add after the last, and its new row is the one selected", () => {
  const d = doc(), at = { x: 10.5, y: 4, z: -2 };
  const item = { name: "barn.smod", label: "barn.smod", entry: 2, here: false, maps: 1 };
  const { op, sel } = placedAt(d, kind("buildings"), item, at);
  assert.deepEqual(op, { op: "add", list: "place0", name: "barn.smod", like: null, place: [10.5, 4, -2, 0, 0, 1, 0, 1, 0] });
  assert.deepEqual(sel, { layer: "pl:0", row: 1 });
  const next = withOp("sha", op)({ base: null, ops: [] });
  assert.equal(next.base, "sha");
  const drawn = withMoves(d, next.ops);
  assert.deepEqual(drawn.placements[0]!.names, ["house.smod", "Tower.smod", "barn.smod"]);
  assert.deepEqual(drawn.placements[0]!.rows[1], { index: 2, placement: { position: v(10.5, 4, -2), forward: v(0, 0, 1), up: v(0, 1, 0) } });
  // A ladder goes to the objects; the next row of each list is counted from the map with the tab's edits.
  assert.deepEqual(placedAt(d, kind("objects"), { ...item, name: "rope.smod" }, at).sel, { layer: "objects", row: 1 });
  assert.equal(rowsIn(drawn, kind("buildings")), 2);
});

test("an effect is drawn as the backend adds it and moves with the tools at once", () => {
  const d = doc(), item = { name: "5", label: "5: fire", entry: null, here: false, maps: null };
  const { op, sel } = placedAt(d, kind("effects"), item, { x: 1, y: 2, z: 3 });
  assert.deepEqual(sel, { layer: "effects", row: 1 });
  const moved = withMoves(d, [op, { op: "set", list: "effects", row: 1, column: "x", value: "9" }]);
  assert.deepEqual(moved.effects[1], { position: v(9, 2, 3), forward: v(0, 0, 1), up: v(0, 1, 0), sequence: 5 });
  // Not a sequence's number: refused, as the backend refuses it.
  assert.equal(withEffect(d, { ...op, name: "fire" } as typeof op), d);
  assert.equal(withEffect(d, { ...op, place: [Number.NaN, 0, 0, 0, 0, 1, 0, 1, 0] } as typeof op), d);
});

test("a sound and a music zone copy the last row's radius and size, and a new name goes after the last", () => {
  const d = doc(), at = { x: 3, y: 1, z: 2 };
  const sound = placedAt(d, kind("sounds"), { name: "wind.wav", label: "wind.wav", entry: 9, here: false, maps: 0 }, at);
  assert.equal((sound.op as { like: number | null }).like, 0);
  const music = placedAt(d, kind("music"), { name: "FIELD.wav", label: "FIELD.wav", entry: 8, here: true, maps: 3 }, at);
  const out = atmosphereOf(d, [sound.op, music.op, { op: "set", list: "music", row: 1, column: "maxX", value: "20" }]);
  assert.deepEqual(out.soundAssets, ["bird.wav", "wind.wav"]);
  assert.deepEqual(out.sounds[1], { asset: 1, center: v(3, 1, 2), radius: 3 });
  assert.deepEqual(out.musicAssets, ["field.wav"]);
  // As added_tests.rs: row 0's 10 x 10 box centred on the spot, its heights, angle and value; then resized.
  assert.deepEqual(out.musicZones[1], { minimum: v(-2, 0, -3), maximum: v(20, 10, 7), angle: 0.5, asset: 0, originalValue: 7 });
  // And moved by the tools: the sound's place is a lane of withMoves.
  const moved = withMoves(out, [sound.op, { op: "set", list: "sounds", row: 1, column: "z", value: "8" }]);
  assert.equal(moved.sounds[1]!.center.z, 8);
  assert.equal(moved.sounds.length, 2, "withMoves leaves the sound's add to the atmosphere");
  // Without a row to copy: the backend's plain size.
  const empty = { ...d, musicZones: [], sounds: [] };
  const fresh = withSound(empty, { op: "add", list: "music", name: "town.mp3", like: null, place: [3, 1, 2, 0, 0, 1, 0, 1, 0] });
  assert.deepEqual([fresh.musicZones[0]!.minimum, fresh.musicZones[0]!.maximum], [v(-29, -49, -30), v(35, 201, 34)]);
  assert.equal(withSound(empty, { op: "add", list: "sounds", name: "x.wav", like: null, place: [0, 0, 0, 0, 0, 1, 0, 1, 0] }).sounds[0]!.radius, 10);
  assert.equal(withSound(d, { op: "add", list: "sounds", name: "", like: null }), d);
});

test("the panel is on the map tab's 3D view and the .wld page's, loaded when they are, and its lists when it opens", () => {
  const page = read("src/features/servermap/MapPage.tsx"), wld = read("src/features/legacy/LegacyMap3D.tsx");
  assert.match(page, /const PlacePanel = lazy\(\(\) => import\("\.\/library\/PlacePanel"\)\)/);
  assert.match(page, /<PlacePanel[\s\S]*edit=\{cp\.mv\.edit\}[\s\S]*select=\{\(s\) => \(cp\.choose\(s\)/);
  assert.match(wld, /const PlacePanel = lazy\(\(\) => import\("\.\.\/servermap\/library\/PlacePanel"\)\)/);
  const panel = read("src/features/servermap/library/PlacePanel.tsx");
  assert.match(panel, /if \(!open \|\| use\) return;/);
  assert.match(read("src/features/servermap/library/ItemTile.tsx"), /IntersectionObserver/);
  const thumbs = read("src/features/servermap/library/thumbs.ts");
  assert.match(thumbs, /kept\.get\(sha\)/);
  assert.match(read("src-tauri/src/lib.rs"), /legacy_art::legacy_art_use/);
});
