// A map's water and environment (servermap/water): the quad, the repeat and the frame the game draws from a layout, the
// fog it uses, the layout the tab's edits leave the map naming, and the edits the window makes. The rules are run; the
// window and the hook reach React, three.js and Tauri, so their wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { readMapValue, type WorldDoc } from "../../src/features/world/mapModel.ts";
import { atmosphereOf, numberTyped } from "../../src/features/servermap/atmosphere/atmosphere.ts";
import { opWords, redoStep, undoStep, type MapDraft, type MapOp } from "../../src/lib/legacy/mapEditApi.ts";
import { CUT_SHORT, readPictures } from "../../src/lib/legacy/waterApi.ts";
import { colourHex, type WaterShown } from "../../src/lib/legacy/waterOp.ts";
import {
  channel, colourBytes, colourTyped, cssOf, fogColourOp, fogHex, fogOf, frameAdded, frameAt, frameNamed, frameNameWhy, GAME_FOG, hexOf, intervalWhy, lastFrameGone, layoutOp, nameAsRead, setWords, skyPath,
  stepsARepeat, tileWhy, WATER_HEIGHT, waterColour, waterNamed, waterOp, waterPath, waterQuad, waterRepeats, waterSetOp, waterShown,
} from "../../src/features/servermap/water/water.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

function doc(): WorldDoc {
  return {
    ...(readMapValue("world", {}) as WorldDoc),
    water: "lake.wtr",
    skyClouds: ["dome.bmp", "low.tga", ""],
    colors: [{ x: 255, y: 255, z: 255 }, { x: 128, y: 128, z: 128 }, { x: 32, y: 19, z: 20 }],
    fogStart: 150,
    fogEnd: 200,
  };
}

test("the water is one quad at height 0, from 2048 steps before the map to three times its size", () => {
  assert.equal(WATER_HEIGHT, 0);
  assert.deepEqual(waterQuad(1024), { from: -2048, to: 3072 });
  assert.deepEqual(waterQuad(2048), { from: -2048, to: 6144 });
});

test("the texture repeats three map sizes over the tile size, so a repeat covers a little more than the tile", () => {
  assert.equal(waterRepeats(1024, 64), 48);
  assert.equal(waterRepeats(2048, 128), 48);
  assert.equal(waterRepeats(1024, 0), 0, "no tile size, no repeat");
  assert.equal(waterRepeats(1024, NaN), 0);
  // 5120 steps of quad over 48 repeats.
  assert.ok(Math.abs(stepsARepeat(1024, 64) - 5120 / 48) < 1e-9);
  assert.equal(stepsARepeat(1024, 0), 0);
});

test("a frame lasts half the layout's interval, and the first follows the last", () => {
  assert.equal(frameAt(0, 150, 32), 0);
  assert.equal(frameAt(74, 150, 32), 0);
  assert.equal(frameAt(75, 150, 32), 1);
  assert.equal(frameAt(75 * 32, 150, 32), 0);
  assert.equal(frameAt(75 * 33 + 1, 150, 32), 1);
  assert.equal(frameAt(-5, 150, 32), 0, "before the start is the first frame");
  assert.equal(frameAt(1000, 150, 0), 0, "a layout without frames shows none");
  assert.equal(frameAt(3, 0, 4), 2, "an interval of none is counted as one");
});

test("a layout's colour is 0xAARRGGBB: its alpha is how solid the water is", () => {
  assert.deepEqual(waterColour(0xd8ffffff), { rgb: 0xffffff, alpha: 216 / 255 });
  assert.deepEqual(waterColour(0x00102030), { rgb: 0x102030, alpha: 0 });
});

test("the fog drawn is none, one of the game's three, or the file's own two numbers when they are a fog", () => {
  assert.equal(fogOf("off", 150, 200), null);
  assert.deepEqual(GAME_FOG.map((g) => fogOf(g.key, 0, 0)), [[150, 200], [200, 300], [200, 400]]);
  assert.deepEqual(fogOf("file", 180, 420), [180, 420]);
  assert.equal(fogOf("file", 200, 200), null, "a start at the end is no fog");
  assert.equal(fogOf("file", -1, 200), null);
  assert.equal(fogOf("file", NaN, 200), null);
});

test("the fog's colour is the third colour, each channel cut to a byte as the game cuts it", () => {
  assert.equal(channel(32.9), 32);
  assert.equal(channel(256), 0);
  assert.equal(channel(NaN), 0);
  assert.equal(fogHex({ x: 32, y: 19, z: 20 }), 0x201314);
  assert.equal(cssOf(0x201314), "#201314");
  assert.equal(hexOf("#4060C0"), 0x4060c0);
  assert.equal(hexOf("blue"), null);
  // One edit sets the three channels, and the tab's edits drawn over the file show it in the third colour only.
  const op = fogColourOp(0x4060c0);
  assert.deepEqual(op, { op: "set", list: "fogColour", row: 0, column: "red", value: "64", also: [{ column: "green", value: "96" }, { column: "blue", value: "192" }] });
  const out = atmosphereOf(doc(), [op]);
  assert.deepEqual(out.colors, [{ x: 255, y: 255, z: 255 }, { x: 128, y: 128, z: 128 }, { x: 64, y: 96, z: 192 }]);
  assert.equal(fogHex(out.colors[2]!), 0x4060c0);
});

test("the tab's edits leave the map naming a layout: another one as it is, or a copy of its own not saved yet", () => {
  const none = { color: null, interval: null, frames: null };
  assert.deepEqual(waterNamed("lake.wtr", []), { name: "lake.wtr", origin: null, tile: null, ...none });
  assert.deepEqual(waterNamed("lake.wtr", [layoutOp("pond.wtr")]), { name: "pond.wtr", origin: null, tile: null, ...none });
  assert.deepEqual(waterNamed("lake.wtr", [layoutOp("")]), { name: "", origin: null, tile: null, ...none }, "no water");
  // A setting makes the map's own; a second one is the same copy of the first origin.
  const first = waterOp("lake.wtr", "18_water.wtr", 32), second = waterOp("18_WATER.wtr", "18_water.wtr", 48);
  assert.deepEqual(waterNamed("lake.wtr", [first]), { name: "18_water.wtr", origin: "lake.wtr", tile: 32, ...none });
  assert.deepEqual(waterNamed("lake.wtr", [first, second]), { name: "18_water.wtr", origin: "lake.wtr", tile: 48, ...none });
  // Naming another layout afterwards lets the copy go; a setting of an own layout is written into it.
  assert.deepEqual(waterNamed("lake.wtr", [first, layoutOp("pond.wtr")]), { name: "pond.wtr", origin: null, tile: null, ...none });
  assert.deepEqual(waterNamed("18_water.wtr", [waterOp("18_water.wtr", "18_water.wtr", 80)]), { name: "18_water.wtr", origin: "18_water.wtr", tile: 80, ...none });
  // The edits drawn over the file name what the save will.
  assert.equal(atmosphereOf(doc(), [first]).water, "18_water.wtr");
  assert.equal(atmosphereOf(doc(), [layoutOp("pond.wtr")]).water, "pond.wtr");
});

test("a tile size is a number the studio writes, kept as the file's float", () => {
  assert.equal(tileWhy(64), null);
  assert.equal(tileWhy(0.01), null);
  assert.match(tileWhy(0) ?? "", /0\.01 to 100000/);
  assert.match(tileWhy(100001) ?? "", /0\.01 to 100000/);
  assert.match(tileWhy(NaN) ?? "", /not a number/);
  assert.deepEqual(waterOp("lake.wtr", "18_water.wtr", 0.1), { op: "water", from: "lake.wtr", to: "18_water.wtr", tile: Math.fround(0.1) });
});

test("a layout is read from Entity\\Water and a sky from Sky, as the game reads them", () => {
  assert.equal(waterPath("lake.wtr"), "Entity\\Water\\lake.wtr");
  assert.equal(skyPath("dome.bmp"), "Sky\\dome.bmp");
});

test("the pictures a client sends are read one by one, and one not drawn is null with its line", () => {
  const lines = ["Sky\\gone.bmp: the client has no such file", "Sky\\odd.tga: not a picture"];
  const text = new TextEncoder().encode(lines.join("\n"));
  const buf = new ArrayBuffer(4 + 8 + 4 + 8 + text.length), dv = new DataView(buf);
  dv.setUint32(0, 2, true);
  dv.setUint32(4, 1, true);
  dv.setUint32(8, 1, true);
  new Uint8Array(buf, 12, 4).set([1, 2, 3, 4]);
  // The second was not drawn: no width and no height. The lines follow the last picture.
  dv.setUint32(16, 0, true);
  dv.setUint32(20, 0, true);
  new Uint8Array(buf, 24).set(text);
  const got = readPictures(buf);
  assert.equal(got.pictures.length, 2);
  assert.deepEqual([got.pictures[0]!.width, got.pictures[0]!.height, [...got.pictures[0]!.rgba]], [1, 1, [1, 2, 3, 4]]);
  assert.equal(got.pictures[1], null);
  assert.deepEqual(got.missing, lines);
  // An answer that ends before the pictures it counts is refused whole: no picture is made from fewer bytes than
  // its size says, which the canvas and the texture would both take badly.
  for (const cut of [0, 3, 8, 14, 20]) assert.throws(() => readPictures(buf.slice(0, cut)), new RegExp(CUT_SHORT), `${cut} bytes`);
  const none = new ArrayBuffer(4);
  assert.deepEqual(readPictures(none), { pictures: [], missing: [] });
});

test("the window keeps what the game loads apart from the editor's own preview, and is loaded when it opens", () => {
  const panel = read("src/features/servermap/water/WaterPanel.tsx"), page = read("src/features/servermap/MapPage.tsx"), hook = read("src/features/servermap/water/useWater.ts");
  assert.match(page, /lazy\(\(\) => import\("\.\/water\/WaterPanel"\)\)/);
  assert.match(page, /win\("Water and environment", "water"\)/);
  for (const title of ["Water · loaded by the game", "Fog, sky and clouds · loaded by the game", "Preview · the editor's own, saved in no file"]) assert.ok(panel.includes(title), title);
  // Every edit goes through the tab's client draft; the preview's switches reach no edit.
  const preview = panel.slice(panel.indexOf("function Preview("), panel.indexOf("export default function WaterPanel"));
  assert.ok(!/commit\(|\bedit\(/.test(preview), "the preview edits nothing");
  assert.match(panel, /p\.edit\(\(d\) => \(\{ \.\.\.d, ops: \[\.\.\.d\.ops, op\] \}\), about\)/);
  // A colour is handed on when the picker is left (the browser's change), not at each step of a drag in it.
  assert.match(panel, /el\.addEventListener\("change", done\);/);
  assert.match(panel, /onChange=\{\(e\) => setPicked\(e\.target\.value\)\}/);
  // The height is shown as the game's constant, with no field to type one in.
  assert.ok(!/label="Water height"/.test(panel));
  assert.match(panel, /fixed by the game/);
  // The water takes no fog, as the game's does not, and the preview's fog is taken back when it is turned off.
  assert.match(hook, /fog: false, side: THREE\.DoubleSide, map: textures\[0\]/);
  assert.match(hook, /stage\.mapFog = null;/);
  assert.match(read("src/features/servermap/MapStage.tsx"), /stage\.mapFog \? stage\.mapFog\[0\] : CLEAR/);
});

test("a number typed in a window is handed on once, though the edit turns its field off", () => {
  const cell = read("src/features/servermap/atmosphere/NumberCell.tsx");
  assert.match(cell, /if \(sent\.current !== null && same\(v, sent\.current\)\) return;/);
  // What is typed and is no number stays in the field with the words why; Escape hands nothing on.
  assert.deepEqual(["64", " 1.5 ", "1,5", "1e3", "-5"].map(numberTyped), [64, 1.5, 1.5, 1000, -5]);
  assert.deepEqual(["", "  ", "abc", "1,5,2", "1.5,2", "Infinity", "NaN"].map(numberTyped), [null, null, null, null, null, null, null]);
  assert.match(cell, /if \(v === null\) return text\.trim\(\) === "" \? setText\(shown\) : setBad\(true\);/);
  assert.match(cell, /if \(left\.current\) return void \(left\.current = false\);/);
  assert.match(cell, /if \(onCommit\(v\) !== false\) return;\s*sent\.current = null;\s*setRefused\(text\);/);
  // A number that was not taken stays in the field, marked and said, and is not handed on again as it is.
  assert.doesNotMatch(cell, /sent\.current = null;\s*setText\(shown\);\s*\}, \[disabled, shown\]\)/);
  assert.match(cell, /if \(disabled \|\| sent\.current === null\) return;\s*sent\.current = null;\s*setRefused\(text\);/);
  assert.match(cell, /if \(refused !== null && text === refused\) return;/);
  assert.match(cell, /aria-invalid=\{bad \|\| kept \|\| undefined\}/);
  assert.match(cell, /was not kept: put it right, or press Escape\./);
  for (const user of ["src/features/servermap/water/WaterPanel.tsx", "src/features/servermap/atmosphere/AtmospherePanel.tsx"]) assert.match(read(user), /import \{ NumberCell \} from "\.\.?\/(atmosphere\/)?NumberCell"/, user);
});

// What the client holds for lake.wtr, as the window is told it.
const held = (): WaterShown => ({ tile: 64, color: 0x98ffffff, interval: 40, frames: ["caust00.dds", "caust01.dds"] });
const draftOf = (ops: MapOp[]): MapDraft => ({ base: "read", seen: null, ops, list: null });

test("an edit kept from before the layout had more settings is the tile size alone, and is worded as one", () => {
  const kept = JSON.parse('{"op":"water","from":"lake.wtr","to":"18_water.wtr","tile":32}') as MapOp;
  assert.deepEqual(waterOp("lake.wtr", "18_water.wtr", 32), kept, "the edit the window made before is the same edit now");
  assert.deepEqual(waterNamed("lake.wtr", [kept]), { name: "18_water.wtr", origin: "lake.wtr", tile: 32, color: null, interval: null, frames: null });
  assert.equal(opWords(kept), "Water: its own layout 18_water.wtr, a copy of lake.wtr with the tile size 32");
  assert.equal(opWords(waterOp("18_WATER.wtr", "18_water.wtr", 48)), "Water: in 18_water.wtr, the tile size 48");
  // Shown over what the client holds, it changes the tile size and nothing else.
  assert.deepEqual(waterShown(waterNamed("lake.wtr", [kept]), held()), { ...held(), tile: 32 });
});

test("each setting of the water is one edit that names it, with what the tab set before it", () => {
  const first = waterNamed("lake.wtr", []), shown = waterShown(first, held())!;
  assert.deepEqual(shown, held(), "no edit: the layout as the client holds it");
  // The colour: the edit names the colour alone, and keeps what the window showed for its words.
  const colour = waterSetOp(first, "18_water.wtr", shown, { color: 0x80102030 });
  assert.deepEqual(colour, { op: "water", from: "lake.wtr", to: "18_water.wtr", color: 0x80102030, was: held() });
  assert.equal(opWords(colour), "Water: its own layout 18_water.wtr, a copy of lake.wtr with the colour 0x80102030 (was 0x98FFFFFF)");
  // The frame time next: made on the map's own layout now, naming the colour too, worded by what it changes.
  const second = waterNamed("lake.wtr", [colour]), shown2 = waterShown(second, held())!;
  assert.deepEqual(second, { name: "18_water.wtr", origin: "lake.wtr", tile: null, color: 0x80102030, interval: null, frames: null });
  const time = waterSetOp(second, "18_water.wtr", shown2, { interval: 60 });
  assert.deepEqual(time, { op: "water", from: "18_water.wtr", to: "18_water.wtr", color: 0x80102030, interval: 60, was: { ...held(), color: 0x80102030 } });
  assert.equal(opWords(time), "Water: in 18_water.wtr, the frame time 60 (was 40)");
  // The tile size, kept as the file's float; the last edit names all the tab set, and no setting it did not touch.
  const third = waterNamed("lake.wtr", [colour, time]), tile = waterSetOp(third, "18_water.wtr", waterShown(third, held())!, { tile: 0.1 });
  assert.deepEqual({ ...tile, was: undefined }, { op: "water", from: "18_water.wtr", to: "18_water.wtr", tile: Math.fround(0.1), color: 0x80102030, interval: 60, was: undefined });
  assert.equal(opWords(tile), `Water: in 18_water.wtr, the tile size ${Math.fround(0.1)} (was 64)`);
  assert.deepEqual(waterNamed("lake.wtr", [colour, time, tile]), { name: "18_water.wtr", origin: "lake.wtr", tile: Math.fround(0.1), color: 0x80102030, interval: 60, frames: null });
  assert.equal(setWords(waterNamed("lake.wtr", [colour, time, tile])), `the tile size ${Math.fround(0.1)}, the colour 0x80102030, the frame time 60`);
  // An edit that names a setting again decides it; one made on another layout starts with its own alone.
  assert.equal(waterNamed("lake.wtr", [colour, time, { op: "water", from: "18_water.wtr", to: "18_water.wtr", color: 1 }]).color, 1);
  assert.deepEqual(waterNamed("lake.wtr", [colour, layoutOp("pond.wtr"), waterOp("pond.wtr", "18_water.wtr", 8)]), { name: "18_water.wtr", origin: "pond.wtr", tile: 8, color: null, interval: null, frames: null });
  // The edits drawn over the file name what the save will.
  assert.equal(atmosphereOf(doc(), [colour, time]).water, "18_water.wtr");
});

test("a frame named again, one added after the last and the last taken away are each one edit, in plain words", () => {
  const start = waterNamed("18_water.wtr", []), shown = waterShown(start, held())!;
  const renamed = waterSetOp(start, "18_water.wtr", shown, { frames: frameNamed(shown.frames, 1, "wave.dds") });
  assert.deepEqual(renamed, { op: "water", from: "18_water.wtr", to: "18_water.wtr", frames: ["caust00.dds", "wave.dds"], was: held() });
  assert.equal(opWords(renamed), 'Water: in 18_water.wtr, frame 2 named "wave.dds" (was "caust01.dds")');
  const two = waterNamed("18_water.wtr", [renamed]), shown2 = waterShown(two, held())!;
  const added = waterSetOp(two, "18_water.wtr", shown2, { frames: frameAdded(shown2.frames, "foam.tga") });
  assert.deepEqual(added.op === "water" && added.frames, ["caust00.dds", "wave.dds", "foam.tga"]);
  assert.equal(opWords(added), 'Water: in 18_water.wtr, a frame "foam.tga" added after the last');
  const three = waterNamed("18_water.wtr", [renamed, added]), shown3 = waterShown(three, held())!;
  const gone = waterSetOp(three, "18_water.wtr", shown3, { frames: lastFrameGone(shown3.frames) });
  assert.deepEqual(added.op === "water" && gone.op === "water" && gone.was?.frames, ["caust00.dds", "wave.dds", "foam.tga"]);
  assert.equal(opWords(gone), 'Water: in 18_water.wtr, its last frame "foam.tga" taken away');
  assert.deepEqual(waterShown(waterNamed("18_water.wtr", [renamed, added, gone]), held())!.frames, ["caust00.dds", "wave.dds"]);
  // A frame's edit on a layout other maps name is a copy's: the words say which layout is made, and from which.
  const copy = waterSetOp(waterNamed("lake.wtr", []), "18_water.wtr", held(), { frames: lastFrameGone(held().frames) });
  assert.equal(opWords(copy), 'Water: its own layout 18_water.wtr, a copy of lake.wtr with its last frame "caust01.dds" taken away');
  // Words for edits not made here: what they name, all of it; and one that names nothing new says so.
  assert.equal(opWords({ op: "water", from: "a.wtr", to: "a.wtr", color: 1, interval: 5, frames: ["x.dds", ""] }), 'Water: in a.wtr, the colour 0x00000001, the frame time 5, 2 frames: "x.dds", ""');
  assert.equal(opWords({ op: "water", from: "a.wtr", to: "a.wtr", frames: ["a", "b", "c"], was: { ...held(), frames: ["a", "b", "c", "d", "e"] } }), "Water: in a.wtr, its last 2 frames taken away");
  assert.equal(opWords({ op: "water", from: "a.wtr", to: "a.wtr", color: held().color, was: held() }), "Water: in a.wtr, nothing it did not hold already");
  // Undo takes the last of them back, and Redo makes it again: the tab's own steps, as any other edit's.
  const all = draftOf([renamed, added, gone]), back = undoStep(all);
  assert.deepEqual(waterShown(waterNamed("18_water.wtr", back.ops), held())!.frames, ["caust00.dds", "wave.dds", "foam.tga"]);
  assert.deepEqual(redoStep(back).ops, all.ops);
  assert.deepEqual(waterShown(waterNamed("18_water.wtr", undoStep(undoStep(back)).ops), held()), held(), "every edit taken back: the layout as it is held");
});

test("a colour is shown and typed as its four bytes in the file's order, and worded as the file's number", () => {
  assert.equal(colourBytes(0x98ffffff), "FF FF FF 98");
  assert.equal(colourBytes(0x80102030), "30 20 10 80");
  assert.equal(colourBytes(0), "00 00 00 00");
  assert.equal(colourTyped("30 20 10 80"), 0x80102030);
  assert.equal(colourTyped(" ff ffFF98 "), 0x98ffffff, "any spacing and case");
  assert.equal(colourTyped("FF FF FF FF"), 0xffffffff, "the largest is a number above zero, as the file's is");
  for (const bad of ["", "FF FF FF", "FF FF FF 98 00", "GG 00 00 00", "#98ffffff", "0x98ffffff"]) assert.equal(colourTyped(bad), null, bad);
  for (const c of [0, 1, 0x98ffffff, 0xffffffff, 0x80000000]) assert.equal(colourTyped(colourBytes(c)), c);
  assert.equal(colourHex(0x80102030), "0x80102030");
  assert.equal(colourHex(1), "0x00000001");
  // The same four bytes, read as the game's 0xAARRGGBB for the swatch.
  assert.deepEqual(waterColour(colourTyped("30 20 10 80")!), { rgb: 0x102030, alpha: 128 / 255 });
});

test("a frame time and a frame's name the game's behaviour is not known for are not kept, in words that say so", () => {
  assert.equal(intervalWhy(40), null);
  assert.equal(intervalWhy(1), null);
  assert.match(intervalWhy(0) ?? "", /0 or less is not known/);
  assert.match(intervalWhy(-40) ?? "", /0 or less is not known/);
  assert.match(intervalWhy(1.5) ?? "", /whole number/);
  assert.match(intervalWhy(2 ** 31) ?? "", /up to 2147483647/);
  assert.equal(frameNameWhy("caust00.dds"), null);
  assert.equal(frameNameWhy(""), null, "a frame without a texture keeps its place");
  assert.equal(frameNameWhy("f".repeat(255)), null);
  assert.match(frameNameWhy("f".repeat(256)) ?? "", /at most 255 characters: what the game does .* is not known/);
  assert.match(frameNameWhy("a\0b") ?? "", /no NUL/);
  // The game reads the last three characters of a name of three or more as dds.
  assert.deepEqual(["foam.tga", "caust00.dds", "abc", "ab", ""].map(nameAsRead), ["foam.dds", "caust00.dds", "dds", "ab", ""]);
  // A list is never changed in place: the edit before keeps its own.
  const frames = ["a.dds", "b.dds"];
  assert.deepEqual([frameNamed(frames, 0, "x.dds"), frameAdded(frames, "c.dds"), lastFrameGone(frames), frames], [["x.dds", "b.dds"], ["a.dds", "b.dds", "c.dds"], ["a.dds"], ["a.dds", "b.dds"]]);
  assert.equal(waterShown(waterNamed("lake.wtr", []), null), null, "nothing is shown, and nothing set, until the layout is read");
  assert.equal(waterShown(waterNamed("lake.wtr", []), { tile: null, color: null, interval: null, frames: [] }), null, "nor for a layout that does not read");
});

test("the window sets the water's colour, frame time and frames through the tab's edits, and draws what they leave", () => {
  const panel = read("src/features/servermap/water/WaterPanel.tsx"), hook = read("src/features/servermap/water/useWater.ts"), cell = read("src/features/servermap/water/TextCell.tsx");
  // Every setting goes through one edit of the tab's draft, with what the tab set before it.
  assert.match(panel, /void commit\(waterSetOp\(named, to, settings, change\), about\)\.then\(then\);/);
  for (const made of ["put({ tile }, ", "put({ color }, ", "put({ interval }, ", "put({ frames: frameNamed(frames, i, v) }, ", "put({ frames: frameAdded(frames, name) }, ", "put({ frames: lastFrameGone(frames) }, "]) assert.ok(panel.includes(made), made);
  // The colour's field holds the bytes as the file stores them, and its label says how they are read and on what evidence.
  assert.match(panel, /value=\{colourBytes\(settings\.color\)\}/);
  assert.match(panel, /the lowest first\. Read as one number they are 0xAARRGGBB/);
  assert.match(panel, /Game\.exe, 0x5d70e2/);
  // What is not known of the game is said, not ruled on.
  assert.match(panel, /are not written: what the game does with them is not known/);
  // Only the last frame is taken away, and a frame is added only with a name typed.
  assert.match(panel, /\{i === frames\.length - 1 && \(\s*<Button/);
  assert.match(panel, /disabled=\{off \|\| next === ""\}/);
  // A text is handed on once, as a number is; Escape hands nothing on.
  assert.match(cell, /if \(text === value \|\| text === sent\.current \|\| text === refused\) return;/);
  // A text that was not taken stays in the field, marked, until it is typed over or Escape puts the layout's own back.
  assert.match(cell, /if \(onCommit\(text\) !== false\) return;\s*sent\.current = null;\s*setRefused\(text\);/);
  assert.match(cell, /aria-invalid=\{refused !== null && refused === text \? true : undefined\}/);
  // A new frame's name leaves its field only once the frame is kept: a refused one stays to be put right.
  assert.match(panel, /\(ok\) => ok && setNext\(\(now\) => \(now === name \? "" : now\)\)/);
  assert.match(cell, /if \(left\.current\) return void \(left\.current = false\);/);
  assert.match(cell, /if \(onCommit\(text\) !== false\) return;/);
  // The picture draws the layout as the edits leave it: their colour and frame time, and their frames by the names the game reads.
  assert.match(hook, /const settings = useMemo\(\(\) => waterShown\(named, info\), \[named, info\]\);/);
  assert.match(hook, /colour = settings\?\.color \?\? null, interval = settings\?\.interval \?\? null/);
  assert.match(hook, /\(settings\?\.frames \?\? \[\]\)\.map\(nameAsRead\)/);
});
