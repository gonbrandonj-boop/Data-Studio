import assert from "node:assert/strict";
import { test } from "node:test";
import { defaultLayout, layoutWords, normalized } from "../../src/features/legacy/sahLayout.ts";

test("a new layout is GCM with the nonce first and the tag last", () => {
  assert.equal(layoutWords(defaultLayout()), "GCM, 12-byte header, nonce at byte 0, tag at 16 bytes before the end");
});

test("a layout keeps only its mode's fields", () => {
  const cbc = normalized({ ...defaultLayout(), mode: "cbc", chunk: { size: 512, nonce: "xorBe" }, aadHeader: true });
  assert.equal(cbc.tag, null);
  assert.equal(cbc.chunk, null);
  assert.equal(cbc.aadHeader, false);
  assert.equal(cbc.padded, true);
  const ecb = normalized({ ...defaultLayout(), mode: "ecb" });
  assert.deepEqual(ecb.iv, { kind: "zero" });
  const stored = normalized({ ...defaultLayout(), chunk: { size: 4096, nonce: "stored" } });
  assert.deepEqual(stored.iv, { kind: "zero" });
  assert.equal(stored.tag, null);
});

test("a stated derivation and size field are in its words", () => {
  const l = { ...defaultLayout(), kdf: { kind: "pbkdf2" as const, salt: null, iterations: 1000, len: 32 }, size: { pos: { at: 8 }, width: 8 } };
  assert.equal(layoutWords(l), "GCM, 12-byte header, nonce at byte 0, tag at 16 bytes before the end, key from PBKDF2 (1000 rounds), size at byte 8");
});
