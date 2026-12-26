// The brush of the editing view (src/features/legacy/edit3d/paint.ts) and the picture a document sends
// (src/lib/legacy/paintDocApi.ts readPixels is pinned by its layout here).

import { test } from "node:test";
import assert from "node:assert/strict";
import { Stroke, colourAt, coverage, cropped, hexOf, pixelOf, rgbOf, type Brush, type Canvas } from "../../src/features/legacy/edit3d/paint.ts";

const blank = (width: number, height: number, fill = [0, 0, 0, 255]): Canvas => {
  const rgba = new Uint8ClampedArray(width * height * 4);
  for (let i = 0; i < width * height; i++) rgba.set(fill, i * 4);
  return { width, height, rgba };
};
const RED: Brush = { size: 4, hardness: 1, strength: 1, colour: [255, 0, 0, 255] };
const at = (c: Canvas, x: number, y: number) => colourAt(c, x, y)!;

test("a hard brush covers its disc fully and a soft one fades to its rim", () => {
  assert.equal(coverage(RED, 0), 1);
  assert.equal(coverage(RED, 1.5), 1);
  assert.equal(coverage(RED, 3), 0);
  const soft: Brush = { ...RED, size: 20, hardness: 0 };
  assert.equal(coverage(soft, 0), 1);
  assert.ok(Math.abs(coverage(soft, 5) - 0.5) < 1e-9);
  assert.equal(coverage(soft, 10), 0);
  // A brush of one pixel paints the pixel it is in the middle of.
  assert.equal(coverage({ ...RED, size: 1 }, 0), 1);
});

test("a dab paints its disc and nothing else, and the stroke says which part changed", () => {
  const c = blank(16, 16);
  const s = new Stroke(c, RED);
  s.to(8, 8);
  assert.deepEqual(at(c, 8, 8), [255, 0, 0, 255]);
  assert.deepEqual(at(c, 7, 7), [255, 0, 0, 255]);
  assert.deepEqual(at(c, 12, 8), [0, 0, 0, 255]);
  const part = s.part()!;
  assert.ok(part.x >= 5 && part.y >= 5 && part.x + part.width <= 11 && part.y + part.height <= 11, JSON.stringify(part));
  // Every changed pixel lies in the part.
  for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) if (at(c, x, y)[0] !== 0) assert.ok(x >= part.x && x < part.x + part.width && y >= part.y && y < part.y + part.height);
  const sent = cropped(c, part);
  assert.equal(sent.length, part.width * part.height * 4);
  assert.deepEqual([...sent.subarray(((8 - part.y) * part.width + (8 - part.x)) * 4, ((8 - part.y) * part.width + (8 - part.x)) * 4 + 4)], [255, 0, 0, 255]);
});

test("a stroke paints the way between two places, and passing twice over a place paints it once", () => {
  const c = blank(64, 16);
  const half: Brush = { ...RED, strength: 0.5 };
  const s = new Stroke(c, half);
  s.to(4, 8);
  s.to(60, 8);
  for (const x of [4, 20, 33, 47, 59]) assert.deepEqual(at(c, x, 8), [128, 0, 0, 255], `x ${x}`);
  // Back over the same way in the same stroke: no darker.
  s.to(4, 8);
  assert.deepEqual(at(c, 33, 8), [128, 0, 0, 255]);
  // A second stroke over it lays its colour again.
  const again = new Stroke(c, half);
  again.to(33, 8);
  assert.deepEqual(at(c, 33, 8), [192, 0, 0, 255]);
});

test("a brush that lands somewhere else does not paint the way there", () => {
  const c = blank(64, 16);
  const s = new Stroke(c, RED);
  s.to(4, 8);
  s.to(60, 8, false);
  assert.deepEqual(at(c, 4, 8), [255, 0, 0, 255]);
  assert.deepEqual(at(c, 60, 8), [255, 0, 0, 255]);
  assert.deepEqual(at(c, 32, 8), [0, 0, 0, 255]);
});

test("the brush's alpha is painted like its colour, and a stroke at the rim stays inside the picture", () => {
  const c = blank(8, 8, [10, 20, 30, 255]);
  const s = new Stroke(c, { ...RED, colour: [0, 0, 0, 0] });
  s.to(0, 0);
  assert.deepEqual(at(c, 0, 0), [0, 0, 0, 0]);
  assert.deepEqual(s.part(), { x: 0, y: 0, width: 2, height: 2 });
  // Wholly outside: nothing is painted and there is no part.
  const out = new Stroke(c, RED);
  out.to(-20, -20);
  assert.equal(out.part(), null);
});

test("a stroke taken back leaves the picture as it was", () => {
  const c = blank(16, 16, [1, 2, 3, 4]);
  const before = c.rgba.slice();
  const s = new Stroke(c, RED);
  s.to(3, 3);
  s.to(12, 12);
  assert.notDeepEqual(c.rgba, before);
  s.takeBack();
  assert.deepEqual(c.rgba, before);
  assert.equal(s.part(), null);
});

test("a UV names the pixel the game samples, the picture repeating, and colours are read and written as #rrggbb", () => {
  const c = blank(64, 32);
  assert.deepEqual(pixelOf(c, 0.5, 0.25), [32, 8]);
  assert.deepEqual(pixelOf(c, 1.5, -0.75), [32, 8]);
  assert.equal(hexOf([255, 128, 0, 9]), "#ff8000");
  assert.deepEqual(rgbOf("#FF8000"), [255, 128, 0]);
  assert.equal(rgbOf("red"), null);
  assert.equal(colourAt(c, 64, 0), null);
});
