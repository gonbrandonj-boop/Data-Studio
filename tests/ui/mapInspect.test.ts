// The Details panel's Materials and References (servermap/inspect.ts): the file a client row names, the rows that name
// the same, how its textures are read and which the client has, and what a server row refers to. The rules are run;
// the sections reach React and Tauri, so their wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import type { RefView, ServerMapView } from "../../src/lib/api";
import { readMapValue, type V3, type WorldDoc } from "../../src/features/world/mapModel.ts";
import { assetIndex, assetLines, fileMissing, fileOf, fileWord, filesNamed, mapsUsing, materialPlan, materialsOf, placeRefs, rowRefs, rowsLike, sequenceSlots } from "../../src/features/servermap/inspect.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const v = (x: number, y: number, z: number): V3 => ({ x, y, z });
const placement = { position: v(1, 2, 3), forward: v(0, 0, 1), up: v(0, 1, 0) };
const row = (index: number) => ({ index, placement });

function doc(): WorldDoc {
  return {
    ...(readMapValue("world", {}) as WorldDoc),
    // Two names of one file (case apart), and a row whose number is outside the names.
    placements: [{ names: ["house.smod", "Tower.smod", "HOUSE.SMOD"], rows: [row(0), row(1), row(2), row(9)] }, { names: ["sub/rock.smod"], rows: [row(0)] }],
    maniRows: [{ building: 1, animation: 0, placement }],
    objects: [{ model: "ladder.smod", placement }, { model: "Ladder.SMOD", placement }, { model: "", placement }],
    effectFile: "map7.eft",
    effects: [{ ...placement, sequence: 3 }, { ...placement, sequence: 3 }, { ...placement, sequence: 4 }],
    musicAssets: ["field.wav"],
    musicZones: [{ minimum: v(0, 0, 0), maximum: v(1, 1, 1), angle: 0, asset: 0, originalValue: 0 }, { minimum: v(0, 0, 0), maximum: v(1, 1, 1), angle: 0, asset: 0xffffffff, originalValue: 0 }],
    soundAssets: ["bird.wav"],
    sounds: [{ asset: 0, center: v(6, 0, 6), radius: 3 }],
    soundZones: [{ minimum: v(0, 0, 0), maximum: v(1, 1, 1), sounds: [0] }],
    portals: [{ minimum: v(0, 0, 0), maximum: v(4, 4, 2), radius: 1, destinationMap: 7, faction: 2, destination: v(1, 2, 3) }],
    npcs: [{ type: 1, id: 5, position: v(9, 0, 9) }, { type: 1, id: 5, position: v(8, 0, 8) }, { type: 2, id: 5, position: v(7, 0, 7) }],
  };
}
const sel = (layer: string, r = 0) => ({ layer, row: r });
const use = { maps: 40, unread: ["world\\9.wld: short"], lists: { place0: { "house.smod": 3 }, music: { "field.wav": 1 } } };

test("a row's file is its list's name under its kind's folder; a row that names nothing has none", () => {
  const d = doc();
  assert.deepEqual(fileOf(d, sel("pl:0")), { kind: "model", path: "Entity\\Building\\house.smod", use: { list: "place0", name: "house.smod" } });
  assert.deepEqual(fileOf(d, sel("pl:1")), { kind: "model", path: "Entity\\Shape\\sub\\rock.smod", use: { list: "place1", name: "sub/rock.smod" } }, "the path with the client's separators, the count under the map's own name");
  assert.deepEqual(fileOf(d, sel("objects", 1)), { kind: "model", path: "Entity\\Object\\Ladder.SMOD", use: { list: "objects", name: "ladder.smod" } });
  assert.deepEqual(fileOf(d, sel("mani")), { kind: "model", path: "Entity\\Building\\Tower.smod", use: { list: "place0", name: "tower.smod" } }, "a MANI row's building is list 0's");
  assert.deepEqual(fileOf(d, sel("effects", 2)), { kind: "effect", path: "Effect\\map7.eft", sequence: 4, use: null });
  assert.deepEqual(fileOf(d, sel("music")), { kind: "audio", path: "field.wav", use: { list: "music", name: "field.wav" } }, "no folder is claimed for a sound");
  assert.deepEqual(fileOf(d, sel("sounds")), { kind: "audio", path: "bird.wav", use: { list: "sounds", name: "bird.wav" } });
  for (const none of [sel("pl:0", 3), sel("pl:0", 4), sel("pl:5"), sel("objects", 2), sel("music", 1), sel("portals"), sel("npcs"), sel("soundZones"), sel("pl:0", -1), sel("pl:0", 0.5)]) assert.equal(fileOf(d, none), null, JSON.stringify(none));
  assert.equal(fileOf({ ...d, effectFile: "" }, sel("effects")), null, "no effect file, no file");
});

test("the rows that name the same file are counted whatever the case of the name; a row that names nothing counts none", () => {
  const d = doc();
  assert.equal(rowsLike(d, sel("pl:0")), 2, "house.smod and HOUSE.SMOD are one file");
  assert.equal(rowsLike(d, sel("pl:0", 1)), 1);
  assert.equal(rowsLike(d, sel("pl:0", 3)), 0, "a number outside the names");
  assert.equal(rowsLike(d, sel("objects")), 2);
  assert.equal(rowsLike(d, sel("objects", 2)), 0, "an empty name");
  assert.equal(rowsLike(d, sel("effects")), 2, "the same sequence");
  assert.equal(rowsLike(d, sel("npcs")), 2, "the same type and id");
  assert.equal(rowsLike(d, sel("music", 1)), 0, "no music");
  assert.equal(rowsLike(d, sel("portals")), 0);
});

test("a model's textures are read from its file, an effect's from its sequence, an NPC's from its look; the rest say why none", () => {
  const d = doc();
  assert.deepEqual(materialPlan(d, sel("pl:0")), { read: "model", path: "Entity\\Building\\house.smod" });
  assert.deepEqual(materialPlan(d, sel("mani")), { read: "model", path: "Entity\\Building\\Tower.smod" });
  assert.deepEqual(materialPlan(d, sel("effects")), { read: "effect", path: "Effect\\map7.eft", sequence: 3 });
  assert.deepEqual(materialPlan(d, sel("npcs", 2)), { read: "npc", type: 2, id: 5 });
  for (const layer of ["music", "sounds", "soundZones"]) assert.deepEqual(materialPlan(d, sel(layer)), { read: null, why: "Music and sounds have no textures." }, layer);
  assert.deepEqual(materialPlan(d, sel("music", 1)), { read: null, why: "Music and sounds have no textures." }, "a zone of no music too");
  assert.match((materialPlan({ ...d, effectFile: "" }, sel("effects")) as { why: string }).why, /names no effect file/);
  for (const none of [sel("portals"), sel("pl:0", 3), sel("npcs", 9), sel("effects", 9)]) assert.match((materialPlan(d, none) as { why: string }).why, /names no model/, JSON.stringify(none));
});

const ref = (name: string, path: string | null, entry: number | null, problem: string | null = null): RefView => ({ name, path, problem, resolved: entry === null ? null : { archiveId: 1, entry }, entryName: null }) as RefView;

test("each texture file is one row that says whether the client has it; an effect's are its sequence's only", () => {
  const textures = [ref("wall.dds", "Entity\\Texture\\wall.dds", 4), ref("roof.dds", "Entity\\Texture\\roof.dds", null), ref("WALL.DDS", "entity\\texture\\WALL.dds", 4), ref("b?d", null, null, "a name the studio cannot spell")];
  assert.deepEqual(materialsOf(textures), [
    { name: "wall.dds", path: "Entity\\Texture\\wall.dds", found: true, why: null },
    { name: "roof.dds", path: "Entity\\Texture\\roof.dds", found: false, why: null },
    { name: "b?d", path: null, found: false, why: "a name the studio cannot spell" },
  ]);
  assert.deepEqual(materialsOf(textures, [1, 7]).map((m) => m.name), ["roof.dds"], "a number outside the list is no file");
  assert.deepEqual(materialsOf([]), []);
  // Sequence 1 starts emitters 0 and 2; emitter 2 steps through textures 3, 1 and one outside the file's list.
  const effect = { kind: "effect", records: [{ textureFrames: [1] }, { textureFrames: [0] }, { textureFrames: [3, 1, null] }], sequences: [{ entries: [] }, { entries: [{ effectId: 0 }, { effectId: 2 }, { effectId: 8 }] }] };
  assert.deepEqual(sequenceSlots(effect, 1), [1, 3]);
  assert.deepEqual(sequenceSlots(effect, 0), [], "a sequence of no emitter draws with none");
  for (const none of [2, -1, 0.5, NaN]) assert.equal(sequenceSlots(effect, none), null, String(none));
  assert.equal(sequenceSlots(null, 0), null);
  assert.equal(sequenceSlots({ kind: "threeDe" }, 0), null, "a file with no sequences");
});

test("a client row's references: its file, the rows of this map that name it, and the client's maps that do", () => {
  const d = doc();
  assert.deepEqual(placeRefs(d, sel("pl:0"), use), {
    all: true,
    lines: [
      { label: "File", value: "Entity\\Building\\house.smod" },
      { label: "On this map", value: "2 rows", title: "The rows of its kind on this map that name the same" },
      { label: "In the client", value: "in 3 maps", title: "Counted over the client's 40 maps; 1 more could not be read" },
    ],
  });
  const tower = placeRefs(d, sel("pl:0", 1), use);
  assert.equal(tower.all, false, "nothing else to choose");
  assert.deepEqual(tower.lines.slice(1).map((l) => l.value), ["this row only", "in no map"], "a name the count does not hold is in no map");
  assert.equal(placeRefs(d, sel("objects"), use).all, true);
  // Still counted, or not countable: the words given are said, never a number.
  assert.equal(placeRefs(d, sel("pl:0"), "counting the client's maps…").lines[2]!.value, "counting the client's maps…");
  const effect = placeRefs(d, sel("effects"), use);
  assert.deepEqual(effect.lines.map((l) => [l.label, l.value]), [["File", "Effect\\map7.eft, sequence 3"], ["On this map", "2 rows"], ["In the client", "not counted"]]);
  assert.equal(effect.all, false, "the page's Choose all like this takes every effect, not this sequence's");
  assert.deepEqual(placeRefs(d, sel("music"), use).lines.map((l) => [l.label, l.value]), [["Name", "field.wav"], ["On this map", "this row only"], ["In the client", "in 1 map"]]);
  assert.deepEqual(placeRefs(d, sel("npcs"), use).lines.map((l) => [l.label, l.value]), [["NPC", "type 1, id 5"], ["On this map", "2 rows"]]);
  assert.deepEqual(placeRefs(d, sel("portals"), use), { lines: [], all: false });
  assert.equal(mapsUsing(fileOf(d, sel("pl:0")), use), 3);
  assert.equal(mapsUsing(fileOf(d, sel("effects")), use), null);
  assert.equal(mapsUsing(null, use), null);
});

test("a server row's references come from the view the page holds", () => {
  const mark = { x: 1, y: 2, z: 3 }, npc = (kind: number, id: number, text: string) => ({ ...mark, text, angle: 0, guard: false, path: [], kind, id });
  const box = { x0: 0, z0: 0, x1: 1, z1: 1, y0: 0, y1: 1 };
  const view = {
    size: 1024, number: 7, editable: [], issues: [], respawns: [], ladders: [], named: [],
    npcs: [npc(1, 5, "Merchant Ann"), npc(1, 5, "Merchant Ann"), npc(2, 9, "type 2, id 9")],
    areas: [{ text: "Wolf, Boar", box, count: 6, monsters: [[2, 11], [3, 11], [1, 12]] }, { text: "Wolf", box, count: 1, monsters: [[1, 11]] }, { text: "no monsters", box, count: 0, monsters: [] }],
    portals: [{ ...mark, text: "to Iris (map 2), any level" }],
  } as unknown as ServerMapView;
  assert.deepEqual(rowRefs(view, "npcs", 0), [
    { label: "NPC", value: "type 1, id 5" }, { label: "Name", value: "Merchant Ann" },
    { label: "On this map", value: "2 rows", title: "The NPC rows of this map with this type and id" },
  ]);
  // The view's text is the numbers again when no name is known: that is not shown as a name.
  assert.equal(rowRefs(view, "npcs", 2)[1]!.value, "none known");
  assert.equal(rowRefs({ ...view, namesLate: true }, "npcs", 2)[1]!.value, "still being read");
  assert.equal(rowRefs({ ...view, namesFailed: "no client is linked" }, "npcs", 2)[1]!.value, "not read: no client is linked");
  assert.deepEqual(rowRefs(view, "monster_areas", 0).map((l) => [l.label, l.value]), [["Monsters", "Wolf, Boar"], ["Monster 11", "5 here, in 2 of 3 areas"], ["Monster 12", "1 here, in 1 of 3 areas"]]);
  assert.deepEqual(rowRefs(view, "monster_areas", 2), [{ label: "Monsters", value: "no monsters" }]);
  assert.deepEqual(rowRefs(view, "portals", 0), [{ label: "Leads", value: "to Iris (map 2), any level" }]);
  for (const [list, r] of [["npcs", 9], ["monster_areas", 9], ["portals", 9], ["ladders", 0], ["respawn_areas", 0], ["named_areas", 0]] as const) assert.deepEqual(rowRefs(view, list, r), [], list);
});

test("the sections are mounted in the card and the panel, read with commands the studio has, and write nothing", () => {
  const sections = read("src/features/servermap/InspectSections.tsx");
  assert.match(read("src/features/servermap/ClientCard.tsx"), /\{inspect && <PlaceInspect \{\.\.\.inspect\} \/>\}/);
  assert.match(read("src/features/servermap/MapPanel.tsx"), /<RowRefs view=\{view\} list=\{list\} row=\{row\} \/>/);
  const page = read("src/features/servermap/MapPage.tsx");
  assert.match(page, /cardInspect = useMemo\(\(\) => \(cardSel && archiveId !== null && cardDoc \? \{ archiveId, doc: cardDoc, sel: cardSel, picks: cardPicks, onAll: cardDrawn \? cardLike : undefined \} : null\)/, "the page's own Choose all like this, the same object until what it reads changes");
  assert.match(page, /inspect=\{cardInspect\}/);
  assert.match(sections, /picks\.length === 1 && samePick\(picks\[0\]!, clientPick\(sel\)\)/, "offered only while that action would start from this place");
  assert.match(sections, /mapsApi\.files\(archiveId, \[plan\.path\]\)/, "the model or effect file is looked up in the client");
  assert.match(sections, /modelsApi\.effect\(archiveId, entry\)/);
  assert.match(sections, /modelsApi\.open\(archiveId, entry\)/);
  assert.match(sections, /mapsApi\.creatures\(archiveId, \[\], \[\(plan\.type << 16\) \| plan\.id\]\)/, "an NPC's look by the key the map draws it by");
  assert.match(sections, /api\.modelClose\(info\.modelId\)/, "the document opened to read them is closed");
  assert.match(sections, /libraryApi\.use\(archiveId\)/, "the library's own count of maps");
  assert.doesNotMatch(sections, /mapEditApi|setDraft|tableSet|tableInsert|tableRemove|<input/, "nothing is written");
});

// ---- the Details panel's lines on a row's file: its path, its number, whether the client has it ----
const audio = (name: string, music: boolean) => (music ? [`Sound\\Music\\${name}`, `Sound\\${name}`] : [`Sound\\${name}`]);
const known = (missing: string[] = [], isKnown = true, problem: string | null = null) => ({ missing: new Set(missing), known: isKnown, problem });

test("every file a map's rows can name is asked for once, by the layer whose names hold it", () => {
  const files = filesNamed(doc(), audio);
  const of = (layer: string) => files.filter((f) => f.layer === layer).map((f) => f.name);
  assert.deepEqual(of("pl:0"), ["house.smod", "tower.smod"], "two spellings of one file are one file");
  assert.deepEqual(of("objects"), ["ladder.smod"], "a row that names nothing asks for nothing");
  assert.deepEqual(files.find((f) => f.layer === "pl:1")?.paths, ["Entity\\Shape\\sub\\rock.smod"]);
  assert.deepEqual(files.find((f) => f.layer === "music")?.paths, ["Sound\\Music\\field.wav", "Sound\\field.wav"], "the paths looked in, in order");
  assert.deepEqual(files.find((f) => f.layer === "effects"), { layer: "effects", name: "", paths: ["Effect\\map7.eft"] });
  assert.equal(new Set(files.map((f) => fileWord(f.layer, f.name))).size, files.length, "each has its own word");
  assert.equal(filesNamed({ ...doc(), effectFile: "" }, audio).some((f) => f.layer === "effects"), false);
});

test("a row is missing its file when the client does not have it, or when a placed model's number names none", () => {
  const d = doc(), missing = new Set([fileWord("pl:0", "tower.smod"), fileWord("objects", "ladder.smod"), fileWord("sounds", "bird.wav")]);
  assert.deepEqual([0, 1, 2, 3].map((r) => fileMissing(d, "pl:0", r, missing)), [false, true, false, true], "row 3's number is outside the names");
  assert.equal(fileMissing(d, "mani", 0, missing), true, "a MANI row moves building 1 of list 0: the tower");
  assert.deepEqual([0, 1, 2].map((r) => fileMissing(d, "objects", r, missing)), [true, true, false], "a row that names nothing is missing nothing");
  assert.equal(fileMissing(d, "sounds", 0, missing), true);
  assert.deepEqual([fileMissing(d, "music", 0, missing), fileMissing(d, "music", 1, missing)], [false, false], "no music is the zone's own choice");
  assert.equal(fileMissing(d, "npcs", 0, missing), false, "an NPC names no file of the map");
  assert.equal(fileMissing(d, "effects", 0, new Set([fileWord("effects", "")])), true, "every effect row lacks the map's one effect file");
  assert.deepEqual([fileMissing(d, "pl:0", -1, missing), fileMissing(d, "pl:0", 99, missing), fileMissing(d, "pl:9", 0, missing)], [false, false, false]);
});

test("the number a row names its file by, and how many names its list has", () => {
  const d = doc();
  assert.deepEqual(assetIndex(d, sel("pl:0", 2)), { index: 2, of: 3, what: "name" });
  assert.deepEqual(assetIndex(d, sel("pl:0", 3)), { index: 9, of: 3, what: "name" }, "a number outside the names is said as it is");
  assert.deepEqual(assetIndex(d, sel("mani")), { index: 1, of: 3, what: "name" });
  assert.deepEqual(assetIndex(d, sel("music", 1)), { index: 0xffffffff, of: 1, what: "name" });
  assert.deepEqual(assetIndex(d, sel("sounds")), { index: 0, of: 1, what: "name" });
  assert.deepEqual(assetIndex(d, sel("effects", 2)), { index: 4, of: null, what: "sequence" });
  assert.deepEqual([assetIndex(d, sel("objects")), assetIndex(d, sel("portals")), assetIndex(d, sel("pl:0", 50))], [null, null, null], "an object holds its file's name itself");
});

test("the card's lines: the path, the number, and whether the client has the file, asked or not", () => {
  const d = doc();
  assert.deepEqual(assetLines(d, sel("pl:0", 1), known(), audio), { lacks: false, lines: [["Asset path", "Entity\\Building\\Tower.smod"], ["Asset index", "1 (the list has 3 names)"], ["Asset file", "in the client"]] });
  const gone = assetLines(d, sel("pl:0", 1), known([fileWord("pl:0", "tower.smod")]), audio);
  assert.deepEqual([gone.lacks, gone.lines.at(-1)], [true, ["Asset file", "NOT in the client"]]);
  const outside = assetLines(d, sel("pl:0", 3), known(), audio);
  assert.deepEqual([outside.lacks, outside.lines], [true, [["Asset index", "9 (the list has 3 names)"], ["Asset file", "none: its number is outside the list's names"]]]);
  assert.deepEqual(assetLines(d, sel("pl:0", 1), known([], false), audio).lines.at(-1), ["Asset file", "asking the client…"]);
  assert.deepEqual(assetLines(d, sel("pl:0", 1), known([], false, "the list could not be read"), audio).lines.at(-1), ["Asset file", "not asked: the list could not be read"]);
  assert.deepEqual(assetLines(d, sel("music"), known(), audio).lines[0], ["Asset path", "Sound\\Music\\field.wav  or  Sound\\field.wav"]);
  assert.deepEqual(assetLines(d, sel("music", 1), known(), audio), { lacks: false, lines: [["Asset index", `${0xffffffff} (the list has 1 name)`]] }, "no music: nothing is missing");
  assert.deepEqual(assetLines(d, sel("effects", 2), known(), audio).lines.slice(0, 2), [["Asset path", "Effect\\map7.eft"], ["Sequence", "4"]]);
  const noFile = assetLines({ ...d, effectFile: "" }, sel("effects"), known(), audio);
  assert.deepEqual([noFile.lines.at(-1), noFile.lacks], [["Asset file", "none: the map names no effect file"], true], "a sequence of no file lacks its file: the list's filter finds it");
  assert.deepEqual(assetLines(d, sel("objects"), known(), audio).lines, [["Asset path", "Entity\\Object\\ladder.smod"], ["Asset file", "in the client"]]);
  assert.deepEqual(assetLines(d, sel("portals"), known(), audio), { lines: [], lacks: false }, "a portal names no file");
});
