// The texture viewer's reading of pixels: one pixel in words, the pixels round it, the pin and how it moves, and the
// level's histogram. The level is read as it was decoded and never changed.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { around, barOf, hexOf, histogramOf, levelName, moved, pixelAt, shareOf, type Pixels } from "../../src/features/texture/pixels.ts";

/** A level of w by h whose pixel (x, y) is [x, y, x + y, alpha(x, y)]. */
const level = (w: number, h: number, alpha: (x: number, y: number) => number = () => 255): Pixels => {
  const rgba = new Uint8ClampedArray(w * h * 4);
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) rgba.set([x, y, x + y, alpha(x, y)], (y * w + x) * 4);
  return { width: w, height: h, rgba };
};
const read = (path: string) => readFileSync(path, "utf8");

test("a pixel is read by its place, and outside the level there is none", () => {
  const l = level(4, 3);
  assert.deepEqual(pixelAt(l, 0, 0), [0, 0, 0, 255]);
  assert.deepEqual(pixelAt(l, 3, 2), [3, 2, 5, 255]);
  for (const [x, y] of [[-1, 0], [0, -1], [4, 0], [0, 3], [1.5, 0], [Number.NaN, 0]] as const) assert.equal(pixelAt(l, x, y), null, `${x},${y}`);
});

test("a colour is written as a style sheet writes it, with its alpha only when it is not opaque", () => {
  assert.equal(hexOf([140, 208, 246, 255]), "#8CD0F6");
  assert.equal(hexOf([0, 0, 0, 255]), "#000000");
  assert.equal(hexOf([255, 1, 16, 0]), "#FF011000");
  assert.equal(hexOf([10, 11, 12, 128]), "#0A0B0C80");
});

test("the pixels round the one read come row by row, with nothing where the level ends", () => {
  const l = level(4, 3);
  const box = around(l, 0, 0, 1);
  assert.equal(box.length, 9);
  assert.deepEqual(box.map((p) => (p ? `${p[0]},${p[1]}` : "-")), ["-", "-", "-", "-", "0,0", "1,0", "-", "0,1", "1,1"]);
  assert.deepEqual(around(l, 2, 1, 1)[4], [2, 1, 3, 255], "the one read is in the middle");
  assert.equal(around(l, 1, 1, 5).length, 121, "eleven each way, as the inspector draws them");
});

test("a pinned pixel moves by the arrow keys and stops at the level's edge", () => {
  const l = { width: 32, height: 16 };
  assert.deepEqual(moved(l, 7, 14, 1, 0), { x: 8, y: 14 });
  assert.deepEqual(moved(l, 7, 14, 0, 8), { x: 7, y: 15 });
  assert.deepEqual(moved(l, 2, 2, -8, -8), { x: 0, y: 0 });
  assert.deepEqual(moved(l, 31, 0, 8, 0), { x: 31, y: 0 });
});

test("every pixel of the level is counted: its values by channel, and how much is opaque and clear", () => {
  const l = level(4, 2, (x, y) => (y === 0 ? 255 : x === 0 ? 0 : 128));
  const h = histogramOf(l);
  assert.equal(h.total, 8);
  assert.equal(h.opaque, 4);
  assert.equal(h.clear, 1);
  assert.deepEqual([...h.r.slice(0, 5)], [2, 2, 2, 2, 0], "x is 0 to 3, twice");
  assert.deepEqual([...h.g.slice(0, 3)], [4, 4, 0], "y is 0 or 1, four times each");
  assert.equal(h.r.reduce((a, b) => a + b, 0), 8);
  assert.equal(h.b.reduce((a, b) => a + b, 0), 8);
  assert.equal(h.most, 4);
  assert.deepEqual([...l.rgba.slice(0, 4)], [0, 0, 0, 255], "the level is not changed");
  const empty = histogramOf({ width: 0, height: 0, rgba: new Uint8ClampedArray(0) });
  assert.deepEqual([empty.total, empty.most, empty.opaque, empty.clear], [0, 0, 0, 0]);
});

test("the plot is by the square root of the count, and a share reads 0% only when there is none", () => {
  assert.equal(barOf(0, 100), 0);
  assert.equal(barOf(100, 100), 1);
  assert.equal(barOf(25, 100), 0.5);
  assert.equal(barOf(5, 0), 0, "an empty level draws nothing");
  assert.equal(shareOf(0, 1000), "0%");
  assert.equal(shareOf(1, 100000), "0.0%", "a few: not none");
  assert.equal(shareOf(879, 1000), "87.9%");
  assert.equal(shareOf(1000, 1000), "100%");
  assert.equal(shareOf(3, 0), "0%");
  assert.deepEqual([levelName(0), levelName(1), levelName(9)], ["Base", "Mip 1", "Mip 9"]);
});

test("the viewer pins a pixel by a click or P, moves it by the arrow keys, and lets it go with the level", () => {
  const editor = read("src/features/TextureEditor.tsx");
  assert.match(editor, /useEffect\(\(\) => setPin\(null\), \[level, mode, info\.revision\]\);/, "a pin is of one level of one picture");
  assert.match(editor, /const read: Read \| null = pin \?\? \(hover \? \{ side: hover\.side, x: hover\.x, y: hover\.y \} : null\);/, "pinned, the inspector reads the pin and not the pointer");
  assert.match(editor, /else if \(k === "p"\) viewRef\.current\?\.togglePin\(\);/);
  assert.match(editor, /if \(!from \|\| e\.button !== 0 \|\| Math\.abs\(e\.clientX - from\.x\) > 3 \|\| Math\.abs\(e\.clientY - from\.y\) > 3\) return;/, "a drag moves the picture and pins nothing");
  assert.match(editor, /onPin\(\{ side: pin\.side, \.\.\.movedPin\(l, pin\.x, pin\.y, by\[0\]!, by\[1\]!\) \}\);/);
  assert.match(editor, /const step = e\.shiftKey \? 8 : 1;/);
  assert.match(editor, /tabIndex=\{0\}\s+role="group"/, "the keyboard reaches the picture");
  const panel = read("src/features/texture/PixelInspector.tsx");
  assert.match(panel, /const h = useMemo\(\(\) => \(level \? histogramOf\(level\) : null\), \[level\]\);/, "counted once for a level, not on every pointer move");
  assert.match(panel, /const wanted = shown \|\| size\[0\] \* size\[1\] <= MOST_FOR_THUMB;/, "a very large level is not fetched for a picture 40 wide");
  assert.doesNotMatch(panel, /invoke\(|api\.texture(?!Level)/, "it reads; it writes nothing");
});
