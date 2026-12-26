// A texture's small picture in its file's Properties: what the backend answers is checked before it is drawn.
import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { PEEK_SIDE, drawnPixels, hasClear, peekOf, peekSaid } from "../../src/features/texture/peekRules.ts";

const read = (path: string) => readFileSync(new URL(`../../${path}`, import.meta.url), "utf8");

function answer(width: number, height: number, fullWidth: number, fullHeight: number, bytes = width * height * 4): ArrayBuffer {
  const out = new ArrayBuffer(16 + bytes);
  const head = new DataView(out);
  [width, height, fullWidth, fullHeight].forEach((n, i) => head.setUint32(i * 4, n, true));
  new Uint8Array(out, 16).fill(255);
  return out;
}

test("the answer is a picture only when its bytes are what its size says", () => {
  const p = peekOf(answer(2, 3, 8, 12));
  assert.ok(p);
  assert.deepEqual([p.width, p.height, p.fullWidth, p.fullHeight, p.pixels.length], [2, 3, 8, 12, 24]);
  assert.equal(peekOf(new ArrayBuffer(8)), null, "no size");
  assert.equal(peekOf(answer(0, 3, 8, 12, 0)), null, "a side of zero");
  assert.equal(peekOf(answer(2, 3, 8, 12, 20)), null, "fewer bytes than its size");
  assert.equal(peekOf(answer(2, 3, 8, 12, 28)), null, "more bytes than its size");
  assert.equal(peekOf(answer(4, 4, 2, 2)), null, "a level larger than its texture");
  assert.equal(peekOf(answer(9000, 1, 9000, 1, 0)), null, "past the largest side");
});

test("its size is said once, and with the level drawn when that is smaller", () => {
  assert.equal(peekSaid({ width: 64, height: 64, fullWidth: 64, fullHeight: 64 }), "64 × 64");
  assert.equal(peekSaid({ width: 512, height: 256, fullWidth: 2048, fullHeight: 1024 }), "2048 × 1024, shown from its 512 × 256 level");
});

test("see-through is said only for a picture that has it", () => {
  assert.equal(hasClear(new Uint8ClampedArray([1, 2, 3, 255, 4, 5, 6, 255])), false);
  assert.equal(hasClear(new Uint8ClampedArray([1, 2, 3, 255, 4, 5, 6, 254])), true);
  assert.equal(hasClear(new Uint8ClampedArray([])), false);
});

test("without its alpha every pixel is drawn solid, and what was read is not changed", () => {
  const read = new Uint8ClampedArray([1, 2, 3, 0, 4, 5, 6, 128]);
  assert.equal(drawnPixels(read, true), read, "with its alpha: as it is");
  assert.deepEqual([...drawnPixels(read, false)], [1, 2, 3, 255, 4, 5, 6, 255]);
  assert.deepEqual([...read], [1, 2, 3, 0, 4, 5, 6, 128]);
});

test("the picture is read for the file shown, keeps nothing open and never shows the file before's", () => {
  const peek = read("src/features/texture/Peek.tsx");
  assert.match(peek, /api\.texturePeek\(archiveId, entry, PEEK_SIDE\)/);
  assert.match(peek, /const mine = got\?\.of === of \? got : null;/, "an answer for another file is not drawn");
  assert.match(peek, /return \(\) => void \(live = false\);/, "a late answer is dropped");
  assert.doesNotMatch(peek, /textureOpen|textureClose/, "the texture's editor is not opened or closed by a look");
  assert.equal(PEEK_SIDE, 512);
  const inspector = read("src/features/Inspector.tsx");
  assert.match(inspector, /\{assetType === "texture" && <TexturePeek archiveId=\{inspector\.archiveId\} entry=\{d\.index\} name=\{d\.name\} \/>\}/);
  const backend = read("src-tauri/src/commands/textures.rs");
  assert.match(backend, /pub async fn texture_peek\(/);
  assert.match(read("src-tauri/src/lib.rs"), /textures::texture_peek,/);
});
