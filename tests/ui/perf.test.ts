// The 3D picture's own counts: what a scene holds for the graphics card, the card's time where it is measured, and a
// measurement said in words.
import { test } from "node:test";
import assert from "node:assert/strict";
import { heldBy } from "../../src/features/servermap/perf/held.ts";
import { gpuTime, type TimerGl } from "../../src/features/servermap/perf/gpuTime.ts";
import { heatOf, heatPixels, heatText, middleFrom, slower, spotsOf } from "../../src/features/servermap/perf/mapHeat.ts";
import { gameRate, gameStats } from "../../src/features/servermap/perf/gameCounters.ts";
import { atShare, BUDGET, measuredOf, measuredText, targetWords } from "../../src/features/servermap/perf/measure.ts";

const sceneOf = (objects: unknown[]) => ({ traverse: (each: (o: unknown) => void) => objects.forEach(each) });

test("a scene's shapes and textures are counted once each, however many meshes share them", () => {
  const positions = new Float32Array(300), index = new Uint16Array(60), matrices = new Float32Array(16 * 8);
  const geometry = { attributes: { position: { array: positions }, uv: { array: new Float32Array(200) } }, index: { array: index } };
  const skin = { isTexture: true, image: { data: new Uint8Array(64 * 64 * 4), width: 64, height: 64 }, generateMipmaps: true, mipmaps: [] };
  const picture = { isTexture: true, image: { width: 100, height: 50 }, generateMipmaps: false, mipmaps: [] };
  const packed = { isTexture: true, image: { width: 256, height: 256 }, mipmaps: [{ data: new Uint8Array(1000) }, { data: new Uint8Array(250) }] };
  const material = { map: skin, alphaMap: null, color: { r: 1 } };
  const shader = { uniforms: { layers: { value: [picture, packed] }, tile: { value: 4 }, same: { value: skin } } };
  const held = heldBy(sceneOf([
    { geometry, material, instanceMatrix: { array: matrices } },
    { geometry, material, instanceMatrix: { array: matrices } }, // a second part of the batch: nothing new
    { geometry: { attributes: { position: { data: { array: positions } } } }, material: [shader, material] }, // the same array, interleaved
    { isGroup: true },
    null,
  ]));
  assert.deepEqual(held, {
    textures: 3, textureBytes: Math.round((64 * 64 * 4 * 4) / 3) + 100 * 50 * 4 + 1250,
    shapes: 2, meshBytes: positions.byteLength + 200 * 4 + index.byteLength + matrices.byteLength,
  });
  assert.deepEqual(heldBy(sceneOf([])), { textures: 0, textureBytes: 0, shapes: 0, meshBytes: 0 });
});

/** A context that answers a timed picture `after` asks later with `ns`; `spoilt`: the card says the time is no good. */
function fakeGl(after: number, ns: number, spoilt = false) {
  const log: string[] = [], asked = new Map<object, number>();
  const gl: TimerGl & { log: string[] } = {
    log,
    getExtension: (name) => (name === "EXT_disjoint_timer_query_webgl2" ? { TIME_ELAPSED_EXT: 1, GPU_DISJOINT_EXT: 2 } : null),
    createQuery: () => ({}),
    deleteQuery: () => void log.push("delete"),
    beginQuery: () => void log.push("begin"),
    endQuery: () => void log.push("end"),
    getQueryParameter: (q: never, name: number) => {
      const n = (asked.get(q) ?? 0) + (name === 10 ? 1 : 0);
      asked.set(q, n);
      return name === 10 ? n > after : ns;
    },
    getParameter: () => spoilt,
    QUERY_RESULT: 11,
    QUERY_RESULT_AVAILABLE: 10,
  };
  return gl;
}

test("the card's time is one picture's, taken when it is ready, and the next is timed only then", () => {
  const gl = fakeGl(2, 4_500_000), card = gpuTime(gl);
  assert.equal(card.measured, true);
  for (let picture = 0; picture < 3; picture++) (card.begin(), card.end());
  // One picture was timed; the two after it found its answer not ready, and timed nothing.
  assert.deepEqual(gl.log, ["begin", "end"]);
  assert.equal(card.ms, null);
  (card.begin(), card.end());
  assert.equal(card.ms, 4.5);
  assert.deepEqual(gl.log, ["begin", "end", "delete", "begin", "end"]);
  card.dispose();
  assert.equal(gl.log.at(-1), "delete");
});

test("a spoilt time is not said, and where the card is not timed nothing is", () => {
  const gl = fakeGl(0, 9_000_000, true), card = gpuTime(gl);
  for (let picture = 0; picture < 4; picture++) (card.begin(), card.end());
  assert.equal(card.ms, null);
  // A time said before is not kept once the card spoils the next: it would be shown as the latest picture's.
  const good = fakeGl(0, 3_000_000), later = gpuTime(good);
  for (let picture = 0; picture < 2; picture++) (later.begin(), later.end());
  assert.equal(later.ms, 3);
  good.getParameter = () => true;
  (later.begin(), later.end());
  assert.equal(later.ms, null);
  for (const none of [null, { getExtension: () => null, getParameter: () => null }, { ...fakeGl(0, 1), createQuery: undefined }]) {
    const off = gpuTime(none);
    (off.begin(), off.end(), off.dispose());
    assert.deepEqual([off.measured, off.ms], [false, null]);
  }
});

test("a measurement says its middle, its 95th and its longest, and whether sixty a second fit", () => {
  const cpu = Array.from({ length: 100 }, (_, i) => i + 1), last = { calls: 2671, triangles: 4078415, shown: 611, instances: 37180 };
  assert.equal(atShare([1, 2, 3, 4], 0.5), 3);
  assert.ok(Number.isNaN(atShare([], 0.5)));
  const slow = measuredOf(2000, 100, cpu, [20, 10, NaN], last);
  assert.deepEqual(slow.cpu, { middle: 51, most95: 96, most: 100 });
  assert.deepEqual(slow.gpu, { middle: 20, most95: 20, most: 20, timed: 2 });
  assert.equal(slow.rate, 50);
  assert.match(targetWords(slow), /the page alone took 96\.0 ms, so this view does not hold 60\./);
  const card = measuredOf(3000, 150, [5, 6, 7], [18], last);
  assert.match(targetWords(card), /the graphics card took 18\.0 ms, so this view does not hold 60\./);
  const held = measuredOf(3000, 225, [5, 6, 7], [9, 11], last);
  // One long picture in a hundred does not fail a view: the 95th is what is held against the 16.7 ms.
  const once = measuredOf(3000, 225, [5, 6, 7], [...Array.from({ length: 99 }, () => 8), 40], last);
  assert.deepEqual([once.gpu!.most95, once.gpu!.most], [8, 40]);
  assert.match(targetWords(once), /This view holds 60\./);
  assert.match(targetWords(held), new RegExp(`60 a second leave ${BUDGET.toFixed(1)} ms a picture: the page took 7\\.0 ms and the card 11\\.0 ms, and 75\\.0 a second were drawn\\. This view holds 60\\.`));
  assert.match(targetWords(measuredOf(3000, 120, [5], [], last)), /yet 40\.0 a second were drawn: something else held the picture back\./);
  assert.equal(targetWords(measuredOf(3000, 0, [], [], last)), "No picture was drawn, so nothing is known.");
  assert.equal(measuredText(held, "Map 1 from above").split("\n")[0], "Map 1 from above: 225 pictures in 3.0 s, 75.0 a second.");
  assert.match(measuredText(held, "x"), /2,671 draw calls, 4,078,415 triangles, 611 of 37,180 placed instances in view\./);
  assert.match(measuredText(measuredOf(1000, 60, [4], [], { ...last, shown: null, instances: null }), "x"), /The graphics card: not measured here\.\n2,671 draw calls, 4,078,415 triangles\.\n/);
});

test("the game picture's counters are said in the page's units, and what the tool did not measure stays unsaid", () => {
  const c = { start: 4, seq: 900, frame_us: 359, gpu_us: 383, draw_calls: 1332, instances_drawn: 7152, instances: 13625, triangles_drawn: 4080235, textures: 500, texture_bytes: 173254504, mesh_bytes: 64602552, pick_us: 6 };
  assert.deepEqual(gameStats(c), { cpu: 0.359, gpu: 0.383, calls: 1332, shown: 7152, instances: 13625, triangles: 4080235, textures: 500, textureBytes: 173254504, meshBytes: 64602552, pick: 0.006 });
  const { gpu_us: _g, pick_us: _p, ...bare } = c;
  assert.deepEqual([gameStats(bare).gpu, gameStats(bare).pick], [null, null]);
  // Pictures a second by the tool's own count of frames; another start counts from its own beginning.
  assert.equal(gameRate({ at: 1000, frame: 900, start: 4 }, { at: 1500, frame: 930, start: 4 }), 60);
  assert.equal(gameRate(null, { at: 1500, frame: 930, start: 4 }), null);
  assert.equal(gameRate({ at: 1000, frame: 900, start: 4 }, { at: 1500, frame: 12, start: 5 }), null);
  assert.equal(gameRate({ at: 1000, frame: 900, start: 4 }, { at: 1500, frame: 12, start: 4 }), null);
  assert.equal(gameRate({ at: 1000, frame: 900, start: 4 }, { at: 1000, frame: 930, start: 4 }), null);
  // The first frames after the picture stood still are not spread over the rest: 12 frames in 10.5 s are not "1 a second".
  assert.equal(gameRate({ at: 1000, frame: 900, start: 4 }, { at: 11500, frame: 912, start: 4 }), null);
});

test("the whole map is measured place by place: the first pictures of a place do not count, and a place over 60's time is red", () => {
  // 8 x 8 places of a map 1024 wide, row by row from the south-west.
  const spots = spotsOf(1024);
  assert.equal(spots.length, 64);
  assert.deepEqual([spots[0], spots[1], spots[8], spots[63]], [{ x: 64, z: 64 }, { x: 192, z: 64 }, { x: 64, z: 192 }, { x: 960, z: 960 }]);
  assert.deepEqual(spotsOf(0), []);
  // The first pictures at a place send the card what was not seen before: their time is not the place's.
  assert.equal(middleFrom([90, 40, 12, 5, 6, 4], 3), 5);
  assert.equal(middleFrom([null, null, 7, null, 3, null, 5], 2), 5);
  assert.equal(middleFrom([90, 40], 3), null);
  const timed = spots.slice(0, 3).map((s, i) => ({ ...s, page: [4, 20, 6][i]!, card: [8, 5, null][i]!, calls: 100 + i, triangles: 1000 }));
  const heat = heatOf(1024, timed);
  // A place is as slow as the longer of the page's time and the card's; the slowest are first.
  assert.deepEqual(timed.map(slower), [8, 20, 6]);
  assert.deepEqual(heat.slowest.map((t) => t.x), [192, 64, 320]);
  assert.equal(heat.over, 1);
  assert.equal(heat.step, 128);
  const px = heatPixels(heat);
  assert.equal(px.length, 64 * 4);
  assert.deepEqual([...px.slice(4, 8)], [235, 40, 40, 190], "over 16.7 ms: red");
  assert.ok(px[3]! > 0 && px[0] !== 235, "under: coloured, not red");
  assert.deepEqual([...px.slice(12, 16)], [0, 0, 0, 0], "not timed: clear");
  const text = heatText(heat, "Map 1", 205.4);
  assert.match(text, /^Map 1: 3 of 64 places \(stopped\) of 128 x 128 steps, each looked at from 205 steps away, 16 pictures each\./);
  assert.match(text, /6\.0 ms at the quickest place, 8\.0 ms at the middle one and 20\.0 ms at the slowest/);
  assert.match(text, /1 place takes longer than the 16\.7 ms a picture has at 60 a second\./);
  assert.match(text, /20\.0 ms at 192, 64: the page 20\.0 ms, the card 5\.0 ms, 101 draw calls, 1,000 triangles/);
  assert.match(text, /the card not measured/);
  assert.equal(heatText(heatOf(1024, []), "Map 1", 0), "Map 1: no place was timed.");
});
