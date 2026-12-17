import { test } from "node:test";
import assert from "node:assert/strict";
import { rendererNote } from "../../src/features/servermap/renderer.ts";

const angle = (api: string) => `ANGLE (NVIDIA, NVIDIA GeForce RTX 4090 (0x00002684) ${api} vs_5_0 ps_5_0, D3D11)`;

test("a Direct3D 11 ANGLE string is fine and names Direct3D 11", () => {
  const n = rendererNote(angle("Direct3D11"))!;
  assert.equal(n.kind, "fine");
  assert.match(n.words, /Direct3D 11/);
});

test("Direct3D11on12, Direct3D 12 and Direct3D9Ex are named as a problem", () => {
  for (const api of ["Direct3D11on12", "Direct3D12", "Direct3D 12", "Direct3D9Ex"]) {
    assert.equal(rendererNote(angle(api))!.kind, "problem", api);
  }
});

test("any other renderer is a problem", () => {
  assert.equal(rendererNote("ANGLE (Google, Vulkan 1.3.0 (SwiftShader Device), SwiftShader driver)")!.kind, "problem");
  assert.equal(rendererNote("Mesa llvmpipe")!.kind, "problem");
});

test("the basic render driver is slow", () => {
  const n = rendererNote("ANGLE (Microsoft, Microsoft Basic Render Driver (0x0000008C) Direct3D11 vs_5_0 ps_5_0, D3D11)")!;
  assert.equal(n.kind, "slow");
  assert.match(n.words, /Remote Desktop/);
});

test("no string is said, not silent", () => {
  for (const none of [null, undefined, ""]) {
    const n = rendererNote(none);
    assert.equal(n.kind, "unknown");
    assert.match(n.words, /not reported/);
  }
});

test("the basic driver on Direct3D 11 on 12 is still named a problem", () => {
  assert.equal(rendererNote("ANGLE (Microsoft, Microsoft Basic Render Driver Direct3D11on12 vs_5_0, D3D11)").kind, "problem");
});
