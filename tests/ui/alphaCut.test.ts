import { test } from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { alphaCut } from "../../src/components/alphaCut.ts";

test("without a record's alpha byte (the Models page) a texture with transparent texels is cut at 0.5", () => {
  assert.equal(alphaCut(undefined, true), 0.5);
  assert.equal(alphaCut(undefined, false), 0);
});

test("a record with alpha byte 0 clips only below 0.01, as the client's shader does", () => {
  assert.equal(alphaCut(0, true), 0.01);
  assert.equal(alphaCut(0, false), 0.01);
});

test("a record with any other alpha byte draws solid, holes or not", () => {
  assert.equal(alphaCut(1, true), 0);
  assert.equal(alphaCut(2, true), 0);
  assert.equal(alphaCut(255, false), 0);
});

test("a mesh by itself is cut by the byte of the row that draws it, as that row is in F6", () => {
  // The file's view hands the byte to the viewer every model is drawn in, which cuts by it.
  assert.match(readFileSync("src/features/legacy/LegacyModel.tsx", "utf8"), /<ModelViewport [^\n]*alphaMode=\{alpha \?\? undefined\}/);
  assert.match(readFileSync("src/components/ModelViewport.tsx", "utf8"), /mat\.alphaTest = opt\.textured && map \? alphaCut\(\(mat\.userData\.alphaMode as number \| undefined\) \?\? mode, mat\.userData\.alpha === true\) : 0;/);
});
