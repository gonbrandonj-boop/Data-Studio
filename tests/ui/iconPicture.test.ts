// A model's view made an icon's picture (src/lib/legacy/iconPicture.ts): cut to the model, centred, the mean of the
// pixels under each of its own, in the bytes a picture file holds.
import assert from "node:assert/strict";
import test from "node:test";
import { readFileSync } from "node:fs";
import { MARGIN, MOST_MARGIN, PNG_CROPS, PNG_SIDES, alphaOf, drawnBox, pngName, savedWords, squareOf, srgbByte } from "../../src/lib/legacy/iconPicture.ts";

/** A `width` x `height` view, clear but for one box of a linear colour at an alpha (multiplied in, as a view has it). */
function view(width: number, height: number, box: { x: number; y: number; width: number; height: number }, colour: [number, number, number], alpha = 1) {
  const pixels = new Float32Array(width * height * 4);
  for (let y = box.y; y < box.y + box.height; y++)
    for (let x = box.x; x < box.x + box.width; x++) pixels.set([colour[0] * alpha, colour[1] * alpha, colour[2] * alpha, alpha], (y * width + x) * 4);
  return pixels;
}
const at = (picture: Uint8ClampedArray, side: number, x: number, y: number) => [...picture.subarray((y * side + x) * 4, (y * side + x) * 4 + 4)];

test("a linear colour is written as the byte a picture file holds", () => {
  assert.equal(srgbByte(0), 0);
  assert.equal(srgbByte(1), 255);
  assert.equal(srgbByte(0.2140411), 127, "middle grey");
  assert.equal(srgbByte(0.001), 3, "the straight part near black");
  assert.equal(srgbByte(-1), 0);
  assert.equal(srgbByte(7), 255);
});

test("what is drawn is found as one box, and a clear view has none", () => {
  const box = { x: 30, y: 12, width: 40, height: 20 };
  assert.deepEqual(drawnBox(view(100, 60, box, [1, 0, 0]), 100, 1), box);
  assert.equal(drawnBox(new Float32Array(100 * 60 * 4), 100, 1), null);
  assert.equal(squareOf(new Float32Array(100 * 60 * 4), 100, 60, 1, 32), null);
  assert.equal(squareOf(new Float32Array(7), 100, 60, 1, 32), null, "a view that is not whole");
});

test("the model is cut out, put in the middle and fills the square but for the margin", () => {
  // A wide box off to one side of a wide view: 80 x 40 of 200 x 100.
  const picture = squareOf(view(200, 100, { x: 100, y: 10, width: 80, height: 40 }, [0.2140411, 1, 0]), 200, 100, 1, 32)!;
  const edge = 32 * MARGIN;
  // Its longer side runs from margin to margin; the shorter is half of that, in the middle.
  assert.deepEqual(at(picture, 32, edge, 16), [127, 255, 0, 255]);
  assert.deepEqual(at(picture, 32, 31 - edge, 16), [127, 255, 0, 255]);
  assert.deepEqual(at(picture, 32, edge - 1, 16), [0, 0, 0, 0]);
  assert.deepEqual(at(picture, 32, 16, 8), [0, 0, 0, 0], "above the box");
  assert.deepEqual(at(picture, 32, 16, 9), [127, 255, 0, 255]);
  assert.deepEqual(at(picture, 32, 16, 22), [127, 255, 0, 255]);
  assert.deepEqual(at(picture, 32, 16, 23), [0, 0, 0, 0], "under the box");
});

test("a pixel half over the model is half clear and keeps the model's colour, not the black around it", () => {
  // 56 view pixels onto 28: a box cut one view pixel short on its left covers half of its first pixel there.
  const whole = view(64, 64, { x: 4, y: 4, width: 56, height: 56 }, [1, 1, 1]);
  for (let y = 4; y < 60; y++) whole.fill(0, (y * 64 + 4) * 4, (y * 64 + 5) * 4);
  whole.set([1, 1, 1, 1], (4 * 64 + 4) * 4); // the box itself still starts at x 4
  const picture = squareOf(whole, 64, 64, 1, 32)!;
  assert.deepEqual(at(picture, 32, 2, 10), [255, 255, 255, 128]);
  assert.deepEqual(at(picture, 32, 3, 10), [255, 255, 255, 255]);
});

test("a see-through model keeps its alpha and its own colour; bytes are read as floats are", () => {
  const glass = squareOf(view(40, 40, { x: 10, y: 10, width: 20, height: 20 }, [1, 0.2140411, 0], 0.5), 40, 40, 1, 16)!;
  assert.deepEqual(at(glass, 16, 8, 8), [255, 127, 0, 128]);
  const bytes = new Uint8Array(40 * 40 * 4);
  for (let y = 10; y < 30; y++) for (let x = 10; x < 30; x++) bytes.set([255, 0, 0, 255], (y * 40 + x) * 4);
  assert.deepEqual(at(squareOf(bytes, 40, 40, 255, 16)!, 16, 8, 8), [255, 0, 0, 255]);
});

test("a model smaller than the square is made larger, not left in a corner", () => {
  const picture = squareOf(view(50, 50, { x: 3, y: 40, width: 4, height: 4 }, [0, 0, 1]), 50, 50, 1, 32)!;
  assert.deepEqual(at(picture, 32, 2, 2), [0, 0, 255, 255]);
  assert.deepEqual(at(picture, 32, 29, 29), [0, 0, 255, 255]);
  assert.deepEqual(at(picture, 32, 1, 1), [0, 0, 0, 0]);
});

test("the cut chooses how much of the square is left clear, and the icon's own cut is what it was", () => {
  // A 40x20 box in a 100x60 view, as a 64 square.
  const pixels = view(100, 60, { x: 30, y: 20, width: 40, height: 20 }, [1, 0, 0]);
  const columns = (picture: Uint8ClampedArray, side: number) => {
    const row = side >> 1;
    let [first, last] = [-1, -1];
    for (let x = 0; x < side; x++) if (picture[(row * side + x) * 4 + 3]! > 0) (first < 0 && (first = x), (last = x));
    return [first, last];
  };
  // To the edge: the longer side fills the square.
  assert.deepEqual(columns(squareOf(pixels, 100, 60, 1, 64, 0)!, 64), [0, 63]);
  // An icon's room: a sixteenth on each side; and that is what no margin given means.
  const icon = squareOf(pixels, 100, 60, 1, 64, MARGIN)!;
  assert.deepEqual(columns(icon, 64), [4, 59]);
  assert.deepEqual(squareOf(pixels, 100, 60, 1, 64), icon);
  // Never so much room that the model is less than half the square, and never less than none.
  assert.deepEqual(columns(squareOf(pixels, 100, 60, 1, 64, 0.9)!, 64), columns(squareOf(pixels, 100, 60, 1, 64, MOST_MARGIN)!, 64));
  assert.deepEqual(squareOf(pixels, 100, 60, 1, 64, -1), squareOf(pixels, 100, 60, 1, 64, 0));
  // The model stays in the middle and as wide as it is tall times two, whatever the cut.
  for (const { margin } of PNG_CROPS) {
    const [a, b] = columns(squareOf(pixels, 100, 60, 1, 64, margin)!, 64);
    assert.equal(a! + b!, 63, `margin ${margin}`);
  }
  assert.ok(PNG_SIDES.every((s) => s >= 1 && s <= 512) && PNG_SIDES.includes(128));
  assert.deepEqual(PNG_CROPS.map((c) => c.margin), [0, MARGIN, 1 / 6]);
});

test("the picture's edge is counted, the name offered ends in .png, and what was saved is said", () => {
  const picture = new Uint8ClampedArray([0, 0, 0, 0, 9, 9, 9, 255, 9, 9, 9, 128, 9, 9, 9, 1]);
  assert.deepEqual(alphaOf(picture), { clear: 1, partly: 2, solid: 1 });
  assert.equal(pngName("Item\\Weapon\\sword_01.3DO", 128), "sword_01_128.png");
  assert.equal(pngName("a/b/c.d.ITM", 32), "c.d_32.png");
  assert.equal(pngName("", 64), "model_64.png");
  assert.equal(pngName('we:ird*"na|me?.3DC', 16), "we_ird__na_me__16.png");
  assert.equal(savedWords("D:\\out\\a.png", { bytes: 12345, side: 64, clear: 3000, partly: 96 }), "Saved D:\\out\\a.png: 64x64 pixels, 12,345 bytes. 3,000 of 4,096 pixels are clear and 96 at the model's rim are partly see-through.");
});

test("the dialog writes nothing until a file was named, and the studio takes a whole picture and a .png name only", () => {
  const dialog = readFileSync(new URL("../../src/features/legacy/ViewPng.tsx", import.meta.url), "utf8");
  // No file named: back out before anything is sent; and the picture is the one shown.
  assert.match(dialog, /const file = await api\.saveFile\(.*\["png"\].*\);\s+\/\/[^\n]*\n\s+if \(!file\) return;/);
  assert.match(dialog, /editApi\.viewPng\(side, picture, file\)/);
  assert.match(dialog, /take\(side, margin\)/);
  // Closing is not possible in the middle of a save, and Cancel sends nothing.
  assert.match(dialog, /onClose=\{\(\) => !busy && setOpen\(false\)\}/);
  const rust = readFileSync(new URL("../../src-tauri/src/legacy/view_png.rs", import.meta.url), "utf8");
  assert.match(rust, /eq_ignore_ascii_case\("png"\)/);
  assert.match(rust, /refuse_export_into\(state, file, "The picture file"\)/);
  assert.match(rust, /write_atomic\(&to, &png\)/);
  // The row's own icon and its sheet code are as they were; the model editor's button opens the icon capture's
  // room, which asks for the icon the same way (captureRules.test.ts).
  const row = readFileSync(new URL("../../src/features/legacy/IconFromModel.tsx", import.meta.url), "utf8");
  assert.match(row, /editApi\.iconFromView\(archiveId, offer\.cell, VIEW_SIDE, offer\.picture, seen\)/);
  const viewer = readFileSync(new URL("../../src/features/ModelViewer.tsx", import.meta.url), "utf8");
  assert.match(viewer, /\{row && moves && <IconButton icon=\{Camera\} label="Capture icon from model" data-model-capture aria-haspopup="dialog" onClick=\{\(\) => setCapturing\(true\)\} \/>\}/);
  assert.match(viewer, /<CaptureRoom meshes=\{meshes\} name=\{rowName \?\? baseName\(info\.title\)\} file=\{rowName \? baseName\(info\.title\) : null\} archiveId=\{moves\.archiveId\} row=\{row\} onClose=\{\(\) => setCapturing\(false\)\} alpha=\{alpha\} hidden=\{hidden\} doubleSided=\{options\.doubleSided\} \/>/);
  assert.match(viewer, /<ViewPng title=\{info\.title\} take=\{takePng\} \/>/);
});
