// A texture's base level against a lower level under one divider (v31 TEX-003): the rules, and the pins of the view.
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { WIPE_LEAP, WIPE_STEP, baseShown, samePlace, valueAt, wipeKey, wipeWords } from "../../src/features/texture/baseRules.ts";

const read = (path: string) => readFileSync(path, "utf8");

test("a pixel of one level is the pixel of another at the same place of the picture", () => {
  const base = { width: 256, height: 256 }, mip2 = { width: 64, height: 64 };
  assert.deepEqual(samePlace(base, 0, 0, mip2), { x: 0, y: 0 });
  assert.deepEqual(samePlace(base, 255, 255, mip2), { x: 63, y: 63 }, "the last pixel stays inside");
  assert.deepEqual(samePlace(base, 120, 67, mip2), { x: 30, y: 16 });
  // Back from the lower level: the middle of the four by four base pixels it was made from.
  assert.deepEqual(samePlace(mip2, 30, 16, base), { x: 122, y: 66 });
  // Sides that do not halve evenly (33 x 17, its level 1 is 16 x 8) and a level of one pixel.
  assert.deepEqual(samePlace({ width: 33, height: 17 }, 32, 16, { width: 16, height: 8 }), { x: 15, y: 7 });
  assert.deepEqual(samePlace(base, 200, 9, { width: 1, height: 1 }), { x: 0, y: 0 });
});

test("a value is read inside the picture only", () => {
  const l = { width: 2, height: 1, rgba: new Uint8ClampedArray([1, 2, 3, 4, 5, 6, 7, 8]) };
  assert.deepEqual(valueAt(l, 1, 0), [5, 6, 7, 8]);
  assert.equal(valueAt(l, 2, 0), null);
  assert.equal(valueAt(l, 0, -1), null);
});

test("the base has nothing to stand against: choosing it ends the comparison", () => {
  assert.equal(baseShown(true, 2), true);
  assert.equal(baseShown(true, 0), false);
  assert.equal(baseShown(false, 2), false);
});

test("the divider moves by the arrow keys, further with Shift, to an edge by Home and End, never past one", () => {
  assert.equal(wipeKey("ArrowRight", false, 0.5), 0.5 + WIPE_STEP);
  assert.equal(wipeKey("ArrowLeft", true, 0.5), 0.5 - WIPE_LEAP);
  assert.equal(wipeKey("ArrowLeft", true, 0.04), 0);
  assert.equal(wipeKey("ArrowRight", false, 0.995), 1);
  assert.equal(wipeKey("Home", false, 0.7), 0);
  assert.equal(wipeKey("End", false, 0.7), 1);
  // A slider's keys: up adds and down lessens as right and left do, so no arrow leaks to the picture's pin.
  assert.equal(wipeKey("ArrowUp", false, 0.5), 0.5 + WIPE_STEP);
  assert.equal(wipeKey("ArrowDown", false, 0.5), 0.5 - WIPE_STEP);
  assert.equal(wipeKey("PageUp", false, 0.5), 0.5 + WIPE_LEAP);
  assert.equal(wipeKey("PageDown", false, 0.95), 0.85);
  assert.equal(wipeKey("p", false, 0.5), null, "not the divider's key");
  assert.equal(wipeKey("toString", false, 0.5), null);
  assert.equal(wipeWords(0.4, "Base", "Mip 2"), "Base 40 %, Mip 2 60 %");
  assert.equal(wipeWords(1.2, "Base", "Mip 2"), "Base 100 %, Mip 2 0 %");
});

test("the view shows the base and the level as one picture, and the divider is a slider the keyboard reaches", () => {
  const editor = read("src/features/TextureEditor.tsx");
  assert.match(editor, /const DIVIDED: Partial<Record<Compare, readonly \[Side, Side\]>> = \{ wipe: \["current", "replacement"\], base: \["base", "current"\] \};/);
  assert.match(editor, /const mode: Compare = compare === "base" \? \(baseShown\(true, level\) \? "base" : "current"\) : replacement \? compare : "current";/);
  assert.match(editor, /const levelOf = \(side: Side\) => \(side === "base" \? 0 : /, "the base is level 0 of the current picture");
  assert.match(editor, /\$\{side === "base" \? "current" : side\}:\$\{n\}/, "one cache entry for a level, whichever side asks");
  assert.match(editor, /if \(compare === "base" \? n === 0 : mode === "replacement"\) setCompare\("current"\);/, "the base exits the comparison");
  // Both are drawn at one size, measured in the chosen level's pixels: a place of the picture is at one place of the
  // window, and the comparison turned on or off leaves the picture as large as it was.
  assert.match(editor, /const first = levels\[mode === "base" \? "current" : sides\[0\]!\];/);
  assert.match(editor, /const w = first\.width \* z;\s+const h = first\.height \* z;/);
  assert.match(editor, /useEffect\(\(\) => setHover\(null\), \[level, mode, info\.revision\]\);/, "what the pointer read is of one level and side");
  assert.match(editor, /under\.current && sides\.includes\(under\.current\.side\) \? under\.current : null/, "P pins no place of a side that is gone");
  assert.match(editor, /if \(divided\) return \{ side: divided\[x < wipe \* size\.w \? 0 : 1\], pane: 0 \};/);
  assert.match(editor, /if \(!divided\) \{\s+for \(const \[s, pane\] of/, "no pixel grid over two levels of different pixels");
  assert.match(editor, /<HistogramPanel level=\{data\[mode === "base" \? "current" : shown\[0\]!\] \?\? null\} \/>/, "the counts are the chosen level's");
  assert.match(editor, /<BaseRead at=\{\(pin \?\? hover\)!\} base=\{data\.base \?\? null\} lower=\{data\.current \?\? null\}/);
  assert.match(editor, /aria-disabled=\{level === 0 \|\| undefined\}/, "at the base the button says why and keeps the keyboard");
  const parts = read("src/features/texture/BaseCompare.tsx");
  assert.match(parts, /role="slider"\s+tabIndex=\{0\}/);
  assert.match(parts, /aria-valuetext=\{wipeWords\(at, left, right\)\}/);
  assert.match(parts, /const to = wipeKey\(e\.key, e\.shiftKey, at\);\s+if \(to === null\) return;\s+e\.preventDefault\(\);\s+e\.stopPropagation\(\);/, "a key of the divider is not also the picture's");
  assert.doesNotMatch(parts, /invoke\(|api\./, "it reads; it writes nothing");
});
