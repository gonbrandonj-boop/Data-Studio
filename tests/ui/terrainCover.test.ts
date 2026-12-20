// The coverage brush and the game's blend of the ground (terrain/cover.ts), as pure rules on a small field, the
// answers of the coverage commands as the page reads them (coverApi.ts), and the blended ground's own textures
// (coverGround.ts) on real three.js objects. The hook and the panel reach React and Tauri, so their wiring is read.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { coverWords, layersWith, readCoverage, readDetails, readLights, SLOTS, type Coverage } from "../../src/lib/legacy/coverApi.ts";
import { groundWords, isGround } from "../../src/lib/legacy/groundApi.ts";
import { paintDab, type Brush } from "../../src/features/servermap/terrain/brush.ts";
import {
  alphasIn, baked, beginCover, coverDab, coverFill, coverOps, drawnOf, dropCover, gateOf, gridKept, nameSlot, PATCH_CELLS, tilesWith, topSlot,
  type CoverBrush, type CoverField,
} from "../../src/features/servermap/terrain/cover.ts";
import { coverGround, covers } from "../../src/features/servermap/coverGround.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");
const SIDE = 256, TEXEL = 4;
/** A tile's coverage for the slots given, each picture mid grey with the alpha given. */
function field(alphas: Record<number, number>): CoverField {
  const planes: (Uint8Array | null)[] = new Array<Uint8Array | null>(SLOTS).fill(null);
  for (const [slot, alpha] of Object.entries(alphas)) {
    const plane = new Uint8Array(SIDE * SIDE * 4).fill(128);
    for (let k = 3; k < plane.length; k += 4) plane[k] = alpha;
    planes[Number(slot)] = plane;
  }
  return { n: 1, side: SIDE, planes };
}
const alpha = (f: CoverField, slot: number, x: number, z: number) => f.planes[slot]![(z * SIDE + x) * 4 + 3]!;
/** A slot grid of `side` samples, all slot 0. */
const grid = (side = 33) => ({ side, materials: new Uint8Array(side * side) });
const TEXTURED = [true, true, true, true, true, false, true, false];
const brush = (size: number, falloff: number): Brush => ({ size, strength: 1, falloff });
const does = (more: Partial<CoverBrush> = {}): CoverBrush => ({ slot: 2, mode: "paint", opacity: 0.6, above: true, locked: [], ...more });
/** The middle of texel (10, 10). */
const AT = 10 * TEXEL + 2;

test("a patch draws the slots its even samples name, and those the nearest even samples around it name", () => {
  const g = grid();
  const set = (c: number, r: number, slot: number) => (g.materials[r * g.side + c] = slot);
  set(20, 4, 2); // patch (1, 0), its third even sample across: its own
  set(3, 3, 3); // an odd sample: read by no patch
  set(16, 6, 4); // patch (1, 0), its first even sample across: the fringe of patch (0, 0) too
  set(4, 20, 5); // slot 6 has no texture: it stands for the first slot that has one
  const d = drawnOf(g.materials, g.side, TEXTURED);
  assert.equal(d.across, 2);
  assert.deepEqual([...d.own], [0b1, 0b10101, 0b1, 0b1]);
  // Patch (0, 0) also draws slot 5 for its neighbour's nearest samples, and not slot 3, named further in; the patches
  // below are no nearer to either sample than their own rows.
  assert.deepEqual([...d.all], [0b10001, 0b10101, 0b1, 0b1]);
  assert.equal(d.first[0], 0);
  assert.equal(PATCH_CELLS, 16);
  // With slot 1 untextured the tile's first slot is the next one drawn.
  g.materials.fill(1);
  assert.equal(drawnOf(g.materials, g.side, [false, true, true]).first[0], 1);
  assert.deepEqual([...drawnOf(g.materials, g.side, [true, false, true]).all], [1, 1, 1, 1]);
});

test("a 60 percent brush leaves 153 of 255 where it is whole, and a drag over the same ground does not add up", () => {
  const f = field({ 0: 255, 2: 0 }), st = beginCover();
  const touched = coverDab(f, st, AT, AT, brush(16, 0.5), does());
  assert.deepEqual(touched, [2]);
  assert.equal(alpha(f, 2, 10, 10), 153);
  assert.equal(alpha(f, 2, 11, 10), 153); // within the whole half of the brush
  assert.ok(alpha(f, 2, 13, 10) > 0 && alpha(f, 2, 13, 10) < 153, "the falloff");
  assert.equal(alpha(f, 2, 15, 10), 0); // past the brush
  assert.equal(alpha(f, 0, 10, 10), 255); // the slot below is as it was
  // Again in the same stroke, and a little aside: the middle stays where the opacity put it.
  coverDab(f, st, AT + 2, AT, brush(16, 0.5), does());
  assert.equal(alpha(f, 2, 10, 10), 153);
  // A new stroke over it at the same opacity leaves the middle as it is.
  coverDab(f, beginCover(), AT, AT, brush(16, 0.5), does());
  assert.equal(alpha(f, 2, 10, 10), 153);
  // The colour of the picture is never touched.
  assert.ok(f.planes[2]!.every((v, i) => i % 4 === 3 || v === 128));
});

test("a paint takes the slots drawn above away; erase takes the opacity's share; a locked slot is left", () => {
  const f = field({ 2: 0, 3: 200, 4: 100 }), st = beginCover();
  const touched = coverDab(f, st, AT, AT, brush(16, 0), does({ locked: [false, false, false, false, true] })).sort();
  assert.deepEqual(touched, [2, 3]);
  assert.deepEqual([alpha(f, 2, 10, 10), alpha(f, 3, 10, 10), alpha(f, 4, 10, 10)], [153, 80, 100]);
  // Without clearing above, only the slot itself.
  const g = field({ 2: 0, 3: 200 });
  coverDab(g, beginCover(), AT, AT, brush(16, 0), does({ above: false }));
  assert.deepEqual([alpha(g, 2, 10, 10), alpha(g, 3, 10, 10)], [153, 200]);
  // Erase at 50%: half of what was there.
  coverDab(g, beginCover(), AT, AT, brush(16, 0), does({ slot: 3, mode: "erase", opacity: 0.5 }));
  assert.equal(alpha(g, 3, 10, 10), 100);
  // A locked slot, and a slot with no file: nothing.
  assert.deepEqual(coverDab(g, beginCover(), AT, AT, brush(16, 0), does({ locked: [false, false, true] })), []);
  assert.deepEqual(coverDab(g, beginCover(), AT, AT, brush(16, 0), does({ slot: 6 })), []);
  assert.deepEqual([tilesWith(g, 2), tilesWith(g, 6)], [1, 0]);
});

test("smooth evens a slot's coverage out", () => {
  const f = field({ 2: 0 });
  f.planes[2]![(10 * SIDE + 10) * 4 + 3] = 255;
  coverDab(f, beginCover(), AT, AT, brush(16, 0), does({ mode: "smooth", opacity: 1 }));
  assert.ok(alpha(f, 2, 10, 10) < 255 && alpha(f, 2, 10, 10) > 0);
  assert.ok(alpha(f, 2, 11, 10) > 0, "its neighbour took some");
});

test("smooth reads across the edge of two tiles, so it leaves no seam there", () => {
  const plane = (alpha: number) => {
    const p = new Uint8Array(SIDE * SIDE * 4).fill(128);
    for (let k = 3; k < p.length; k += 4) p[k] = alpha;
    return p;
  };
  const planes: (Uint8Array | null)[] = new Array<Uint8Array | null>(4 * SLOTS).fill(null);
  planes[2] = plane(0); // row 0, column 0
  planes[SLOTS + 2] = plane(255); // row 0, column 1
  const f: CoverField = { n: 2, side: SIDE, planes };
  // On the edge between the two tiles, on row 10.
  coverDab(f, beginCover(), 256 * TEXEL, AT, brush(16, 0), does({ mode: "smooth", opacity: 1 }));
  const left = f.planes[2]![(10 * SIDE + 255) * 4 + 3]!, right = f.planes[SLOTS + 2]![(10 * SIDE + 0) * 4 + 3]!;
  assert.ok(left > 0, `the first tile's edge took some of its neighbour's (${left})`);
  assert.ok(right < 255, `and the neighbour's edge gave some (${right})`);
});

test("a stroke ends as the box of alpha it changed, with the texels it left marked; dropped, all is as it was", () => {
  const f = field({ 2: 0, 3: 0 }), st = beginCover();
  coverDab(f, st, AT, AT, brush(5, 0), does());
  const ops = coverOps(f, st);
  // Slot 4 was read, as it lies above, and never changed: it is no part of the edit.
  assert.equal(ops.length, 1);
  const op = ops[0]!;
  assert.deepEqual([op.slot, op.side, op.x, op.z, op.w], [2, SIDE, 9, 9, 3]);
  assert.deepEqual(op.alpha, [-1, 153, -1, 153, 153, 153, -1, 153, -1]);
  assert.equal(alphasIn(ops), 9);
  assert.deepEqual(dropCover(f, st).sort(), [2, 3]);
  assert.equal(alpha(f, 2, 10, 10), 0);
  assert.deepEqual(coverOps(f, st), []);
});

test("the slope and the height asked for keep the brush out, and a fill works the whole map where they fit", () => {
  // A ground that rises along x at 45 degrees from x = 512.
  const floor = (x: number) => (x < 512 ? 0 : x - 512);
  assert.equal(gateOf(floor, null, null), undefined);
  const steep = gateOf(floor, [30, 60], null)!, low = gateOf(floor, null, [-1, 1])!;
  assert.deepEqual([steep(100, 100), steep(700, 100), low(100, 100), low(700, 100)], [false, true, true, false]);
  const f = field({ 2: 0 }), st = beginCover();
  assert.deepEqual(coverFill(f, st, does({ opacity: 1, gate: steep })), [2]);
  assert.deepEqual([alpha(f, 2, 10, 10), alpha(f, 2, 200, 10), alpha(f, 2, 200, 250)], [0, 255, 255]);
  // The same gate on a dab.
  const g = field({ 2: 0 });
  assert.deepEqual(coverDab(g, beginCover(), AT, AT, brush(16, 0), does({ gate: steep })), []);
});

test("a paint names the slot in the patches it is now drawn in: one even sample, of the slot the patch names most", () => {
  const g = grid(), f = field({ 0: 255, 2: 0 }), st = beginCover();
  coverDab(f, st, AT, AT, brush(6, 0), does()); // inside patch (1, 1): game x and z from 32 to 64
  const box = nameSlot(g, f, st, 2, []);
  assert.deepEqual(box, { x: 22, z: 22, w: 1, h: 1 });
  assert.equal(g.materials[22 * g.side + 22], 2);
  assert.equal(g.materials.filter((v) => v === 2).length, 1);
  // The game then draws it there, and the slot seen is the one painted where it is at least half.
  const d = drawnOf(g.materials, g.side, TEXTURED);
  assert.deepEqual([...d.own], [0b1, 0b1, 0b1, 0b101]);
  assert.equal(topSlot(f, d, TEXTURED, AT, AT), 2);
  assert.equal(topSlot(f, d, TEXTURED, 20, 20), 0);
  // Named already: nothing more. A locked slot gives no sample up.
  assert.equal(nameSlot(g, f, st, 2, []), null);
  const h = grid();
  assert.equal(nameSlot(h, f, st, 2, [true]), null);
  assert.ok(h.materials.every((v) => v === 0));
});

test("the slot grid's own paint leaves locked slots and the ground the gate keeps out", () => {
  const g = { ...grid(), heights: new Float32Array(33 * 33) };
  g.materials.fill(1, 0, 33 * 8); // the first rows are slot 2, locked below
  const before = g.materials.slice();
  const box = gridKept(g, before, paintDab(g, 16, 16, 8, 3), [false, true], undefined);
  assert.ok(box);
  assert.equal(g.materials[4 * 33 + 8], 1); // a locked slot's sample
  assert.equal(g.materials[9 * 33 + 8], 3);
  const h = { ...grid(), heights: new Float32Array(33 * 33) }, was = h.materials.slice();
  gridKept(h, was, paintDab(h, 16, 16, 8, 3), [], (x) => x > 16);
  assert.deepEqual([h.materials[8 * 33 + 6], h.materials[8 * 33 + 10]], [0, 3]);
});

test("the bake blends as the game does: the first slot whole, later ones by their alpha, none under 8, then the light", () => {
  const g = grid();
  g.materials[6 * g.side + 6] = 2; // patch (0, 0) names slot 3; patch (1, 1) does not
  const f = field({ 0: 0, 2: 153 });
  const details = new Uint8Array(SLOTS * 4);
  details.set([100, 100, 100, 255], 0);
  details.set([200, 200, 200, 255], 8);
  const parts = { field: f, drawn: drawnOf(g.materials, g.side, TEXTURED), details, detailSide: 1, tiles: [8, 8, 8, 0, 0, 0, 0, 0], light: null };
  const px = (out: Uint8Array, x: number, z: number) => out[(z * 512 + x) * 4]!;
  const out = baked(parts, 512); // two pixels a game unit
  // Where slot 3 is drawn over slot 1 at 153: 100.5 + (200.5 - 100.5) * 0.6.
  assert.ok(Math.abs(px(out, 10, 10) - 161) <= 1, `${px(out, 10, 10)}`);
  // In a patch that does not name slot 3 its coverage draws nothing: slot 1 alone, whole though its alpha is 0.
  assert.ok(Math.abs(px(out, 200, 200) - 101) <= 1, `${px(out, 200, 200)}`);
  assert.equal(out[3], 255);
  // Under 8 of 255 a later slot is left out.
  const faint = baked({ ...parts, field: field({ 0: 0, 2: 7 }) }, 512);
  assert.ok(Math.abs(px(faint, 10, 10) - 101) <= 1);
  // A hidden slot is left out; the light multiplies.
  assert.ok(Math.abs(px(baked({ ...parts, hidden: [false, false, true] }, 512), 10, 10) - 101) <= 1);
  const light = { side: 1, data: new Uint8Array([128, 128, 128, 255]) };
  assert.ok(Math.abs(px(baked({ ...parts, light }, 512), 10, 10) - 81) <= 1);
});

test("the coverage, light and detail answers are read as the commands lay them out", () => {
  const side = 2, plane = Uint8Array.from({ length: side * side * 4 }, (_, i) => i + 1);
  const cover = new Uint8Array(8 + SLOTS + plane.length);
  new DataView(cover.buffer).setUint32(0, 1, true);
  new DataView(cover.buffer).setUint32(4, side, true);
  cover[8 + 3] = 2;
  cover.set(plane, 8 + SLOTS);
  const c = readCoverage(cover.buffer);
  assert.deepEqual([c.n, c.side, [...c.forms]], [1, 2, [0, 0, 0, 2, 0, 0, 0, 0]]);
  assert.deepEqual(c.planes.map((x) => x && [...x]), [null, null, null, [...plane], null, null, null, null]);
  assert.deepEqual(readCoverage(new ArrayBuffer(0)), { n: 0, side: 0, forms: new Uint8Array(0), planes: [] });
  const words = new TextEncoder().encode("0_00_L.dds: not a picture");
  const lights = new Uint8Array(4 + 8 + 4 + 8 + words.length), lv = new DataView(lights.buffer);
  lv.setUint32(0, 1, true);
  lv.setUint32(4, 1, true);
  lv.setUint32(8, 1, true);
  lights.set([9, 8, 7, 6], 12);
  lights.set(words, 16 + 8); // a second "tile" is not read: n * n is 1
  const l = readLights(lights.buffer.slice(0, 16));
  assert.deepEqual([l.n, l.tiles[0] && [...l.tiles[0].rgba], l.unread], [1, [9, 8, 7, 6], []]);
  const details = new Uint8Array(4 + 8 + 8 + 4 + 3), dv = new DataView(details.buffer);
  dv.setUint32(0, 2, true); // the first is not drawn, the second is one texel
  dv.setUint32(12, 1, true);
  dv.setUint32(16, 1, true);
  details.set([1, 2, 3, 4], 20);
  details.set(new TextEncoder().encode("why"), 24);
  const d = readDetails(details.buffer);
  assert.deepEqual([d.pictures[0], d.pictures[1] && [...d.pictures[1].rgba], d.missing], [null, [1, 2, 3, 4], ["why"]]);
});

test("a coverage stroke and a slot edit are ground edits, said in words", () => {
  const stroke = { op: "cover" as const, covers: [{ slot: 2, side: 256, x: 0, z: 0, w: 1, alpha: [153] }, { slot: 3, side: 256, x: 0, z: 0, w: 1, alpha: [0] }], grid: { x: 6, z: 6, w: 1, slots: [2] } };
  assert.ok(isGround(stroke) && isGround({ op: "layer", slot: 5 }));
  assert.equal(groundWords(stroke), "Coverage painted on slots 3, 4, with the slot grid naming it");
  assert.equal(coverWords({ op: "layer", slot: 5, texture: "sand.tga", tile: 4 }), "Ground slot 6: sand.tga, repeated every 4 units");
  assert.equal(coverWords({ op: "layer", slot: 5 }), "Ground slot 6: its texture taken out");
});

test("the palette's slots follow the tab's slot edits as the map will hold them", () => {
  const base = [{ texture: "grass.tga", tileSize: 8, associatedReference: "walk.wav" }, { texture: "", tileSize: 4, associatedReference: "" }];
  const ops = [
    { op: "layer", slot: 0, texture: "rock.tga", tile: 16 }, // replaced: its sound stays
    { op: "layer", slot: 1, texture: "sand.tga", tile: 4 }, // an empty slot given a texture
    { op: "layer", slot: 2, texture: "road.tga", tile: 2 }, // the next slot, added
    { op: "layer", slot: 5, texture: "late.tga", tile: 2 }, // not the next: as the map refuses it
    { op: "paint", x: 0, z: 0, w: 1, slots: [1] },
    { op: "layer", slot: 1 }, // taken out: it keeps its place
  ];
  assert.deepEqual(layersWith(base, ops), [
    { texture: "rock.tga", tileSize: 16, associatedReference: "walk.wav" },
    { texture: "", tileSize: 0, associatedReference: "" },
    { texture: "road.tga", tileSize: 2, associatedReference: "" },
  ]);
  // Never a ninth.
  const eight = Array.from({ length: 8 }, () => base[0]!);
  assert.equal(layersWith(eight, [{ op: "layer", slot: 8, texture: "nine.tga", tile: 4 }]).length, 8);
  assert.equal(base[0]!.texture, "grass.tga");
});

test("the blended ground's coverage pictures are the texture's own bytes, sent again one picture at a time", () => {
  const made: { dispose: () => void }[] = [];
  const own = <T extends { dispose: () => void }>(x: T) => (made.push(x), x);
  const picture = { width: 1, height: 1, rgba: new Uint8Array([10, 20, 30, 255]) };
  const textures = { slots: [{ tile: 8, picture }, { tile: 4, picture: null }, { tile: 4, picture }], missing: [] };
  const plane = () => new Uint8Array(SIDE * SIDE * 4).fill(128);
  const coverage: Coverage = { n: 1, side: SIDE, forms: new Uint8Array(SLOTS), planes: [plane(), null, plane(), null, null, null, null, null] };
  const g = grid(513);
  assert.ok(covers(coverage, 1024) && !covers(coverage, 2048) && !covers({ ...coverage, planes: [] }, 1024));
  const ground = coverGround(textures, coverage, { n: 1, tiles: [null], unread: [] }, g.materials, g.side, true, own);
  const texture = ground.material.uniforms.cover!.value as { image: { data: Uint8Array }; layerUpdates: Set<number>; version: number };
  // Painting the picture changes the bytes the graphics card is sent.
  coverDab(ground.field, beginCover(), AT, AT, brush(16, 0), does());
  assert.equal(texture.image.data[2 * SIDE * SIDE * 4 + (10 * SIDE + 10) * 4 + 3], 153);
  const version = texture.version;
  ground.sent([2]);
  assert.deepEqual([[...texture.layerUpdates], texture.version > version], [[2], true]);
  // A slot with no file is drawn whole there; the client's own files are never taken for it.
  assert.equal(ground.field.planes[1], null);
  assert.equal(texture.image.data[1 * SIDE * SIDE * 4 + 3], 255);
  // The slots with a texture, and the tile's first slot as the grid names them.
  assert.deepEqual(ground.textured.slice(0, 3), [true, false, true]);
  assert.equal((ground.material.uniforms.first!.value as number[])[0], 0);
  g.materials.fill(2);
  ground.regrid();
  assert.equal((ground.material.uniforms.first!.value as number[])[0], 2);
  // A slot given a texture is drawn; taken out, the grid's samples of it stand for the first slot.
  ground.slot(1, picture, 6);
  assert.deepEqual([ground.textured[1], (ground.material.uniforms.tiles!.value as number[])[1]], [true, 6]);
  ground.slot(2, null, 0);
  assert.equal((ground.material.uniforms.first!.value as number[])[0], 0);
  ground.look([false, true], 2, true);
  const u = ground.material.uniforms;
  assert.deepEqual([(u.shown!.value as number[]).slice(0, 2), u.look!.value, u.shade!.value], [[1, 0], 2, 1]);
  assert.ok(made.length >= 4);
});

test("the wiring: the paint tool paints the coverage, the palette holds eight slots and offers no ninth", () => {
  const hook = read("src/features/servermap/terrain/useTerrain.ts"), palette = read("src/features/servermap/terrain/LayerPalette.tsx");
  const shader = read("src/features/servermap/coverGround.ts"), panel = read("src/features/servermap/terrain/TerrainPanel.tsx");
  // The .wld page's view has one camera and no `eye`: the brushes and the place tool find the ground with it.
  assert.match(hook, /handle\.current\?\.eye \?\? handle\.current\?\.camera/);
  assert.match(read("src/features/servermap/library/usePlace.ts"), /handle\.current\?\.eye \?\? handle\.current\?\.camera/);
  assert.match(hook, /kind: "cover", st, grid: t\.materials\.slice\(\), brush: b/);
  // Paint laid in place is read again from the edits whatever becomes of the stroke: a refused one leaves nothing.
  assert.equal(hook.match(/shown\.current\.covered = true;/g)?.length, 2);
  // A slot's pictures are one client's: another client's never reach this ground.
  assert.match(palette, /read\.archiveId === archiveId && read\.key === key/);
  assert.match(hook, /c\.keepCover\(view, st\.st, st\.grid, st\.brush\)/);
  assert.match(hook, /topSlot\(cover\.field, cover\.drawn, cover\.textured, hit\.x, hit\.z\)/);
  assert.match(hook, /stroke\.current\?\.kind === "cover"\) return;/); // a stroke under way keeps its picture
  assert.match(palette, /Array\.from\(\{ length: SLOTS \}/);
  assert.match(palette, /there is no ninth to add/);
  assert.match(palette, /the studio makes none: only the map's slot grid can be painted here/);
  assert.match(panel, /<LayerPalette t=\{t\}/);
  // The game's order: the tile's first slot whole, a later one by its alpha, left out under 8 of 255.
  assert.match(shader, /if \(s == first\[t\]\) c = own;\s+else if \(k\.a >= \$\{\(DRAWN_FROM \/ 255\)\.toFixed\(5\)\}\) c = mix\(c, own, k\.a\);/);
  assert.match(shader, /vec3 own = clamp\(d \+ k\.rgb - \.5, 0\., 1\.\);/);
  assert.equal(SLOTS, 8);
});
